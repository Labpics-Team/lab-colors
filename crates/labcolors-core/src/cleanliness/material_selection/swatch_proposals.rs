use super::{CleanlinessPresentation, Swatch, SwatchRaster, data};
use crate::Srgb8;

impl SwatchRaster {
    /// Nominal visible colours strictly above the complete observed swatch in
    /// the registered ordinal model. A trial still needs a feasible assignment
    /// and a complete renderer readback under the same presentation.
    pub fn strict_swatch_candidates(
        &self,
        presentation: CleanlinessPresentation,
    ) -> impl Iterator<Item = Srgb8> {
        let source = match presentation {
            CleanlinessPresentation::IsolatedSwatch => self.measured_swatch(),
            CleanlinessPresentation::Scene => None,
        };
        source.into_iter().flat_map(Swatch::successors)
    }
}

impl Swatch {
    pub(super) fn successors(&'static self) -> impl Iterator<Item = Srgb8> {
        data::SWATCHES
            .iter()
            .filter(|proposed| proposed.dominates(self))
            .map(|proposed| Srgb8::new(proposed.rgb))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CleanlinessPresentation::{IsolatedSwatch, Scene};

    #[test]
    fn only_strict_successors_of_the_registered_whole_swatch_are_offered()
    -> Result<(), &'static str> {
        let brown = [185, 122, 87, 255];
        let white = [255; 4];
        let raster = |a: [u8; 4], b: [u8; 4]| {
            SwatchRaster::new(2, 1, [a, b].concat()).ok_or("invalid raster")
        };
        let ordinary = raster(brown, brown)?;
        let mut colors: Vec<_> = ordinary
            .strict_swatch_candidates(IsolatedSwatch)
            .map(Srgb8::bytes)
            .collect();
        colors.sort_unstable();
        assert_eq!(colors, [[0, 163, 232], [254, 242, 0], [255; 3]]);
        assert!(ordinary.strict_swatch_candidates(Scene).next().is_none());
        for field in [
            raster(white, white)?,
            raster(brown, white)?,
            raster(brown, [185, 122, 87, 254])?,
            raster([184, 122, 87, 255], [184, 122, 87, 255])?,
        ] {
            assert!(
                field
                    .strict_swatch_candidates(IsolatedSwatch)
                    .next()
                    .is_none()
            );
        }
        Ok(())
    }
}
