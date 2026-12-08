//! Material choice from a registered observation or the author's complete reference field.
//! The renderer owns its drawing pipeline. Every proposed pigment assignment
//! must already satisfy the original program at the proposed material values.
use super::gray_swatch::GraySwatch;
use super::raster_reference::{
    MAX_RASTER_OPACITY_TRIALS, MaterialOpacityTrial, OpaqueRasterReference, RasterOpacityDomains,
    RasterPreparation,
};
use crate::Srgb8;
use std::cmp::Ordering;

/// Identifies the measured quantity, stimulus set and interpretation of the published bounds.
pub const ORDINAL_SWATCH_MODEL: &str = "skilters-2023-ordinal-srgb8-v1";

/// What the host presents to an observer. Uniform pixels in a larger scene
/// do not establish the presentation used for the isolated colour question.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CleanlinessPresentation {
    /// Complete scene without a registered isolated stimulus.
    #[default]
    Scene,
    /// An individually presented nominal sRGB swatch from the measured catalogue.
    IsolatedSwatch,
    /// Advisory transfer to a separately shown solid patch on a fixed medium-gray surround.
    /// The renderer returns only the complete patch, not the surround or a crop of a scene.
    GraySurroundSwatch,
}

impl CleanlinessPresentation {
    /// The observational or advisory model registered for this presentation.
    pub const fn model(self) -> Option<&'static str> {
        match self {
            Self::IsolatedSwatch => Some(ORDINAL_SWATCH_MODEL),
            Self::GraySurroundSwatch => Some("sato-gray-swatch-direction-v1"),
            Self::Scene => None,
        }
    }

    fn stimulus(self, rgb: Srgb8) -> Option<Stimulus> {
        match self {
            Self::Scene => None,
            Self::IsolatedSwatch => Swatch::from_rgb(rgb).map(Stimulus::Measured),
            Self::GraySurroundSwatch => GraySwatch::new(rgb).map(Stimulus::Advisory),
        }
    }
}

/// An empirical comparison and fidelity to an authored field are different objectives.
#[derive(Clone, Copy)]
pub enum MaterialFieldPreference<'a> {
    /// Require evidence applicable to the given presentation.
    Presentation(CleanlinessPresentation),
    /// Compare each final channel at the same registered pixel to the author's render.
    TowardReference(&'a OpaqueRasterReference),
}

impl<'a> From<CleanlinessPresentation> for MaterialFieldPreference<'a> {
    fn from(presentation: CleanlinessPresentation) -> Self {
        Self::Presentation(presentation)
    }
}

enum Baseline<'a> {
    Swatch(CleanlinessPresentation, Srgb8, Stimulus),
    Field(&'a OpaqueRasterReference),
}

impl<'a> MaterialFieldPreference<'a> {
    fn baseline(self, ordinary: &SwatchRaster) -> Result<Baseline<'a>, SwatchDecision> {
        match self {
            Self::Presentation(p) => ordinary
                .stimulus(p)
                .map(|(rgb, sample)| Baseline::Swatch(p, rgb, sample))
                .ok_or(SwatchDecision::OutsideModel),
            Self::TowardReference(reference) => {
                match reference.same_field(ordinary.width, ordinary.height, &ordinary.rgba) {
                    None => Err(SwatchDecision::OutsideModel),
                    Some(true) => Err(SwatchDecision::AtReference),
                    Some(false) => Ok(Baseline::Field(reference)),
                }
            }
        }
    }
}

impl Baseline<'_> {
    fn rgb(&self) -> Option<Srgb8> {
        match self {
            Self::Swatch(_, rgb, _) => Some(*rgb),
            Self::Field(_) => None,
        }
    }

    fn compare(
        &self,
        ordinary: &SwatchRaster,
        trial: &SwatchRaster,
    ) -> (SwatchDecision, Option<Srgb8>) {
        use SwatchDecision::*;
        if (trial.width, trial.height) != (ordinary.width, ordinary.height) {
            return (OutsideModel, None);
        }
        match self {
            Self::Swatch(p, original, baseline) => match trial.stimulus(*p) {
                Some((rgb, _)) if rgb == *original => (Identical, Some(rgb)),
                Some((rgb, sample)) => (baseline.compare(&sample), Some(rgb)),
                None => (OutsideModel, None),
            },
            Self::Field(reference) => (
                registered_direction(reference.rgba(), &ordinary.rgba, &trial.rgba),
                None,
            ),
        }
    }
}

