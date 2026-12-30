//! Authored Point composition in the ordinary Program selector. Proposal order
//! is heuristic; certified symmetric profiles alone retain a feasible tuple.
//! This byte-domain discovery is not a proof about the continuous source domain.

use super::reference_completion::{
    PointMeasurementPrecisionV1, PointMeasurementV1, PreparedPointSelectionV1,
};
use super::*;
use crate::certified_numeric::{CertifiedScalarV1, sort_descending_profile};

#[derive(Clone, Copy)]
pub(super) struct PointRegionV1<'a> {
    node: RegionNodeV1<'a>,
    order: Option<&'a [usize]>,
}

impl<'a> PointRegionV1<'a> {
    fn position(self, local: usize) -> Ordering {
        self.order.map_or_else(
            || local.cmp(&self.node.depth),
            |ranks| ranks[local].cmp(&ranks[self.node.depth]),
        )
    }

    pub(super) fn is_fixed(self, local: usize) -> bool {
        self.position(local) == Ordering::Less
    }

    pub(super) fn domain(
        self,
        local: usize,
        values: &[Srgb8],
        whole: AssignmentDomainV1<'a>,
    ) -> AssignmentDomainV1<'a> {
        match self.position(local) {
            Ordering::Less => {
                let point = values[local].bytes();
                AssignmentDomainV1::Cube {
                    lower: point,
                    upper: point,
                }
            }
            Ordering::Equal => self.node.domain,
            Ordering::Greater => whole,
        }
    }
}

pub(super) fn measured<E: ProgramConstraintEvaluatorSetV1>(
    value: Result<(), reference_completion::ReferenceCompletionErrorV1<ProgramEvaluatorError<E>>>,
) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    match value {
        Ok(()) => Ok(true),
        Err(reference_completion::ReferenceCompletionErrorV1::Numeric(_)) => Ok(false),
        Err(reference_completion::ReferenceCompletionErrorV1::ResourceExhausted) => {
            Err(ProgramSessionEvaluationError::ResourceExhausted)
        }
        Err(reference_completion::ReferenceCompletionErrorV1::Binding(error)) => {
            Err(map_program_execution_binding_error(error))
        }
        Err(reference_completion::ReferenceCompletionErrorV1::Evaluation(error)) => Err(error),
        Err(_) => Err(ProgramSessionEvaluationError::InternalInvariant),
    }
}

pub(in crate::program_session) fn execution_profile_identity(budget: u64) -> [u8; 32] {
    const DOMAIN: &[u8] = b"labcolors.composition-point.v19.tone-grounds.visible-source-order.authored-range-start.transparent-primary.independent-neutral-tone-traversal.bounded-opaque-backdrop-order.paired-source-tones.coupled-material-neighborhood.material-source-discovery.authored-segment-polish.monotone-source-over.nominal-visible-boxes.certified-full-point.worst-case-per-use.explicit-tone-first.substitution-equivalent-leaf-profile.lex-minimax.source-frontier.component-budget.hard-region.byte-discovery.authored-continuous-minimum.reference-visible-minimum.measured-incumbent-recovery\0";
    execution_identity_with_budget(DOMAIN, budget)
}

#[derive(Default)]
pub(super) struct BuffersV1 {
    values: Vec<Srgb8>,
    best: Vec<Srgb8>,
    working: Vec<Srgb8>,
    authored: Vec<Srgb8>,
    scores: Vec<f64>,
    constant_primary: Vec<bool>,
    primary: Vec<CertifiedScalarV1>,
    source: Vec<CertifiedScalarV1>,
    best_primary: Vec<CertifiedScalarV1>,
    best_source: Vec<CertifiedScalarV1>,
    refined_primary: Vec<CertifiedScalarV1>,
    refined_source: Vec<CertifiedScalarV1>,
    left: Vec<CertifiedScalarV1>,
    right: Vec<CertifiedScalarV1>,
    sort: Vec<CertifiedScalarV1>,
}

fn copy<T: Copy>(destination: &mut Vec<T>, source: &[T]) -> Result<(), ()> {
    destination.clear();
    destination.try_reserve(source.len()).map_err(|_| ())?;
    destination.extend_from_slice(source);
    Ok(())
}

