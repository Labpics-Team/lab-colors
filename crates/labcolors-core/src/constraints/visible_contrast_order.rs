//! Each contrast belongs to the final visible paint and its own physical backing.

use crate::Srgb8;
use crate::appearance::ResolvedOccurrence;
use crate::color_intent::reference_transport::{contrast_ratio, luminance};
use crate::emission::{PointEmissionV1, rgb_bounds};
use crate::spaces::srgb::relative_luminance_ratio;

type Range = [f64; 2];

/// Relative luminance is monotone in every encoded channel. At fixed backdrop
/// the minimum contrast is at the nearest luminance and the maximum at an end.
fn contrast_at([lo, hi]: Range, backdrop: f64) -> Range {
    [
        relative_luminance_ratio(backdrop.clamp(lo, hi), backdrop),
        relative_luminance_ratio(lo, backdrop).max(relative_luminance_ratio(hi, backdrop)),
    ]
}

fn contrast_range(ink: Range, ground: Range) -> Range {
    let lo = contrast_at(ink, ground[0]);
    let hi = contrast_at(ink, ground[1]);
    let min = if ink[0] <= ground[1] && ground[0] <= ink[1] {
        1.0
    } else {
        lo[0].min(hi[0])
    };
    [min, lo[1].max(hi[1])]
}

pub(crate) fn contrast_box(ink: [[u8; 3]; 2], ground: [[u8; 3]; 2]) -> Range {
    let ys = |box_: [[u8; 3]; 2]| box_.map(|rgb| luminance(Srgb8::new(rgb)));
    contrast_range(ys(ink), ys(ground))
}

#[derive(Clone, Copy)]
struct Endpoint {
    ratio: f64,
    range: Range,
    ink: Range,
    ground: Range,
    transparent: bool,
}

impl Endpoint {
    fn new(visible: [u8; 3], backdrop: [u8; 3], emission: PointEmissionV1) -> Self {
        let bounds = |color, radius| {
            let (lo, hi) = rgb_bounds(color, radius);
            [lo, hi].map(|rgb| luminance(Srgb8::new(rgb)))
        };
        if emission.exact() {
            let ink = luminance(Srgb8::new(visible));
            let ground = luminance(Srgb8::new(backdrop));
            let ratio = relative_luminance_ratio(ink, ground);
            return Self {
                ratio,
                range: [ratio; 2],
                ink: [ink; 2],
                ground: [ground; 2],
                transparent: emission.same_as_backdrop,
            };
        }
        let ink = bounds(visible, emission.visible_radius);
        let ground = bounds(backdrop, emission.backdrop_radius);
        let transparent = emission.same_as_backdrop;
        Self {
            ratio: contrast_ratio(Srgb8::new(visible), Srgb8::new(backdrop)),
            range: if transparent {
                [1.0; 2]
            } else {
                contrast_range(ink, ground)
            },
            ink,
            ground,
            transparent,
        }
    }

    fn at(self, ground: f64) -> Range {
        if self.transparent {
            [1.0; 2]
        } else {
            contrast_at(self.ink, ground)
        }
    }
}

/// Ordered nominal contrast ratios and enclosed raster ranges for the two uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramVisibleContrastOrderMeasurementV1 {
    ratios: [u64; 2],
    bounds: [[u64; 2]; 2],
    allow_ties: bool,
    satisfied: bool,
}

impl ProgramVisibleContrastOrderMeasurementV1 {
    pub(crate) fn between(
        endpoints: [&ResolvedOccurrence; 2],
        shared_backdrop: bool,
        allow_ties: bool,
    ) -> Self {
        let [a, b] = endpoints
            .map(|p| Endpoint::new(p.visible(), p.certificate().backdrop_rgb(), p.emission()));
        Self::measure(
            a,
            b,
            shared_backdrop,
            endpoints[0].same_emission(endpoints[1]),
            allow_ties,
        )
    }

    fn measure(
        a: Endpoint,
        b: Endpoint,
        shared_backdrop: bool,
        shared_ink: bool,
        allow_ties: bool,
    ) -> Self {
        let ordered = |stronger, weaker| {
            if allow_ties {
                stronger >= weaker
            } else {
                stronger > weaker
            }
        };
        let satisfied = if shared_backdrop && shared_ink {
            allow_ties
        } else if a.ground[0] == a.ground[1] || !shared_backdrop {
            ordered(a.range[0], b.range[1])
        } else {
            // For two fixed inks the comparison on opposite sides of a common
            // backdrop changes monotonically. On the same side their own
            // luminances decide. At footprint overlap the minimum can be 1
            // inside the interval (especially when the weaker paint is clear).
            let [lo, hi] = a.ground;
            [lo, hi, a.ink[0].clamp(lo, hi), a.ink[1].clamp(lo, hi)]
                .into_iter()
                .all(|g| ordered(a.at(g)[0], b.at(g)[1]))
        };
        Self {
            ratios: [a.ratio, b.ratio].map(f64::to_bits),
            bounds: [a.range, b.range].map(|r| r.map(f64::to_bits)),
            allow_ties,
            satisfied,
        }
    }

