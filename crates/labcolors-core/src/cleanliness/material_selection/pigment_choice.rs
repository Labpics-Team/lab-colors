//! Compare complete renders when the declaration admits unordered source pigments.
use super::*;
use std::sync::Arc;

/// The common preference of all improving renders so far. For registered fidelity
/// it takes one byte per channel, independent of the number of candidates.
enum ObservedBest<'a> {
    Ordinal(Vec<&'static Swatch>),
    Toward { goal: &'a [u8], nearest: Vec<u8> },
}

impl<'a> ObservedBest<'a> {
    fn new(baseline: &Baseline<'a>) -> Self {
        match baseline {
            Baseline::Swatch(_) => Self::Ordinal(Vec::new()),
            Baseline::Field(reference) => Self::Toward {
                goal: reference.rgba(),
                nearest: Vec::new(),
            },
        }
    }

    // Does the old representative still meet all comparisons? Does the newcomer?
    fn include(&mut self, previous: Option<&SwatchRaster>, trial: &SwatchRaster) -> (bool, bool) {
        match self {
            Self::Ordinal(seen) => {
                let current = trial
                    .measured_swatch()
                    .expect("improvement over a measured swatch");
                let at_least = |a: &Swatch, b: &Swatch| a.rgb == b.rgb || a.dominates(b);
                let old_wins = previous
                    .and_then(SwatchRaster::measured_swatch)
                    .is_some_and(|old| at_least(old, current));
                let new_wins = seen.iter().all(|old| at_least(current, old));
                if !seen.iter().any(|old| old.rgb == current.rgb) {
                    seen.push(current);
                }
                (old_wins, new_wins)
            }
            Self::Toward { goal, nearest } => {
                if nearest.is_empty() {
                    nearest.extend_from_slice(&trial.rgba);
                    return (false, true);
                }
                let (mut old_wins, mut new_wins) = (previous.is_some(), true);
                for ((best, &candidate), &target) in nearest.iter_mut().zip(&trial.rgba).zip(*goal)
                {
                    match candidate.abs_diff(target).cmp(&best.abs_diff(target)) {
                        Ordering::Less => {
                            *best = candidate;
                            old_wins = false;
                        }
                        Ordering::Greater => new_wins = false,
                        Ordering::Equal => {}
                    }
                }
                (old_wins, new_wins)
            }
        }
    }
}

impl SwatchRaster {
    /// Check the full original program and renderer at each declared source and
    /// material assignment. Pigment array order is never a preference. A choice
    /// must match the best observed field and the best ranks on every port among
    /// strict improvements. Otherwise retain the ordinary frame and its own image.
    pub fn select_composition<'a, F: PartialEq, E>(
        self,
        preference: impl Into<MaterialFieldPreference<'a>>,
        ordinary: F,
        opacities: RasterOpacityDomains,
        pigments: &[(u32, Arc<[Srgb8]>)],
        mut prepare: impl FnMut(
            MaterialOpacityTrial<'_>,
            &[(u32, Srgb8)],
        ) -> Result<RasterPreparation<F>, E>,
        mut draw: impl FnMut(&F, &Self) -> Result<Option<Self>, E>,
    ) -> Result<SwatchSelection<F>, E> {
        if pigments.is_empty() {
            return self.select_material(
                preference,
                ordinary,
                opacities,
                |t| prepare(t, &[]),
                draw,
            );
        }
        let baseline = preference.into().baseline(&self);
        let rgb = baseline.as_ref().ok().and_then(Baseline::rgb);
        let mut retained = SwatchSelection {
            decision: baseline
                .as_ref()
                .err()
                .copied()
                .unwrap_or(SwatchDecision::NoAlternative),
            frame: ordinary,
            image: self,
            ordinary_rgb: rgb,
            selected_rgb: rgb,
        };
        let Ok(baseline) = baseline else {
            return Ok(retained);
        };
        let counts: Vec<_> = opacities
            .inputs()
            .iter()
            .map(RasterOpacityDomains::count)
            .chain(pigments.iter().map(|(_, colors)| colors.len()))
            .collect();
        let total = counts
            .iter()
            .fold(1usize, |n, &count| n.saturating_mul(count));
        if total > MAX_RASTER_OPACITY_TRIALS {
            retained.decision = SwatchDecision::ProposalLimit;
            return Ok(retained);
        }
        let mut ranks = vec![0; counts.len()];
        let port_count = opacities.inputs().len();
        let mut lowest = vec![usize::MAX; port_count];
        let mut pins = Vec::with_capacity(pigments.len());
        let mut observed = ObservedBest::new(&baseline);
        let mut winner: Option<SwatchSelection<F>> = None;
        let mut unique = true;
        let mut improved = false;
        for ordinal in 0..total {
            let mut tuple = ordinal;
            for (rank, &count) in ranks.iter_mut().zip(&counts) {
                *rank = tuple % count;
                tuple /= count;
            }
            let (ports, sources) = ranks.split_at(port_count);
            pins.clear();
            pins.extend(
                pigments
                    .iter()
                    .zip(sources)
                    .map(|((id, colors), &i)| (*id, colors[i])),
            );
            let frame = match prepare(opacities.trial(ports), &pins)? {
                RasterPreparation::Ready(frame) => frame,
                RasterPreparation::NotReady => continue,
                RasterPreparation::SearchLimit => {
                    retained.decision = SwatchDecision::SearchLimit;
                    return Ok(retained);
                }
                RasterPreparation::ProposalLimit => {
                    retained.decision = SwatchDecision::ProposalLimit;
                    return Ok(retained);
                }
            };
            if frame == retained.frame {
                continue;
            }
            let Some(image) = draw(&frame, &retained.image)? else {
                retained
                    .decision
                    .observe_without_improvement(SwatchDecision::OutsideModel);
                continue;
            };
            let (decision, selected_rgb) = baseline.compare(&retained.image, &image);
            if !matches!(
                decision,
                SwatchDecision::Improved | SwatchDecision::TowardReference
            ) {
                retained.decision.observe_without_improvement(decision);
                continue;
            }
            improved = true;
            let (mut keep, mut replace) =
                observed.include(winner.as_ref().map(|w| &w.image), &image);
            for (best, &offered) in lowest.iter_mut().zip(ports) {
                keep &= *best <= offered;
                replace &= offered <= *best;
                *best = offered.min(*best);
            }
            if !keep {
                winner = replace.then_some(SwatchSelection {
                    decision,
                    frame,
                    image,
                    ordinary_rgb: rgb,
                    selected_rgb,
                });
                unique = true;
            } else if replace && winner.as_ref().is_some_and(|w| w.frame != frame) {
                unique = false;
            }
        }
        if improved {
            retained.decision = SwatchDecision::AmbiguousComposition;
        }
        Ok(winner.filter(|_| unique).unwrap_or(retained))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::OpacityInputId;
    use crate::program_session::{OpacityAlternativesV1, OpacityInput};

    fn image(rgb: [u8; 3]) -> SwatchRaster {
        let [r, g, b] = rgb;
        SwatchRaster::new(1, 1, vec![r, g, b, 255]).expect("complete readback")
    }

    #[test]
    fn a_second_unordered_pigment_cannot_win_by_wire_position() -> Result<(), &'static str> {
        let brown = [185, 122, 87];
        let blue = [0, 163, 232];
        let yellow = [254, 242, 0];
        for colors in [
            vec![blue, brown],
            vec![brown, yellow, blue],
            vec![blue, yellow, brown],
        ] {
            let ambiguous = colors.len() == 3;
            let palette = [(17, colors.into_iter().map(Srgb8::new).collect())];
            let selected = image(brown).select_composition::<_, &'static str>(
                CleanlinessPresentation::IsolatedSwatch,
                brown,
                Default::default(),
                &palette,
                |_ports, pins| Ok(RasterPreparation::Ready(pins[0].1.bytes())),
                |&frame, _| Ok(Some(image(frame))),
            )?;
            assert_eq!(selected.frame, if ambiguous { brown } else { blue });
            assert_eq!(
                selected.decision,
                if ambiguous {
                    SwatchDecision::AmbiguousComposition
                } else {
                    SwatchDecision::Improved
                }
            );
        }
        Ok(())
    }

    #[test]
    fn streamed_choice_agrees_with_the_full_order_of_renders_and_materials()
    -> Result<(), &'static str> {
        // Two pigments × two ranked opacities. Every trial can leave the ordinary
        // field intact or improve a different subset of independently drawn channels.
        // The independent oracle compares every pair, including equal-looking paints.
        let ordinary = (9usize, 0usize);
        let original = [0; 3];
        let reference = image([7, 5, 0])
            .into_reference()
            .ok_or("opaque reference")?;
        let colors = [Srgb8::new([1; 3]), Srgb8::new([2; 3])];
        let palette = [(3, Arc::from(colors))];
        for table in 0..256 {
            let visible = |index: usize| {
                let choice = (table >> (2 * index)) & 3;
                [
                    if choice & 1 != 0 { 7 } else { 0 },
                    if choice & 2 != 0 { 5 } else { 0 },
                    0,
                ]
            };
            let better: Vec<_> = (0..4).filter(|&i| visible(i) != original).collect();
            let best: Vec<_> = better
                .iter()
                .copied()
                .filter(|&i| {
                    better.iter().all(|&j| {
                        i % 2 <= j % 2 && visible(i).iter().zip(visible(j)).all(|(a, b)| *a >= b)
                    })
                })
                .collect();
            let material = OpacityInput::selected(
                OpacityInputId::new(5),
                0.,
                OpacityAlternativesV1::Unorm8 {
                    from: 0,
                    through: 1,
                },
            );
            let selected = image(original).select_composition::<_, &'static str>(
                MaterialFieldPreference::TowardReference(&reference),
                ordinary,
                RasterOpacityDomains::new(vec![material]),
                &palette,
                |trial, pins| {
                    let (_, alpha) = trial.ports().next().ok_or("missing material")?;
                    let pigment = colors
                        .iter()
                        .position(|&c| c == pins[0].1)
                        .ok_or("missing source")?;
                    Ok(RasterPreparation::Ready((
                        pigment,
                        usize::from(alpha != 0.),
                    )))
                },
                |&(pigment, rank), _| Ok(Some(image(visible(2 * pigment + rank)))),
            )?;
            match best.as_slice() {
                &[i] => {
                    assert_eq!(selected.decision, SwatchDecision::TowardReference);
                    assert_eq!(selected.frame, (i / 2, i % 2));
                    assert_eq!(selected.image.rgba, image(visible(i)).rgba);
                }
                _ => {
                    assert_eq!(selected.frame, ordinary);
                    assert_eq!(
                        selected.decision,
                        if better.is_empty() {
                            SwatchDecision::Identical
                        } else {
                            SwatchDecision::AmbiguousComposition
                        }
                    );
                }
            }
        }
        Ok(())
    }
}