// The same non-overshooting channel order holds under any strictly increasing
// transfer function. No distance, perceptual scale, mask or area weight is needed.
fn registered_direction(reference: &[u8], ordinary: &[u8], trial: &[u8]) -> SwatchDecision {
    use SwatchDecision::*;
    let (mut toward, mut away) = (true, true);
    for ((goal, before), after) in reference
        .chunks_exact(4)
        .zip(ordinary.chunks_exact(4))
        .zip(trial.chunks_exact(4))
    {
        if after[3] != 255 {
            return OutsideModel;
        }
        for c in 0..3 {
            let (r, b, a) = (goal[c], before[c], after[c]);
            toward &= (b.min(r)..=b.max(r)).contains(&a);
            away &= (a.min(r)..=a.max(r)).contains(&b);
        }
    }
    match (toward, away) {
        (true, true) => Identical,
        (true, false) => TowardReference,
        (false, true) => OrdinaryPreferred,
        (false, false) => Incomparable,
    }
}

enum Stimulus {
    Measured(&'static Swatch),
    Advisory(GraySwatch),
}

impl Stimulus {
    fn compare(&self, trial: &Self) -> SwatchDecision {
        use SwatchDecision::*;
        match (self, trial) {
            (Self::Measured(a), Self::Measured(b)) if b.dominates(a) => Improved,
            (Self::Measured(a), Self::Measured(b)) if a.dominates(b) => OrdinaryPreferred,
            (Self::Advisory(a), Self::Advisory(b)) if !a.comparable(b) => OutsideModel,
            (Self::Advisory(a), Self::Advisory(b)) if b.improves(a) => Suggested,
            (Self::Advisory(a), Self::Advisory(b)) if a.improves(b) => OrdinaryPreferred,
            _ => Incomparable,
        }
    }
}

struct Swatch {
    rgb: [u8; 3],
    lower: [(u16, u16); 4],
    upper: [(u16, u16); 4],
}

#[path = "ordinal_swatch_data.rs"]
mod data;

impl Swatch {
    fn from_rgb(rgb: Srgb8) -> Option<&'static Self> {
        data::SWATCHES.iter().find(|item| item.rgb == rgb.bytes())
    }

    fn dominates(&self, other: &Self) -> bool {
        // Each denominator is a positive sample size <=304. Cross-products
        // fit exactly in u32 even for the full u16 representation.
        let mut strict = false;
        for ((a, b), (c, d)) in self.lower.into_iter().zip(other.upper) {
            match (u32::from(a) * u32::from(d)).cmp(&(u32::from(c) * u32::from(b))) {
                Ordering::Less => return false,
                Ordering::Greater => strict = true,
                Ordering::Equal => {}
            }
        }
        strict
    }
}

