//! Operational hue/chroma preference for an encoded source paint.
//! The 2021 Oklab matrices and the sRGB8 encoder are those of the runtime.

use super::{in_gamut, oklab, oklab_to_srgb_linear, srgb8_from_linear};
use crate::Srgb8;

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
}
