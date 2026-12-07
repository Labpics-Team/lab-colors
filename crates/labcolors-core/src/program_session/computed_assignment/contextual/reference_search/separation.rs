//! Construct one joint starting tuple on the authored hue rays. The finite
//! palette only guides discovery; it cannot rule out any physical RGB tuple.

use super::*;
use crate::appearance::ResolvedOccurrence;
use crate::constraints::{ProgramVisibleSeparationMeasurementV1, VisibleSeparationBoundsV1};

#[derive(Clone, Copy)]
struct Hint {
    source: Srgb8,
    sample: ResolvedOccurrence,
    visible: [f64; 3],
    movement: f64,
}

#[derive(Clone, Copy)]
struct Peer {
    index: usize,
    bounds: VisibleSeparationBoundsV1,
    same_pixel: bool,
}

#[derive(Clone, Copy)]
struct LocalBound {
    fixed: Option<CompiledOccurrenceSlotV1>,
    bounds: VisibleSeparationBoundsV1,
    same_pixel: bool,
}

fn compatible<E: ProgramConstraintEvaluatorSetV1>(
    epoch: &ProgramEpochV1<E>,
    hints: &[Hint],
    mut options: u32,
    point: &Hint,
    edge: Peer,
) -> u32 {
    let mut kept = 0;
    while options != 0 {
        let i = options.trailing_zeros() as usize;
        let other = &hints[i];
        let radii = epoch.relation_radii(edge.same_pixel, &point.sample, &other.sample);
        let allowed = if radii == [0; 2] {
            let distance = squared_distance(point.visible, other.visible).sqrt();
            (edge.bounds.minimum()..=edge.bounds.maximum()).contains(&distance)
        } else {
            ProgramVisibleSeparationMeasurementV1::between(
                Srgb8::new(point.sample.visible()),
                Srgb8::new(other.sample.visible()),
                radii,
                edge.bounds,
            )
            .satisfied()
        };
        if allowed {
            kept |= 1 << i;
        }
        options &= options - 1;
    }
    kept
}

pub(in crate::program_session::computed_assignment) fn is_peer<Invocation>(
    constraint: &CompiledPointConstraint<Invocation>,
) -> bool {
    ProgramEvaluationPhaseV1::Hard.includes(constraint.mode)
        && matches!(
            constraint.body,
            CompiledProgramConstraintBodyV1::VisibleRelation {
                invocation: CompiledCoreRelationInvocationV1::PairSeparation(_),
                ..
            }
        )
}

