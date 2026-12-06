//! A source that cannot be placed on its current surfaces may have a
//! supported placement on a nearby material. Each successful trial has passed
//! the ordinary whole-component assessment and is retained by that search.
use super::*;
use crate::appearance::CompiledAppearanceGraph;

#[derive(Clone, Copy)]
pub(super) struct BackdropPin {
    pub(super) parent: usize,
    pub(super) source: Srgb8,
    pub(super) dependent: Option<usize>,
}

#[derive(Clone, Copy)]
struct Parent {
    local: usize,
    anchor: Srgb8,
    domain: AssignmentDomainV1,
    pivot: u8,
    previous: [u8; 2],
}

pub(super) struct MovableBackdrops {
    parents: Vec<Parent>,
    dependent: Option<usize>,
}

impl MovableBackdrops {
    pub(super) fn collect(
        slots: impl Iterator<Item = CompiledOccurrenceSlotV1>,
        dependent: Option<usize>,
        sources: &[(PaintInputId, usize)],
        graph: &CompiledAppearanceGraph,
        context: &ContextV1<'_>,
        values: &[Srgb8],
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
                let local = sources[i].1;
                if Some(local) != dependent {
                    let domain = context.domains[local];
                    let pivot = tone_position(values[local], domain);
                    pushed(
                        &mut parents,
                        Parent {
                            local,
                            anchor: context.targets[local].declaration.anchor,
                            domain,
                            pivot,
                            previous: [pivot; 2],
                        },
                    )?;
                    break;
                }
            }
        }
        parents.sort_unstable_by_key(|p| p.local);
        parents.dedup_by_key(|p| p.local);
        Ok(Self { parents, dependent })
    }

    pub(super) fn movable(&self) -> bool {
        !self.parents.is_empty()
    }

    pub(super) fn search<T>(
        mut self,
        values: &mut [Srgb8],
        work: &mut u64,
        mut assess: impl FnMut(
            &mut [Srgb8],
            BackdropPin,
            &mut u64,
        ) -> Result<Option<bool>, ProgramSessionEvaluationError<T>>,
    ) -> Result<(), ProgramSessionEvaluationError<T>> {
        if !self.movable() {
            return Ok(());
        }
        let Some(left) = work.checked_sub(values.len() as u64) else {
            return Ok(());
        };
        *work = left;
        let initial =
            cloned(values).map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let mut probe = |parent: &Parent, step, work: &mut u64| {
            let source = tone_source(parent.anchor, parent.domain, step);
            if source == initial[parent.local] || !parent.domain.contains(source) {
                return Ok(Some(false));
            }
            let Some(left) = work.checked_sub(initial.len() as u64) else {
                return Ok(None);
            };
            *work = left;
            values.copy_from_slice(&initial);
            // A repeated pigment can inspect this surface through a different
            // application before the surface's own preference is visited.
            values[parent.local] = source;
            assess(
                values,
                BackdropPin {
                    parent: parent.local,
                    source,
                    dependent: self.dependent,
                },
                work,
            )
        };
        // Give each physical surface a turn at the same scale before moving
        // farther away from the tone the consumer requested.
        for distance in (0..u8::BITS).map(|power| 1u8 << power).chain([u8::MAX]) {
            for parent in &mut self.parents {
                for (side, step) in [
                    parent.pivot.saturating_sub(distance),
                    parent.pivot.saturating_add(distance),
                ]
                .into_iter()
                .enumerate()
                {
                    if *work == 0 {
                        return Ok(());
                    }
                    let mut closer = parent.previous[side];
                    if step == closer {
                        continue;
                    }
                    parent.previous[side] = step;
                    match probe(parent, step, work)? {
                        Some(true) => {}
                        Some(false) => continue,
                        None => return Ok(()),
                    }
                    // The first admissible tuple remains in the joint search.
                    // Try closer tones without assuming monotone feasibility.
                    let mut found = step;
                    while found.abs_diff(closer) > 1 && *work != 0 {
                        let middle = found.midpoint(closer);
                        match probe(parent, middle, work)? {
                            Some(true) => found = middle,
                            Some(false) => closer = middle,
                            None => return Ok(()),
                        }
                    }
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}