pub(super) fn profile_order(a: &[CertifiedScalarV1], b: &[CertifiedScalarV1]) -> Option<Ordering> {
    for (&a, &b) in a.iter().zip(b) {
        if a.strictly_below(b) {
            return Some(Ordering::Less);
        }
        if b.strictly_below(a) {
            return Some(Ordering::Greater);
        }
        if !a.proves_equal(b) {
            return None;
        }
    }
    Some(Ordering::Equal)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IncumbentProfileV1 {
    Unmeasured,
    Measured(PointMeasurementPrecisionV1),
}

/// A feasible tuple remains available even if its objective cannot be
/// measured. Once a certified profile is available, an unmeasured tuple
/// cannot displace it. Comparability and feasibility are independent.
#[derive(Default)]
pub(super) struct FeasibleIncumbentV1 {
    profile: Option<IncumbentProfileV1>,
    unresolved_comparison: bool,
}

impl FeasibleIncumbentV1 {
    pub(super) fn has_value(&self) -> bool {
        self.profile.is_some()
    }

    pub(super) fn precision(&self) -> Option<PointMeasurementPrecisionV1> {
        match self.profile {
            Some(IncumbentProfileV1::Measured(precision)) => Some(precision),
            _ => None,
        }
    }

    pub(super) fn refined(&mut self) {
        debug_assert!(self.precision().is_some());
        self.profile = Some(IncumbentProfileV1::Measured(
            PointMeasurementPrecisionV1::Refined,
        ));
    }

    pub(super) fn unresolved(&self) -> bool {
        self.unresolved_comparison || self.profile == Some(IncumbentProfileV1::Unmeasured)
    }

    pub(super) fn consider(
        &mut self,
        measured: bool,
        precision: PointMeasurementPrecisionV1,
        order: Option<Ordering>,
        tuple_order: Ordering,
    ) -> bool {
        // A distinct tuple with an unproved order must never count as a
        // proved tie. Keep conservative evidence even if it is later
        // discarded: an improvement of the incumbent alone cannot certify
        // its relationship to every previously incomparable tuple.
        self.unresolved_comparison |= self.has_value()
            && tuple_order != Ordering::Equal
            && (!measured || self.precision().is_none() || order.is_none());
        let next = if measured {
            IncumbentProfileV1::Measured(precision)
        } else {
            IncumbentProfileV1::Unmeasured
        };
        let retain = match (self.profile, next) {
            (None, _) => true,
            (Some(IncumbentProfileV1::Unmeasured), IncumbentProfileV1::Measured(_)) => true,
            (Some(IncumbentProfileV1::Unmeasured), IncumbentProfileV1::Unmeasured) => {
                tuple_order == Ordering::Less
            }
            (Some(IncumbentProfileV1::Measured(_)), IncumbentProfileV1::Unmeasured) => false,
            (Some(IncumbentProfileV1::Measured(_)), IncumbentProfileV1::Measured(_)) => {
                order == Some(Ordering::Less)
                    || order == Some(Ordering::Equal) && tuple_order == Ordering::Less
            }
        };
        if retain {
            self.profile = Some(next);
        }
        retain
    }
}

fn initial_precision() -> PointMeasurementPrecisionV1 {
    #[cfg(test)]
    if tests::force_refined() {
        return PointMeasurementPrecisionV1::Refined;
    }
    PointMeasurementPrecisionV1::Screened
}

fn sorted_order(buffers: &mut BuffersV1) -> Option<Ordering> {
    let zero = CertifiedScalarV1::exact(0.0).ok()?;
    buffers.sort.resize(buffers.left.len(), zero);
    sort_descending_profile(&mut buffers.left, &mut buffers.sort).ok()?;
    sort_descending_profile(&mut buffers.right, &mut buffers.sort).ok()?;
    profile_order(&buffers.left, &buffers.right)
}

fn compare_primary<E: ProgramConstraintEvaluatorSetV1>(
    prepared: &PreparedPointSelectionV1<'_, '_, E>,
    context: &ContextV1<'_>,
    component: &ComputedComponentV1,
    buffers: &mut BuffersV1,
    region: Option<PointRegionV1<'_>>,
) -> Option<Ordering> {
    // A plain ground sets the input to a local tone. Stacked tone curves
    // remain peers, as do colors related only by a hard condition.
    for (ground, explicit_tone) in [(true, false), (false, true), (false, false)] {
        if !ground && !explicit_tone && !context.shared_characters.is_empty() {
            let misses = if let Some(region) = region {
                context.shared_character_misses(|local| {
                    region
                        .domain(local, &buffers.values, context.domains[local])
                        .bounds()
                })
            } else {
                context.shared_point_misses(&buffers.values)
            };
            let order = misses.cmp(&context.shared_point_misses(&buffers.best));
            if order != Ordering::Equal {
                return Some(order);
            }
        }
        buffers.left.clear();
        buffers.right.clear();
        // A shared immutable expression can be cancelled from both multisets.
        // Matching non-singleton bounds never authorize cancellation.
        for variable in 0..component.point_variable_count() {
            let local = component.point_variable(variable);
            if context.targets[local].tone_ground != ground
                || context.targets[local].has_explicit_tone() != explicit_tone
                || buffers.constant_primary.get(local) == Some(&true)
                || prepared.same_point_expression(
                    component,
                    local,
                    &buffers.values,
                    &buffers.best,
                    region,
                )
            {
                continue;
            }
            buffers.left.push(buffers.primary[variable]);
            buffers.right.push(buffers.best_primary[variable]);
        }
        match sorted_order(buffers)? {
            Ordering::Equal => {}
            order => return Some(order),
        }
    }
    Some(Ordering::Equal)
}

fn compare<E: ProgramConstraintEvaluatorSetV1>(
    prepared: &PreparedPointSelectionV1<'_, '_, E>,
    context: &ContextV1<'_>,
    component: &ComputedComponentV1,
    buffers: &mut BuffersV1,
    region: Option<PointRegionV1<'_>>,
) -> Option<Ordering> {
    match compare_primary(prepared, context, component, buffers, region)? {
        Ordering::Equal => {}
        order => return Some(order),
    }
    buffers.left.clear();
    buffers.right.clear();
    for variable in 0..component.point_variable_count() {
        let local = component.point_variable(variable);
        if region.is_none_or(|node| node.is_fixed(local))
            && buffers.values[local] == buffers.best[local]
        {
            continue;
        }
        buffers.left.push(buffers.source[variable]);
        buffers.right.push(buffers.best_source[variable]);
    }
    sorted_order(buffers)
}

struct SearchV1<'a, 'context, 'program, 'scratch, E: ProgramConstraintEvaluatorSetV1> {
    context: &'a ContextV1<'context>,
    component: &'a ComputedComponentV1,
    prepared: &'a mut PreparedPointSelectionV1<'program, 'scratch, E>,
    buffers: &'a mut BuffersV1,
    evidence: SearchEvidenceV1,
    budget: u64,
    incumbent: FeasibleIncumbentV1,
    initial_precision: PointMeasurementPrecisionV1,
}

impl<E: ProgramConstraintEvaluatorSetV1> SearchV1<'_, '_, '_, '_, E> {
    fn measure_current(
        &mut self,
        region: Option<PointRegionV1<'_>>,
        precision: PointMeasurementPrecisionV1,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        #[cfg(test)]
        tests::measured_profile(region.is_some(), precision);
        measured::<E>(self.prepared.measure_point_component(
            self.component,
            &self.buffers.values,
            region,
            &self.context.local_cases.order,
            &mut self.buffers.primary,
            &mut self.buffers.source,
            PointMeasurementV1::Profile(precision),
        ))
    }

    fn refine_incumbent(
        &mut self,
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        if self.incumbent.precision() != Some(PointMeasurementPrecisionV1::Screened) {
            return Ok(());
        }
        #[cfg(test)]
        tests::refined_incumbent();
        let refined = measured::<E>(self.prepared.measure_point_component(
            self.component,
            &self.buffers.best,
            None,
            &self.context.local_cases.order,
            &mut self.buffers.refined_primary,
            &mut self.buffers.refined_source,
            PointMeasurementV1::Profile(PointMeasurementPrecisionV1::Refined),
        ))?;
        if refined {
            std::mem::swap(
                &mut self.buffers.best_primary,
                &mut self.buffers.refined_primary,
            );
            std::mem::swap(
                &mut self.buffers.best_source,
                &mut self.buffers.refined_source,
            );
            self.incumbent.refined();
        }
        Ok(())
    }

    fn refine_current(
        &mut self,
        region: Option<PointRegionV1<'_>>,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        // The screened enclosure is still valid when refinement fails.
        std::mem::swap(&mut self.buffers.primary, &mut self.buffers.refined_primary);
        std::mem::swap(&mut self.buffers.source, &mut self.buffers.refined_source);
        let refined = self.measure_current(region, PointMeasurementPrecisionV1::Refined)?;
        if !refined {
            std::mem::swap(&mut self.buffers.primary, &mut self.buffers.refined_primary);
            std::mem::swap(&mut self.buffers.source, &mut self.buffers.refined_source);
        }
        Ok(refined)
    }

    fn assess_profile(
        &mut self,
        region: Option<PointRegionV1<'_>>,
    ) -> Result<
        (bool, PointMeasurementPrecisionV1, Option<Ordering>),
        ProgramSessionEvaluationError<ProgramEvaluatorError<E>>,
    > {
        let mut precision = self.initial_precision;
        let mut current_measured = self.measure_current(region, precision)?;
        if !current_measured && precision == PointMeasurementPrecisionV1::Screened {
            precision = PointMeasurementPrecisionV1::Refined;
            current_measured = self.measure_current(region, precision)?;
        }
        if self.incumbent.precision().is_none() || !current_measured {
            return Ok((current_measured, precision, None));
        }
        let mut order = compare(
            self.prepared,
            self.context,
            self.component,
            self.buffers,
            region,
        );
        if order.is_none()
            && (precision == PointMeasurementPrecisionV1::Screened
                || self.incumbent.precision() == Some(PointMeasurementPrecisionV1::Screened))
        {
            // Refine both operands before an ambiguous tuple decision or a
            // budget-affecting region branch. A wider screening interval may
            // neither retain a worse tuple nor consume extra search nodes.
            self.refine_incumbent()?;
            if precision == PointMeasurementPrecisionV1::Screened && self.refine_current(region)? {
                precision = PointMeasurementPrecisionV1::Refined;
            }
            order = compare(
                self.prepared,
                self.context,
                self.component,
                self.buffers,
                region,
            );
        }
        Ok((current_measured, precision, order))
    }

    fn synchronize(&mut self) {
        self.context.expand_sources(&mut self.buffers.values);
    }

    fn assess(
        &mut self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<Option<(usize, bool)>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>>
    {
        if self.evidence.visited >= self.budget {
            return Ok(None);
        }
        self.evidence.visited += 1;
        self.evidence.points += 1;
        self.evidence.examined += 1;
        self.synchronize();
        let failures = assess_refined(
            self.context,
            runtime,
            epoch,
            scenarios,
            &self.buffers.values,
            &mut self.buffers.scores,
            arena,
        )?;
        if failures != 0 {
            return Ok(Some((failures, false)));
        }
        let (measured, precision, order) = self.assess_profile(None)?;
        // At a proved P+S tie, canonical tuple order picks a representative;
        // it is not reported as a scientific improvement.
        let retain = self.incumbent.consider(
            measured,
            precision,
            order,
            self.buffers.values.cmp(&self.buffers.best),
        );
        if retain {
            copy(&mut self.buffers.best, &self.buffers.values)
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            copy(&mut self.buffers.best_primary, &self.buffers.primary)
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            copy(&mut self.buffers.best_source, &self.buffers.source)
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        }
        Ok(Some((0, retain)))
    }

    fn discover_material_sources(
        &mut self,
        seed_limit: u64,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        // A desired visible tone can lie outside the gamut a translucent source
        // can produce. Probe the physical source itself with independently varied
        // lightness and chroma. Hold other paints at their authored values first,
        // then try either domain endpoint of one companion to cross a joint
        // constraint boundary. Only the complete tuple can become an incumbent.
        let component = self.component;
        let context = self.context;
        let variables = component.point_variable_count();
        let endpoints = (0..variables).flat_map(|v| {
            let local = component.point_variable(v);
            let (low, high) = context.domains[local].bounds();
            [(local, low), (local, high)].map(|(local, rgb)| (local, Srgb8::new(rgb)))
        });
        let mut remaining = seed_limit.saturating_sub(self.evidence.visited);
        self.buffers.values.copy_from_slice(&self.buffers.authored);
        for companion in std::iter::once(None).chain(endpoints.map(Some)) {
            if remaining == 0 {
                break;
            }
            if let Some((local, source)) = companion {
                if source == self.buffers.authored[local] {
                    continue;
                }
                self.buffers.values[local] = source;
            }
            for variable in 0..variables {
                let local = self.component.point_variable(variable);
                if companion.is_some_and(|(other, _)| other == local) {
                    continue;
                }
                let anchor = self.buffers.authored[local];
                let chroma_steps = if anchor.is_achromatic() { 0 } else { 8 };
                for chroma_step in 0..=chroma_steps {
                    let chroma = 1.0 - f64::from(chroma_step) / 8.0;
                    let mut previous = None;
                    for index in 0..=128_u8 {
                        // Count even a duplicate or out-of-domain hint so a small
                        // budget also bounds the cost of constructing proposals.
                        if remaining == 0 {
                            return Ok(());
                        }
                        remaining -= 1;
                        let step = if index == 0 {
                            128
                        } else {
                            (index - 1).reverse_bits() >> 1
                        };
                        let source = crate::color_intent::source_tone(
                            anchor,
                            f64::from(step) / 128.0,
                            chroma,
                        );
                        if previous == Some(source) || !self.context.domains[local].contains(source)
                        {
                            continue;
                        }
                        previous = Some(source);
                        self.buffers.values[local] = source;
                        self.assess(runtime, epoch, scenarios, arena)?;
                    }
                }
                self.buffers.values[local] = anchor;
            }
            if let Some((local, _)) = companion {
                self.buffers.values[local] = self.buffers.authored[local];
            }
        }
        Ok(())
    }

    fn polish_toward_authored(
        &mut self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        self.buffers.values.copy_from_slice(&self.buffers.best);
        for variable in 0..self.component.point_variable_count() {
            if self.evidence.visited >= self.budget {
                break;
            }
            let local = self.component.point_variable(variable);
            let from = self.buffers.values[local].bytes();
            let to = self.buffers.authored[local].bytes();
            let steps = u16::from(
                from.into_iter()
                    .zip(to)
                    .map(|(a, b)| a.abs_diff(b))
                    .max()
                    .unwrap_or(0),
            );
            // Try the exact authored paint first; feasibility along the segment
            // need not be monotone on a colored material or a multi-case input.
            for step in (1..=steps).rev() {
                if self.evidence.visited >= self.budget {
                    return Ok(());
                }
                self.buffers.values[local] = Srgb8::new(std::array::from_fn(|i| {
                    ((u16::from(from[i]) * (steps - step) + u16::from(to[i]) * step + steps / 2)
                        / steps) as u8
                }));
                self.assess(runtime, epoch, scenarios, arena)?;
            }
            self.buffers.values[local] = self.buffers.best[local];
        }
        Ok(())
    }

    fn polish_materials(
        &mut self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        // With a colored backdrop the admissible sources can lie in a narrow
        // band oblique to both a constant-hue ray and the segment to the anchor.
        // Move several channels together. Only assess() may retain a tuple.
        self.buffers.values.copy_from_slice(&self.buffers.best);
        for bit in (0..u8::BITS).rev() {
            let stride = 1_u8 << bit;
            loop {
                let mut improved = false;
                // A changed fill makes different inks feasible and vice versa.
                // Revisit the connected paints before reducing the mesh width.
                for variable in 0..self.component.point_variable_count() {
                    let local = self.component.point_variable(variable);
                    let center = self.buffers.best[local];
                    let [red, green, blue] = center
                        .bytes()
                        .map(|v| [v.checked_sub(stride), Some(v), v.checked_add(stride)]);
                    for r in red.into_iter().flatten() {
                        for g in green.into_iter().flatten() {
                            for b in blue.into_iter().flatten() {
                                if self.evidence.visited >= self.budget {
                                    return Ok(());
                                }
                                let source = Srgb8::new([r, g, b]);
                                if source == center || !self.context.domains[local].contains(source)
                                {
                                    continue;
                                }
                                self.buffers.values[local] = source;
                                self.assess(runtime, epoch, scenarios, arena)?;
                            }
                        }
                    }
                    self.buffers.values[local] = self.buffers.best[local];
                    improved |= self.buffers.best[local] != center;
                }
                if !improved {
                    break;
                }
            }
        }
        Ok(())
    }

    fn region_worse(
        &mut self,
        node: PointRegionV1<'_>,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        if self.incumbent.precision().is_none() {
            return Ok(false);
        }
        if self.initial_precision == PointMeasurementPrecisionV1::Screened {
            // This box includes the tuple itself, so it cannot strictly lose.
            if (0..self.component.targets.len()).all(|local| {
                node.domain(local, &self.buffers.values, self.context.domains[local])
                    .contains(self.buffers.best[local])
            }) {
                return Ok(false);
            }
            let witnessed = measured::<E>(self.prepared.measure_point_component(
                self.component,
                &self.buffers.values,
                Some(node),
                &self.context.local_cases.order,
                &mut self.buffers.primary,
                &mut self.buffers.source,
                PointMeasurementV1::RegionWitness,
            ))?;
            // Each use has independent witnesses for its interval lower bound.
            // Such a profile can disprove pruning but cannot retain a tuple.
            if witnessed
                && compare_primary(
                    self.prepared,
                    self.context,
                    self.component,
                    self.buffers,
                    Some(node),
                ) == Some(Ordering::Less)
            {
                return Ok(false);
            }
        }
        let (measured, _, order) = self.assess_profile(Some(node))?;
        Ok(measured && order == Some(Ordering::Greater))
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::program_session) fn select_component<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    observation: LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    arena: &mut ProgramEvaluationArenaV1<E>,
    prepared: &mut PreparedPointSelectionV1<'_, '_, E>,
) -> Result<SearchResultV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let mut buffers = prepared.take_point_buffers();
    let result = search(
        selection,
        observation,
        runtime,
        epoch,
        arena,
        prepared,
        &mut buffers,
    );
    prepared.restore_point_buffers(buffers);
    result
}