#[allow(clippy::too_many_arguments)] // Full V3 visits and physical proposal work have separate budgets.
pub(super) fn start<E: ProgramConstraintEvaluatorSetV1>(
    search: &mut ReferenceRuntimeV1<'_, '_, '_, '_, E>,
    initial: &[Srgb8],
    limit: u64,
    work: &mut u64,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    arena: &mut ProgramEvaluationArenaV1<E>,
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    if search.best.is_some() || *work == 0 {
        return Ok(());
    }
    let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
    let context = &search.context;
    let n = context.targets.len();
    let Some(indices) = context.constraint_indices else {
        return Ok(());
    };
    let [case] = *context.local_cases.order else {
        return Ok(());
    };
    // Bound preparation and scratch before touching source rays. Remaining work
    // bounds forward checks even when there is no compatible assignment here.
    let setup = n.saturating_mul(n).saturating_add(
        n.saturating_add(indices.len())
            .saturating_mul(u32::BITS as usize),
    );
    let Some(left) = work.checked_sub(setup as u64) else {
        return Ok(());
    };
    if context
        .targets
        .iter()
        .any(|t| !t.independent_backdrop || t.appearance.is_none())
        || (0..n).any(|t| !context.represents_target(t))
        || !indices.iter().any(|&i| is_peer(&epoch.constraints[i]))
    {
        return Ok(());
    }
    *work = left;
    let mut slots = Vec::new();
    slots
        .try_reserve_exact(n)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    slots.extend(
        context
            .targets
            .iter()
            .enumerate()
            .filter_map(|(i, t)| t.appearance.map(|s| (s, i))),
    );
    slots.sort_unstable();
    let local = |slot| {
        slots
            .binary_search_by_key(&slot, |p| p.0)
            .ok()
            .map(|i| slots[i].1)
    };
    let inputs = scenarios
        .physical_values(case)
        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    let mut peers = buffer(n, Vec::new()).map_err(allocation)?;
    let mut unary = buffer(n, Vec::new()).map_err(allocation)?;
    let CompiledTargetSelectionV1::Computed(selection) = &epoch.target_selection else {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    };
    let mut has_relation = false;
    for &idx in indices {
        let condition = &epoch.constraints[idx];
        if !ProgramEvaluationPhaseV1::Hard.includes(condition.mode) {
            continue;
        }
        match &condition.body {
            CompiledProgramConstraintBodyV1::VisibleRelation {
                reference,
                candidates,
                invocation: CompiledCoreRelationInvocationV1::PairSeparation(bounds),
            } => {
                let [other] = candidates.as_ref() else {
                    return Err(ProgramSessionEvaluationError::InternalInvariant);
                };
                let same_pixel = condition
                    .same_pixel_input
                    .is_some_and(|slot| inputs[slot].srgb8() == Srgb8::new([1; 3]));
                for (left, right) in [(reference.slot, other.slot), (other.slot, reference.slot)] {
                    let Some(i) = local(left) else { continue };
                    if let Some(j) = local(right) {
                        if i == j {
                            continue;
                        }
                        pushed(
                            &mut peers[i],
                            Peer {
                                index: j,
                                bounds: *bounds,
                                same_pixel,
                            },
                        )
                        .map_err(allocation)?;
                    } else if selection
                        .constraint_factor(idx)
                        .is_some_and(|factor| factor.targets.len() == 1)
                    {
                        // A secondary occurrence need not be immutable. It can be
                        // measured on this single source's ray only if no other
                        // changing source contributes to the compiled relation.
                        pushed(
                            &mut unary[i],
                            LocalBound {
                                fixed: Some(right),
                                bounds: *bounds,
                                same_pixel,
                            },
                        )
                        .map_err(allocation)?;
                    }
                    has_relation = true;
                }
            }
            CompiledProgramConstraintBodyV1::VisibleUnary {
                slot, invocation, ..
            } => {
                if let (Some(i), ProgramConstraintContentV1::VisibleSeparation { bounds, .. }) = (
                    local(*slot),
                    epoch.evaluator.constraint_content(*invocation),
                ) {
                    pushed(
                        &mut unary[i],
                        LocalBound {
                            fixed: None,
                            bounds,
                            same_pixel: false,
                        },
                    )
                    .map_err(allocation)?;
                }
            }
            _ => {}
        }
    }
    if !has_relation {
        return Ok(());
    }
    let mut hints = buffer(n, Vec::<Hint>::new()).map_err(allocation)?;
    for row in &mut hints {
        row.try_reserve_exact(u32::BITS as usize)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    }
    let mut values = cloned(initial).map_err(allocation)?;
    // One authored colour and a tonal walk fit in one word. Evaluate each column
    // through the same physical graph: source-over, opacity, coincident emissions
    // and uncertainty of a fixed comparison paint are part of the observation.
    for k in 0..u32::BITS {
        for (i, t) in context.targets.iter().enumerate() {
            values[i] = if k == 0 {
                t.declaration.anchor
            } else {
                color_at_lightness(
                    t.character_source(),
                    f64::from(k - 1) / f64::from(u32::BITS - 2),
                )
            };
        }
        apply_targets::<E>(context.targets, runtime, &values)?;
        let mut paints = prepare_candidate_paints(
            &epoch.graph,
            context.physical,
            runtime.bindings,
            epoch.observation_group.schema.as_slice(),
            runtime.workspace,
        )
        .map_err(map_program_execution_binding_error)?;
        let evaluation = paints.evaluate_physical_case(inputs);
        for &(slot, i) in &slots {
            let source = values[i];
            let t = &context.targets[i];
            if !context.domains[i].contains(source) {
                continue;
            }
            let sample = *evaluation
                .occurrence_at(slot)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            let rgb = Srgb8::new(sample.visible());
            let visible = lab(rgb);
            if !t.admits_displacement(visible)
                || t.effective_intent()
                    .is_some_and(|intent| !intent.identity.contains(t.identity_point(source, rgb)))
            {
                continue;
            }
            let mut admissible = true;
            for edge in &unary[i] {
                let (other, radii) = if let Some(fixed) = edge.fixed {
                    let pixel = evaluation
                        .occurrence_at(fixed)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    (
                        Srgb8::new(pixel.visible()),
                        epoch.relation_radii(edge.same_pixel, &sample, pixel),
                    )
                } else {
                    let e = sample.emission();
                    (
                        Srgb8::new(sample.certificate().backdrop_rgb()),
                        if e.same_as_backdrop {
                            [0; 2]
                        } else {
                            [e.visible_radius, e.backdrop_radius]
                        },
                    )
                };
                if !ProgramVisibleSeparationMeasurementV1::between(rgb, other, radii, edge.bounds)
                    .satisfied()
                {
                    admissible = false;
                    break;
                }
            }
            if admissible {
                hints[i].push(Hint {
                    source,
                    sample,
                    visible,
                    movement: squared_distance(
                        if source == rgb { visible } else { lab(source) },
                        t.source_anchor_lab,
                    ),
                });
            }
        }
    }
    apply_targets::<E>(context.targets, runtime, initial)?;
    let mut masks = buffer(n, 0_u32).map_err(allocation)?;
    for (i, row) in hints.iter_mut().enumerate() {
        row.sort_unstable_by(|a, b| {
            a.movement
                .total_cmp(&b.movement)
                .then_with(|| a.source.cmp(&b.source))
        });
        row.dedup_by_key(|h| h.source);
        if row.is_empty() {
            return Ok(());
        }
        masks[i] = u32::MAX >> (u32::BITS - row.len() as u32);
    }
    let mut attempts = limit
        .saturating_sub(search.evidence.visited)
        .min(u64::from(u32::BITS));
    assemble(epoch, &hints, &peers, &masks, values, work, |sources| {
        if attempts == 0 {
            return Ok(None);
        }
        attempts -= 1;
        search.assess_tuple(runtime, epoch, scenarios, sources, arena)
    })?;
    apply_targets::<E>(search.context.targets, runtime, initial)
}

