//! A physical pigment can depend on more than one surface. Keep moves which
//! reduce whole-component violations private; only ordinary joint assessment
//! can retain a finished assignment.
use super::*;
use crate::appearance::AppearanceEvaluationView;

#[derive(Clone, Copy)]
pub(super) struct BackdropPins<'a> {
    sources: &'a [(usize, Srgb8)],
    dependents: &'a [usize],
}

impl BackdropPins<'_> {
    pub(super) fn conditioned() -> Self {
        Self {
            sources: &[],
            dependents: &[],
        }
    }

    pub(super) fn source(self, local: usize) -> Option<Srgb8> {
        self.sources
            .binary_search_by_key(&local, |&(index, _)| index)
            .ok()
            .map(|i| self.sources[i].1)
    }
    pub(super) fn is_dependent(self, local: usize) -> bool {
        self.dependents.binary_search(&local).is_ok()
    }
}

#[derive(Clone, Copy)]
struct Parent<'a> {
    local: usize,
    domain: AssignmentDomainV1<'a>,
    anchor: Srgb8,
    influence: f64,
}

#[derive(Clone, Default)]
pub(super) struct MovableBackdrops<'a> {
    parents: Vec<Parent<'a>>,
    dependents: Vec<usize>,
}

impl<'a> MovableBackdrops<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn observe(
        &mut self,
        slot: CompiledOccurrenceSlotV1,
        dependent: Option<usize>,
        view: &AppearanceEvaluationView<'_, '_>,
        sources: &[(PaintInputId, usize)],
        context: &ContextV1<'a>,
        work: &mut u64,
    ) -> Result<bool, ()> {
        let mut transmission = 1.0;
        for (port, opacity) in view.backdrop_paints(slot) {
            let Some(left) = work.checked_sub(1) else {
                return Ok(false);
            };
            *work = left;
            let a = opacity.value();
            let influence = transmission * a;
            transmission *= 1.0 - a;
            if a == 0.0 {
                continue;
            }
            let Ok(i) = sources.binary_search_by_key(&port, |&(id, _)| id) else {
                continue;
            };
            let local = sources[i].1;
            if Some(local) == dependent {
                continue;
            }
            if let Some(last) = self.parents.last_mut().filter(|p| p.local == local) {
                last.influence = last.influence.max(influence);
                continue;
            }
            let domain = context.domains[local];
            let (lower, upper) = domain.bounds();
            if lower == upper {
                continue;
            }
            pushed(
                &mut self.parents,
                Parent {
                    local,
                    domain,
                    anchor: context.targets[local].character_source(),
                    influence,
                },
            )?;
        }
        Ok(true)
    }

    pub(super) fn mark(&mut self, local: usize) -> Result<(), ()> {
        pushed(&mut self.dependents, local)
    }

    pub(super) fn include(&mut self, mut other: Self) -> Result<(), ()> {
        self.parents
            .try_reserve(other.parents.len())
            .map_err(|_| ())?;
        self.dependents
            .try_reserve(other.dependents.len())
            .map_err(|_| ())?;
        self.parents.append(&mut other.parents);
        self.dependents.append(&mut other.dependents);
        Ok(())
    }

    pub(super) fn movable(&self) -> bool {
        !self.parents.is_empty()
    }

    pub(super) fn search<T>(
        mut self,
        values: &mut [Srgb8],
        mut failures: usize,
        work: &mut u64,
        mut assess: impl FnMut(
            &mut [Srgb8],
            BackdropPins<'_>,
            &mut u64,
        ) -> Result<Option<usize>, ProgramSessionEvaluationError<T>>,
    ) -> Result<(), ProgramSessionEvaluationError<T>> {
        if !self.movable() || failures == 0 {
            return Ok(());
        }
        // Share one variable across all paths that actually contain its pigment.
        // Alpha only orders proposals; nonzero contributors remain eligible even
        // when a long product of transmittances underflows.
        self.parents.sort_unstable_by(|a, b| {
            a.local
                .cmp(&b.local)
                .then_with(|| b.influence.total_cmp(&a.influence))
        });
        self.parents.dedup_by_key(|p| p.local);
        self.dependents.sort_unstable();
        self.dependents.dedup();
        let Some(left) = work.checked_sub(values.len() as u64 + self.parents.len() as u64) else {
            return Ok(());
        };
        *work = left;
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let initial = cloned(values).map_err(allocation)?;
        let mut order = Vec::new();
        order
            .try_reserve_exact(self.parents.len())
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        order.extend(
            self.parents.iter().enumerate().map(|(index, parent)| {
                (index, tone_position(initial[parent.local], parent.domain))
            }),
        );
        order.sort_unstable_by(|&(a, _), &(b, _)| {
            self.parents[b]
                .influence
                .total_cmp(&self.parents[a].influence)
                .then_with(|| a.cmp(&b))
        });
        let mut steps = buffer(self.parents.len(), None).map_err(allocation)?;
        let mut pins = Vec::new();
        pins.try_reserve_exact(self.parents.len())
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let mut probe = |steps: &[Option<u8>], work: &mut u64| {
            let cost = initial.len().saturating_add(steps.len()) as u64;
            let Some(left) = work.checked_sub(cost) else {
                return Ok(None);
            };
            *work = left;
            values.copy_from_slice(&initial);
            pins.clear();
            for (parent, &step) in self.parents.iter().zip(steps) {
                let Some(step) = step else { continue };
                let source = tone_source(parent.anchor, parent.domain, step);
                if !parent.domain.contains(source) {
                    return Ok(Some(usize::MAX));
                }
                if initial[parent.local] == source {
                    continue;
                }
                values[parent.local] = source;
                pins.push((parent.local, source));
            }
            assess(
                values,
                BackdropPins {
                    sources: &pins,
                    dependents: &self.dependents,
                },
                work,
            )
        };
        // Improve the actual number of unsatisfied conditions. A move that
        // resolves only one use is useful for the next one; different supports
        // can independently choose opposite polarities.
        for distance in (0..u8::BITS).map(|power| 1u8 << power).chain([u8::MAX]) {
            loop {
                let before = failures;
                for &(i, pivot) in &order {
                    for step in [
                        pivot.saturating_sub(distance),
                        pivot.saturating_add(distance),
                    ] {
                        if step == pivot || steps[i] == Some(step) {
                            continue;
                        }
                        let previous = steps[i];
                        steps[i] = Some(step);
                        let Some(count) = probe(&steps, work)? else {
                            return Ok(());
                        };
                        if count < failures {
                            failures = count;
                        } else {
                            steps[i] = previous;
                        }
                    }
                }
                if failures == 0 || failures == before {
                    break;
                }
            }
            if failures == 0 {
                break;
            }
        }
        if failures != 0 {
            return Ok(());
        }
        // Retain the verified assignment while trying to restore each
        // relevant surface towards its preferred tone, holding the other
        // already required adjustments. No monotone-feasibility proof is used.
        for &(i, pivot) in &order {
            let Some(mut accepted) = steps[i] else {
                continue;
            };
            let mut closer = pivot;
            steps[i] = None;
            let Some(count) = probe(&steps, work)? else {
                return Ok(());
            };
            if count == 0 {
                continue;
            }
            while accepted.abs_diff(closer) > 1 {
                let middle = accepted.midpoint(closer);
                steps[i] = Some(middle);
                match probe(&steps, work)? {
                    Some(0) => accepted = middle,
                    Some(_) => closer = middle,
                    None => return Ok(()),
                }
            }
            steps[i] = Some(accepted);
        }
        Ok(())
    }
}
