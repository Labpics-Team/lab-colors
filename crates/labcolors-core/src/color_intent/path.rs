//! The paints one pigment turns into as it gets lighter or darker.
//!
//! A darker paint keeps the pigment's hue and chroma as far as sRGB allows, a
//! lighter one is its tint with a share of the pigment screened by itself.
//! Yellow therefore deepens towards orange instead of olive, and blue lightens
//! towards cyan. Samples chosen by the author replace this default wherever
//! they are given.
//!
//! Everything is mixed as linear light, so a paint stays inside sRGB without
//! cutting its chroma. Such a cut makes pure blues jump next to the pigment.

use super::{ColorIntentErrorV1, chroma, hue, oklab};
use crate::Srgb8;
use crate::spaces::oklab::{oklab_to_srgb_linear, srgb_linear_to_oklab};
use crate::spaces::srgb::{srgb_gamma_inv, srgb_linear_from_srgb8, srgb8_from_linear};

type Light = [f64; 3];

/// Neighbours differ by about a fifth of a visible step (0.02 in Oklab).
const LIGHTNESS_STEPS: u32 = 256;

/// Share of the pigment screened by itself in a lighter tint. The share was
/// fitted on Tailwind CSS palettes only, then checked on Radix, Open Color and
/// IBM Carbon.
const BLEND_SHARE: f64 = 0.15;

/// Dark yellow keeps nothing of yellow: it reads as mustard, then khaki. It is
/// led to this warm orange instead. A blend with itself cannot do that, since
/// equal red and green channels of pure yellow never part. Chosen by eye: an
/// author who wants mustard gives it as a sample.
const EMBER: Srgb8 = Srgb8::new([240, 90, 0]);
const EMBER_SHARE: f64 = 0.8;

/// How much a pigment is a bright yellow: none for orange, for greens and for
/// grays. A brand as dark as the ember is already mustard by its author's will.
fn yellowness(pigment: [f64; 3]) -> f64 {
    let ramp = |value: f64, from: f64, to: f64| {
        let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let hue = hue(pigment).rem_euclid(360.0);
    let ember = oklab(EMBER)[0];
    ramp(hue, 60.0, 88.0)
        * (1.0 - ramp(hue, 110.0, 120.0))
        * ramp(chroma(pigment), 0.0, 0.08)
        * ramp(pigment[0], ember, ember + 0.1)
}

/// All distinct displayed paints, in RGB order for domain lookup.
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

    // The lightness grid controls the shape, not which paints are allowed.
    // Split at every authored stop too, even when several fall in one step.
    let mut paints = Vec::new();
    let mut previous = [0.0; 3];
    let mut next = 0;
    for step in 0..=LIGHTNESS_STEPS {
        let lightness = f64::from(step) / f64::from(LIGHTNESS_STEPS);
        while next < authored.len() && oklab(authored[next])[0] <= lightness {
            let stop = srgb_linear_from_srgb8(authored[next]);
            segment(previous, stop, &mut paints);
            previous = stop;
            next += 1;
        }
        if step == 0 || step == LIGHTNESS_STEPS {
            continue;
        }
        let point = if next == 0 {
            blended(authored[0], lightness)
        } else if next == authored.len() {
            blended(authored[next - 1], lightness)
        } else {
            between(authored[next - 1], authored[next], lightness)
        };
        segment(previous, point, &mut paints);
        previous = point;
    }
    segment(previous, [1.0; 3], &mut paints);
    paints.sort_unstable();
    paints.dedup();
    Ok(paints)
}

