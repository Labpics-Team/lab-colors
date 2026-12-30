//! Construct a starting tuple for one authored contrast hierarchy. Its
//! adjacent multipliers all use the compiled relation's actual point law.
//! Greedy walks over finite pigment rays can miss feasible combinations.
use super::*;
use crate::appearance::ModeledSrgb8PointOccurrence;
use crate::color_intent::reference_transport::{next_down, next_up};

struct Member<'g> {
    local: Option<usize>,
    minimum_strength: f64,
    cases: Vec<(PaintOnBackdrop<'g>, ModeledSrgb8PointOccurrence)>,
}

fn pair_passes(
    relation: &CompiledTonalHierarchyV1,
    edge: usize,
    members: &[Member<'_>],
    source: impl Fn(usize) -> Option<Srgb8>,
) -> bool {
    let strong = &members[edge];
    let weak = &members[edge + 1];
    let strong_source = strong.local.and_then(&source);
    let weak_source = weak.local.and_then(source);
    strong
        .cases
        .iter()
        .zip(&weak.cases)
        .all(|(&(s, observed_s), &(w, observed_w))| {
            let a = strong_source.map_or(observed_s, |c| s.project(c).0);
            let b = weak_source.map_or(observed_w, |c| w.project(c).0);
            relation
                .measure_local_pair(
                    edge,
                    Srgb8::new(a.visible()),
                    Srgb8::new(b.visible()),
                    Srgb8::new(a.backdrop()),
                    Srgb8::new(b.backdrop()),
                )
                .satisfied()
        })
}

impl<'a, 'p, 'program, 'scratch, E: ProgramConstraintEvaluatorSetV1>
    ReferenceRuntimeV1<'a, 'p, 'program, 'scratch, E>
{
    #[allow(clippy::too_many_arguments)]
    pub(super) fn repair_hierarchy(
        &self,
        values: &mut [Srgb8],
        endpoints: &[CompiledVisibleRelationEndpointV1],
        relation: &CompiledTonalHierarchyV1,
        sources: &[(PaintInputId, usize)],
        placements: &[Vec<Placement<E::Invocation>>],
        effects: &mut [SourceEffect],
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        pin: Option<BackdropPins<'_>>,
        supports: &mut MovableBackdrops<'a>,
        reserve: u64,
        other_supports: bool,
        work: &mut u64,
    ) -> Result<Option<bool>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let n = values.len();
        let Some(left) = work.checked_sub(n.saturating_add(endpoints.len()) as u64) else {
            return Ok(None);
        };
        *work = left;
        let mut members = Vec::new();
        members
            .try_reserve_exact(endpoints.len())
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let mut locals = Vec::new();
        locals
            .try_reserve_exact(endpoints.len())
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let mut assigned = buffer(n, false).map_err(allocation)?;
        let mut edges = buffer(n, Vec::new()).map_err(allocation)?;
        for endpoint in endpoints {
            let local = epoch
                .graph
                .occurrence_source_input(endpoint.occurrence)
                .and_then(|port| sources.binary_search_by_key(&port, |&(id, _)| id).ok())
                .map(|i| sources[i].1);
            let mut minimum_strength = 1.0_f64;
            if let Some(local) = local {
                effects[local].hierarchy_member = true;
                if !assigned[local] {
                    locals.push(local);
                    assigned[local] = true;
                }
                let Some(left) = work.checked_sub(placements[local].len() as u64) else {
                    return Ok(None);
                };
                *work = left;
                for &(slot, condition) in &placements[local] {
                    let Condition::Visible(rule) = condition else {
                        continue;
                    };
                    if slot != endpoint.slot {
                        continue;
                    }
                    if let ProgramConstraintContentV1::Wcag22Srgb8 { criterion, .. } =
                        epoch.evaluator.constraint_content(rule)
                    {
                        let twice = crate::wcag22::twice_minimum_contrast(criterion);
                        minimum_strength = minimum_strength.max(f64::from(twice) / 2.0);
                    }
                }
            }
            members.push(Member {
                local,
                minimum_strength,
                cases: Vec::new(),
            });
        }
        // A required contrast of the weaker ink sets a minimum for every
        // preceding ink, even before its individual source is selected.
        let mut needed = members
            .last()
            .expect("a compiled hierarchy has members")
            .minimum_strength;
        for (member, &ratio) in members
            .iter_mut()
            .rev()
            .skip(1)
            .zip(relation.ratios().iter().rev())
        {
            needed = member.minimum_strength.max(next_down(needed * ratio));
            member.minimum_strength = needed;
        }
        for (i, pair) in members.windows(2).enumerate() {
            if let Some(local) = pair[0].local {
                pushed(&mut edges[local], i).map_err(allocation)?;
            }
            if let Some(local) = pair[1].local.filter(|l| Some(*l) != pair[0].local) {
                pushed(&mut edges[local], i).map_err(allocation)?;
            }
        }
        let rows = &self.context.local_cases.order;
        let slots = locals.iter().fold(endpoints.len(), |count, &local| {
            count.saturating_add(placements[local].len())
        });
        if !self.reserve_projection(work, runtime, epoch, rows.len(), slots) {
            return Ok(None);
        }
        self.context.expand_sources(values);
        apply_targets::<E>(self.context.targets, runtime, values)?;
        let mut paints = prepare_candidate_paints(
            &epoch.graph,
            self.context.physical,
            runtime.bindings,
            epoch.observation_group.schema.as_slice(),
            runtime.workspace,
        )
        .map_err(map_program_execution_binding_error)?;
        let mut uses = buffer(n, Uses::new()).map_err(allocation)?;
        let mut attainable = true;
        for &case in rows {
            let inputs = scenarios
                .physical_values(case)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            let view = paints.evaluate_physical_case(inputs);
            let mut darker = true;
            let mut lighter = true;
            for (member, endpoint) in members.iter_mut().zip(endpoints) {
                if pin.is_none()
                    && !supports
                        .observe(
                            endpoint.slot,
                            member.local,
                            &view,
                            sources,
                            &self.context,
                            work,
                        )
                        .map_err(allocation)?
                {
                    return Ok(None);
                }

                let paint = view
                    .paint_on_backdrop(endpoint.slot)
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                let observed = view
                    .occurrence_at(endpoint.slot)
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                let point = observed.certificate();
                let domain = member.local.map_or_else(
                    || AssignmentDomainV1::Cube {
                        lower: point.subject_rgb(),
                        upper: point.subject_rgb(),
                    },
                    |local| self.context.domains[local],
                );
                let [low, _, high] = peers::physical_ceilings(
                    domain,
                    point.subject_opacity().value(),
                    [Srgb8::new(point.backdrop_rgb()); 2],
                );
                darker &= next_up(low) >= member.minimum_strength;
                lighter &= next_up(high) >= member.minimum_strength;
                pushed(&mut member.cases, (paint, observed.modeled_srgb8_point()))
                    .map_err(allocation)?;
            }
            attainable &= darker || lighter;
            for &local in &locals {
                for &(slot, condition) in &placements[local] {
                    let paint = view
                        .paint_on_backdrop(slot)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    pushed(&mut uses[local], (paint, condition)).map_err(allocation)?;
                }
            }
        }
        if (0..relation.ratios().len()).all(|edge| pair_passes(relation, edge, &members, |_| None))
        {
            return Ok(Some(false));
        }
        // Each case needs one polarity shared by the whole chain. Avoid
        // walking source tones on a frozen backdrop with too little headroom.
        // Only the joint assessment can publish a frame or establish conflict.
        if !attainable {
            return Ok(None);
        }
        let observed = members[0].cases[0].1;
        let darker = polarity(
            Srgb8::new(observed.visible()),
            Srgb8::new(observed.backdrop()),
        ) == TonalPolarityV1::Darker;
        let first_end = if darker { 0 } else { 255 };
        let mut trial = cloned(values).map_err(allocation)?;
        let held = if supports.movable() || other_supports {
            reserve
        } else {
            0
        };
        // First keep the individual preferences as far as their predecessors
        // allow. A weaker role's hard minimum may require more headroom. The
        // two endpoint walks try to leave it on either side of the backdrop.
        'attempt: for end in [None, Some(first_end), Some(255 - first_end)] {
            assigned.fill(false);
            for &local in &locals {
                assigned[local] = true;
                let origin = end.map_or(values[local], |byte| Srgb8::new([byte; 3]));
                let cost = uses[local]
                    .len()
                    .saturating_add(1)
                    .saturating_add(edges[local].len().saturating_mul(rows.len()));
                let next = spend_above(work, held, |available| {
                    let mut accept = |color| {
                        *available = available.checked_sub(cost as u64)?;
                        if !self.admits_source(local, color, &uses[local], &epoch.evaluator) {
                            return Some(false);
                        }
                        let passes = edges[local].iter().all(|&edge| {
                            let known = |i: usize| members[i].local.is_none_or(|k| assigned[k]);
                            !known(edge)
                                || !known(edge + 1)
                                || pair_passes(relation, edge, &members, |k| {
                                    Some(if k == local { color } else { trial[k] })
                                })
                        });
                        Some(passes)
                    };
                    if let Some(fixed) = pin.and_then(|p| p.source(local)) {
                        accept(fixed)?.then_some(fixed)
                    } else {
                        source_on_tonal_ray(
                            origin,
                            self.context.targets[local].character_source(),
                            self.context.domains[local],
                            accept,
                        )
                    }
                });
                let Some(source) = next else {
                    continue 'attempt;
                };
                trial[local] = source;
            }
            // This also covers fixed-to-fixed edges on a changing backdrop.
            if (0..relation.ratios().len())
                .all(|edge| pair_passes(relation, edge, &members, |k| Some(trial[k])))
            {
                for &local in &locals {
                    effects[local].changed |= trial[local] != values[local];
                    values[local] = trial[local];
                }
                return Ok(Some(true));
            }
        }
        Ok(None)
    }
}
