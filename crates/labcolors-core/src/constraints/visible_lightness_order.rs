//! Порядок Oklab L двух окончательных encoded sRGB8 цветов.
//! Оба применения принадлежат одному проверяемому физическому сценарию.

use crate::Srgb8;
use crate::spaces::oklab::{srgb8_box_oklab_bounds, srgb8_to_oklab};

/// Положительная разность означает, что второй цвет светлее первого в Oklab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramVisibleLightnessOrderMeasurementV1 {
    colors: [Srgb8; 2],
    delta_bits: u64,
    delta_bounds_bits: [u64; 2],
    allow_ties: bool,
}

impl ProgramVisibleLightnessOrderMeasurementV1 {
    pub(crate) fn between(darker: Srgb8, lighter: Srgb8, radii: [u8; 2], allow_ties: bool) -> Self {
        let colors = [darker, lighter];
        let delta = srgb8_to_oklab(lighter)[0] - srgb8_to_oklab(darker)[0];
        let bounds = if radii == [0; 2] {
            [delta; 2]
        } else {
            let lightness_bounds = |color: Srgb8, radius| {
                let (lower, upper) = crate::emission::rgb_bounds(color.bytes(), radius);
                let (lo, hi) = srgb8_box_oklab_bounds(lower, upper);
                [lo[0], hi[0]]
            };
            let a = lightness_bounds(darker, radii[0]);
            let b = lightness_bounds(lighter, radii[1]);
            [b[0] - a[1], b[1] - a[0]]
        };
        Self {
            colors,
            delta_bits: delta.to_bits(),
            delta_bounds_bits: bounds.map(f64::to_bits),
            allow_ties,
        }
    }

    pub(crate) fn satisfied(self) -> bool {
        Self::permits(self.delta_bounds()[0], self.allow_ties)
    }

    pub(crate) fn permits(delta: f64, allow_ties: bool) -> bool {
        if allow_ties {
            delta >= 0.0
        } else {
            delta > 0.0
        }
    }

    /// Видимые тёмный и светлый участники в порядке декларации.
    #[must_use]
    pub const fn colors(self) -> [Srgb8; 2] {
        self.colors
    }

    /// Разность машинных Oklab L на опорных RGB8.
    #[must_use]
    pub const fn delta(self) -> f64 {
        f64::from_bits(self.delta_bits)
    }

    /// Включённые границы разности при объявленной точности эмиссии.
    #[must_use]
    pub fn delta_bounds(self) -> [f64; 2] {
        self.delta_bounds_bits.map(f64::from_bits)
    }

    /// Разрешено ли совпадение светлоты.
    #[must_use]
    pub const fn allow_ties(self) -> bool {
        self.allow_ties
    }
}

#[cfg(test)]
mod tests {
    use super::ProgramVisibleLightnessOrderMeasurementV1 as Order;
    use crate::Srgb8;

    #[test]
    fn lightness_order_admits_ties_only_when_the_complete_delta_range_allows_them() {
        let a = Srgb8::new([128; 3]);
        let b = Srgb8::new([129; 3]);
        for (radii, left, right, weak, strict) in [
            ([0, 0], a, a, true, false),
            ([0, 0], a, b, true, true),
            ([0, 0], b, a, false, false),
            ([3, 3], a, a, false, false),
            ([3, 3], a, b, false, false),
        ] {
            for (allow_ties, pass) in [(true, weak), (false, strict)] {
                let measurement = Order::between(left, right, radii, allow_ties);
                assert_eq!(measurement.satisfied(), pass);
                let [lower, upper] = measurement.delta_bounds();
                assert!(lower <= measurement.delta() && measurement.delta() <= upper);
            }
        }
    }
}
