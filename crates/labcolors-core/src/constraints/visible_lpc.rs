//! Range of perceived contrast between a visible paint and its actual backdrop.
//!
//! WCAG ratios only set a floor. A range also says how quiet a caption or a
//! divider should be. The curve in `lpc` reads display luminance and knows which
//! side is lighter, so one range describes the same strength on light and dark.

use core::convert::Infallible;

use crate::Srgb8;
use crate::color_intent::reference_transport::luminance;
use crate::constraints::{
    Evaluator, HardClassifier, HardDecision, ProgramConstraintContentV1,
    ProgramPointEvaluatorContentV1, ProgramPointTargetV1, private,
};

/// Inclusive range of |LPC|. Polarity is not part of the declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VisibleLpcBoundsV1 {
    minimum_bits: u64,
    maximum_bits: u64,
}

impl VisibleLpcBoundsV1 {
    /// White on black reaches just under 108.
    pub(crate) const MAXIMUM: f64 = 108.0;

    pub(crate) fn new(minimum: f64, maximum: f64) -> Option<Self> {
        (minimum >= 0.0 && minimum <= maximum && maximum <= Self::MAXIMUM).then(|| Self {
            // Adding zero turns -0.0 into the canonical zero.
            minimum_bits: (minimum + 0.0).to_bits(),
            maximum_bits: (maximum + 0.0).to_bits(),
        })
    }

    pub(crate) const fn minimum(self) -> f64 {
        f64::from_bits(self.minimum_bits)
    }

    pub(crate) const fn maximum(self) -> f64 {
        f64::from_bits(self.maximum_bits)
    }

    fn contains(self, [lower, upper]: [f64; 2]) -> bool {
        lower >= self.minimum() && upper <= self.maximum()
    }

    /// Whether some pair inside the two RGB boxes may satisfy the range.
    pub(crate) fn may_contain(
        self,
        visible: ([u8; 3], [u8; 3]),
        backdrop: ([u8; 3], [u8; 3]),
    ) -> bool {
        // Region bounds only prune. Leave room for the last bits of `powf`.
        const SLACK: f64 = 1e-6;
        let [lower, upper] = magnitude_bounds(visible, backdrop);
        lower <= self.maximum() + SLACK && upper >= self.minimum() - SLACK
    }
}

/// The signed curve falls with paint luminance and grows with backdrop
/// luminance on both sides of zero, so opposite corners enclose the boxes.
fn magnitude_bounds(visible: ([u8; 3], [u8; 3]), backdrop: ([u8; 3], [u8; 3])) -> [f64; 2] {
    let signed = |paint, ground| {
        crate::lpc::contrast_core(luminance(Srgb8::new(paint)), luminance(Srgb8::new(ground)))
    };
    let low = signed(visible.1, backdrop.0);
    let high = signed(visible.0, backdrop.1);
    let nearest = if low <= 0.0 && high >= 0.0 {
        0.0
    } else {
        low.abs().min(high.abs())
    };
    [nearest, low.abs().max(high.abs())]
}

/// Measured contrast with the range left by the material's rasterization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramVisibleLpcMeasurementV1 {
    visible: Srgb8,
    backdrop: Srgb8,
    range_bits: [u64; 2],
    bounds: VisibleLpcBoundsV1,
}

impl ProgramVisibleLpcMeasurementV1 {
    /// Final visible paint and its actual backdrop.
    #[must_use]
    pub const fn colors(self) -> [Srgb8; 2] {
        [self.visible, self.backdrop]
    }

    /// Positive for a dark paint on a light ground, negative for the reverse.
    #[must_use]
    pub fn contrast(self) -> f64 {
        crate::lpc::contrast_core(luminance(self.visible), luminance(self.backdrop))
    }

    /// Smallest and largest magnitude the rendered pixels can have.
    #[must_use]
    pub const fn contrast_bounds(self) -> [f64; 2] {
        [
            f64::from_bits(self.range_bits[0]),
            f64::from_bits(self.range_bits[1]),
        ]
    }

