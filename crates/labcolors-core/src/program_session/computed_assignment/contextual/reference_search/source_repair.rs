//! Seek a nearby admitted source when inverse compositing or byte rounding
//! misses a condition. A pigment is tested against all its registered uses
//! on the proposed backdrops. Only the subsequent joint V3 evaluation can
//! accept the assignment, including when a repaired pigment changes a backdrop.
use super::super::tonal_ray::{source_on_tonal_ray, tone_position, tone_source};
use super::*;
use crate::appearance::PaintOnBackdrop;

mod backdrop;
mod hierarchy;
use backdrop::{BackdropPins, MovableBackdrops};

#[derive(Clone, Copy)]
enum Condition<I> {
    Intent(usize),
    Visible(I),
    RelativeSeparation(I, VisibleSeparationBoundsV1),
}

// The pigment ray may miss the entire distance band on a tinted backdrop.
// Project toward/away from the guided color *around the actual visible backdrop*;
// at coincidence try both lightness directions instead. These are hints only.
#[derive(Clone, Copy)]
struct BackdropSeparationHint<'graph> {
    sample: PaintOnBackdrop<'graph>,
    backdrop: Srgb8,
    alpha: f64,
    bounds: VisibleSeparationBoundsV1,
}

impl BackdropSeparationHint<'_> {
    fn sources(self, origin: Srgb8) -> [Srgb8; 2] {
        let Self {
            sample,
            backdrop,
            alpha,
            bounds,
        } = self;
        let actual = lab(Srgb8::new(sample.project(origin).0.visible()));
        let center = lab(backdrop);
        let length = squared_distance(actual, center).sqrt();
        let direction = if length == 0.0 {
            [1.0, 0.0, 0.0]
        } else {
            std::array::from_fn(|axis| (actual[axis] - center[axis]) / length)
        };
        let radius = bounds.minimum().midpoint(bounds.maximum());
        [radius, -radius].map(|radius| {
            let desired = std::array::from_fn(|axis| center[axis] + direction[axis] * radius);
            let rgb = crate::spaces::srgb::srgb8_from_linear(
                crate::spaces::oklab::oklab_to_srgb_linear(desired),
            );
            inverse_hint(rgb, backdrop.bytes(), alpha)
        })
    }
}

type Uses<'g, I> = Vec<(PaintOnBackdrop<'g>, Condition<I>)>;
type Placement<I> = (CompiledOccurrenceSlotV1, Condition<I>);

enum Repair<'a> {
    Projected(bool),
    Missing,
    PinRejected,
    Unsupported(MovableBackdrops<'a>),
}

pub(super) enum RepairStart {
    Assessed { failures: usize },
    Conditioned { limit: u64 },
}

/// A pigment probe cannot consume work retained for changing its support.
/// Unspent work is returned, including on a successful early exit.
fn spend_above<T>(work: &mut u64, reserve: u64, search: impl FnOnce(&mut u64) -> T) -> T {
    let allowance = work.saturating_sub(reserve);
    let mut available = allowance;
    let outcome = search(&mut available);
    *work -= allowance - available;
    outcome
}

#[cfg(test)]
mod budget_tests {
    use super::*;
    use crate::composition::source_over_channel_srgb8;

    #[test]
    fn a_failed_pigment_ray_leaves_work_to_try_a_different_support() {
        let origin = Srgb8::new([125; 3]);
        let domain = AssignmentDomainV1::Gray {
            lower: 0,
            upper: 255,
        };
        let seek = |support, remaining: &mut u64| {
            source_on_tonal_ray(origin, origin, domain, |rgb| {
                *remaining = remaining.checked_sub(2)?;
                Some(source_over_channel_srgb8(rgb.bytes()[0], 0.5, support) == 190)
            })
        };
        // No 50%-opaque pigment over black reaches 190. On white, 125 does.
        let mut work = 128;
        assert_eq!(spend_above(&mut work, 64, |w| seek(0, w)), None);
        assert_eq!(work, 64);
        assert_eq!(seek(255, &mut work), Some(origin));
        assert_eq!(work, 62);
        let mut fixed = 128;
        assert_eq!(spend_above(&mut fixed, 0, |w| seek(0, w)), None);
        assert_eq!(fixed, 0);
    }
}

#[derive(Clone, Copy, Default)]
struct SourceEffect {
    hierarchy_member: bool,
    changed: bool,
}

