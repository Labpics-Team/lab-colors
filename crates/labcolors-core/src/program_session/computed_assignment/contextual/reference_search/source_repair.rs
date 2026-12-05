//! Seek a nearby admitted source when inverse compositing or byte rounding
//! misses a condition. A pigment is tested against all its registered uses
//! on the proposed backdrops. Only the subsequent joint V3 evaluation can
//! accept the assignment, including when a repaired pigment changes a backdrop.
use super::*;
use crate::appearance::PaintOnBackdrop;

mod hierarchy;

#[derive(Clone, Copy)]
enum Condition<I> {
    Intent(usize),
    Visible(I),
}

type Uses<'g, I> = Vec<(PaintOnBackdrop<'g>, Condition<I>)>;
type Placement<I> = (CompiledOccurrenceSlotV1, Condition<I>);

fn tone_position(source: Srgb8, domain: AssignmentDomainV1) -> u8 {
    let lightness = lab(source)[0].clamp(0.0, 1.0);
    match domain {
        AssignmentDomainV1::Gray { .. } => {
            color_at_lightness(Srgb8::new([0; 3]), lightness).bytes()[0]
        }
        AssignmentDomainV1::Cube { .. } => (255.0 * lightness).round() as u8,
    }
}

fn tone_source(anchor: Srgb8, domain: AssignmentDomainV1, step: u8) -> Srgb8 {
    match domain {
        AssignmentDomainV1::Gray { .. } => Srgb8::new([step; 3]),
        AssignmentDomainV1::Cube { .. } => color_at_lightness(anchor, f64::from(step) / 255.0),
    }
}

/// The origin can be off the pigment's identity ray after inverse compositing.
/// Gray domains walk actual source bytes. Chromatic domains sample a finite
/// gamut-mapped ray; exhausting it says nothing about other RGB sources.
fn source_on_tonal_ray(
    origin: Srgb8,
    anchor: Srgb8,
    domain: AssignmentDomainV1,
    mut accept: impl FnMut(Srgb8) -> Option<bool>,
) -> Option<Srgb8> {
    if accept(origin)? {
        return Some(origin);
    }
    let pivot = tone_position(origin, domain);
    for distance in 0..=u8::MAX {
        for step in [
            pivot.checked_sub(distance),
            pivot.checked_add(distance).filter(|_| distance != 0),
        ]
        .into_iter()
        .flatten()
        {
            let source = tone_source(anchor, domain, step);
            if accept(source)? {
                return Some(source);
            }
        }
    }
    None
}

fn nearby_source(
    origin: Srgb8,
    anchor: Srgb8,
    domain: AssignmentDomainV1,
    mut accept: impl FnMut(Srgb8) -> Option<bool>,
) -> Option<Srgb8> {
    source_on_tonal_ray(origin, anchor, domain, &mut accept)
        .or_else(|| super::source_domain::nearby(domain, origin, accept))
}

enum Repair {
    Projected(bool),
    Missing,
    Hierarchy(CompiledOccurrenceSlotV1),
}

