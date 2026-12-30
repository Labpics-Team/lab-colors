//! Operational hue/chroma preference for an encoded source paint.
//! The 2021 Oklab matrices and the sRGB8 encoder are those of the runtime.

use super::{in_gamut, oklab, oklab_to_srgb_linear, srgb8_from_linear};
use crate::Srgb8;
use crate::spaces::oklab::{LMS_TO_SRGB, OKLAB_TO_LMS, srgb8_box_oklab_bounds};

#[derive(Clone, Copy)]
pub(crate) struct HueChromaReferenceV1 {
    reference: Srgb8,
    ab: [f64; 2],
}

impl HueChromaReferenceV1 {
    pub(crate) fn new(reference: Srgb8) -> Self {
        let [_, a, b] = oklab(reference);
        Self {
            reference,
            ab: [a, b],
        }
    }

    // Equal channels encode the same neutral character at every lightness.
    // Matrix residuals can push its inverse outside the gamut at either end.
    fn contains_neutral_match(self, lower: [u8; 3], upper: [u8; 3]) -> bool {
        self.reference.is_achromatic()
            && lower[0].max(lower[1]).max(lower[2]) <= upper[0].min(upper[1]).min(upper[2])
    }

    pub(crate) fn loss(self, source: Srgb8, lab: [f64; 3]) -> f64 {
        if source == self.reference || self.reference.is_achromatic() && source.is_achromatic() {
            return 0.0;
        }
        let [a, b] = self.ab;
        let same_character = oklab_to_srgb_linear([lab[0], a, b]);
        if in_gamut(same_character) && srgb8_from_linear(same_character) == source {
            return 0.0;
        }
        let da = lab[1] - a;
        let db = lab[2] - b;
        da * da + db * db
    }

    pub(crate) fn lower_bound(self, lower: [u8; 3], upper: [u8; 3]) -> f64 {
        self.lower_bound_with(lower, upper, srgb8_box_oklab_bounds)
    }

    pub(crate) fn lower_bound_with(
        self,
        lower: [u8; 3],
        upper: [u8; 3],
        project: impl FnOnce([u8; 3], [u8; 3]) -> ([f64; 3], [f64; 3]),
    ) -> f64 {
        if lower == upper {
            let source = Srgb8::new(lower);
            return self.loss(source, oklab(source));
        }
        let reference = self.reference.bytes();
        if self.contains_neutral_match(lower, upper)
            || (0..3).all(|axis| (lower[axis]..=upper[axis]).contains(&reference[axis]))
        {
            return 0.0;
        }
        let (lo, hi) = project(lower, upper);
        let [a, b] = self.ab;
        // Each root is monotone in L at fixed a/b. Cubing and projecting
        // with the same ordered binary64 operations encloses every actual
        // inverse. A feasible encoding witness must be in gamut first.
        let cube =
            |l: f64| OKLAB_TO_LMS.map(|row| ((row[0] * l + row[1] * a) + row[2] * b).powi(3));
        let low = cube(lo[0]);
        let high = cube(hi[0]);
        let project = |row: [f64; 3], upper: bool| {
            let point: [f64; 3] = std::array::from_fn(|i| {
                if (row[i] >= 0.0) == upper {
                    high[i]
                } else {
                    low[i]
                }
            });
            (row[0] * point[0] + row[1] * point[1]) + row[2] * point[2]
        };
        // Bound the encoding cells conservatively by adjacent code *centres*.
        // Every byte round trips through the shipped decoder and encoder;
        // monotonicity then rules out an interval at or beyond either neighbour.
        // This avoids treating an inverse gamma half-step as a live encoder wall.
        if LMS_TO_SRGB.iter().enumerate().all(|(axis, &row)| {
            let minimum = project(row, false);
            let maximum = project(row, true);
            let first = lower[axis];
            let last = upper[axis];
            minimum <= 1.0
                && maximum >= 0.0
                && (first == 0 || maximum > crate::spaces::srgb::decode_8bit(first - 1))
                && (last == u8::MAX || minimum < crate::spaces::srgb::decode_8bit(last + 1))
        }) {
            return 0.0;
        }
        let da = (lo[1] - a).max(a - hi[1]).max(0.0);
        let db = (lo[2] - b).max(b - hi[2]).max(0.0);
        da * da + db * db
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_character_is_constant_across_the_entire_byte_axis() {
        for anchor in 0..=255 {
            let model = HueChromaReferenceV1::new(Srgb8::new([anchor; 3]));
            for tone in 0..=255 {
                let source = Srgb8::new([tone; 3]);
                assert_eq!(model.loss(source, oklab(source)), 0.0, "{anchor} -> {tone}");
            }
        }
    }

    #[test]
    fn boxes_enclose_every_source_loss_including_encoded_equivalents() {
        let anchors = [[31, 45, 92], [13, 61, 56], [0, 0, 0], [255, 255, 255]];
        for anchor in anchors {
            let model = HueChromaReferenceV1::new(Srgb8::new(anchor));
            assert_eq!(
                model.loss(Srgb8::new(anchor), oklab(Srgb8::new(anchor))),
                0.0
            );
            for lower in [
                [0, 0, 30],
                [0, 16, 12],
                [170, 218, 211],
                [247, 248, 246],
                [200, 7, 33],
            ] {
                let upper = lower.map(|n| n + 5);
                let bound = model.lower_bound(lower, upper).max(model.lower_bound_with(
                    lower,
                    upper,
                    crate::spaces::oklab::correlated_bounds,
                ));
                for red in lower[0]..=upper[0] {
                    for green in lower[1]..=upper[1] {
                        for blue in lower[2]..=upper[2] {
                            let rgb = Srgb8::new([red, green, blue]);
                            assert!(bound <= model.loss(rgb, oklab(rgb)), "{anchor:?} {rgb:?}");
                        }
                    }
                }
            }
        }
    }
}
