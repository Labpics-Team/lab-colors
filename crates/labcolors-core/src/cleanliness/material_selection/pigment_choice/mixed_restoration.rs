use super::{OpaqueRasterReference, RasterAction, SwatchRaster};

/// Keep the exact sites of the visible proposal. Only complementary renderer
/// readbacks warrant probing a mixture. Never infer a paint's footprint from its ID.
#[derive(Default)]
pub(super) struct MixedRestoration {
    exact_sites: Vec<u64>,
    pub(super) complementary: bool,
}

impl MixedRestoration {
    /// Keep space for declared material and pigment alternatives. A mixed probe
    /// must never displace an admitted choice or its RGB8 refinement.
    pub(super) fn budget(
        opacities: &super::RasterOpacityDomains,
        trials: &super::RasterPigmentTrials<'_>,
    ) -> usize {
        let declared = trials
            .palettes
            .iter()
            .map(|(_, colors)| colors.len())
            .chain(trials.reference_pigments.iter().map(|_| 2))
            .fold(opacities.tuple_count().max(1), usize::saturating_mul);
        let backtracking = if trials.reference_pigments.is_empty() {
            0
        } else {
            u8::BITS as usize - 1
        };
        super::MAX_RASTER_OPACITY_TRIALS.saturating_sub(declared.saturating_add(2 + backtracking))
    }

    pub(super) fn observe(
        &mut self,
        action: RasterAction,
        image: &SwatchRaster,
        reference: &OpaqueRasterReference,
    ) {
        if !matches!(action, RasterAction::TryVisible | RasterAction::TryInverse)
            || reference.same_field(image.width, image.height, &image.rgba) != Some(false)
        {
            return;
        }
        let sites = || {
            image
                .rgba
                .chunks(4 * 64)
                .zip(reference.rgba().chunks(4 * 64))
                .map(|(actual, goal)| {
                    let count = actual.len() / 4;
                    let valid = u64::MAX >> (64 - count);
                    let exact = actual
                        .chunks_exact(4)
                        .zip(goal.chunks_exact(4))
                        .enumerate()
                        .fold(0u64, |bits, (i, (a, b))| bits | (u64::from(a == b) << i));
                    (exact, valid)
                })
        };
        match action {
            RasterAction::TryVisible => self.exact_sites.extend(sites().map(|(bits, _)| bits)),
            RasterAction::TryInverse if !self.exact_sites.is_empty() => {
                self.complementary = sites()
                    .zip(&self.exact_sites)
                    .all(|((bits, valid), &previous)| bits | previous == valid);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complement_requires_opaque_matching_pixels_at_each_registered_location() {
        let frame = |extent: (u32, u32), changes: &[(usize, u8, u8)]| {
            let mut bytes = [10, 20, 30, 255].repeat((extent.0 * extent.1) as usize);
            for &(i, r, a) in changes {
                bytes[4 * i] = r;
                bytes[4 * i + 3] = a;
            }
            SwatchRaster::new(extent.0, extent.1, bytes).expect("rectangular frame")
        };
        let size = (65, 1);
        let goal = frame(size, &[]).into_reference().expect("opaque");
        let offered = |extent, changes| {
            let mut mixed = MixedRestoration::default();
            mixed.observe(
                RasterAction::TryVisible,
                &frame(size, &[(0, 9, 255), (64, 9, 255)]),
                &goal,
            );
            mixed.observe(RasterAction::TryInverse, &frame(extent, changes), &goal);
            mixed.complementary
        };
        assert!(offered(size, &[(3, 9, 255)]));
        assert!(!offered(size, &[(64, 9, 255)]));
        assert!(!offered(size, &[(3, 9, 0)]));
        assert!(!offered((1, 65), &[(3, 9, 255)]));
    }

    #[test]
    fn mixed_probe_never_consumes_the_budget_reserved_for_declared_alternatives() {
        let rgb = crate::Srgb8::new([40; 3]);
        let opacities = super::super::RasterOpacityDomains::default();
        let source = [(3, rgb); 5];
        let trials = |n| super::super::RasterPigmentTrials {
            reference_pigments: &source[..n],
            ..Default::default()
        };
        assert_eq!(
            MixedRestoration::budget(&opacities, &trials(2)),
            32 - 4 - 7 - 2
        );
        assert_eq!(MixedRestoration::budget(&opacities, &trials(5)), 0);
    }
}