    /// Binary64 relative-luminance contrasts, strongest occurrence first.
    #[must_use]
    pub fn ratios(self) -> [f64; 2] {
        self.ratios.map(f64::from_bits)
    }
    /// Inclusive ranges for each contrast under its source-over emission allowance.
    #[must_use]
    pub fn ratio_bounds(self) -> [[f64; 2]; 2] {
        self.bounds.map(|range| range.map(f64::from_bits))
    }
    /// Whether the two uses may have equal contrast.
    #[must_use]
    pub const fn allow_ties(self) -> bool {
        self.allow_ties
    }
    pub(crate) const fn satisfied(self) -> bool {
        self.satisfied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(
        ink: u8,
        paper: u8,
        radius: u8,
        backdrop_radius: u8,
        transparent: bool,
    ) -> Endpoint {
        Endpoint::new(
            [ink; 3],
            [paper; 3],
            PointEmissionV1 {
                visible_radius: radius,
                backdrop_radius,
                same_as_backdrop: transparent,
            },
        )
    }

    #[test]
    fn contrast_order_uses_two_local_ratios_in_either_polarity() {
        let strong = endpoint(0, 255, 0, 0, false);
        let weak = endpoint(255, 32, 0, 0, false);
        let measured =
            ProgramVisibleContrastOrderMeasurementV1::measure(strong, weak, false, false, false);
        assert!(measured.satisfied());
        assert!(measured.ratios()[0] > measured.ratios()[1]);
        let reversed =
            ProgramVisibleContrastOrderMeasurementV1::measure(weak, strong, false, false, true);
        assert!(!reversed.satisfied());

        for ties in [false, true] {
            let equal = ProgramVisibleContrastOrderMeasurementV1::measure(
                strong,
                endpoint(255, 0, 0, 0, false),
                false,
                false,
                ties,
            );
            assert_eq!(equal.satisfied(), ties);
            // Two transparent paints have CR=1 even on unrelated uncertain backdrops.
            let clear = ProgramVisibleContrastOrderMeasurementV1::measure(
                endpoint(32, 32, 3, 3, true),
                endpoint(99, 99, 3, 3, true),
                false,
                false,
                ties,
            );
            assert_eq!(clear.ratio_bounds(), [[1.0; 2]; 2]);
            assert_eq!(clear.satisfied(), ties);
        }
    }

    #[test]
    fn contrast_order_with_material_allowance_encloses_each_actual_channel_case() {
        let a = endpoint(147, 143, 3, 3, false);
        let b = endpoint(149, 143, 3, 3, false);
        for ties in [false, true] {
            for same_ground in [true, false] {
                let measured = ProgramVisibleContrastOrderMeasurementV1::measure(
                    a,
                    b,
                    same_ground,
                    false,
                    ties,
                );
                let mut all = true;
                for left in 144..=150 {
                    for right in 146..=152 {
                        for g in 140..=146 {
                            for h in 140..=146 {
                                if same_ground && g != h {
                                    continue;
                                }
                                let ratio = |color, paper| {
                                    contrast_ratio(Srgb8::new([color; 3]), Srgb8::new([paper; 3]))
                                };
                                let r = [ratio(left, g), ratio(right, h)];
                                for (actual, bounds) in r.into_iter().zip(measured.ratio_bounds()) {
                                    assert!(bounds[0] <= actual && actual <= bounds[1]);
                                }
                                all &= if ties { r[0] >= r[1] } else { r[0] > r[1] };
                            }
                        }
                    }
                }
                assert_eq!(all, measured.satisfied());
            }
        }
        let strong = endpoint(105, 143, 3, 3, false);
        let weak = endpoint(112, 143, 3, 3, false);
        assert!(
            ProgramVisibleContrastOrderMeasurementV1::measure(strong, weak, true, false, false)
                .satisfied()
        );
        assert!(
            !ProgramVisibleContrastOrderMeasurementV1::measure(strong, weak, false, false, false)
                .satisfied()
        );
        // At intermediate backing 143 both paints disappear; strict order fails.
        let stronger = endpoint(143, 143, 0, 3, false);
        let weaker = endpoint(143, 143, 3, 3, true);
        assert!(
            !ProgramVisibleContrastOrderMeasurementV1::measure(
                stronger, weaker, true, false, false
            )
            .satisfied()
        );
    }
}
