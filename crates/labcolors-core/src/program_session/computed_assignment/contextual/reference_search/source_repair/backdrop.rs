//! A source that cannot be placed on its current surfaces may have a
//! supported placement on a nearby material. Every trial rebuilds the
//! dependent paints; only the caller's whole-component assessment accepts it.
use super::*;
use crate::appearance::CompiledAppearanceGraph;

#[derive(Clone, Copy)]
pub(super) struct BackdropPin {
    pub parent: usize,
    pub source: Srgb8,
    pub dependent: Option<usize>,
}

pub(super) struct MovableBackdrops {
    parents: Vec<usize>,
    dependent: Option<usize>,
}

impl MovableBackdrops {
    pub(super) fn collect(
        slots: impl Iterator<Item = CompiledOccurrenceSlotV1>,
        dependent: Option<usize>,
        sources: &[(PaintInputId, usize)],
        graph: &CompiledAppearanceGraph,
        work: &mut u64,
    ) -> Result<Self, ()> {
        let mut parents = Vec::new();
        'slots: for slot in slots {
            for port in graph.backdrop_sources(slot) {
                let Some(left) = work.checked_sub(1) else {
                    break 'slots;
                };
                *work = left;
                let Ok(i) = sources.binary_search_by_key(&port, |&(id, _)| id) else {
                    continue;
                };
                let parent = sources[i].1;
                if Some(parent) != dependent {
                    pushed(&mut parents, parent)?;
                    break;
                }
            }
        }
        parents.sort_unstable();
        parents.dedup();
        Ok(Self { parents, dependent })
    }

    pub(super) fn movable(&self) -> bool {
        !self.parents.is_empty()
    }

    pub(super) fn search<T>(
        self,
        context: &ContextV1<'_>,
        values: &mut [Srgb8],
        work: &mut u64,
        mut attempt: impl FnMut(
            &mut [Srgb8],
            Option<BackdropPin>,
            &mut u64,
        ) -> Result<Repair, ProgramSessionEvaluationError<T>>,
    ) -> Result<bool, ProgramSessionEvaluationError<T>> {
        if !self.movable() || *work == 0 {
            return Ok(false);
        }
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let initial = cloned(values).map_err(allocation)?;
        let mut walks = Vec::new();
        walks
            .try_reserve_exact(self.parents.len())
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        for &parent in &self.parents {
            let pivot = tone_position(initial[parent], context.domains[parent]);
            walks.push((parent, pivot, [pivot; 2]));
        }
        let mut probe = |tuple: &mut [Srgb8], parent: usize, step, work: &mut u64| {
            let domain = context.domains[parent];
            let source = tone_source(context.targets[parent].declaration.anchor, domain, step);
            if source == initial[parent] || !domain.contains(source) {
                return Ok(false);
            }
            tuple.copy_from_slice(&initial);
            // A repeated pigment can inspect this surface through a different
            // application before the surface's own preference is visited.
            tuple[parent] = source;
            Ok(matches!(
                attempt(
                    tuple,
                    Some(BackdropPin {
                        parent,
                        source,
                        dependent: self.dependent
                    }),
                    work
                )?,
                Repair::Projected(_)
            ))
        };
        // Give each physical surface a turn at the same scale. An unrelated
        // use of a common pigment cannot spend the budget on distant tones
        // before the other uses have been tried nearby.
        for distance in (0..u8::BITS).map(|power| 1u8 << power).chain([u8::MAX]) {
            for &mut (parent, pivot, ref mut previous) in &mut walks {
                for (side, step) in [
                    pivot.saturating_sub(distance),
                    pivot.saturating_add(distance),
                ]
                .into_iter()
                .enumerate()
                {
                    if *work == 0 {
                        return Ok(false);
                    }
                    let mut closer = previous[side];
                    if step == closer {
                        continue;
                    }
                    previous[side] = step;
                    if !probe(values, parent, step, work)? {
                        continue;
                    }
                    // Keep the successful tuple while tightening the same
                    // bracket. Failed trials never imply monotonicity.
                    let mut found = step;
                    if found.abs_diff(closer) > 1 && *work != 0 {
                        let mut trial = cloned(values).map_err(allocation)?;
                        while found.abs_diff(closer) > 1 && *work != 0 {
                            let middle = found.midpoint(closer);
                            if probe(&mut trial, parent, middle, work)? {
                                found = middle;
                                values.copy_from_slice(&trial);
                            } else {
                                closer = middle
                            }
                        }
                    }
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