/// Owned, complete, row-major sRGB RGBA8 renderer readback.
pub struct SwatchRaster {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl SwatchRaster {
    /// Reject a malformed buffer. Transparent or nonuniform images are valid
    /// readbacks outside the measured swatch domain.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        (Self::byte_len(width, height)? == rgba.len()).then_some(Self {
            width,
            height,
            rgba,
        })
    }

    /// Required size of a nonempty RGBA8 image on this platform.
    pub fn byte_len(width: u32, height: u32) -> Option<usize> {
        let pixels = (width as usize).checked_mul(height as usize)?;
        (pixels != 0).then_some(pixels)?.checked_mul(4)
    }

    /// Single-pixel preflight for the original measured-catalogue mode.
    pub fn admits_trial_pixel(&self, width: u32, height: u32, rgba: [u8; 4]) -> bool {
        self.admits_trial_pixel_for(CleanlinessPresentation::IsolatedSwatch, width, height, rgba)
    }

    /// A disqualifying pixel or extent rules out a trial. A matching pixel
    /// still requires verification of the entire readback.
    pub fn admits_trial_pixel_for<'a>(
        &self,
        preference: impl Into<MaterialFieldPreference<'a>>,
        width: u32,
        height: u32,
        [r, g, b, a]: [u8; 4],
    ) -> bool {
        self.width == width
            && self.height == height
            && a == 255
            && match preference.into() {
                MaterialFieldPreference::Presentation(p) => {
                    p.stimulus(Srgb8::new([r, g, b])).is_some()
                }
                MaterialFieldPreference::TowardReference(_) => true,
            }
    }

    /// Width of the selected complete image.
    pub fn width(&self) -> u32 {
        self.width
    }
    /// Height of the selected complete image.
    pub fn height(&self) -> u32 {
        self.height
    }
    /// Exact renderer bytes that supported this decision.
    pub fn into_rgba(self) -> Vec<u8> {
        self.rgba
    }

    /// Keep a complete opaque render as a target, never a predicted clean score.
    pub fn into_reference(self) -> Option<OpaqueRasterReference> {
        OpaqueRasterReference::capture(self.width, self.height, self.rgba).ok()
    }

    fn stimulus(&self, presentation: CleanlinessPresentation) -> Option<(Srgb8, Stimulus)> {
        let mut pixels = self.rgba.chunks_exact(4);
        let [r, g, b, 255] = pixels.next()? else {
            return None;
        };
        let rgb = Srgb8::new([*r, *g, *b]);
        let sample = presentation.stimulus(rgb)?;
        pixels
            .all(|pixel| pixel == [*r, *g, *b, 255])
            .then_some((rgb, sample))
    }
}

/// Outcome of comparing admissible material assignments to the ordinary field.
/// An improvement or a movement toward the author's target is a preview, not a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwatchDecision {
    /// A different measured swatch strictly dominates the ordinary distribution.
    Improved,
    /// The model predicts a better patch. The author can preview or ignore it.
    Suggested,
    /// Strict non-overshooting progress toward the authored render, not an empirical judgement.
    TowardReference,
    /// The ordinary image already equals the registered target.
    AtReference,
    /// The model favors NoMove over the comparable changes.
    OrdinaryPreferred,
    /// Distinct physical inputs reproduced the same supported field.
    Identical,
    /// The supported fields are unordered under the selected preference.
    Incomparable,
    /// An image, extent or pair lay outside the observation domain.
    OutsideModel,
    /// The graph supplied no ready material alternative.
    NoAlternative,
    /// Improving assignments make competing concessions on different ports.
    AmbiguousMaterial,
    /// A material assignment could not be resolved inside the V3 search budget.
    SearchLimit,
    /// The physical proposal budget or declaration bound was reached.
    ProposalLimit,
}

impl SwatchDecision {
    /// Stable spelling for public adapters.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Improved => "improved",
            Self::Suggested => "suggested",
            Self::TowardReference => "toward-reference",
            Self::AtReference => "at-reference",
            Self::OrdinaryPreferred => "ordinary-preferred",
            Self::Identical => "identical",
            Self::Incomparable => "incomparable",
            Self::OutsideModel => "outside-model",
            Self::NoAlternative => "no-alternative",
            Self::AmbiguousMaterial => "ambiguous-material",
            Self::SearchLimit => "search-limit",
            Self::ProposalLimit => "proposal-limit",
        }
    }
}

/// A verified assignment together with exactly the readback used to select it.
pub struct SwatchSelection<F> {
    /// Reason for retaining or replacing the ordinary assignment.
    pub decision: SwatchDecision,
    /// The physical input to the selected draw.
    pub frame: F,
    /// The complete field produced from that input.
    pub image: SwatchRaster,
    /// Observed RGB of the ordinary readback, when in scope.
    pub ordinary_rgb: Option<Srgb8>,
    /// Observed RGB of the selected readback, when in scope.
    pub selected_rgb: Option<Srgb8>,
}

