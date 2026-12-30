//! Discover a joint starting tuple from tone rays and the authored identity domains. The
//! finite palette orders proposals; it never closes a physical RGB region.

use super::*;
use crate::appearance::ResolvedOccurrence;
use crate::constraints::{ProgramVisibleSeparationMeasurementV1, VisibleSeparationBoundsV1};

type Mask = u128;
const TONES: usize = u32::BITS as usize;
const NEIGHBORS: usize = 6; // one step in each direction of each encoded axis
const EXTRA_COLUMNS: usize = (TONES - 2) / 2 * NEIGHBORS;
const _: () = assert!(TONES + EXTRA_COLUMNS <= Mask::BITS as usize);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Palette {
    TonalRay,
    Identity,
}

fn neighboring_source(source: Srgb8, axis_and_side: usize) -> Srgb8 {
    // One step of a coarse 4-bit grid. Interleave it with the tonal walk;
    // this varies hue and chroma without adding a color-space rule.
    const STEP: u8 = u8::MAX / 15;
    let mut rgb = source.bytes();
    let v = &mut rgb[axis_and_side / 2];
    *v = if axis_and_side % 2 == 0 {
        v.saturating_sub(STEP)
    } else {
        v.saturating_add(STEP)
    };
    Srgb8::new(rgb)
}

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
enum LocalBound<I> {
    Pair(CompiledOccurrenceSlotV1, VisibleSeparationBoundsV1, bool),
    Visible(I),
}

