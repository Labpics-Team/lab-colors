//! A directional preview for separately shown swatches on a medium gray surround.
//!
//! The domain bounds describe the retrospective replay, not psychophysical
//! thresholds. Jointly increasing L* and C* avoids assigning a trade-off or
//! scalar score; it is a hypothesis about an edit, not measured dominance.
use crate::Srgb8;
use crate::spaces::srgb::{D65_WHITE, xyz_d65_from_srgb8_v1};

pub(super) struct GraySwatch {
    lab: [f64; 3],
    chroma: f64,
}

impl GraySwatch {
    // Comparison in nominal CIELAB(D65), not in a solver's authoring geometry.
    pub(super) fn new(rgb: Srgb8) -> Option<Self> {
        let delta: f64 = 6. / 29.;
        let f = |v: f64| {
            if v > delta.powi(3) {
                v.cbrt()
            } else {
                v / (3. * delta.powi(2)) + 4. / 29.
            }
        };
        let [x, y, z] = xyz_d65_from_srgb8_v1(rgb);
        let [x, y, z] = [
            f(x / D65_WHITE[0]),
            f(y / D65_WHITE[1]),
            f(z / D65_WHITE[2]),
        ];
        let [l, a, b] = [116. * y - 16., 500. * (x - y), 200. * (y - z)];
        let chroma = a.hypot(b);
        ((30. ..=92.).contains(&l) && (24. ..=85.).contains(&chroma)).then_some(Self {
            lab: [l, a, b],
            chroma,
        })
    }

    // The hue bound limits the tested edit domain. It cannot preserve a
    // category or replace the author's hard role constraints.
    pub(super) fn comparable(&self, other: &Self) -> bool {
        let [l, a, b] = self.lab;
        let [ll, aa, bb] = other.lab;
        let distance2 = (ll - l).powi(2) + (aa - a).powi(2) + (bb - b).powi(2);
        const COS_15: f64 = 0.965_925_826_289_068_3;
        (100. ..=1600.).contains(&distance2)
            && a * aa + b * bb >= COS_15 * self.chroma * other.chroma
    }

    pub(super) fn improves(&self, ordinary: &Self) -> bool {
        self.lab[0] - ordinary.lab[0] >= 1. && self.chroma - ordinary.chroma >= 1.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(l: f64, c: f64, h: f64) -> GraySwatch {
        let (sin, cos) = h.to_radians().sin_cos();
        GraySwatch {
            lab: [l, c * cos, c * sin],
            chroma: c,
        }
    }

    #[test]
    fn comparison_uses_circular_hue_and_bounded_displacement() {
        let before = point(40., 30., 356.);
        for (hue, expected) in [(4., true), (11.01, false)] {
            let after = point(60., 40., hue);
            assert_eq!(before.comparable(&after), expected);
            assert_eq!(after.comparable(&before), expected);
            assert!(after.improves(&before));
            assert!(!before.improves(&after));
        }
        let before = point(40., 30., 0.);
        assert!(!before.comparable(&point(49.99, 30., 0.)));
        assert!(before.comparable(&point(50., 30., 0.)));
        assert!(before.comparable(&point(80., 30., 0.)));
        assert!(!before.comparable(&point(80.01, 30., 0.)));
        assert!(point(50., 31., 0.).improves(&before));
        assert!(!point(50., 30.99, 0.).improves(&before));
        assert!(!point(40.99, 50., 0.).improves(&before));
        assert!(GraySwatch::new(Srgb8::new([120; 3])).is_none());
    }
}