/// Compare ready alternatives with NoMove under one declared field preference.
/// The renderer supplies every pixel under the same registration.
/// Among improving assignments one must achieve the best available authored
/// rank on each material port. Conflicting ranks keep the ordinary frame.
pub fn prefer_cleaner<'a, F: PartialEq, E>(
    preference: impl Into<MaterialFieldPreference<'a>>,
    ordinary: F,
    domains: RasterOpacityDomains,
    prepare: impl FnMut(MaterialOpacityTrial<'_>) -> Result<RasterPreparation<F>, E>,
    mut draw: impl FnMut(&F) -> Result<SwatchRaster, E>,
) -> Result<SwatchSelection<F>, E> {
    draw(&ordinary)?.select_material(preference, ordinary, domains, prepare, |frame, _| {
        draw(frame).map(Some)
    })
}

impl SwatchRaster {
    /// Select a material against this complete ordinary image. The trial renderer may
    /// return None when an actual pixel or extent excludes the field from the model.
    /// Positive decisions always require the owned, complete trial readback.
    pub fn select_material<'a, F: PartialEq, E>(
        self,
        preference: impl Into<MaterialFieldPreference<'a>>,
        ordinary: F,
        domains: RasterOpacityDomains,
        mut prepare: impl FnMut(MaterialOpacityTrial<'_>) -> Result<RasterPreparation<F>, E>,
        mut draw: impl FnMut(&F, &Self) -> Result<Option<Self>, E>,
    ) -> Result<SwatchSelection<F>, E> {
        use SwatchDecision::*;
        let baseline = preference.into().baseline(&self);
        let rgb = baseline.as_ref().ok().and_then(Baseline::rgb);
        let mut retained = SwatchSelection {
            decision: baseline.as_ref().err().copied().unwrap_or(NoAlternative),
            frame: ordinary,
            image: self,
            ordinary_rgb: rgb,
            selected_rgb: rgb,
        };
        let Ok(baseline) = baseline else {
            return Ok(retained);
        };
        if domains.inputs().is_empty() {
            return Ok(retained);
        }
        let counts: Vec<_> = domains
            .inputs()
            .iter()
            .map(RasterOpacityDomains::count)
            .collect();
        let total = counts
            .iter()
            .fold(1usize, |total, &n| total.saturating_mul(n));
        // One UNORM8 port has at most 256 physical values. For coupled material
        // choices preserve the existing raster preparation bound.
        let limit = if counts.len() == 1 {
            usize::from(u8::MAX) + 1
        } else {
            MAX_RASTER_OPACITY_TRIALS
        };
        let mut ranks = vec![0; counts.len()];
        let mut improved: Option<(Vec<usize>, SwatchSelection<F>)> = None;
        for ordinal in 0..total.min(limit) {
            let mut tuple = ordinal;
            for (rank, &n) in ranks.iter_mut().zip(&counts) {
                *rank = tuple % n;
                tuple /= n;
            }
            // A later material that spends at least as much on every authored
            // port cannot displace an established improvement.
            if improved
                .as_ref()
                .is_some_and(|(best, _)| best.iter().zip(&ranks).all(|(a, b)| a <= b))
            {
                continue;
            }
            let frame = match prepare(domains.trial(&ranks))? {
                RasterPreparation::Ready(frame) => frame,
                RasterPreparation::NotReady => continue,
                RasterPreparation::SearchLimit => {
                    retained.decision = SearchLimit;
                    return Ok(retained);
                }
                RasterPreparation::ProposalLimit => {
                    retained.decision = ProposalLimit;
                    return Ok(retained);
                }
            };
            if frame == retained.frame {
                continue;
            }
            let Some(image) = draw(&frame, &retained.image)? else {
                retained.decision = OutsideModel;
                continue;
            };
            let (decision, trial_rgb) = baseline.compare(&retained.image, &image);
            if matches!(decision, Improved | Suggested | TowardReference) {
                if improved.is_some() {
                    // The componentwise minimum of these two tuples occurs before
                    // the first improvement in the original mixed-radix order.
                    retained.decision = AmbiguousMaterial;
                    return Ok(retained);
                }
                let selection = SwatchSelection {
                    decision,
                    frame,
                    image,
                    ordinary_rgb: rgb,
                    selected_rgb: trial_rgb,
                };
                if ranks[..ranks.len() - 1].iter().all(|&rank| rank == 0) {
                    return Ok(selection);
                }
                improved = Some((ranks.clone(), selection));
            } else if decision == OutsideModel
                || (decision == Incomparable && retained.decision != OutsideModel)
                || (decision == OrdinaryPreferred
                    && matches!(retained.decision, NoAlternative | Identical))
                || retained.decision == NoAlternative
            {
                retained.decision = decision;
            }
        }
        if total > limit {
            retained.decision = ProposalLimit;
            return Ok(retained);
        }
        Ok(improved.map_or(retained, |(_, selection)| selection))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::OpacityInputId;
    use crate::program_session::{OpacityAlternativesV1, OpacityInput};

    fn swatch(i: usize) -> SwatchRaster {
        let [r, g, b] = data::SWATCHES[i].rgb;
        SwatchRaster::new(2, 1, vec![r, g, b, 255, r, g, b, 255]).expect("two complete pixels")
    }

    #[test]
    fn registered_order_preserves_every_channel_in_place_and_excludes_partial_images()
    -> Result<(), &'static str> {
        use SwatchDecision::*;
        // An overshoot can reduce even the maximum and sum of absolute errors.
        // The order uses neither, and will not spend a matched accent on a larger region.
        let original = [[40, 90, 20, 255], [180, 130, 80, 255]];
        let goal = [[100, 20, 50, 255], [70, 180, 80, 255]];
        let middle = [[80, 60, 30, 255], [140, 150, 80, 255]];
        let image = |pixels: [[u8; 4]; 2]| {
            SwatchRaster::new(2, 1, pixels.concat()).ok_or("expected two RGBA pixels")
        };
        let reference = image(goal)?
            .into_reference()
            .ok_or("expected an opaque reference")?;
        let policy = MaterialFieldPreference::TowardReference(&reference);
        let ordinary = image(original)?;
        let baseline = policy
            .baseline(&ordinary)
            .map_err(|decision| decision.as_str())?;
        for (pixels, expected) in [
            (middle, TowardReference),
            (goal, TowardReference),
            (original, Identical),
            ([[101, 60, 30, 255], middle[1]], Incomparable),
            ([middle[0], [140, 150, 81, 255]], Incomparable),
            ([[30, 92, 18, 255], original[1]], OrdinaryPreferred),
            ([middle[1], middle[0]], Incomparable),
            ([middle[0], [140, 150, 80, 254]], OutsideModel),
        ] {
            assert_eq!(
                baseline.compare(&ordinary, &image(pixels)?),
                (expected, None)
            );
        }
        let reshaped =
            SwatchRaster::new(1, 2, middle.concat()).ok_or("expected two stacked pixels")?;
        assert_eq!(baseline.compare(&ordinary, &reshaped), (OutsideModel, None));
        assert!(matches!(policy.baseline(&reshaped), Err(OutsideModel)));
        assert!(matches!(policy.baseline(&image(goal)?), Err(AtReference)));
        assert!(image([[0; 4], goal[1]])?.into_reference().is_none());
        assert!(matches!(
            policy.baseline(&image([original[0], [1; 4]])?),
            Err(OutsideModel)
        ));
        Ok(())
    }

