//! Material choice from a registered observation or the author's complete reference field.
//! The renderer owns its drawing pipeline. Every proposed pigment assignment
//! must already satisfy the original program at the proposed material values.
use super::raster_reference::{
    MAX_RASTER_OPACITY_TRIALS, MaterialOpacityTrial, OpaqueRasterReference, RasterOpacityDomains,
    RasterPreparation,
};
use crate::Srgb8;
use std::cmp::Ordering;

mod pigment_choice;
mod swatch_proposals;
pub use pigment_choice::{CompositionProposal, RasterPigmentTrials};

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
}

impl CleanlinessPresentation {
    /// The observational model registered for this presentation.
    pub const fn model(self) -> Option<&'static str> {
        match self {
            Self::IsolatedSwatch => Some(ORDINAL_SWATCH_MODEL),
            Self::Scene => None,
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
    Swatch(&'static Swatch),
    Field(&'a OpaqueRasterReference),
}

impl<'a> MaterialFieldPreference<'a> {
    fn baseline(self, ordinary: &SwatchRaster) -> Result<Baseline<'a>, SwatchDecision> {
        match self {
            Self::Presentation(CleanlinessPresentation::Scene) => Err(SwatchDecision::OutsideModel),
            Self::Presentation(CleanlinessPresentation::IsolatedSwatch) => ordinary
                .measured_swatch()
                .map(Baseline::Swatch)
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
            Self::Swatch(swatch) => Some(Srgb8::new(swatch.rgb)),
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
            Self::Swatch(baseline) => {
                let Some(sample) = trial.measured_swatch() else {
                    return (OutsideModel, None);
                };
                let decision = if sample.rgb == baseline.rgb {
                    Identical
                } else if sample.dominates(baseline) {
                    Improved
                } else if baseline.dominates(sample) {
                    OrdinaryPreferred
                } else {
                    Incomparable
                };
                (decision, Some(Srgb8::new(sample.rgb)))
            }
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
                MaterialFieldPreference::Presentation(CleanlinessPresentation::Scene) => false,
                MaterialFieldPreference::Presentation(CleanlinessPresentation::IsolatedSwatch) => {
                    Swatch::from_rgb(Srgb8::new([r, g, b])).is_some()
                }
                MaterialFieldPreference::TowardReference(_) => true,
            }
    }

    fn matches(&self, reference: &OpaqueRasterReference) -> bool {
        reference.matches(self.width, self.height, &self.rgba)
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

    fn measured_swatch(&self) -> Option<&'static Swatch> {
        let mut pixels = self.rgba.chunks_exact(4);
        let [r, g, b, 255] = pixels.next()? else {
            return None;
        };
        let sample = Swatch::from_rgb(Srgb8::new([*r, *g, *b]))?;
        pixels
            .all(|pixel| pixel == [*r, *g, *b, 255])
            .then_some(sample)
    }
}

/// Outcome of comparing admissible material assignments to the ordinary field.
/// An improvement or a movement toward the author's target is a preview, not a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwatchDecision {
    /// A different measured swatch strictly dominates the ordinary distribution.
    Improved,
    /// Strict non-overshooting progress toward the authored render, not an empirical judgement.
    TowardReference,
    /// A newly selected complete opaque image exactly matches the registered reference.
    Restored,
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
    /// Several improving physical assignments lack a unique common preference.
    AmbiguousComposition,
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
            Self::TowardReference => "toward-reference",
            Self::Restored => "restored",
            Self::AtReference => "at-reference",
            Self::OrdinaryPreferred => "ordinary-preferred",
            Self::Identical => "identical",
            Self::Incomparable => "incomparable",
            Self::OutsideModel => "outside-model",
            Self::NoAlternative => "no-alternative",
            Self::AmbiguousMaterial => "ambiguous-material",
            Self::AmbiguousComposition => "ambiguous-composition",
            Self::SearchLimit => "search-limit",
            Self::ProposalLimit => "proposal-limit",
        }
    }

    fn observe_without_improvement(&mut self, trial: Self) {
        use SwatchDecision::*;
        if trial == OutsideModel
            || (trial == Incomparable && *self != OutsideModel)
            || (trial == OrdinaryPreferred && matches!(*self, NoAlternative | Identical))
            || *self == NoAlternative
        {
            *self = trial;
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

impl<F> SwatchSelection<F> {
    fn new(
        decision: SwatchDecision,
        frame: F,
        image: SwatchRaster,
        ordinary_rgb: Option<Srgb8>,
        selected_rgb: Option<Srgb8>,
    ) -> Self {
        Self {
            decision,
            frame,
            image,
            ordinary_rgb,
            selected_rgb,
        }
    }

    fn recognize_restoration(&mut self, reference: Option<&OpaqueRasterReference>) {
        if self.decision == SwatchDecision::TowardReference
            && reference.is_some_and(|goal| self.image.matches(goal))
        {
            self.decision = SwatchDecision::Restored;
        }
    }

    /// Whole-field identity under the same viewing conditions. The selected
    /// image is the actual readback, including any fallback to the ordinary frame.
    pub fn field_relation(
        &self,
        reference: &OpaqueRasterReference,
        same_viewing_context: bool,
    ) -> super::raster_reference::RasterFieldRelation {
        reference.field_relation(
            self.image.width,
            self.image.height,
            &self.image.rgba,
            same_viewing_context,
        )
    }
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

// These callers supply only synchronous preparation and readback. Polling once
// keeps their existing stack-only path while sharing the asynchronous selector.
fn synchronous<T>(future: impl Future<Output = T>) -> T {
    use std::task::{Context, Poll, Waker};
    let Poll::Ready(result) = std::pin::pin!(future).poll(&mut Context::from_waker(Waker::noop()))
    else {
        unreachable!("synchronous material callbacks cannot suspend");
    };
    result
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
        let baseline = preference.into().baseline(&self);
        synchronous(self.select_material_async(
            baseline,
            ordinary,
            domains,
            None,
            async |trial| prepare(trial),
            async |frame, raster| draw(frame, raster),
        ))
    }

    async fn select_material_async<'a, F: PartialEq, E>(
        self,
        baseline: Result<Baseline<'a>, SwatchDecision>,
        ordinary: F,
        domains: RasterOpacityDomains,
        mut compared: Option<pigment_choice::Compared<'a, F>>,
        mut prepare: impl AsyncFnMut(MaterialOpacityTrial<'_>) -> Result<RasterPreparation<F>, E>,
        mut draw: impl AsyncFnMut(&F, &Self) -> Result<Option<Self>, E>,
    ) -> Result<SwatchSelection<F>, E> {
        use SwatchDecision::*;
        let rgb = baseline.as_ref().ok().and_then(Baseline::rgb);
        let mut retained = SwatchSelection::new(
            baseline.as_ref().err().copied().unwrap_or(NoAlternative),
            ordinary,
            self,
            rgb,
            rgb,
        );
        let Ok(baseline) = baseline else {
            return Ok(retained);
        };
        let finish =
            |ordinary, selected: Option<_>, compared: Option<pigment_choice::Compared<'a, F>>| {
                match compared {
                    Some(fields) => fields.finish(ordinary),
                    None => selected.unwrap_or(ordinary),
                }
            };
        if domains.inputs().is_empty() {
            return Ok(finish(retained, None, compared));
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
        let mut best_ranks: Option<Vec<usize>> = None;
        let mut selected = None;
        for ordinal in 0..total.min(limit) {
            let mut tuple = ordinal;
            for (rank, &n) in ranks.iter_mut().zip(&counts) {
                *rank = tuple % n;
                tuple /= n;
            }
            // A later material that spends at least as much on every authored
            // port cannot displace an established improvement.
            if best_ranks
                .as_ref()
                .is_some_and(|best| best.iter().zip(&ranks).all(|(a, b)| a <= b))
            {
                continue;
            }
            let frame = match prepare(domains.trial(&ranks)).await? {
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
            let Some(image) = draw(&frame, &retained.image).await? else {
                retained.decision = OutsideModel;
                continue;
            };
            let (decision, trial_rgb) = baseline.compare(&retained.image, &image);
            if matches!(decision, Improved | TowardReference) {
                let selection = SwatchSelection::new(decision, frame, image, rgb, trial_rgb);
                if let Some(fields) = compared.as_mut() {
                    fields.consider(selection, &ranks, true);
                } else {
                    selected = Some(selection);
                }
                if best_ranks.is_some() {
                    // The two minima trade ranks. The ordinary material choice
                    // stops here; a previously observed rank-zero field can still win.
                    retained.decision = AmbiguousMaterial;
                    return Ok(finish(retained, None, compared));
                }
                if ranks[..ranks.len() - 1].iter().all(|&rank| rank == 0) {
                    return Ok(finish(retained, selected, compared));
                }
                best_ranks = Some(ranks.clone());
            } else {
                retained.decision.observe_without_improvement(decision);
            }
        }
        if total > limit {
            retained.decision = ProposalLimit;
            return Ok(retained);
        }
        Ok(finish(retained, selected, compared))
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