fn compatible<E: ProgramConstraintEvaluatorSetV1>(
    epoch: &ProgramEpochV1<E>,
    hints: &[Hint],
    mut options: Mask,
    point: &Hint,
    edge: Peer,
) -> Mask {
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
    for palette in [Palette::TonalRay, Palette::Identity] {
        sample_starts(
            search, initial, limit, palette, work, runtime, epoch, scenarios, arena,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)] // Full V3 visits and physical proposal work have separate budgets.
fn sample_starts<E: ProgramConstraintEvaluatorSetV1>(
    search: &mut ReferenceRuntimeV1<'_, '_, '_, '_, E>,
    initial: &[Srgb8],
    limit: u64,
    palette: Palette,
    work: &mut u64,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    arena: &mut ProgramEvaluationArenaV1<E>,
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    if search.best.is_some() || *work == 0 || search.evidence.visited >= limit {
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
    if (0..n).any(|t| !context.represents_target(t))
        || !indices.iter().any(|&i| is_peer(&epoch.constraints[i]))
    {
        return Ok(());
    }
    // Only paints with immutable backdrops have a stable ray as the other
    // sources change. Dependent uses are completed under these chosen paints.
    let mut slots = Vec::new();
    slots.try_reserve_exact(n).map_err(|_| allocation(()))?;
    slots.extend(context.targets.iter().enumerate().filter_map(|(i, t)| {
        t.appearance
            .filter(|_| t.independent_backdrop)
            .map(|s| (s, i))
    }));
    let count = slots.len();
    if count == 0 {
        return Ok(());
    }
    let conditioned = count != n;
    if palette == Palette::Identity
        && (conditioned
            || slots
                .iter()
                .any(|&(_, i)| context.targets[i].effective_intent().is_none()))
    {
        return Ok(());
    }
    slots.sort_unstable();
    let local = |slot| slots.binary_search_by_key(&slot, |p| p.0).ok();
    // Reserve physical projection, ray filtering and forward checks from the
    // existing proposal budget. No table or cache survives this invocation.
    let nodes = epoch
        .graph
        .case_node_bound(context.physical, runtime.workspace);
    let column = n.saturating_add(nodes).saturating_add(indices.len());
    // Nine evenly spaced interior samples in both tone directions share one
    // source-centered plane; each plane samples three hue and chroma positions.
    const RANGE_COLUMNS: usize = 1 + 19 * 9;
    let columns = if palette == Palette::Identity {
        RANGE_COLUMNS
    } else {
        TONES
    };
    let setup = count
        .saturating_mul(count)
        .saturating_add(column.saturating_mul(columns));
    let Some(left) = work.checked_sub(setup as u64) else {
        return Ok(());
    };
    let inputs = scenarios
        .physical_values(case)
        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    let mut peers = buffer(count, Vec::new()).map_err(allocation)?;
    let mut unary = buffer(count, Vec::new()).map_err(allocation)?;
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
                let factor = selection.constraint_factor(idx);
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
                        has_relation = true;
                    } else if factor.is_some_and(|factor| factor.targets.len() == 1) {
                        // A secondary occurrence need not be immutable. It can be
                        // measured on this single source's ray only if no other
                        // changing source contributes to the compiled relation.
                        pushed(&mut unary[i], LocalBound::Pair(right, *bounds, same_pixel))
                            .map_err(allocation)?;
                        has_relation = true;
                    }
                }
            }
            CompiledProgramConstraintBodyV1::VisibleUnary {
                slot, invocation, ..
            } => {
                if let Some(i) = local(*slot) {
                    pushed(&mut unary[i], LocalBound::Visible(*invocation)).map_err(allocation)?;
                }
            }
            _ => {}
        }
    }
    if !has_relation {
        return Ok(());
    }
    *work = left;
    let mut hints = buffer(count, Vec::<Hint>::new()).map_err(allocation)?;
    for row in &mut hints {
        row.try_reserve_exact(columns).map_err(|_| allocation(()))?;
    }
    let mut values = cloned(initial).map_err(allocation)?;
    let mut ray = cloned(initial).map_err(allocation)?;
    let mut present = buffer(count, true).map_err(allocation)?;
    let mut sample = 0;
    let mut variant = 0;
    let mut wide = false;
    // A column measures one proposal per paint in a shared physical pass.
    while sample < columns {
        for (row, &(_, i)) in slots.iter().enumerate() {
            if palette == Palette::Identity && sample > 0 {
                let cell = sample - 1;
                let tone = (cell / 9) as f64 / 10.0 - 0.9;
                // Inset both boundaries to leave room for RGB8 rounding.
                let chroma = [1.0 / 64.0, 0.5, 63.0 / 64.0][cell % 3];
                let angle = [-31.0 / 32.0, 0.0, 31.0 / 32.0][(cell / 3) % 3];
                let identity = context.targets[i]
                    .effective_intent()
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?
                    .identity;
                let source = identity.sample_source(tone, chroma, angle);
                present[row] = source.is_some();
                if let Some(rgb) = source {
                    values[i] = rgb;
                }
                continue;
            }
            if sample != 0 && variant == 0 {
                ray[i] = color_at_lightness(
                    context.targets[i].character_source(),
                    (sample - 1) as f64 / (TONES - 2) as f64,
                );
            }
            values[i] = if variant == 0 {
                ray[i]
            } else {
                neighboring_source(ray[i], variant - 1)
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
        for (row, &(slot, i)) in slots.iter().enumerate() {
            let source = values[i];
            let t = &context.targets[i];
            if !present[row] || !context.domains[i].contains(source) {
                continue;
            }
            let sample = *evaluation
                .occurrence_at(slot)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            let rgb = Srgb8::new(sample.visible());
            let visible = lab(rgb);
            if !t.admits_displacement(lab(t.declaration.operand(source, rgb)))
                || t.effective_intent()
                    .is_some_and(|intent| !intent.identity.contains(t.identity_point(source, rgb)))
            {
                continue;
            }
            let mut admissible = true;
            for &edge in &unary[row] {
                let allowed = match edge {
                    LocalBound::Pair(fixed, bounds, same_pixel) => {
                        let pixel = evaluation
                            .occurrence_at(fixed)
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        ProgramVisibleSeparationMeasurementV1::between(
                            rgb,
                            Srgb8::new(pixel.visible()),
                            epoch.relation_radii(same_pixel, &sample, pixel),
                            bounds,
                        )
                        .satisfied()
                    }
                    LocalBound::Visible(invocation) => {
                        epoch.evaluator.allows_source_hint(
                            ProgramPointTargetV1::new(
                                sample.modeled_srgb8_point(),
                                sample.emission(),
                            ),
                            invocation,
                        ) != Some(false)
                    }
                };
                if !allowed {
                    admissible = false;
                    break;
                }
            }
            if admissible {
                hints[row].push(Hint {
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

        if palette == Palette::TonalRay
            && sample == 0
            && conditioned
            && hints.iter().any(Vec::is_empty)
        {
            // Widen only when an initial support fails its own conditions.
            if let Some(left) = work.checked_sub(column.saturating_mul(EXTRA_COLUMNS) as u64) {
                *work = left;
                for row in &mut hints {
                    row.try_reserve_exact(TONES + EXTRA_COLUMNS - row.len())
                        .map_err(|_| allocation(()))?;
                }
                wide = true;
            }
        }
        if wide && sample > 0 && sample % 2 == 0 && variant < NEIGHBORS {
            variant += 1;
        } else {
            variant = 0;
            sample += 1;
        }
    }
    apply_targets::<E>(context.targets, runtime, initial)?;
    for row in &mut hints {
        row.sort_unstable_by(|a, b| {
            a.movement
                .total_cmp(&b.movement)
                .then_with(|| a.source.cmp(&b.source))
        });
        row.dedup_by_key(|h| h.source);
        if row.len() > Mask::BITS as usize {
            // Cover the whole ordered interval with the available mask bits.
            let last = row.len() - 1;
            for i in 1..Mask::BITS as usize {
                row[i] = row[i * last / (Mask::BITS as usize - 1)];
            }
            row.truncate(Mask::BITS as usize);
        }
        if row.is_empty() {
            return Ok(());
        }
    }
    let mut attempts = limit
        .saturating_sub(search.evidence.visited)
        .min(TONES as u64);
    let mut order = if conditioned {
        search.repair_order(epoch)?
    } else {
        Vec::new()
    };
    order.retain(|&(_, i)| {
        !search.context.targets[i].independent_backdrop
            || search.context.targets[i].appearance.is_none()
    });
    let mut completed = cloned(initial).map_err(allocation)?;
    assemble(
        epoch,
        &hints,
        &peers,
        &slots,
        values,
        work,
        |sources, work| {
            if attempts == 0 || search.evidence.visited >= limit {
                return Ok(None);
            }
            attempts -= 1;
            if conditioned {
                completed.copy_from_slice(sources);
                search.repair_sources(
                    &mut completed,
                    &order,
                    runtime,
                    epoch,
                    scenarios,
                    work,
                    arena,
                    source_repair::RepairStart::Conditioned { limit },
                )
            } else {
                search.assess_tuple(runtime, epoch, scenarios, sources, arena)
            }
        },
    )?;
    apply_targets::<E>(search.context.targets, runtime, initial)
}

fn assemble<E: ProgramConstraintEvaluatorSetV1>(
    epoch: &ProgramEpochV1<E>,
    hints: &[Vec<Hint>],
    peers: &[Vec<Peer>],
    slots: &[(CompiledOccurrenceSlotV1, usize)],
    mut values: Vec<Srgb8>,
    work: &mut u64,
    mut assess: impl FnMut(
        &mut [Srgb8],
        &mut u64,
    ) -> Result<
        Option<usize>,
        ProgramSessionEvaluationError<ProgramEvaluatorError<E>>,
    >,
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
    // Other hard conditions may invalidate a ray-compatible combination. A
    // bounded number of full physical attempts may revisit earlier choices.
    let n = hints.len();
    // A depth owns the remaining colours of each variable. A failed extension
    // restores the preceding row, including every previously admitted option.
    // Allocation is bounded by the same quadratic work check as the variable scan.
    let mut domains = buffer(
        n.checked_mul(n + 1).ok_or_else(|| allocation(()))?,
        0 as Mask,
    )
    .map_err(allocation)?;
    for (domain, row) in domains[..n].iter_mut().zip(hints) {
        *domain = Mask::MAX >> (Mask::BITS - row.len() as u32);
    }
    let mut branches = Vec::<(usize, Mask)>::new();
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
            values[slots[i].1] = point.source;
            if depth + 1 == n {
                if !matches!(assess(&mut values, work)?, Some(failures) if failures != 0) {
                    return Ok(());
                }
            } else {
                depth += 1;
            }
        }
    }
}