    #[test]
    fn dominance_requires_all_cut_points_and_one_strict_improvement() {
        let a = Swatch {
            rgb: [0; 3],
            lower: [(1, 4), (1, 2), (6, 8), (1, 1)],
            upper: [(1, 4), (1, 2), (6, 8), (1, 1)],
        };
        let b = Swatch {
            rgb: [1; 3],
            lower: [(0, 1), (2, 4), (3, 4), (1, 1)],
            upper: [(0, 1), (2, 4), (3, 4), (1, 1)],
        };
        assert!(a.dominates(&b));
        assert!(!b.dominates(&a));
        assert!(!a.dominates(&a));
        let c = Swatch {
            upper: [(0, 1), (1, 2), (7, 8), (1, 1)],
            ..b
        };
        assert!(!a.dominates(&c));
        let mut pairs = Vec::new();
        for clean in &data::SWATCHES {
            for dirty in &data::SWATCHES {
                if clean.dominates(dirty) {
                    pairs.push((clean.rgb, dirty.rgb));
                }
            }
        }
        pairs.sort_unstable();
        assert_eq!(
            pairs,
            [[0, 163, 232], [254, 242, 0], [255; 3]].map(|rgb| (rgb, [185, 122, 87]))
        );
    }

    #[test]
    fn advisory_comparison_needs_ready_opaque_complete_patches_and_can_keep_no_move()
    -> Result<(), &'static str> {
        const ORDINARY: [u8; 4] = [0x46, 0x6a, 0x90, 255];
        const BETTER: [u8; 4] = [0x39, 0x8e, 0xd9, 255];
        const OTHER_DIRECTION: [u8; 4] = [0x31, 0x89, 0x9d, 255];
        const LARGER_L_ONLY: [u8; 4] = [0x77, 0x9d, 0xc5, 255];
        // Same preferred opacity for all comparisons: the signal is the
        // resulting visible raster, not the source pigment or direction of alpha.
        for (before, after, expected, render_trial) in [
            (ORDINARY, [BETTER; 2], SwatchDecision::Suggested, true),
            (
                BETTER,
                [ORDINARY; 2],
                SwatchDecision::OrdinaryPreferred,
                true,
            ),
            (ORDINARY, [ORDINARY; 2], SwatchDecision::Identical, true),
            (
                ORDINARY,
                [OTHER_DIRECTION; 2],
                SwatchDecision::OutsideModel,
                true,
            ),
            (
                ORDINARY,
                [LARGER_L_ONLY; 2],
                SwatchDecision::Incomparable,
                true,
            ),
            (
                ORDINARY,
                [BETTER, ORDINARY],
                SwatchDecision::OutsideModel,
                true,
            ),
            (
                ORDINARY,
                [BETTER, [0x39, 0x8e, 0xd9, 254]],
                SwatchDecision::OutsideModel,
                true,
            ),
            (ORDINARY, [BETTER; 2], SwatchDecision::NoAlternative, false),
        ] {
            let mut drawn = Vec::new();
            let domains = RasterOpacityDomains::new(vec![OpacityInput::selected(
                OpacityInputId::new(0),
                0.,
                OpacityAlternativesV1::Unorm8 {
                    from: 0,
                    through: 1,
                },
            )]);
            let chosen = prefer_cleaner(
                CleanlinessPresentation::GraySurroundSwatch,
                false,
                domains,
                |trial| {
                    let change = trial.ports().any(|(_, v)| v > 0.);
                    Ok(if change && !render_trial {
                        RasterPreparation::NotReady
                    } else {
                        RasterPreparation::Ready(change)
                    })
                },
                |&change| {
                    drawn.push(change);
                    let pixels = if change { after } else { [before; 2] };
                    SwatchRaster::new(2, 1, pixels.concat()).ok_or("expected two RGBA pixels")
                },
            )?;
            assert_eq!(chosen.decision, expected, "{before:?} -> {after:?}");
            let suggested = expected == SwatchDecision::Suggested;
            assert_eq!(chosen.frame, suggested);
            assert_eq!(
                chosen.image.into_rgba(),
                if suggested { after } else { [before; 2] }.concat()
            );
            assert_eq!(
                drawn.as_slice(),
                if render_trial {
                    &[false, true][..]
                } else {
                    &[false]
                }
            );
        }
        Ok(())
    }

    #[test]
    fn partial_material_search_retains_the_ordinary_field() {
        let brown = data::SWATCHES
            .iter()
            .position(|s| s.rgb == [185, 122, 87])
            .expect("published brown");
        let blue = data::SWATCHES
            .iter()
            .position(|s| s.rgb == [0, 163, 232])
            .expect("published blue");
        // Two eight-value ports. [1, 0] improves the field, but [0, 7] may
        // also improve it by spending only on the other port.
        for (unknown, decision) in [
            (None, SwatchDecision::ProposalLimit),
            (Some((0, 0)), SwatchDecision::SearchLimit),
            (Some((0, 1)), SwatchDecision::SearchLimit),
        ] {
            let domains = RasterOpacityDomains::new(
                (0..2)
                    .map(|port| {
                        OpacityInput::selected(
                            OpacityInputId::new(port),
                            0.,
                            OpacityAlternativesV1::Unorm8 {
                                from: 0,
                                through: 7,
                            },
                        )
                    })
                    .collect(),
            );
            let selected = prefer_cleaner(
                CleanlinessPresentation::IsolatedSwatch,
                (0u8, 0u8),
                domains,
                |trial| {
                    let mut ranks = trial.ports().map(|(_, value)| (value * 255.).round() as u8);
                    let tuple = (
                        ranks.next().expect("first port"),
                        ranks.next().expect("second port"),
                    );
                    Ok::<_, ()>(if unknown == Some(tuple) {
                        RasterPreparation::SearchLimit
                    } else {
                        RasterPreparation::Ready(tuple)
                    })
                },
                |&tuple| {
                    Ok(swatch(if tuple == (1, 0) || tuple == (0, 7) {
                        blue
                    } else {
                        brown
                    }))
                },
            )
            .expect("infallible renderer");
            assert_eq!(selected.decision, decision);
            assert_eq!(selected.frame, (0, 0));
            assert_eq!(selected.image.rgba, swatch(brown).rgba);
        }
    }

    #[test]
    fn material_ports_select_a_jointly_preferred_improvement_or_retain_the_ordinary_frame() {
        let brown = data::SWATCHES
            .iter()
            .position(|s| s.rgb == [185, 122, 87])
            .expect("published nominal");
        let blue = data::SWATCHES
            .iter()
            .position(|s| s.rgb == [0, 163, 232])
            .expect("published nominal");
        // Every subset of the eight physical assignments. The independent
        // oracle takes coordinatewise material minima over the improving set.
        for successes in (0u16..256).step_by(2) {
            let inputs = RasterOpacityDomains::new(
                (0..3)
                    .map(|port| {
                        OpacityInput::selected(
                            OpacityInputId::new(port),
                            0.,
                            OpacityAlternativesV1::Unorm8 {
                                from: 0,
                                through: 1,
                            },
                        )
                    })
                    .collect(),
            );
            let selected = prefer_cleaner(
                CleanlinessPresentation::IsolatedSwatch,
                0u8,
                inputs,
                |trial| {
                    let key = trial
                        .ports()
                        .fold(0, |k, (port, value)| k | (u8::from(value != 0.) << port));
                    Ok::<_, ()>(RasterPreparation::Ready(key))
                },
                |&frame| {
                    Ok(swatch(if successes & (1 << frame) != 0 {
                        blue
                    } else {
                        brown
                    }))
                },
            )
            .expect("infallible renderer");
            let best = (0..8u8)
                .filter(|i| successes & (1 << i) != 0)
                .reduce(|a, b| a & b);
            if let Some(key) = best.filter(|i| successes & (1 << i) != 0) {
                assert_eq!(
                    (selected.frame, selected.decision),
                    (key, SwatchDecision::Improved)
                );
                assert_eq!(selected.image.rgba, swatch(blue).rgba);
            } else {
                let decision = if best.is_some() {
                    SwatchDecision::AmbiguousMaterial
                } else {
                    SwatchDecision::Identical
                };
                assert_eq!((selected.frame, selected.decision), (0, decision));
                assert_eq!(selected.image.rgba, swatch(brown).rgba);
            }
        }
    }
}