/// Rounding the physical backdrop and inverting a material produce only a
/// priority. Full-point measurements always interpret the continuous composition.
fn projected_source<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1<'_>,
    local: usize,
    case: usize,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
) -> Result<Srgb8, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let target = &context.targets[local];
    let (backdrop, alpha) =
        physical_context(target, context.physical, runtime, epoch, scenarios, case)?;
    let desired = target.backdrop_curve().map_or_else(
        || context.preferred_rgb[case * context.targets.len() + local],
        |curve| curve.preferred_color(target.effective_anchor(), Srgb8::new(backdrop)),
    );
    Ok(source_for_preference(target, desired, backdrop, alpha))
}

#[allow(clippy::too_many_arguments)]
fn search<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    mut observation: LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    arena: &mut ProgramEvaluationArenaV1<E>,
    prepared: &mut PreparedPointSelectionV1<'_, '_, E>,
    buffers: &mut BuffersV1,
) -> Result<SearchResultV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let budget = selection.budget.min(observation.work_limit);
    let mut standalone_work = budget.min(EXECUTION_NODE_LIMIT_V1);
    let proposal_work = observation
        .proposal_work
        .take()
        .unwrap_or(&mut standalone_work);
    let retained = observation.retained;
    let component = observation.component;
    let scenarios = observation.scenarios;
    let context = ContextV1::for_observation::<E>(selection, observation, None)?;
    prepared
        .refresh_point_component(component, &context.local_cases.order)
        .map_err(|error| match error {
            reference_completion::ReferenceCompletionErrorV1::ResourceExhausted => {
                ProgramSessionEvaluationError::ResourceExhausted
            }
            _ => ProgramSessionEvaluationError::InternalInvariant,
        })?;
    let count = context.targets.len();
    let variables = component.point_variable_count();
    buffers.authored.clear();
    buffers
        .authored
        .try_reserve(count)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    buffers.authored.extend(
        context
            .targets
            .iter()
            .map(|target| target.declaration.anchor),
    );
    copy(&mut buffers.values, &buffers.authored)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    copy(&mut buffers.working, &buffers.authored)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    buffers.scores.resize(count, 0.0);
    for values in [&mut buffers.left, &mut buffers.right, &mut buffers.sort] {
        values.clear();
        values
            .try_reserve(count)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    }
    // A source has one preferred tone after fixing its physical backdrop.
    // Different observed backdrops can require a compromise far from any one
    // of them. Preserve the wide search's starts across those local cases.
    let tree_order = component
        .backdrop_order
        .as_ref()
        .filter(|order| !order.requires_single_context || context.local_cases.order.len() == 1);
    let mut state = SearchV1 {
        context: &context,
        component,
        prepared,
        buffers,
        evidence: SearchEvidenceV1 {
            completion: CompletionV1::BudgetExhausted,
            numerical_order_unresolved: false,
            visited: 0,
            regions: 0,
            points: 0,
            endpoint_evaluations: 0,
            examined: 0,
            open_regions: 0,
        },
        budget,
        incumbent: FeasibleIncumbentV1::default(),
        initial_precision: initial_precision(),
    };
    let authored = state.assess(runtime, epoch, scenarios, arena)?;
    let authored_optimal = authored.is_some_and(|(failures, _)| failures == 0)
        && context.shared_point_misses(&state.buffers.authored) == 0
        && match state
            .prepared
            .authored_continuous_terms_minimal(component, &context.local_cases.order)
        {
            Ok(proven) => proven,
            Err(error) => {
                measured::<E>(Err(error))?;
                false
            }
        };
    if authored_optimal {
        // Each primary term is zero or constant over the complete continuous
        // source domain. The authored tuple also minimizes every source distance.
        state.evidence.completion = CompletionV1::AuthoredExact;
    } else {
        if runtime.goal == ProgramResolutionGoalV1::FirstFrame && state.incumbent.has_value() {
            return finish(state, runtime, epoch, scenarios, false);
        }
        // Opacity is uniform across surface cases. A zero-alpha primary use on
        // an independent backdrop has a constant visible and preferred color
        // for every tuple. One physical evaluation covers the entire component.
        let constants = &mut state.buffers.constant_primary;
        constants.clear();
        if context
            .targets
            .iter()
            .any(|target| !target.opaque && target.independent_backdrop)
        {
            constants
                .try_reserve(count)
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            let inputs = scenarios
                .physical_values(context.local_cases.order[0])
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            let mut paints = prepare_candidate_paints(
                &epoch.graph,
                context.physical,
                runtime.bindings,
                epoch.observation_group.schema.as_slice(),
                runtime.workspace,
            )
            .map_err(map_program_execution_binding_error)?;
            let evaluation = paints.evaluate_physical_case(inputs);
            for target in context.targets.iter() {
                constants.push(
                    !target.declaration.measures_source()
                        && target.independent_backdrop
                        && target
                            .appearance
                            .and_then(|slot| evaluation.occurrence_at(slot))
                            .is_some_and(|usage| {
                                usage.certificate().subject_opacity().value() == 0.0
                            }),
                );
            }
        }
        let seed_limit = (budget / COORDINATE_BUDGET_DIVISOR).max(state.evidence.visited);
        if !state.incumbent.has_value()
            && state.evidence.visited < seed_limit
            && context.propose_sources_in_authored_ranges(&mut state.buffers.values)
        {
            state.assess(runtime, epoch, scenarios, arena)?;
        }
        if runtime.goal == ProgramResolutionGoalV1::FirstFrame
            && !state.incumbent.has_value()
            && context
                .targets
                .propose_retained(retained, &mut state.buffers.values)
        {
            state.assess(runtime, epoch, scenarios, arena)?;
            if !state.incumbent.has_value() {
                state
                    .buffers
                    .values
                    .copy_from_slice(&state.buffers.authored);
                apply_targets::<E>(context.targets, runtime, &state.buffers.values)?;
            }
        }
        if runtime.goal == ProgramResolutionGoalV1::FirstFrame {
            if !state.incumbent.has_value() && state.evidence.visited < budget {
                if let Some(source) = context.opaque_contrast_source(
                    runtime,
                    epoch,
                    scenarios,
                    proposal_work,
                    |_, _| None,
                )? {
                    state.buffers.values[0] = source;
                    state.assess(runtime, epoch, scenarios, arena)?;
                }
            }
            return finish(state, runtime, epoch, scenarios, false);
        }
        let constraints = region_constraints(epoch, context.constraint_indices)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let mut bounds = BoundsV1::new(count, constraints)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        // At fixed opacity the two physical endpoint tuples enclose every visible
        // paint. Rule out a material before spending its successors' point budget.
        if !state.incumbent.has_value()
            && !component.choices.is_empty()
            && epoch.graph.supports_rgb_box_endpoints()
            && context
                .targets
                .iter()
                .any(|target| target.exact_visible_goal())
        {
            let possible =
                bounds.may_pass_domains(&context, runtime, epoch, scenarios, true, |local| {
                    context.domains[local]
                })?;
            state.evidence.endpoint_evaluations = bounds.evaluations;
            apply_targets::<E>(context.targets, runtime, &state.buffers.values)?;
            if !possible {
                state.evidence.completion = CompletionV1::Complete;
                return finish(state, runtime, epoch, scenarios, false);
            }
        }
        if !state.incumbent.has_value() && variables >= 2 {
            let proposals = component
                .point_constraints()
                .iter()
                .filter_map(|&index| paired_tones(context.targets, &epoch.constraints[index]))
                .flatten();
            for (_, [(left, first), (right, second)]) in
                (state.evidence.visited..seed_limit).zip(proposals)
            {
                state
                    .buffers
                    .values
                    .copy_from_slice(&state.buffers.authored);
                state.buffers.values[left] = first;
                state.buffers.values[right] = second;
                state.assess(runtime, epoch, scenarios, arena)?;
            }
        }
        // Independent contextual starts and physical coordinate repair share
        // the component's existing cap; no conditional subsolver runs here.
        // Projected sources and the tone hint of a fully opaque paint with a
        // fixed preference do not vary with the backdrop. Repeating the same
        // hints for every byte spends the component budget on duplicate tuples.
        let origin_cases = state
            .prepared
            .point_objective_cases(component, &context.local_cases.order);
        for origin in 0..=origin_cases.len() {
            if state.evidence.visited >= seed_limit {
                break;
            }
            let origin_limit = state.evidence.visited
                + (seed_limit - state.evidence.visited) / (origin_cases.len() + 1 - origin) as u64;
            copy(&mut state.buffers.values, &state.buffers.authored)
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            if origin > 0 {
                let case = origin_cases[origin - 1];
                for ordinal in 0..variables {
                    let local = tree_order.map_or_else(
                        || component.point_variable(ordinal),
                        |order| order.locals[ordinal],
                    );
                    apply_targets::<E>(context.targets, runtime, &state.buffers.values)?;
                    state.buffers.values[local] =
                        projected_source(&context, local, case, runtime, epoch, scenarios)?;
                }
            }
            let Some((mut failures, _)) = state.assess(runtime, epoch, scenarios, arena)? else {
                break;
            };
            // The physical seed and its containing branch still undergo the full
            // assessment. A feasible bound lets the physical tree skip local sweeps.
            if tree_order.is_some() && state.incumbent.has_value() {
                continue;
            }
            copy(&mut state.buffers.working, &state.buffers.values)
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            let mut heuristic = state.buffers.scores.iter().copied().fold(0.0_f64, f64::max);
            'sweeps: for pass in 0..2 {
                for position in 0..variables {
                    let variable = if pass == 0 {
                        variables - 1 - position
                    } else {
                        position
                    };
                    let local = component.point_variable(variable);
                    let target = &context.targets[local];
                    let Some(intent) = target.effective_intent() else {
                        continue;
                    };
                    for &case in origin_cases {
                        if state.evidence.visited >= origin_limit {
                            break 'sweeps;
                        }
                        apply_targets::<E>(context.targets, runtime, &state.buffers.working)?;
                        let (backdrop, alpha) = physical_context(
                            target,
                            context.physical,
                            runtime,
                            epoch,
                            scenarios,
                            case,
                        )?;
                        let mut previous = None;
                        for step in 0..=255 {
                            if state.evidence.visited >= origin_limit {
                                break;
                            }
                            let value = if alpha == 0.0 || target.declaration.reference_appearance()
                            {
                                color_at_lightness(
                                    target.declaration.anchor,
                                    f64::from(step) / 255.0,
                                )
                            } else {
                                tonal_hint(
                                    target,
                                    &intent,
                                    f64::from(step) / 255.0,
                                    backdrop,
                                    alpha,
                                )
                            };
                            if previous == Some(value) || !context.domains[local].contains(value) {
                                continue;
                            }
                            previous = Some(value);
                            copy(&mut state.buffers.values, &state.buffers.working)
                                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                            state.buffers.values[local] = value;
                            let Some((next_failures, retained)) =
                                state.assess(runtime, epoch, scenarios, arena)?
                            else {
                                break;
                            };
                            let score =
                                state.buffers.scores.iter().copied().fold(0.0_f64, f64::max);
                            if retained
                                || next_failures < failures
                                || next_failures != 0
                                    && next_failures == failures
                                    && score < heuristic
                            {
                                copy(&mut state.buffers.working, &state.buffers.values).map_err(
                                    |_| ProgramSessionEvaluationError::ResourceExhausted,
                                )?;
                                failures = next_failures;
                                heuristic = score;
                            }
                        }
                    }
                }
            }
        }
        let mut segment_polish = false;
        if !state.incumbent.has_value() {
            state.discover_material_sources(seed_limit, runtime, epoch, scenarios, arena)?;
            // A late change to a fill can make an earlier text adjustment unnecessary.
            segment_polish = state.incumbent.has_value();
        }
        let materials = (0..variables)
            .filter(|&variable| !context.opaque[component.point_variable(variable)])
            .count() as u64;
        let polish_work = if state.incumbent.has_value() {
            let segments = if segment_polish { variables as u64 } else { 0 };
            // Material polishing moves every connected paint, opaque ones too.
            let moved = if materials != 0 {
                2 * variables as u64
            } else {
                0
            };
            (segments + moved) * u64::from(u8::MAX)
        } else {
            0
        };
        let tree_limit = budget - polish_work.min(budget / COORDINATE_BUDGET_DIVISOR);
        let mut stack = Vec::new();
        let capacity = context
            .domains
            .iter()
            .try_fold(1usize, |n, domain| n.checked_add(domain.split_depth() + 1))
            .ok_or(ProgramSessionEvaluationError::ResourceExhausted)?;
        stack
            .try_reserve_exact(capacity)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let seed = context.local_cases.order[0];
        // A prefix changes only upon descent. Keep its priority with the
        // region, so siblings share it and backtracking cannot leave a stale
        // hint from a different physical backdrop.
        let branch_preference =
            |local: usize, values: &[Srgb8], runtime: &mut ProgramEvaluationRuntimeV1| {
                if tree_order.is_some() && context.targets[local].backdrop_curve().is_some() {
                    apply_targets::<E>(context.targets, runtime, values)?;
                    let source =
                        projected_source(&context, local, seed, runtime, epoch, scenarios)?;
                    Ok(crate::spaces::oklab::srgb8_to_oklab(source))
                } else {
                    Ok(context.preferred[seed * count + local])
                }
            };
        let first = tree_order.map_or_else(|| component.point_variable(0), |order| order.locals[0]);
        let preferred = branch_preference(first, &state.buffers.values, runtime)?;
        if let Some(node) = region_node(
            first,
            context.domains[first],
            tree_limit,
            preferred,
            &mut state.evidence,
        ) {
            stack.push((node, preferred));
        }
        let mut complete = !stack.is_empty();
        while let Some((mut node, preferred)) = stack.pop() {
            state.synchronize();
            let depth = node.depth;
            let volume = node
                .domain
                .cardinality()
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            let Some(ordinal) = node.ordinal else {
                let region = PointRegionV1 {
                    node,
                    order: tree_order.map(|order| &*order.ranks),
                };
                let may_pass = bounds.may_pass_domains(
                    &context,
                    runtime,
                    epoch,
                    scenarios,
                    false,
                    |local| region.domain(local, &state.buffers.values, context.domains[local]),
                )?;
                state.evidence.endpoint_evaluations = bounds.evaluations;
                if !may_pass || state.region_worse(region)? {
                    state
                        .evidence
                        .close_region()
                        .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                    continue;
                }
                if volume > 16 {
                    let (a, b) = node.domain.split();
                    let Some(a) = region_node(depth, a, tree_limit, preferred, &mut state.evidence)
                    else {
                        complete = false;
                        break;
                    };
                    let Some(b) = region_node(depth, b, tree_limit, preferred, &mut state.evidence)
                    else {
                        complete = false;
                        break;
                    };
                    state
                        .evidence
                        .close_region()
                        .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                    let (first, second) = if a.lower_score <= b.lower_score {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    stack.push((second, preferred));
                    stack.push((first, preferred));
                } else {
                    node.ordinal = Some(0);
                    stack.push((node, preferred));
                }
                continue;
            };
            if state.evidence.visited >= tree_limit {
                complete = false;
                break;
            }
            if ordinal + 1 < volume {
                stack.push((
                    RegionNodeV1 {
                        ordinal: Some(ordinal + 1),
                        ..node
                    },
                    preferred,
                ));
            } else {
                state
                    .evidence
                    .close_region()
                    .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
            }
            state.buffers.values[depth] = node.domain.value(ordinal);
            let next = tree_order.map_or_else(
                || (depth + 1..count).find(|&local| component.point_representative(local) == local),
                |order| order.locals.get(order.ranks[depth] + 1).copied(),
            );
            if let Some(local) = next {
                state.evidence.visited += 1;
                state.evidence.points += 1;
                let preferred = branch_preference(local, &state.buffers.values, runtime)?;
                if let Some(next) = region_node(
                    local,
                    context.domains[local],
                    tree_limit,
                    preferred,
                    &mut state.evidence,
                ) {
                    stack.push((next, preferred));
                } else {
                    complete = false;
                    break;
                }
            } else {
                state.assess(runtime, epoch, scenarios, arena)?;
            }
        }
        if complete {
            state.evidence.completion = CompletionV1::Complete;
        } else if tree_limit < budget {
            if segment_polish {
                state.polish_toward_authored(runtime, epoch, scenarios, arena)?;
            }
            if materials != 0 {
                state.polish_materials(runtime, epoch, scenarios, arena)?;
            }
        }
    }
    finish(state, runtime, epoch, scenarios, authored_optimal)
}

fn finish<E: ProgramConstraintEvaluatorSetV1>(
    mut state: SearchV1<'_, '_, '_, '_, E>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    authored_optimal: bool,
) -> Result<SearchResultV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let context = state.context;
    state.evidence.numerical_order_unresolved = !authored_optimal && state.incumbent.unresolved();
    let values = if state.incumbent.has_value() {
        let mut values = Vec::new();
        copy(&mut values, &state.buffers.best)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        Some(values)
    } else {
        None
    };
    let reference_selections = if let Some(values) = &values {
        if context
            .targets
            .iter()
            .any(|target| target.reference_backdrop.is_some())
        {
            Some(reference_search::reports_for_values(
                context,
                runtime,
                epoch,
                scenarios,
                values,
                |_| Ok(None),
            )?)
        } else {
            None
        }
    } else {
        None
    };
    Ok(SearchResultV1 {
        values,
        evidence: state.evidence,
        reference_selections,
    })
}

#[cfg(test)]
pub(super) mod tests;
