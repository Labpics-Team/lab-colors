//! The paints one pigment turns into as it gets lighter or darker.
//!
//! A darker paint is the dimmed pigment with a share of the pigment multiplied
//! by itself, a lighter one is its tint with a share of the pigment screened by
//! itself. Yellow therefore deepens towards orange instead of olive, and blue
//! lightens towards cyan. Samples chosen by the author replace this default
//! wherever they are given.
//!
//! Everything is mixed as linear light, so a paint stays inside sRGB without
//! cutting its chroma. Such a cut makes pure blues jump next to the pigment.

use super::{ColorIntentErrorV1, oklab};
use crate::Srgb8;
use crate::spaces::oklab::{oklab_to_srgb_linear, srgb_linear_to_oklab};
use crate::spaces::srgb::{srgb_gamma_inv, srgb_linear_from_srgb8, srgb8_from_linear};

type Light = [f64; 3];

/// Neighbours differ by about a fifth of a visible step (0.02 in Oklab).
const LIGHTNESS_STEPS: u32 = 256;

/// A full blend turns the hue too far. The share was fitted on Tailwind CSS
/// palettes only, then checked on Radix, Open Color and IBM Carbon.
const BLEND_SHARE: f64 = 0.15;

/// Paints of a pigment from dark to light, including the pigment and samples.
pub(crate) fn pigment_path(
    pigment: Srgb8,
    samples: &[Srgb8],
) -> Result<Vec<Srgb8>, ColorIntentErrorV1> {
    let mut authored = Vec::with_capacity(samples.len() + 1);
    authored.push(pigment);
    authored.extend_from_slice(samples);
    if authored.iter().all(|rgb| rgb.is_achromatic()) {
        return Ok((0..=u8::MAX).map(|v| Srgb8::new([v; 3])).collect());
    }
    let by_lightness =
        |a: &Srgb8, b: &Srgb8| oklab(*a)[0].total_cmp(&oklab(*b)[0]).then_with(|| a.cmp(b));
    authored.sort_unstable_by(by_lightness);
    authored.dedup();
    // Two different paints of one lightness leave no single path between them.
    if authored
        .windows(2)
        .any(|pair| oklab(pair[0])[0] == oklab(pair[1])[0])
    {
        return Err(ColorIntentErrorV1::InvalidCurve);
    }

    let mut paints = authored.clone();
    for step in 0..=LIGHTNESS_STEPS {
        let lightness = f64::from(step) / f64::from(LIGHTNESS_STEPS);
        let next = authored.partition_point(|&rgb| oklab(rgb)[0] < lightness);
        paints.push(srgb8_from_linear(if next == 0 {
            blended(authored[0], lightness)
        } else if next == authored.len() {
            blended(authored[next - 1], lightness)
        } else {
            between(authored[next - 1], authored[next], lightness)
        }));
    }
    paints.sort_unstable_by(by_lightness);
    paints.dedup();
    Ok(paints)
}

fn mix(from: Light, to: Light, share: f64) -> Light {
    std::array::from_fn(|i| (1.0 - share) * from[i] + share * to[i])
}

/// The point of a continuous mixture that has this Oklab lightness.
fn reach(lightness: f64, mixture: impl Fn(f64) -> Light) -> Light {
    let rising = srgb_linear_to_oklab(mixture(1.0))[0] > srgb_linear_to_oklab(mixture(0.0))[0];
    let (mut before, mut after) = (0.0, 1.0);
    // The interval becomes narrower than any sRGB8 code can show.
    for _ in 0..24 {
        let middle = 0.5 * (before + after);
        if (srgb_linear_to_oklab(mixture(middle))[0] < lightness) == rising {
            before = middle;
        } else {
            after = middle;
        }
    }
    mixture(after)
}

/// The wanted paint, or the closest one to it on the way from an sRGB paint.
fn inside_srgb(safe: Light, wanted: Light) -> Light {
    let share = (0..3).fold(1.0_f64, |share, i| {
        let limit = if wanted[i] > 1.0 {
            1.0
        } else if wanted[i] < 0.0 {
            0.0
        } else {
            return share;
        };
        share.min((limit - safe[i]) / (wanted[i] - safe[i]))
    });
    mix(safe, wanted, share.max(0.0))
}

fn between(dark: Srgb8, light: Srgb8, lightness: f64) -> Light {
    let (from, to) = (oklab(dark), oklab(light));
    let share = (lightness - from[0]) / (to[0] - from[0]);
    let (from_light, to_light) = (srgb_linear_from_srgb8(dark), srgb_linear_from_srgb8(light));
    inside_srgb(
        reach(lightness, |t| mix(from_light, to_light, t)),
        oklab_to_srgb_linear(mix(from, to, share)),
    )
}

