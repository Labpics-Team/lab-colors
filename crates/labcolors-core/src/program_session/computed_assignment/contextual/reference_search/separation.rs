//! Construct one joint starting tuple on the authored hue rays. The finite
//! palette only guides discovery; it cannot rule out any physical RGB tuple.

use super::*;
use crate::constraints::VisibleSeparationBoundsV1;

#[derive(Clone, Copy)]
struct Hint {
    source: Srgb8,
    visible: [f64; 3],
    movement: f64,
}

#[derive(Clone, Copy)]
struct Peer {
    index: usize,
    bounds: VisibleSeparationBoundsV1,
}

fn allowed(a: [f64; 3], b: [f64; 3], bounds: VisibleSeparationBoundsV1) -> bool {
    let distance = squared_distance(a, b).sqrt();
    (bounds.minimum()..=bounds.maximum()).contains(&distance)
}

// One authored source plus a coarse tonal walk fit in a machine word. Every
// retained alternative has a physical source, including exact black and white.
const STEPS: u32 = u32::BITS - 2;

fn compatible(
    hints: &[Hint],
    mut options: u32,
    point: &Hint,
    bounds: VisibleSeparationBoundsV1,
) -> u32 {
    let mut kept = 0;
    while options != 0 {
        let i = options.trailing_zeros() as usize;
        let bit = 1 << i;
        if allowed(point.visible, hints[i].visible, bounds) {
            kept |= bit;
        }
        options ^= bit;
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

pub(super) fn propose<E: ProgramConstraintEvaluatorSetV1>(
    search: &ReferenceRuntimeV1<'_, '_, '_, '_, E>,
    epoch: &ProgramEpochV1<E>,
) -> Result<Option<Vec<Srgb8>>, ()> {
    let context = &search.context;
    let n = context.targets.len();
    let Some(indices) = context.constraint_indices else {
        return Ok(None);
    };
    let [case] = *context.local_cases.order else {
        return Ok(None);
    };
    let work = search
        .budget
        .saturating_sub(search.evidence.visited)
        .min(EXECUTION_NODE_LIMIT_V1);
    // Bound preparation and scratch space before touching source rays. The remaining
    // allowance bounds forward checks even when a cyclic graph cannot be constructed.
    let setup = n.saturating_mul(n).saturating_add(
        n.saturating_add(indices.len())
            .saturating_mul(u32::BITS as usize),
    );
    let Some(work) = work.checked_sub(setup as u64) else {
        return Ok(None);
    };
    if n < 2
        || context
            .targets
            .iter()
            .any(|t| !t.independent_backdrop || t.appearance.is_none())
        || (0..n).any(|t| !context.represents_target(t))
        || !indices.iter().any(|&i| is_peer(&epoch.constraints[i]))
    {
        return Ok(None);
    }
    let mut slots = Vec::new();
    slots.try_reserve_exact(n).map_err(|_| ())?;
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
    let mut peers = buffer(n, Vec::new())?;
    let mut unary = buffer(n, Vec::new())?;
    let mut has_peer = false;
    for rule in region_constraints(epoch, Some(indices))? {
        let RegionConstraintV1::Separation {
            slot,
            other,
            bounds,
        } = rule
        else {
            continue;
        };
        let Some(i) = local(slot) else { continue };
        if let Some(slot) = other {
            if let Some(j) = local(slot) {
                if i != j {
                    pushed(&mut peers[i], Peer { index: j, bounds })?;
                    pushed(&mut peers[j], Peer { index: i, bounds })?;
                    has_peer = true;
                }
            }
        } else {
            pushed(&mut unary[i], bounds)?;
        }
    }
    if !has_peer {
        return Ok(None);
    }
    let mut hints = buffer(n, Vec::new())?;
    let mut masks = buffer(n, 0_u32)?;
    let mut values = Vec::new();
    values.try_reserve_exact(n).map_err(|_| ())?;
    for (i, target) in context.targets.iter().enumerate() {
        let point = search.appearance[case * n + i];
        let backdrop = lab(point.backdrop);
        let anchor = target.declaration.anchor;
        values.push(anchor);
        let row = &mut hints[i];
        row.try_reserve_exact(u32::BITS as usize).map_err(|_| ())?;
        let tones =
            (0..=STEPS).map(|k| color_at_lightness(anchor, f64::from(k) / f64::from(STEPS)));
        for source in std::iter::once(anchor).chain(tones) {
            if !context.domains[i].contains(source) {
                continue;
            }
            let visible = if point.alpha == 1.0 {
                source
            } else {
                Srgb8::new(std::array::from_fn(|c| {
                    crate::composition::source_over_channel_srgb8(
                        source.bytes()[c],
                        point.alpha,
                        point.backdrop.bytes()[c],
                    )
                }))
            };
            if target.effective_intent().is_some_and(|intent| {
                !intent
                    .identity
                    .contains(target.identity_point(source, visible))
            }) {
                continue;
            }
            let visible = lab(visible);
            if !target.admits_displacement(visible) {
                continue;
            }
            if unary[i]
                .iter()
                .all(|&bounds| allowed(visible, backdrop, bounds))
            {
                row.push(Hint {
                    source,
                    visible,
                    movement: squared_distance(lab(source), target.source_anchor_lab),
                });
            }
        }
        row.sort_unstable_by(|a, b| {
            a.movement
                .total_cmp(&b.movement)
                .then_with(|| a.source.cmp(&b.source))
        });
        row.dedup_by_key(|h| h.source);
        if row.is_empty() {
            return Ok(None);
        }
        masks[i] = u32::MAX >> (u32::BITS - row.len() as u32);
    }
    assemble(&hints, &peers, &masks, values, work)
}

fn assemble(
    hints: &[Vec<Hint>],
    peers: &[Vec<Peer>],
    masks: &[u32],
    mut values: Vec<Srgb8>,
    mut work: u64,
) -> Result<Option<Vec<Srgb8>>, ()> {
    let n = masks.len();
    // A depth owns the remaining colours of each variable. A failed extension
    // restores the preceding row, including every previously admitted option.
    // Allocation is bounded by the same quadratic work check as the variable scan.
    let mut domains = buffer(n.checked_mul(n + 1).ok_or(())?, 0_u32)?;
    domains[..n].copy_from_slice(masks);
    let mut branches = Vec::<(usize, u32)>::new();
    branches.try_reserve_exact(n).map_err(|_| ())?;
    let mut depth = 0;
    loop {
        let (parent, child) = domains[depth * n..(depth + 2) * n].split_at_mut(n);
        if branches.len() == depth {
            // Fail first on the smallest domain; use incident requirements and
            // the compiled local order to break ties deterministically.
            let i = (0..n)
                .filter(|&i| parent[i] != 0)
                .min_by_key(|&i| (parent[i].count_ones(), std::cmp::Reverse(peers[i].len()), i))
                .ok_or(())?;
            branches.push((i, parent[i]));
        }
        let (i, remaining) = &mut branches[depth];
        if *remaining == 0 {
            branches.pop();
            if depth == 0 {
                return Ok(None);
            }
            depth -= 1;
            continue;
        }
        let Some(left) = work.checked_sub(n as u64) else {
            return Ok(None);
        };
        work = left;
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
                return Ok(None);
            };
            work = left;
            child[j] = compatible(&hints[j], child[j], point, edge.bounds);
            if child[j] == 0 {
                viable = false;
                break;
            }
        }
        if viable {
            values[i] = point.source;
            depth += 1;
            if depth == n {
                return Ok(Some(values));
            }
        }
    }
}