fn assemble<E: ProgramConstraintEvaluatorSetV1>(
    epoch: &ProgramEpochV1<E>,
    hints: &[Vec<Hint>],
    peers: &[Vec<Peer>],
    masks: &[u32],
    mut values: Vec<Srgb8>,
    work: &mut u64,
    mut assess: impl FnMut(
        &mut [Srgb8],
    ) -> Result<
        Option<usize>,
        ProgramSessionEvaluationError<ProgramEvaluatorError<E>>,
    >,
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
    // Other hard conditions may invalidate a ray-compatible combination. A
    // bounded number of full physical attempts may revisit earlier choices.
    let n = masks.len();
    // A depth owns the remaining colours of each variable. A failed extension
    // restores the preceding row, including every previously admitted option.
    // Allocation is bounded by the same quadratic work check as the variable scan.
    let mut domains =
        buffer(n.checked_mul(n + 1).ok_or_else(|| allocation(()))?, 0_u32).map_err(allocation)?;
    domains[..n].copy_from_slice(masks);
    let mut branches = Vec::<(usize, u32)>::new();
    branches
        .try_reserve_exact(n)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    let mut depth = 0;
    loop {
        let (parent, child) = domains[depth * n..(depth + 2) * n].split_at_mut(n);
        if branches.len() == depth {
            // Fail first on the smallest domain; use incident requirements and
            // the compiled local order to break ties deterministically.
            let i = (0..n)
                .filter(|&i| parent[i] != 0)
                .min_by_key(|&i| (parent[i].count_ones(), std::cmp::Reverse(peers[i].len()), i))
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            branches.push((i, parent[i]));
        }
        let (i, remaining) = &mut branches[depth];
        if *remaining == 0 {
            branches.pop();
            if depth == 0 {
                return Ok(());
            }
            depth -= 1;
            continue;
        }
        let Some(left) = work.checked_sub(n as u64) else {
            return Ok(());
        };
        *work = left;
        let i = *i;
        let index = remaining.trailing_zeros() as usize;
        *remaining &= *remaining - 1;
        let point = &hints[i][index];
        child.copy_from_slice(parent);
        child[i] = 0;
        let mut viable = true;
        for edge in &peers[i] {
            let j = edge.index;
            if parent[j] == 0 {
                continue;
            }
            let Some(left) = work.checked_sub(u64::from(child[j].count_ones())) else {
                return Ok(());
            };
            *work = left;
            child[j] = compatible(epoch, &hints[j], child[j], point, *edge);
            if child[j] == 0 {
                viable = false;
                break;
            }
        }
        if viable {
            values[i] = point.source;
            if depth + 1 == n {
                if !matches!(assess(&mut values)?, Some(failures) if failures != 0) {
                    return Ok(());
                }
            } else {
                depth += 1;
            }
        }
    }
}