impl<'a, 'p, 'program, 'scratch, E: ProgramConstraintEvaluatorSetV1>
    ReferenceRuntimeV1<'a, 'p, 'program, 'scratch, E>
{
    fn use_admitted(
        &self,
        source: Srgb8,
        (sample, condition): (PaintOnBackdrop<'_>, Condition<E::Invocation>),
        evaluator: &E,
    ) -> Option<bool> {
        let (point, emission) = sample.project(source);
        match condition {
            Condition::Intent(i) => {
                let target = &self.context.targets[i];
                let visible = Srgb8::new(point.visible());
                (target.admits_displacement(lab(target.declaration.operand(source, visible)))
                    && target.effective_intent().is_none_or(|intent| {
                        intent
                            .identity
                            .contains(target.identity_point(source, visible))
                    }))
                .then_some(true)
            }
            Condition::Visible(rule) | Condition::RelativeSeparation(rule, _) => Some(
                evaluator.allows_source_hint(ProgramPointTargetV1::new(point, emission), rule)
                    != Some(false),
            ),
        }
    }

    fn source_violations(
        &self,
        local: usize,
        source: Srgb8,
        uses: &Uses<'_, E::Invocation>,
        evaluator: &E,
    ) -> Option<usize> {
        if !self.context.domains[local].contains(source) {
            return None;
        }
        let mut failures = 0;
        for &usage in uses {
            failures += usize::from(!self.use_admitted(source, usage, evaluator)?);
        }
        Some(failures)
    }

    fn admits_source(
        &self,
        local: usize,
        source: Srgb8,
        uses: &Uses<'_, E::Invocation>,
        evaluator: &E,
    ) -> bool {
        self.context.domains[local].contains(source)
            && uses
                .iter()
                .all(|&usage| self.use_admitted(source, usage, evaluator) == Some(true))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn repair_sources(
        &mut self,
        values: &mut [Srgb8],
        order: &[(usize, usize)],
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        work: &mut u64,
        arena: &mut ProgramEvaluationArenaV1<E>,
        start: RepairStart,
    ) -> Result<Option<usize>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let Some(indices) = self.context.constraint_indices else {
            return Ok(None);
        };
        let targets = self.context.targets;
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let setup = targets.len().saturating_add(indices.len());
        let Some(left) = work.checked_sub(setup as u64) else {
            return Ok(None);
        };
        *work = left;
        let mut placements = buffer(targets.len(), Vec::new()).map_err(allocation)?;
        let mut sources = Vec::new();
        sources
            .try_reserve_exact(targets.len())
            .map_err(|_| allocation(()))?;
        let writable = if matches!(start, RepairStart::Conditioned { .. }) {
            let mut writable = buffer(targets.len(), false).map_err(allocation)?;
            for &(_, local) in order {
                writable[local] = true;
            }
            Some(writable)
        } else {
            None
        };
        for (local, target) in targets.iter().enumerate() {
            let rep = self.context.target_representative(local);
            if writable.as_ref().is_some_and(|w| !w[rep]) {
                continue;
            }
            sources.push((target_paint_input_id(target.id), rep));
            if let Some(slot) = target.appearance {
                pushed(&mut placements[rep], (slot, Condition::Intent(local)))
                    .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            }
        }
        sources.sort_unstable_by_key(|&(port, _)| port);
        for &index in indices {
            let constraint = &epoch.constraints[index];
            if !ProgramEvaluationPhaseV1::Hard.includes(constraint.mode) {
                continue;
            }
            if let CompiledProgramConstraintBodyV1::VisibleUnary {
                occurrence,
                slot,
                invocation,
                ..
            } = constraint.body
            {
                if let Some(local) = epoch
                    .graph
                    .occurrence_source_input(occurrence)
                    .and_then(|port| sources.binary_search_by_key(&port, |&(id, _)| id).ok())
                    .map(|i| sources[i].1)
                {
                    let condition = match constraint
                        .derived_from_reference
                        .then(|| epoch.evaluator.constraint_content(invocation))
                    {
                        Some(ProgramConstraintContentV1::VisibleSeparation { bounds, .. }) => {
                            Condition::RelativeSeparation(invocation, bounds)
                        }
                        _ => Condition::Visible(invocation),
                    };
                    pushed(&mut placements[local], (slot, condition))
                        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                }
            }
        }
        let reserve = *work / 2;
        let project = |search: &Self,
                       values: &mut [Srgb8],
                       pin: Option<BackdropPins<'_>>,
                       authored_origin: bool,
                       runtime: &mut _,
                       work: &mut u64| {
            search.repair_on_backdrops(
                values,
                order,
                pin,
                &sources,
                &placements,
                indices,
                runtime,
                epoch,
                scenarios,
                reserve,
                work,
                authored_origin,
            )
        };
        if let RepairStart::Conditioned { limit } = start {
            if self.evidence.visited >= limit {
                return Ok(None);
            }
            // Complete only the unassigned paints. Try their authored origins
            // once as well as guided origins; the full joint profile decides.
            let pin = Some(BackdropPins::conditioned());
            let mut guided = cloned(values).map_err(allocation)?;
            let mut result = match project(self, &mut guided, pin, false, runtime, work)? {
                Repair::Missing => return Ok(None),
                Repair::Unsupported(_) | Repair::PinRejected => Some(usize::MAX),
                Repair::Projected(_) => {
                    self.assess_tuple(runtime, epoch, scenarios, &mut guided, arena)?
                }
            };
            // The second proposal keeps the same support colors. Use the
            // physically authored occurrences as the origin for attached
            // pigments, so a valid chromatic ink needn't be rediscovered
            // from an achromatic endpoint after a support moves.
            let authored_differs = order
                .iter()
                .any(|&(_, local)| guided[local] != targets[local].declaration.anchor);
            if authored_differs
                && self.evidence.visited < limit
                && matches!(
                    project(self, values, pin, true, runtime, work)?,
                    Repair::Projected(_)
                )
                && self.assess_tuple(runtime, epoch, scenarios, values, arena)? == Some(0)
            {
                result = Some(0);
            }
            return Ok(result);
        }
        let assessed = cloned(values).map_err(allocation)?;
        let projected = project(self, values, None, false, runtime, work)?;
        if matches!(projected, Repair::Missing | Repair::PinRejected) {
            return Ok(None);
        }
        let failures = match start {
            RepairStart::Assessed { failures } if assessed == values => failures,
            _ => {
                let Some(failures) = self.assess_tuple(runtime, epoch, scenarios, values, arena)?
                else {
                    return Ok(None);
                };
                failures
            }
        };
        match projected {
            Repair::Projected(_) => {
                let mut remaining = failures;
                // Individually admitted paints can still violate a relation. Try
                // nearby tones across the whole projection before spending a
                // complete ray on any one paint. Keep the other starts available.
                let limit = self.budget / PAINT_BUDGET_DIVISOR;
                if self.best.is_some() || self.evidence.visited >= limit {
                    return Ok(None);
                }
                let mut trial = assessed;
                for distance in 0..=u8::MAX {
                    for &(_, local) in order {
                        let domain = self.context.domains[local];
                        let pivot = tone_position(values[local], domain);
                        for step in tonal_ray::steps_at_distance(pivot, distance) {
                            if *work == 0 || self.evidence.visited >= limit {
                                return Ok(None);
                            }
                            *work -= 1;
                            let source =
                                tone_source(targets[local].character_source(), domain, step);
                            if source == values[local] || !domain.contains(source) {
                                continue;
                            }
                            trial.copy_from_slice(values);
                            trial[local] = source;
                            let Some(next) =
                                self.assess_tuple(runtime, epoch, scenarios, &mut trial, arena)?
                            else {
                                return Ok(None);
                            };
                            if next < remaining {
                                values.copy_from_slice(&trial);
                                remaining = next;
                                if remaining == 0 {
                                    return Ok(None);
                                }
                                break;
                            }
                        }
                    }
                }
            }
            Repair::Unsupported(supports) => {
                supports.search(values, failures, work, |values, pin, work| {
                    if self.evidence.visited >= self.budget {
                        return Ok(None);
                    }
                    match project(self, values, Some(pin), false, runtime, work)? {
                        Repair::Missing => return Ok(None),
                        Repair::PinRejected => return Ok(Some(usize::MAX)),
                        _ => {}
                    }
                    self.assess_tuple(runtime, epoch, scenarios, values, arena)
                })?;
            }
            Repair::Missing | Repair::PinRejected => {}
        }
        Ok(None)
    }

    // Stage every source in the batch before changing the tuple. A bounded
    // refresh can preserve its last proposal if any sibling runs out of work.
    #[allow(clippy::too_many_arguments)]
    fn project_batch(
        &self,
        values: &mut [Srgb8],
        batch: &[(usize, usize)],
        pin: Option<BackdropPins<'_>>,
        sources: &[(PaintInputId, usize)],
        placements: &[Vec<Placement<E::Invocation>>],
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        reserve: u64,
        work: &mut u64,
        authored_origin: bool,
        mut changed: impl FnMut(usize),
    ) -> Result<Repair<'a>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let targets = self.context.targets;
        let rows = &self.context.local_cases.order;
        let slots = batch
            .iter()
            .map(|&(_, local)| placements[local].len())
            .sum();
        if !self.reserve_projection(work, runtime, epoch, rows.len(), slots) {
            return Ok(Repair::Missing);
        }
        self.context.expand_sources(values);
        apply_targets::<E>(targets, runtime, values)?;
        let mut paints = prepare_candidate_paints(
            &epoch.graph,
            self.context.physical,
            runtime.bindings,
            epoch.observation_group.schema.as_slice(),
            runtime.workspace,
        )
        .map_err(map_program_execution_binding_error)?;
        let mut samples = buffer(
            batch.len(),
            (
                Srgb8::new([0; 3]),
                Uses::new(),
                MovableBackdrops::default(),
                None,
            ),
        )
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        for &case in rows {
            let observed = scenarios
                .physical_values(case)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            let view = paints.evaluate_physical_case(observed);
            for (index, &(_, local)) in batch.iter().enumerate() {
                if case == rows[0] {
                    let (backdrop, alpha) = context_of(&targets[local], &view)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    let guided = pin.and_then(|p| p.source(local)).unwrap_or_else(|| {
                        if authored_origin {
                            targets[local].declaration.anchor
                        } else {
                            self.guided_source(local, case, Srgb8::new(backdrop), alpha)
                        }
                    });
                    samples[index].0 = guided;
                }
                for &(slot, condition) in &placements[local] {
                    let sample = view
                        .paint_on_backdrop(slot)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    if let (None, Condition::RelativeSeparation(_, bounds)) =
                        (samples[index].3, condition)
                    {
                        let certificate = view
                            .occurrence_at(slot)
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?
                            .certificate();
                        samples[index].3 = Some(BackdropSeparationHint {
                            sample,
                            backdrop: Srgb8::new(certificate.backdrop_rgb()),
                            alpha: certificate.subject_opacity().value(),
                            bounds,
                        });
                    }
                    pushed(&mut samples[index].1, (sample, condition))
                        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                    if pin.is_none()
                        && !samples[index]
                            .2
                            .observe(slot, Some(local), &view, sources, &self.context, work)
                            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?
                    {
                        return Ok(Repair::Missing);
                    }
                }
            }
        }
        let mut unsupported = MovableBackdrops::default();
        let mut incomplete = false;
        for ((_, local), (origin, uses, supports, hint)) in batch.iter().copied().zip(&mut samples)
        {
            let domain = self.context.domains[local];
            let mut best = None;
            let mut probe = |source, remaining: &mut u64| {
                *remaining = remaining.checked_sub(uses.len() as u64 + 1)?;
                let count = self.source_violations(local, source, uses, &epoch.evaluator);
                if let Some(failures) = count {
                    if best.is_none_or(|(prior, _)| failures < prior) {
                        best = Some((failures, source));
                    }
                }
                Some(count == Some(0))
            };
            let held = if supports.movable() { reserve } else { 0 };
            if let Some(fixed) = pin.and_then(|p| p.source(local)) {
                match probe(fixed, work) {
                    Some(true) => continue,
                    Some(false) => return Ok(Repair::PinRejected),
                    None => return Ok(Repair::Missing),
                }
            }
            let source = spend_above(work, held, |available| {
                // Use one physical edge in stable case order. Every proposal
                // is still checked at every use on the current support.
                if let Some(hint) = hint.filter(|_| *available >= 4 * (uses.len() as u64 + 1)) {
                    if probe(*origin, available) == Some(true) {
                        return Some(*origin);
                    }
                    *available -= 1; // project both trial sources
                    if let Some(source) = hint
                        .sources(*origin)
                        .into_iter()
                        .find(|&source| probe(source, available) == Some(true))
                    {
                        return Some(source);
                    }
                }
                if let Some(source) =
                    source_on_tonal_ray(*origin, targets[local].character_source(), domain, |s| {
                        probe(s, available)
                    })
                {
                    return Some(source);
                }
                if probe(values[local], available) == Some(true) {
                    return Some(values[local]);
                }
                if pin.is_some_and(|p| p.is_dependent(local)) {
                    return None;
                }
                let held_for_other_pins = if pin.is_some() { reserve } else { 0 };
                spend_above(available, held_for_other_pins, |left| {
                    super::source_domain::nearby(domain, *origin, |s| probe(s, left))
                })
            });
            if let Some(source) = source {
                *origin = source;
            } else {
                // Partial local support is evidence for the next private
                // coordinate trial, never authority to return a frame.
                *origin = best.map_or(values[local], |(_, s)| s);
                incomplete = true;
                if pin.is_none() {
                    supports
                        .mark(local)
                        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                    unsupported
                        .include(std::mem::take(supports))
                        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                }
            }
        }
        let mut updated = false;
        for ((_, local), (source, _, _, _)) in batch.iter().copied().zip(samples) {
            if values[local] != source {
                values[local] = source;
                changed(local);
                updated = true;
            }
        }
        Ok(if incomplete {
            Repair::Unsupported(unsupported)
        } else {
            Repair::Projected(updated)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn repair_on_backdrops(
        &self,
        values: &mut [Srgb8],
        order: &[(usize, usize)],
        pin: Option<BackdropPins<'_>>,
        sources: &[(PaintInputId, usize)],
        placements: &[Vec<Placement<E::Invocation>>],
        indices: &[usize],
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        reserve: u64,
        work: &mut u64,
        authored_origin: bool,
    ) -> Result<Repair<'a>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let mut changed = false;
        let mut incomplete = false;
        let mut unsupported = MovableBackdrops::default();
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        for batch in dependency_batches(order, self.mode) {
            match self.project_batch(
                values,
                batch,
                pin,
                sources,
                placements,
                runtime,
                epoch,
                scenarios,
                reserve,
                work,
                authored_origin,
                |_| {},
            )? {
                Repair::Projected(updated) => changed |= updated,
                stopped @ (Repair::Missing | Repair::PinRejected) => return Ok(stopped),
                Repair::Unsupported(s) => {
                    incomplete = true;
                    unsupported.include(s).map_err(allocation)?;
                }
            }
        }
        let mut effects = Vec::new();
        let mut hierarchy_changed = false;
        for &index in indices {
            let constraint = &epoch.constraints[index];
            if !ProgramEvaluationPhaseV1::Hard.includes(constraint.mode) {
                continue;
            }
            if let CompiledProgramConstraintBodyV1::ComputedVisibleRelation {
                occurrences,
                hierarchy,
            } = &constraint.body
            {
                if effects.is_empty() {
                    let Some(left) = work.checked_sub(values.len() as u64) else {
                        return Ok(Repair::Missing);
                    };
                    *work = left;
                    effects = buffer(values.len(), SourceEffect::default())
                        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                }
                let mut supports = MovableBackdrops::default();
                if let Some(repaired) = self.repair_hierarchy(
                    values,
                    occurrences,
                    hierarchy,
                    sources,
                    placements,
                    &mut effects,
                    runtime,
                    epoch,
                    scenarios,
                    pin,
                    &mut supports,
                    reserve,
                    unsupported.movable(),
                    work,
                )? {
                    hierarchy_changed |= repaired;
                } else {
                    incomplete = true;
                    unsupported.include(supports).map_err(allocation)?;
                }
            }
        }
        if hierarchy_changed {
            // A repaired panel can be below a primary use, a repeated pigment
            // or a fixed intermediate layer. Only revisit such sources; keep
            // the selected hierarchy members fixed during this one pass.
            let mut dependents = Vec::new();
            for batch in dependency_batches(order, self.mode) {
                dependents.clear();
                for &(depth, local) in batch {
                    let Some(left) = work.checked_sub(1 + placements[local].len() as u64) else {
                        return Ok(Repair::Projected(true));
                    };
                    *work = left;
                    if effects[local].hierarchy_member {
                        continue;
                    }
                    'uses: for &(slot, _) in &placements[local] {
                        for port in epoch.graph.backdrop_sources(slot) {
                            let Some(left) = work.checked_sub(1) else {
                                return Ok(Repair::Projected(true));
                            };
                            *work = left;
                            if sources
                                .binary_search_by_key(&port, |&(id, _)| id)
                                .is_ok_and(|i| effects[sources[i].1].changed)
                            {
                                pushed(&mut dependents, (depth, local)).map_err(|_| {
                                    ProgramSessionEvaluationError::ResourceExhausted
                                })?;
                                break 'uses;
                            }
                        }
                    }
                }
                if !dependents.is_empty() {
                    match self.project_batch(
                        values,
                        &dependents,
                        pin,
                        sources,
                        placements,
                        runtime,
                        epoch,
                        scenarios,
                        reserve,
                        work,
                        authored_origin,
                        |local| effects[local].changed = true,
                    )? {
                        stopped @ (Repair::Missing | Repair::PinRejected) => return Ok(stopped),
                        Repair::Projected(_) => {}
                        Repair::Unsupported(s) => {
                            incomplete = true;
                            unsupported.include(s).map_err(allocation)?;
                        }
                    }
                }
            }
        }
        if incomplete {
            return Ok(Repair::Unsupported(unsupported));
        }
        Ok(Repair::Projected(changed || hierarchy_changed))
    }
}