    /// Declared inclusive range.
    #[must_use]
    pub const fn declared(self) -> [f64; 2] {
        [self.bounds.minimum(), self.bounds.maximum()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VisibleLpcV1;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VisibleLpcPassV1;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VisibleLpcViolationV1;

impl private::EvaluatorSealed for VisibleLpcV1 {}
impl private::HardClassifierSealed for VisibleLpcV1 {}

impl Evaluator<ProgramPointTargetV1> for VisibleLpcV1 {
    type Invocation = VisibleLpcBoundsV1;
    type Identity = Self;
    type Release = Self;
    type Capability = Self;
    type Measurement = ProgramVisibleLpcMeasurementV1;
    type Error = Infallible;

    fn identity(&self) -> Self {
        Self
    }
    fn release(&self) -> Self {
        Self
    }
    fn capability(&self) -> Self {
        Self
    }

    fn evaluate(
        &self,
        target: &ProgramPointTargetV1,
        bounds: &VisibleLpcBoundsV1,
    ) -> Result<ProgramVisibleLpcMeasurementV1, Infallible> {
        let (encoded, emission) = (target.encoded(), target.emission());
        let range = if emission.same_as_backdrop {
            [0.0; 2]
        } else {
            magnitude_bounds(
                crate::emission::rgb_bounds(encoded.visible(), emission.visible_radius),
                crate::emission::rgb_bounds(encoded.backdrop(), emission.backdrop_radius),
            )
        };
        Ok(ProgramVisibleLpcMeasurementV1 {
            visible: Srgb8::new(encoded.visible()),
            backdrop: Srgb8::new(encoded.backdrop()),
            range_bits: range.map(f64::to_bits),
            bounds: *bounds,
        })
    }
}

impl ProgramPointEvaluatorContentV1 for VisibleLpcV1 {
    fn program_constraint_content_v1(
        &self,
        bounds: VisibleLpcBoundsV1,
    ) -> ProgramConstraintContentV1 {
        ProgramConstraintContentV1::VisibleLpc { bounds }
    }
}

impl HardClassifier<VisibleLpcBoundsV1, ProgramVisibleLpcMeasurementV1> for VisibleLpcV1 {
    type Pass = VisibleLpcPassV1;
    type Violation = VisibleLpcViolationV1;

    fn classify(
        &self,
        bounds: &VisibleLpcBoundsV1,
        measurement: &ProgramVisibleLpcMeasurementV1,
    ) -> HardDecision<VisibleLpcPassV1, VisibleLpcViolationV1> {
        if bounds.contains(measurement.contrast_bounds()) {
            HardDecision::Pass(VisibleLpcPassV1)
        } else {
            HardDecision::Violation(VisibleLpcViolationV1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn ranges_are_ordered_finite_and_zero_is_canonical() {
        for (low, high) in [
            (f64::NAN, 1.0),
            (0.0, f64::NAN),
            (-1.0, 1.0),
            (2.0, 1.0),
            (0.0, 108.1),
        ] {
            assert!(VisibleLpcBoundsV1::new(low, high).is_none());
        }
        assert_eq!(
            VisibleLpcBoundsV1::new(-0.0, 5.0),
            VisibleLpcBoundsV1::new(0.0, 5.0)
        );
        let [_, strongest] = magnitude_bounds(([255; 3], [255; 3]), ([0; 3], [0; 3]));
        assert!((107.0..=VisibleLpcBoundsV1::MAXIMUM).contains(&strongest));
    }

    proptest! {
        #[test]
        fn boxes_enclose_the_contrast_of_every_pair_inside(
            corners in any::<[[u8; 3]; 4]>(), picks in any::<[[u8; 3]; 2]>()
        ) {
            let ordered = |a: [u8; 3], b: [u8; 3]| (
                std::array::from_fn(|i| a[i].min(b[i])),
                std::array::from_fn(|i| a[i].max(b[i])),
            );
            let paint = ordered(corners[0], corners[1]);
            let ground = ordered(corners[2], corners[3]);
            let inside = |(lo, hi): ([u8; 3], [u8; 3]), pick: [u8; 3]| -> [u8; 3] {
                std::array::from_fn(|i| {
                    lo[i] + (u16::from(pick[i]) % (u16::from(hi[i] - lo[i]) + 1)) as u8
                })
            };
            let (p, g) = (inside(paint, picks[0]), inside(ground, picks[1]));
            let [exact, _] = magnitude_bounds((p, p), (g, g));
            let [low, high] = magnitude_bounds(paint, ground);
            prop_assert!(low <= exact + 1e-9 && exact <= high + 1e-9);
        }
    }
}