impl<'a, 'p, 'program, 'scratch, E: ProgramConstraintEvaluatorSetV1>
    ReferenceRuntimeV1<'a, 'p, 'program, 'scratch, E>
{
    fn admits_source(
        &self,
        local: usize,
        source: Srgb8,
        uses: &Uses<'_, E::Invocation>,
        evaluator: &E,
    ) -> bool {
        self.context.domains[local].contains(source)
            && uses.iter().all(|(sample, condition)| {
                let (point, emission) = sample.project(source);
                match *condition {
                    Condition::Intent(i) => {
                        let t = &self.context.targets[i];
                        let rgb = Srgb8::new(point.visible());
                        t.admits_displacement(lab(rgb))
                            && t.effective_intent().is_none_or(|intent| {
                                intent.identity.contains(t.identity_point(source, rgb))
                            })
                    }
                    Condition::Visible(rule) => {
                        evaluator
                            .allows_source_hint(ProgramPointTargetV1::new(point, emission), rule)
                            != Some(false)
                    }
                }
            })
    }

    pub(super) fn repair_sources(
        &self,
        values: &mut [Srgb8],
        order: &[(usize, usize)],
        mode: ProgramSelectionModeV1,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        work: &mut u64,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let Some(indices) = self.context.constraint_indices else {
            return Ok(false);
        };
        let targets = self.context.targets;
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let setup = targets.len().saturating_add(indices.len());
        let Some(left) = work.checked_sub(setup as u64) else {
            return Ok(false);
        };
        *work = left;
        let mut placements = buffer(targets.len(), Vec::new())
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let mut sources = Vec::new();
        sources
            .try_reserve_exact(targets.len())
            .map_err(allocation)?;
        for (local, target) in targets.iter().enumerate() {
            let rep = self.context.target_representative(local);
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
                    pushed(
                        &mut placements[local],
                        (slot, Condition::Visible(invocation)),
                    )
                    .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                }
            }
        }
        let mut attempt = |values: &mut [Srgb8], pin, work: &mut u64| {
            self.repair_on_backdrops(
                values,
                order,
                mode,
                pin,
                &sources,
                &placements,
                indices,
                runtime,
                epoch,
                scenarios,
                work,
            )
        };
        let parent_slot = match attempt(values, None, work)? {
            Repair::Projected(changed) => return Ok(changed),
            Repair::Missing => return Ok(false),
            Repair::Hierarchy(slot) => slot,
        };
        // A clipped strongest ink and the weakest ink's required readability
        // may not fit together on the preferred panel. Try nearby panel tones,
        // rebuilding all its dependents and their actual material at each step.
        let Some(parent) = epoch
            .graph
            .backdrop_source_input(parent_slot)
            .and_then(|port| sources.binary_search_by_key(&port, |&(id, _)| id).ok())
            .map(|i| sources[i].1)
        else {
            return Ok(false);
        };
        let initial =
            cloned(values).map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let domain = self.context.domains[parent];
        let pivot = tone_position(initial[parent], domain);
        let steps = (0..u8::BITS)
            .flat_map(|power| {
                let distance = 1u8 << power;
                [pivot.checked_sub(distance), pivot.checked_add(distance)]
                    .into_iter()
                    .flatten()
            })
            .chain([0, 255]);
        let mut probe_panel = |tuple: &mut [Srgb8], step, work: &mut u64| {
            let source = tone_source(targets[parent].declaration.anchor, domain, step);
            if source == initial[parent] || !domain.contains(source) {
                return Ok(false);
            }
            tuple.copy_from_slice(&initial);
            Ok(matches!(
                attempt(tuple, Some((parent, source)), work)?,
                Repair::Projected(_)
            ))
        };
        let mut previous = [pivot; 2];
        for step in steps {
            if *work == 0 {
                return Ok(false);
            }
            let side = usize::from(step > pivot);
            if !probe_panel(values, step, work)? {
                previous[side] = step;
                continue;
            }
            // A coarse step can overshoot a readable panel by many source
            // codes. Retain this proposal while trying tones closer to the
            // preference. No monotonicity of the other conditions is required.
            let mut closer = previous[side];
            let mut found = step;
            if found.abs_diff(closer) > 1 && *work != 0 {
                let mut trial =
                    cloned(values).map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                while found.abs_diff(closer) > 1 && *work != 0 {
                    let middle = found.midpoint(closer);
                    if probe_panel(&mut trial, middle, work)? {
                        found = middle;
                        values.copy_from_slice(&trial);
                    } else {
                        closer = middle;
                    }
                }
            }
            return Ok(true);
        }
        Ok(false)
    }

    #[allow(clippy::too_many_arguments)]
    fn repair_on_backdrops(
        &self,
        values: &mut [Srgb8],
        order: &[(usize, usize)],
        mode: ProgramSelectionModeV1,
        pin: Option<(usize, Srgb8)>,
        sources: &[(PaintInputId, usize)],
        placements: &[Vec<Placement<E::Invocation>>],
        indices: &[usize],
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        work: &mut u64,
    ) -> Result<Repair, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let targets = self.context.targets;
        let rows = &self.context.local_cases.order;
        let mut changed = false;
        for batch in dependency_batches(order, mode) {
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
            let slots = batch
                .iter()
                .map(|&(_, local)| placements[local].len())
                .sum::<usize>();
            let charge = targets.len().saturating_add(
                rows.len()
                    .saturating_mul(paints.case_node_count().saturating_add(slots)),
            );
            let Some(left) = work.checked_sub(charge as u64) else {
                *work = 0;
                return Ok(Repair::Missing);
            };
            *work = left;
            let mut samples: Vec<Vec<(PaintOnBackdrop<'_>, Condition<E::Invocation>)>> =
                buffer(batch.len(), Vec::new())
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
                        let guided = pin.filter(|&(i, _)| local == i).map_or_else(
                            || self.guided_source(local, case, Srgb8::new(backdrop), alpha),
                            |(_, source)| source,
                        );
                        changed |= values[local] != guided;
                        values[local] = guided;
                    }
                    for &(slot, condition) in &placements[local] {
                        let sample = view
                            .paint_on_backdrop(slot)
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        pushed(&mut samples[index], (sample, condition))
                            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                    }
                }
            }
            for ((_, local), uses) in batch.iter().copied().zip(samples) {
                let origin = values[local];
                let source = nearby_source(
                    origin,
                    targets[local].declaration.anchor,
                    self.context.domains[local],
                    |source| {
                        *work = work.checked_sub(uses.len() as u64 + 1)?;
                        Some(self.admits_source(local, source, &uses, &epoch.evaluator))
                    },
                );
                let Some(source) = source else {
                    return Ok(Repair::Missing);
                };
                changed |= origin != source;
                values[local] = source;
            }
        }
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
                let Some(repaired) = self.repair_hierarchy(
                    values,
                    occurrences,
                    hierarchy,
                    sources,
                    placements,
                    runtime,
                    epoch,
                    scenarios,
                    work,
                )?
                else {
                    return Ok(Repair::Hierarchy(occurrences[0].slot));
                };
                changed |= repaired;
            }
        }
        Ok(Repair::Projected(changed))
    }
}
