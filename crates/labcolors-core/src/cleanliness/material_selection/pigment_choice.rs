//! Compare complete renders when the declaration admits unordered source pigments.
use super::super::raster_reference::RasterAction;
use super::*;
use crate::program_wire::ProgramRasterProposals;
use std::sync::Arc;

mod mixed_restoration;
use mixed_restoration::MixedRestoration;

/// Sources of physically testable changes in an admitted graph. Each proposed
/// combination still goes through its original constraints and full renderer.
#[derive(Default)]
pub struct RasterPigmentTrials<'a> {
    /// Unordered exact source sets supplied by the declaration.
    pub palettes: &'a [(u32, Arc<[Srgb8]>)],
    /// Applications of adjustable sources that may reproduce a measured swatch.
    pub visible_occurrences: &'a [u32],
    /// Sources that differ between two ready renders of the same program. Used
    /// only when the author asks to approach that registered reference.
    pub reference_pigments: &'a [(u32, Srgb8)],
}

/// Hard conditions to apply to one candidate at the supplied physical opacity tuple.
#[derive(Clone, Copy)]
pub enum CompositionProposal<'a> {
    /// Intrinsic target colours and an optional nominal at one visible occurrence.
    Pigments {
        /// Physical target IDs and the intrinsic pigments to require.
        pins: &'a [(u32, Srgb8)],
        /// When present, require this complete visible emission at the occurrence.
        visible: Option<(u32, Srgb8)>,
    },
    /// Joint source or visible conditions derived from the two ready reports.
    Restore(RasterAction),
}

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
    fn include<F>(
        &mut self,
        previous: Option<&SwatchSelection<F>>,
        trial: &SwatchRaster,
        selected_rgb: Option<Srgb8>,
    ) -> (bool, bool) {
        match self {
            Self::Ordinal(seen) => {
                let current = selected_rgb
                    .and_then(Swatch::from_rgb)
                    .expect("improvement over a measured swatch");
                let at_least = |a: &Swatch, b: &Swatch| a.rgb == b.rgb || a.dominates(b);
                let old_wins = previous
                    .and_then(|selection| selection.selected_rgb)
                    .and_then(Swatch::from_rgb)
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

// A winner must actually attain the observed field and material rank on every axis.
pub(super) struct Compared<'a, F> {
    field: ObservedBest<'a>,
    lowest: Vec<usize>,
    winner: Option<SwatchSelection<F>>,
    unique: bool,
}

impl<'a, F: PartialEq> Compared<'a, F> {
    fn new(baseline: &Baseline<'a>) -> Self {
        Self {
            field: ObservedBest::new(baseline),
            lowest: Vec::new(),
            winner: None,
            unique: true,
        }
    }

    pub(super) fn consider(
        &mut self,
        trial: SwatchSelection<F>,
        ranks: &[usize],
        independent: bool,
    ) {
        let (mut keep, mut replace) =
            self.field
                .include(self.winner.as_ref(), &trial.image, trial.selected_rgb);
        self.lowest.resize(ranks.len(), usize::MAX);
        for (best, &offered) in self.lowest.iter_mut().zip(ranks) {
            keep &= *best <= offered;
            replace &= offered <= *best;
            *best = offered.min(*best);
        }
        if !keep {
            self.winner = replace.then_some(trial);
            self.unique = true;
        } else if independent
            && replace
            && self.winner.as_ref().is_some_and(|w| w.frame != trial.frame)
        {
            self.unique = false;
        }
    }
    pub(super) fn finish(self, mut ordinary: SwatchSelection<F>) -> SwatchSelection<F> {
        ordinary.decision = SwatchDecision::AmbiguousComposition;
        self.winner.filter(|_| self.unique).unwrap_or(ordinary)
    }
}

impl SwatchRaster {
    /// Check the original program and renderer at each candidate. For a measured
    /// isolated swatch the registered model also proposes visible colours at
    /// adjustable applications. Pigment array order is never a preference. A choice
    /// must match the best observed field and the best ranks on every port among
    /// strict improvements. Otherwise retain the ordinary frame and its own image.
    pub fn select_composition<'a, F: PartialEq, E>(
        self,
        preference: impl Into<MaterialFieldPreference<'a>>,
        ordinary: F,
        opacities: RasterOpacityDomains,
        trials: RasterPigmentTrials<'_>,
        mut prepare: impl FnMut(
            MaterialOpacityTrial<'_>,
            &[(u32, Srgb8)],
            Option<(u32, Srgb8)>,
        ) -> Result<RasterPreparation<F>, E>,
        mut draw: impl FnMut(&F, &Self) -> Result<Option<Self>, E>,
    ) -> Result<SwatchSelection<F>, E> {
        synchronous(self.select_composition_async(
            preference,
            ordinary,
            opacities,
            trials,
            async |trial, pins, visible| prepare(trial, pins, visible),
            async |frame, raster| draw(frame, raster),
        ))
    }

    /// Choose by the same complete readbacks when preparing or rendering an
    /// individual frame may suspend. Only the current trial is outstanding.
    /// Dropping the future discards the uncommitted comparison and its images.
    pub async fn select_composition_async<'a, F: PartialEq, E>(
        self,
        preference: impl Into<MaterialFieldPreference<'a>>,
        ordinary: F,
        opacities: RasterOpacityDomains,
        trials: RasterPigmentTrials<'_>,
        mut prepare: impl AsyncFnMut(
            MaterialOpacityTrial<'_>,
            &[(u32, Srgb8)],
            Option<(u32, Srgb8)>,
        ) -> Result<RasterPreparation<F>, E>,
        draw: impl AsyncFnMut(&F, &Self) -> Result<Option<Self>, E>,
    ) -> Result<SwatchSelection<F>, E> {
        self.select_composition_with_restoration_async(
            preference,
            ordinary,
            opacities,
            trials,
            None,
            async |trial, proposal| {
                let CompositionProposal::Pigments { pins, visible } = proposal else {
                    unreachable!("a restoration proposal requires two registered reports")
                };
                prepare(trial, pins, visible).await
            },
            draw,
        )
        .await
    }

    /// Include the joint proposals from the registered ready frames in the authored
    /// comparison. Each must pass the hard graph and improve its complete readback.
    #[allow(clippy::too_many_arguments)]
    pub fn select_composition_with_restoration<'a, F: PartialEq, E>(
        self,
        preference: impl Into<MaterialFieldPreference<'a>>,
        ordinary: F,
        opacities: RasterOpacityDomains,
        trials: RasterPigmentTrials<'_>,
        restoration: Option<&ProgramRasterProposals>,
        mut prepare: impl FnMut(
            MaterialOpacityTrial<'_>,
            CompositionProposal<'_>,
        ) -> Result<RasterPreparation<F>, E>,
        mut draw: impl FnMut(&F, &Self) -> Result<Option<Self>, E>,
    ) -> Result<SwatchSelection<F>, E> {
        synchronous(self.select_composition_with_restoration_async(
            preference,
            ordinary,
            opacities,
            trials,
            restoration,
            async |trial, proposal| prepare(trial, proposal),
            async |frame, raster| draw(frame, raster),
        ))
    }

    /// Same selection for a renderer whose readback or preparation can suspend.
    #[allow(clippy::too_many_arguments)]
    pub async fn select_composition_with_restoration_async<'a, F: PartialEq, E>(
        self,
        preference: impl Into<MaterialFieldPreference<'a>>,
        ordinary: F,
        opacities: RasterOpacityDomains,
        trials: RasterPigmentTrials<'_>,
        restoration: Option<&ProgramRasterProposals>,
        mut prepare: impl AsyncFnMut(
            MaterialOpacityTrial<'_>,
            CompositionProposal<'_>,
        ) -> Result<RasterPreparation<F>, E>,
        mut draw: impl AsyncFnMut(&F, &Self) -> Result<Option<Self>, E>,
    ) -> Result<SwatchSelection<F>, E> {
        let preference = preference.into();
        let baseline = match preference.baseline(&self) {
            Ok(baseline) => baseline,
            Err(decision) => return Ok(SwatchSelection::new(decision, ordinary, self, None, None)),
        };
        let reference = match &baseline {
            Baseline::Field(reference) => Some(*reference),
            Baseline::Swatch(_) => None,
        };
        let mut compared = Compared::new(&baseline);
        let port_count = opacities.inputs().len();
        let mut ranks = Vec::new();
        let mut partial_restoration = false;
        if let Some((reference, plan)) = reference.zip(restoration) {
            // Both preparations serve the same requested visible field. The
            // original graph's preferred physical assignment has first choice.
            let mixed_budget = MixedRestoration::budget(&opacities, &trials);
            let mut mixed = MixedRestoration::default();
            for action in plan.restoration_attempts().take(2 + mixed_budget) {
                if matches!(action, RasterAction::TryMixed { .. }) && !mixed.complementary {
                    break;
                }
                let RasterPreparation::Ready(frame) =
                    prepare(opacities.requested(), CompositionProposal::Restore(action)).await?
                else {
                    continue;
                };
                if frame == ordinary {
                    continue;
                }
                let Some(candidate) = draw(&frame, &self).await? else {
                    continue;
                };
                if candidate.matches(reference) {
                    compared.unique = true;
                    compared.winner = Some(SwatchSelection::new(
                        SwatchDecision::Restored,
                        frame,
                        candidate,
                        None,
                        None,
                    ));
                    break;
                }
                if mixed_budget > 0 && plan.has_mixed_targets() {
                    mixed.observe(action, &candidate, reference);
                }
                let (decision, _) = baseline.compare(&self, &candidate);
                if decision == SwatchDecision::TowardReference {
                    partial_restoration = true;
                    ranks.resize(port_count, 0);
                    let trial = SwatchSelection::new(decision, frame, candidate, None, None);
                    compared.consider(trial, &ranks, false);
                }
            }
        }
        let restored_at_requested_material = compared
            .winner
            .as_ref()
            .is_some_and(|w| w.decision == SwatchDecision::Restored);
        let pigments = trials.palettes;
        let occurrences = trials.visible_occurrences;
        let original = match preference {
            MaterialFieldPreference::TowardReference(_) => trials.reference_pigments,
            _ => &[],
        };
        let nominees: Vec<_> = match &baseline {
            Baseline::Swatch(swatch) if !occurrences.is_empty() => swatch.successors().collect(),
            _ => Vec::new(),
        };
        let only_materials = pigments.is_empty() && nominees.is_empty() && original.is_empty();
        if !restored_at_requested_material && only_materials {
            let mut result = self
                .select_material_async(
                    Ok(baseline),
                    ordinary,
                    opacities,
                    partial_restoration.then_some(compared),
                    async |t| {
                        prepare(
                            t,
                            CompositionProposal::Pigments {
                                pins: &[],
                                visible: None,
                            },
                        )
                        .await
                    },
                    draw,
                )
                .await?;
            result.recognize_restoration(reference.filter(|_| restoration.is_some()));
            return Ok(result);
        }
        let rgb = baseline.rgb();
        let mut retained =
            SwatchSelection::new(SwatchDecision::NoAlternative, ordinary, self, rgb, rgb);
        let counts: Vec<_> = opacities
            .inputs()
            .iter()
            .map(|input| {
                if restored_at_requested_material {
                    1
                } else {
                    RasterOpacityDomains::count(input)
                }
            })
            .chain(pigments.iter().map(|(_, colors)| colors.len()))
            .chain(original.iter().map(|_| 2))
            .collect();
        // The ordinary direction also covers finite pigments and material-only
        // changes. With neither, its one frame has already been drawn.
        let ordinary_direction = usize::from(!counts.is_empty());
        let directions =
            ordinary_direction.saturating_add(occurrences.len().saturating_mul(nominees.len()));
        let total = counts
            .iter()
            .fold(directions, |n, &count| n.saturating_mul(count));
        if total > MAX_RASTER_OPACITY_TRIALS {
            retained.decision = SwatchDecision::ProposalLimit;
            return Ok(retained);
        }
        ranks.resize(counts.len(), 0);
        let mut pins = Vec::with_capacity(pigments.len());
        let mut improved = restored_at_requested_material;
        let mut refine_authored = false;
        for ordinal in 0..total {
            let mut tuple = ordinal;
            for (rank, &count) in ranks.iter_mut().zip(&counts) {
                *rank = tuple % count;
                tuple /= count;
            }
            let (ports, sources) = ranks.split_at(port_count);
            let (sources, restore) = sources.split_at(pigments.len());
            pins.clear();
            pins.extend(
                pigments
                    .iter()
                    .zip(sources)
                    .map(|((id, colors), &i)| (*id, colors[i])),
            );
            pins.extend(
                original
                    .iter()
                    .zip(restore)
                    .filter_map(|(&source, &rank)| (rank == 1).then_some(source)),
            );
            if pins.is_empty() && ports.is_empty() && !original.is_empty() {
                continue;
            }
            let visible = tuple.checked_sub(ordinary_direction).map(|index| {
                (
                    occurrences[index / nominees.len()],
                    nominees[index % nominees.len()],
                )
            });
            let authored_endpoint = !original.is_empty()
                && ports.iter().all(|&rank| rank == 0)
                && restore.iter().all(|&take| take == 1);
            let frame = match prepare(
                opacities.trial(ports),
                CompositionProposal::Pigments {
                    pins: &pins,
                    visible,
                },
            )
            .await?
            {
                RasterPreparation::Ready(frame) => frame,
                RasterPreparation::NotReady => {
                    refine_authored |= authored_endpoint;
                    continue;
                }
                RasterPreparation::SearchLimit => {
                    retained.decision = SwatchDecision::SearchLimit;
                    return Ok(retained);
                }
                RasterPreparation::ProposalLimit => {
                    retained.decision = SwatchDecision::ProposalLimit;
                    return Ok(retained);
                }
            };
            if frame == retained.frame
                || (restored_at_requested_material
                    && compared
                        .winner
                        .as_ref()
                        .is_some_and(|best| frame == best.frame))
            {
                continue;
            }
            let Some(image) = draw(&frame, &retained.image).await? else {
                retained
                    .decision
                    .observe_without_improvement(SwatchDecision::OutsideModel);
                continue;
            };
            if restored_at_requested_material {
                if reference.is_some_and(|goal| image.matches(goal)) {
                    compared.unique = false; // separate physical assignment, same exact field at the same rank
                }
                continue;
            }
            let (decision, selected_rgb) = baseline.compare(&retained.image, &image);
            if decision == SwatchDecision::Incomparable && authored_endpoint {
                refine_authored = true;
            }
            if !matches!(
                decision,
                SwatchDecision::Improved | SwatchDecision::TowardReference
            ) {
                retained.decision.observe_without_improvement(decision);
                continue;
            }
            improved = true;
            let trial = SwatchSelection::new(decision, frame, image, rgb, selected_rgb);
            compared.consider(trial, ports, true);
        }
        // A partial restoration must still compete with the first admissible
        // backtracking step the ordinary pigment search would have presented.
        if let Some(plan) = restoration.filter(|_| !improved && refine_authored) {
            ranks[..port_count].fill(0);
            // An inadmissible endpoint or a spill in its readback says nothing
            // about nearer pigments. Each still needs admission and a full draw.
            for shift in 1..u8::BITS {
                if !plan.source_step(original, shift, &mut pins) {
                    break;
                }
                let proposal = CompositionProposal::Pigments {
                    pins: &pins,
                    visible: None,
                };
                let frame = match prepare(opacities.requested(), proposal).await? {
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
                if let Some(image) = draw(&frame, &retained.image).await? {
                    let (decision, _) = baseline.compare(&retained.image, &image);
                    if decision == SwatchDecision::TowardReference {
                        improved = true;
                        let trial = SwatchSelection::new(decision, frame, image, rgb, None);
                        compared.consider(trial, &ranks[..port_count], true);
                        break;
                    }
                }
            }
        }
        let mut selected = if improved || partial_restoration {
            compared.finish(retained)
        } else {
            retained
        };
        selected.recognize_restoration(reference.filter(|_| restoration.is_some()));
        Ok(selected)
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
    fn measured_visible_proposals_are_selected_by_the_actual_whole_render()
    -> Result<(), &'static str> {
        let brown = [185, 122, 87];
        let blue = [0, 163, 232];
        let yellow = [254, 242, 0];
        for output in [blue, yellow, [0, 0, 0]] {
            let mut visits = Vec::new();
            let selection = image(brown).select_composition(
                CleanlinessPresentation::IsolatedSwatch,
                brown,
                Default::default(),
                RasterPigmentTrials {
                    visible_occurrences: &[41, 42],
                    ..Default::default()
                },
                |_, pins, visible| {
                    assert!(pins.is_empty());
                    let (use_id, nominal) = visible.ok_or("missing visible proposal")?;
                    visits.push((use_id, nominal.bytes()));
                    Ok(if nominal.bytes() == blue {
                        // Both applications lead to the same physical paint.
                        RasterPreparation::Ready(blue)
                    } else {
                        RasterPreparation::NotReady
                    })
                },
                |_, _| Ok::<_, &'static str>(Some(image(output))),
            )?;
            assert_eq!(visits.len(), 6);
            if output == blue || output == yellow {
                assert_eq!(selection.frame, blue);
                assert_eq!(selection.selected_rgb, Some(Srgb8::new(output)));
                assert_eq!(selection.decision, SwatchDecision::Improved);
            } else {
                assert_eq!(selection.frame, brown);
                assert_ne!(selection.decision, SwatchDecision::Improved);
            }
        }
        Ok(())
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
                RasterPigmentTrials {
                    palettes: &palette,
                    ..Default::default()
                },
                |_ports, pins, _| Ok(RasterPreparation::Ready(pins[0].1.bytes())),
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
                RasterPigmentTrials {
                    palettes: &palette,
                    ..Default::default()
                },
                |trial, pins, _| {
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
    #[test]
    fn suspended_preparations_and_renders_are_visited_once() -> Result<(), &'static str> {
        use std::cell::Cell;
        use std::task::{Context, Poll, Waker};

        async fn pause() {
            let mut first = true;
            std::future::poll_fn(|cx| {
                if std::mem::take(&mut first) {
                    cx.waker().wake_by_ref();
                    Poll::Pending
                } else {
                    Poll::Ready(())
                }
            })
            .await;
        }

        let brown = [185, 122, 87];
        let blue = [0, 163, 232];
        let yellow = [254, 242, 0];
        let palette = [(3, Arc::from([Srgb8::new(blue), Srgb8::new(yellow)]))];
        for pigments in [false, true] {
            let trials = || RasterPigmentTrials {
                palettes: if pigments { &palette } else { &[] },
                ..Default::default()
            };
            let domains = if pigments {
                RasterOpacityDomains::default()
            } else {
                RasterOpacityDomains::new(vec![OpacityInput::selected(
                    OpacityInputId::new(17),
                    0.0,
                    OpacityAlternativesV1::Unorm8 {
                        from: 0,
                        through: 255,
                    },
                )])
            };
            let source = |ports: MaterialOpacityTrial<'_>, pins: &[(u32, Srgb8)]| {
                if let Some(&(_, color)) = pins.first() {
                    color.bytes()
                } else if ports.ports().any(|(_, alpha)| alpha == 1.0) {
                    blue
                } else {
                    brown
                }
            };
            let preference = CleanlinessPresentation::IsolatedSwatch;
            let expected = image(brown).select_composition::<_, &'static str>(
                preference,
                brown,
                domains.clone(),
                trials(),
                |ports, pins, _| Ok(RasterPreparation::Ready(source(ports, pins))),
                |&frame, _| Ok(Some(image(frame))),
            )?;
            let visits = Cell::new(0);
            let run = || {
                image(brown).select_composition_async(
                    preference,
                    brown,
                    domains.clone(),
                    trials(),
                    async |ports, pins, _| {
                        visits.set(visits.get() + 1);
                        pause().await;
                        Ok(RasterPreparation::Ready(source(ports, pins)))
                    },
                    async |frame, _| {
                        visits.set(visits.get() + 1);
                        pause().await;
                        Ok::<_, &'static str>(Some(image(*frame)))
                    },
                )
            };
            let mut cx = Context::from_waker(Waker::noop());
            assert!(std::pin::pin!(run()).poll(&mut cx).is_pending());
            assert_eq!(visits.replace(0), 1); // Cancellation during preparation never calls draw.
            let mut future = std::pin::pin!(run());
            // Two distinct pigment renders, or 256 material preparations with one different render.
            let callbacks = if pigments { 4 } else { 257 };
            for invoked in 1..=callbacks {
                assert!(future.as_mut().poll(&mut cx).is_pending());
                assert_eq!(visits.get(), invoked);
            }
            let Poll::Ready(selected) = future.poll(&mut cx) else {
                return Err("selection replayed a trial");
            };
            let selected = selected?;
            assert_eq!(selected.decision, expected.decision);
            assert_eq!(selected.frame, expected.frame);
            assert_eq!(selected.image.rgba, expected.image.rgba);
        }
        Ok(())
    }
}