fn blended(pigment: Srgb8, lightness: f64) -> Light {
    let [own, a, b] = oklab(pigment);
    let darker = lightness < own;
    let light = srgb_linear_from_srgb8(pigment);
    // A channel at 0 or 1 is a fixed point of both blends: keep it movable.
    let encoded = pigment
        .bytes()
        .map(|v| (f64::from(v) / 255.0).clamp(1.0 / 255.0, 254.0 / 255.0));
    let itself = reach(lightness, |t| {
        let times = 1.0 + 63.0 * t;
        encoded.map(|v| {
            srgb_gamma_inv(if darker {
                v.powf(times)
            } else {
                1.0 - (1.0 - v).powf(times)
            })
        })
    });
    let plain = if darker {
        reach(lightness, |t| mix(light, [0.0; 3], t))
    } else {
        // Mixing with white light alone turns blue to violet.
        let fade = (1.0 - lightness) / (1.0 - own);
        inside_srgb(
            reach(lightness, |t| mix(light, [1.0; 3], t)),
            oklab_to_srgb_linear([lightness, a * fade, b * fade]),
        )
    };
    mix(plain, itself, BLEND_SHARE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color_intent::hue;

    const YELLOW: Srgb8 = Srgb8::new([255, 208, 0]);
    const BLUE: Srgb8 = Srgb8::new([0, 103, 244]);
    const AMBER: Srgb8 = Srgb8::new([178, 80, 0]);

    fn at(path: &[Srgb8], lightness: f64) -> [f64; 3] {
        path.iter()
            .map(|&rgb| oklab(rgb))
            .min_by(|a, b| {
                (a[0] - lightness)
                    .abs()
                    .total_cmp(&(b[0] - lightness).abs())
            })
            .expect("a path is never empty")
    }

    fn turn(from: Srgb8, to: [f64; 3]) -> f64 {
        (hue(to) - hue(oklab(from)) + 540.0).rem_euclid(360.0) - 180.0
    }

    /// Scattered pigments, and blues at the sharpest corner of sRGB.
    fn pigments() -> impl Iterator<Item = Srgb8> {
        let scattered = (1_u32..=200).map(|n| {
            let [_, r, g, b] = n.wrapping_mul(0x9e37_79b1).to_be_bytes();
            Srgb8::new([r, g, b])
        });
        let blues = (0_u8..40).map(|n| Srgb8::new([n / 2, n, 255 - n]));
        scattered.chain(blues).chain([YELLOW, BLUE])
    }

    fn assert_continuous(path: &[Srgb8]) {
        for pair in path.windows(2) {
            let (dark, light) = (oklab(pair[0]), oklab(pair[1]));
            assert!(dark[0] <= light[0], "{pair:?}");
            // Codes next to black are themselves further apart than a step.
            let gap = (0..3)
                .map(|i| (dark[i] - light[i]).powi(2))
                .sum::<f64>()
                .sqrt();
            assert!(dark[0] < 0.2 || gap < 0.02, "{pair:?} {gap}");
        }
    }

    #[test]
    fn yellow_deepens_towards_orange_and_blue_lightens_towards_cyan() {
        let yellow = pigment_path(YELLOW, &[]).unwrap();
        assert!(turn(YELLOW, at(&yellow, 0.55)) < -5.0);
        let blue = pigment_path(BLUE, &[]).unwrap();
        assert!(turn(BLUE, at(&blue, 0.85)) < -3.0);
    }

    #[test]
    fn a_path_keeps_the_pigment_and_has_no_visible_gaps() {
        for pigment in pigments() {
            let path = pigment_path(pigment, &[]).unwrap();
            assert!(path.contains(&pigment), "{pigment:?}");
            assert_continuous(&path);
        }
    }

    #[test]
    fn samples_lead_the_path_instead_of_the_default_blend() {
        let path = pigment_path(YELLOW, &[AMBER]).unwrap();
        assert!(path.contains(&YELLOW) && path.contains(&AMBER));
        assert_continuous(&path);
        let middle = turn(YELLOW, at(&path, 0.7));
        assert!(turn(YELLOW, oklab(AMBER)) < middle && middle < 0.0);
        assert_eq!(path, pigment_path(AMBER, &[YELLOW]).unwrap());
    }

    #[test]
    fn gray_stays_gray() {
        let path = pigment_path(Srgb8::new([120; 3]), &[]).unwrap();
        assert_eq!(path.len(), 256);
        assert!(path.iter().all(|rgb| rgb.is_achromatic()));
    }
}