/// A linear-light segment changes its displayed paint only at the half-code
/// boundaries of its three channels. Visit intervals, not a fixed number of
/// samples: two crossings can be arbitrarily close. Equal crossings move
/// together (a neutral segment must never introduce colored paints).
fn segment(from: Light, to: Light, paints: &mut Vec<Srgb8>) {
    let mut code = srgb8_from_linear(from).bytes();
    let end = srgb8_from_linear(to).bytes();
    paints.push(Srgb8::new(code));
    let crossing = |i: usize, value: u8| {
        if value == end[i] {
            return f64::INFINITY;
        }
        let half = if value < end[i] { 0.5 } else { -0.5 };
        let wall = srgb_gamma_inv((f64::from(value) + half) / 255.0);
        (wall - from[i]) / (to[i] - from[i])
    };
    let mut times: Light = std::array::from_fn(|i| crossing(i, code[i]));
    while code != end {
        let first = times[0].min(times[1]).min(times[2]);
        for i in 0..3 {
            if times[i] == first {
                code[i] = if code[i] < end[i] {
                    code[i] + 1
                } else {
                    code[i] - 1
                };
                times[i] = crossing(i, code[i]);
            }
        }
        paints.push(Srgb8::new(code));
    }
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
    let origin = oklab(pigment);
    let [own, a, b] = origin;
    let light = srgb_linear_from_srgb8(pigment);
    if lightness < own {
        // Keep the pigment's hue and chroma as far as sRGB allows. Dimming
        // channels alone lifts their gamma-shifted ratios toward gray, and a
        // brand blue loses its recognizable deep shade.
        // Outside the gamut the inverse cubic can turn back and introduce
        // light in a channel the pigment never had. Dimming only removes light.
        let wanted = oklab_to_srgb_linear([lightness, a, b]);
        let dimmed = std::array::from_fn(|i| wanted[i].clamp(0.0, light[i]));
        let share = EMBER_SHARE * yellowness(origin);
        if share == 0.0 {
            return dimmed;
        }
        let ember = srgb_linear_from_srgb8(EMBER);
        let warm = if lightness < oklab(EMBER)[0] {
            reach(lightness, |t| mix(ember, [0.0; 3], t))
        } else {
            reach(lightness, |t| mix(ember, light, t))
        };
        mix(dimmed, warm, share)
    } else {
        // A channel at 0 or 1 is a fixed point of screen: keep it movable.
        let encoded = pigment.bytes().map(|v| f64::from(v.clamp(1, 254)) / 255.0);
        let itself = reach(lightness, |t| {
            let times = 1.0 + 63.0 * t;
            encoded.map(|v| srgb_gamma_inv(1.0 - (1.0 - v).powf(times)))
        });
        // Mixing with white light alone turns blue to violet.
        let fade = (1.0 - lightness) / (1.0 - own);
        let tint = inside_srgb(
            reach(lightness, |t| mix(light, [1.0; 3], t)),
            oklab_to_srgb_linear([lightness, a * fade, b * fade]),
        );
        mix(tint, itself, BLEND_SHARE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const YELLOW: Srgb8 = Srgb8::new([255, 208, 0]);
    const BLUE: Srgb8 = Srgb8::new([0, 103, 244]);
    const AMBER: Srgb8 = Srgb8::new([178, 80, 0]);

    fn path_for(pigment: Srgb8, samples: &[Srgb8]) -> Vec<Srgb8> {
        pigment_path(pigment, samples)
            .unwrap_or_else(|error| panic!("path for {pigment:?} via {samples:?}: {error:?}"))
    }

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
        assert_eq!(path.first(), Some(&Srgb8::new([0; 3])));
        assert_eq!(path.last(), Some(&Srgb8::new([255; 3])));
        assert!(path.windows(2).all(|pair| pair[0] < pair[1]));
        let mut ordered = path.to_vec();
        ordered.sort_unstable_by(|a, b| oklab(*a)[0].total_cmp(&oklab(*b)[0]));
        for pair in ordered.windows(2) {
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
        let red = Srgb8::new([255, 59, 48]);
        for yellow in [YELLOW, Srgb8::new([255, 255, 0]), Srgb8::new([234, 179, 8])] {
            let deep = at(&path_for(yellow, &[]), 0.55);
            assert!(turn(yellow, deep) < -20.0, "{yellow:?} turns to mustard");
            assert!(turn(red, deep) > 15.0, "{yellow:?} reads as an error");
        }
        let lime = Srgb8::new([163, 230, 53]);
        let deep = at(&path_for(lime, &[]), 0.55);
        assert!(turn(lime, deep).abs() < 12.0, "lime stays green");
        let blue = path_for(BLUE, &[]);
        assert!(turn(BLUE, at(&blue, 0.85)) < -3.0);
    }

    #[test]
    fn a_path_keeps_the_pigment_and_has_no_visible_gaps() {
        for pigment in pigments() {
            let path = path_for(pigment, &[]);
            assert!(path.contains(&pigment), "{pigment:?}");
            assert_continuous(&path);
        }
    }

    #[test]
    fn nearly_equal_brands_stay_nearly_equal_when_they_deepen() {
        for green in 120_u8..=254 {
            let deep = |green| {
                let path = path_for(Srgb8::new([255, green, 0]), &[]);
                at(&path, 0.55)
            };
            let (a, b) = (deep(green), deep(green + 1));
            let gap = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
            assert!(gap < 0.02, "{green}: {gap}");
        }
    }

    #[test]
    fn samples_lead_the_path_instead_of_the_default_blend() {
        let path = path_for(YELLOW, &[AMBER]);
        assert!(path.contains(&YELLOW) && path.contains(&AMBER));
        assert_continuous(&path);
        let middle = turn(YELLOW, at(&path, 0.7));
        assert!(turn(YELLOW, oklab(AMBER)) < middle && middle < 0.0);
        assert_eq!(path, path_for(AMBER, &[YELLOW]));
    }

    #[test]
    fn continuous_shades_keep_a_readable_dark_blue_window() {
        let blue = Srgb8::new([0, 122, 255]);
        let path = path_for(blue, &[]);
        let readable_near_blue = path
            .iter()
            .any(|&rgb| rgb == Srgb8::new([0, 0, 125]) || rgb == Srgb8::new([0, 0, 124]));
        assert!(
            readable_near_blue,
            "a continuous shade cannot skip the dark blue window"
        );
        // Every visible intermediate shade costs a code, but the path stays tiny
        // next to the RGB cube it replaces.
        assert!(path.len() <= 1024, "path swelled to {} paints", path.len());
    }

    #[test]
    fn gray_stays_gray() {
        let path = path_for(Srgb8::new([120; 3]), &[]);
        assert_eq!(path.len(), 256);
        assert!(path.iter().all(|rgb| rgb.is_achromatic()));
    }
}
