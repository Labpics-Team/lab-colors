//! Геометрия авторского цветового характера и контекстных опор.
//!
//! Имя роли не участвует в вычислении. Один источник задаёт направление оттенка,
//! а место применения — текущую опору светлоты. Все ограничения проверяются на
//! конечных sRGB8 значениях, в том числе после поиска и квантования.

use crate::Srgb8;
use crate::lcs::LcsCoordinates;
use crate::spaces::oklab::{oklab_to_srgb_linear, srgb8_neutral_lightness, srgb8_to_oklab};
use crate::spaces::srgb::srgb8_from_linear;
use crate::spaces::vc::ViewingConditions;

pub(crate) mod character;
pub(crate) mod path;
pub(crate) mod reference_transport;

/// An authored color character creates a preferred paint for a particular brand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DerivedCharacterV1 {
    Fraction {
        pigment: Srgb8,
        strength_bits: u64,
        tone: Option<Srgb8>,
    },
    Sample {
        pigment: Srgb8,
        reference: Srgb8,
        sample: Srgb8,
    },
}

impl DerivedCharacterV1 {
    pub(crate) fn new(
        pigment: Srgb8,
        strength: f64,
        tone: Option<Srgb8>,
    ) -> Result<Self, ColorIntentErrorV1> {
        if !(0.0..=1.0).contains(&strength) {
            return Err(ColorIntentErrorV1::InvalidRange);
        }
        let strength_bits = if strength == 0.0 {
            0
        } else {
            strength.to_bits()
        };
        Ok(Self::Fraction {
            pigment,
            strength_bits,
            tone,
        })
    }

    pub(crate) fn from_sample(
        pigment: Srgb8,
        reference: Srgb8,
        sample: Srgb8,
    ) -> Result<Self, ColorIntentErrorV1> {
        if reference.is_achromatic() && !sample.is_achromatic() {
            return Err(ColorIntentErrorV1::NeutralChroma);
        }
        Ok(Self::Sample {
            pigment,
            reference,
            sample,
        })
    }

    pub(crate) fn with_pigment(mut self, replacement: Srgb8) -> Self {
        let (Self::Fraction { pigment, .. } | Self::Sample { pigment, .. }) = &mut self;
        *pigment = replacement;
        self
    }

    pub(crate) fn anchor(self) -> Srgb8 {
        match self {
            Self::Sample {
                pigment,
                reference,
                sample,
            } => {
                if pigment == reference {
                    sample
                } else if sample == reference {
                    pigment
                } else {
                    LcsCoordinates::transferred_sample(reference, pigment, sample).project_srgb8()
                }
            }
            Self::Fraction {
                pigment,
                strength_bits,
                tone,
            } => {
                if tone.is_none() && (strength_bits == 1.0_f64.to_bits() || pigment.is_achromatic())
                {
                    return pigment;
                }
                let pigment = LcsCoordinates::from_srgb8(pigment, &ViewingConditions::srgb());
                tone.map_or(pigment, |sample| pigment.with_srgb8_tone(sample))
                    .attenuate(f64::from_bits(strength_bits))
                    .project_srgb8()
            }
        }
    }

    /// An independent tone preserves the source chroma. A sampled paint supplies both coordinates.
    pub(crate) fn character_anchor(mut self) -> Srgb8 {
        if let Self::Fraction { tone, .. } = &mut self {
            *tone = None;
        }
        self.anchor()
    }

    pub(crate) fn sampled(self) -> bool {
        matches!(self, Self::Sample { .. })
    }

    pub(crate) fn identity_bytes(self) -> [u8; 15] {
        let mut bytes = [0; 15];
        let pigment = match self {
            Self::Fraction {
                pigment,
                strength_bits,
                tone,
            } => {
                bytes[3..11].copy_from_slice(&strength_bits.to_le_bytes());
                if let Some(tone) = tone {
                    bytes[11] = 1;
                    bytes[12..].copy_from_slice(&tone.bytes());
                }
                pigment
            }
            Self::Sample {
                pigment,
                reference,
                sample,
            } => {
                bytes[3..6].copy_from_slice(&reference.bytes());
                bytes[11] = 2;
                bytes[12..].copy_from_slice(&sample.bytes());
                pigment
            }
        };
        bytes[..3].copy_from_slice(&pigment.bytes());
        bytes
    }
}

/// An inclusive Oklch chroma range for the encoded color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AuthoredChroma {
    /// Absolute Oklch chroma.
    Absolute([f64; 2]),
    /// Fractions of the current character's Oklch chroma, each in [0, 1].
    Relative([f64; 2]),
}

impl AuthoredChroma {
    pub(crate) fn bounds(self) -> [f64; 2] {
        match self {
            Self::Absolute(range) | Self::Relative(range) => range,
        }
    }

    fn checked(self) -> Result<Self, ColorIntentErrorV1> {
        let range = checked_range(self.bounds(), 1.0)?;
        Ok(match self {
            Self::Absolute(_) => Self::Absolute(range),
            Self::Relative(_) => Self::Relative(range),
        })
    }
}

/// Настройки геометрии в Oklch: градусы, цветность и светлота [0, 1].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct IdentityOptionsV1 {
    /// Наибольшее отклонение от оттенка опорной краски, в градусах.
    pub hue_deviation: Option<f64>,
    /// Границы цветности готового цвета.
    pub chroma: Option<AuthoredChroma>,
    /// Включённый диапазон светлоты Oklab.
    pub lightness: Option<[f64; 2]>,
}

impl IdentityOptionsV1 {
    const HUE: u8 = 1;
    const LIGHTNESS: u8 = 4;

    pub(crate) fn mask(self) -> u8 {
        let chroma = match self.chroma {
            None => 0,
            Some(AuthoredChroma::Absolute(_)) => 2,
            Some(AuthoredChroma::Relative(_)) => 8,
        };
        let declared = |present, bound| if present { bound } else { 0 };
        chroma
            | declared(self.hue_deviation.is_some(), Self::HUE)
            | declared(self.lightness.is_some(), Self::LIGHTNESS)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColorIntentErrorV1 {
    NonFinite,
    InvalidRange,
    InvalidHueDeviation,
    NeutralChroma,
    InvalidCurve,
}

/// Версия авторской политики, а не порог именования цветов человеком.
///
/// При отсутствии overrides источник сохраняет геометрическое направление
/// оттенка с окном ±18° и от 10% до 100% своей chroma. Округлённый RGB может
/// превысить верхнюю границу, только если её соблюдение до кодирования даёт
/// ровно те же bytes. Явный chroma override задаёт строгие encoded границы.
/// Точная серая ось остаётся серой; почти нейтральный цвет сохраняет оттенок.
const IDENTITY_POLICY_VERSION: u8 = 2;
const DEFAULT_HUE_DEVIATION_DEGREES: f64 = 18.0;
const DEFAULT_MINIMUM_CHROMA_FRACTION: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ColorIdentityDomainV1 {
    source: Srgb8,
    neutral: bool,
    force_neutral: bool,
    /// Which bounds the author declared. Each bound itself is stored once below.
    authored: u8,
    authored_chroma: Option<AuthoredChroma>,
    hue: f64,
    hue_deviation: f64,
    chroma: [f64; 2],
    lightness: [f64; 2],
    neutral_extent: Option<[u8; 2]>,
}

// Все float-поля проходят admission и канонизацию; NaN непредставим.
impl Eq for ColorIdentityDomainV1 {}

fn checked_range(value: [f64; 2], maximum: f64) -> Result<[f64; 2], ColorIntentErrorV1> {
    if !value.iter().all(|v| v.is_finite()) {
        return Err(ColorIntentErrorV1::NonFinite);
    }
    if value[0] < 0.0 || value[0] > value[1] || value[1] > maximum {
        return Err(ColorIntentErrorV1::InvalidRange);
    }
    Ok(value.map(|v| if v == 0.0 { 0.0 } else { v }))
}

pub(crate) fn oklab(rgb: Srgb8) -> [f64; 3] {
    srgb8_to_oklab(rgb)
}

fn chroma(lab: [f64; 3]) -> f64 {
    lab[1].hypot(lab[2])
}

fn hue(lab: [f64; 3]) -> f64 {
    lab[2].atan2(lab[1]).to_degrees()
}

fn hue_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).abs();
    d.min(360.0 - d)
}

fn contains_lightness(range: [f64; 2], value: f64) -> bool {
    range[0] <= value && value <= range[1]
}

/// Enclose the actual admitted gray codes, without assuming that lightness
/// along the quantized gray axis is monotone. Any holes remain point-checked.
fn neutral_extent(lightness: [f64; 2]) -> Option<[u8; 2]> {
    let mut admitted = srgb8_neutral_lightness()
        .iter()
        .enumerate()
        .filter(|&(_, &value)| contains_lightness(lightness, value));
    let first = admitted.next()?.0;
    let last = admitted.next_back().map_or(first, |(index, _)| index);
    Some([first as u8, last as u8])
}

impl ColorIdentityDomainV1 {
    #[cfg(test)]
    pub(crate) fn new(
        source: Srgb8,
        force_neutral: bool,
        options: IdentityOptionsV1,
    ) -> Result<Self, ColorIntentErrorV1> {
        Self::from_source_domain(source, force_neutral, options, false)
    }

    /// An explicit pigment set supplies its own family. Only authored identity limits narrow it.
    pub(crate) fn from_source_domain(
        source: Srgb8,
        force_neutral: bool,
        options: IdentityOptionsV1,
        explicit_palette: bool,
    ) -> Result<Self, ColorIntentErrorV1> {
        let hue_deviation = options.hue_deviation.unwrap_or(if explicit_palette {
            180.0
        } else {
            DEFAULT_HUE_DEVIATION_DEGREES
        });
        if !hue_deviation.is_finite() {
            return Err(ColorIntentErrorV1::NonFinite);
        }
        if !(0.0..=180.0).contains(&hue_deviation) {
            return Err(ColorIntentErrorV1::InvalidHueDeviation);
        }
        let authored_chroma = options.chroma.map(AuthoredChroma::checked).transpose()?;
        let relative = matches!(authored_chroma, Some(AuthoredChroma::Relative(_)));
        let achromatic = source.is_achromatic();
        let zero_chroma = matches!(authored_chroma, Some(AuthoredChroma::Relative([_, 0.0])));
        let neutral = force_neutral
            || zero_chroma
            || (achromatic && (!explicit_palette || hue_deviation < 180.0 || relative));
        // Ignore the matrix residual of an exact gray. A neutral domain can still constrain a colored source.
        let lab = if neutral && achromatic {
            [0.0; 3]
        } else {
            oklab(source)
        };
        let chroma = match authored_chroma {
            Some(AuthoredChroma::Absolute(range)) => range,
            Some(AuthoredChroma::Relative(range)) => range.map(|v| v * chroma(lab)),
            None if explicit_palette => [0.0, 1.0],
            None if neutral => [0.0, 0.0],
            None => [chroma(lab) * DEFAULT_MINIMUM_CHROMA_FRACTION, chroma(lab)],
        };
        if neutral && chroma[0] > 0.0 {
            return Err(ColorIntentErrorV1::NeutralChroma);
        }
        let lightness = checked_range(options.lightness.unwrap_or([0.0, 1.0]), 1.0)?;
        Ok(Self {
            source,
            neutral,
            force_neutral,
            authored: options.mask(),
            authored_chroma,
            hue: if neutral { 0.0 } else { hue(lab) },
            // A signed zero must not create a second identity.
            hue_deviation: hue_deviation.abs(),
            chroma,
            lightness,
            neutral_extent: if neutral {
                neutral_extent(lightness)
            } else {
                None
            },
        })
    }

    /// A derived weak tint is a preference, not an absolute requirement
    /// that forbids readable neutral recourse at the edge of the gamut.
    /// Explicit authored chroma bounds still apply.
    pub(crate) fn derived(mut self) -> Self {
        if self.authored_chroma.is_none() {
            self.chroma[0] = 0.0;
        }
        self
    }

    pub(crate) const fn force_neutral(&self) -> bool {
        self.force_neutral
    }

    pub(crate) const fn neutral(&self) -> bool {
        self.neutral
    }

    pub(crate) const fn source(&self) -> Srgb8 {
        self.source
    }

    /// A reused pigment may change lightness to meet local conditions. Its
    /// preferred chromatic family keeps the authored hue and chroma policy.
    pub(crate) fn chromatic_family(mut self) -> Self {
        self.authored &= !IdentityOptionsV1::LIGHTNESS;
        self.lightness = [0.0, 1.0];
        self.neutral_extent = self.neutral.then_some([0, 255]);
        self
    }

    pub(crate) fn contains(&self, rgb: Srgb8) -> bool {
        // Номинальный hue серого от round-off матриц не становится характером.
        if rgb.is_achromatic() {
            return self.chroma[0] == 0.0
                && contains_lightness(
                    self.lightness,
                    srgb8_neutral_lightness()[rgb.bytes()[0] as usize],
                );
        }
        if self.neutral {
            return false;
        }
        let lab = oklab(rgb);
        if !contains_lightness(self.lightness, lab[0]) {
            return false;
        }
        let c = chroma(lab);
        if c < self.chroma[0] || hue_distance(hue(lab), self.hue) > self.hue_deviation {
            return false;
        }
        if c <= self.chroma[1] {
            return true;
        }
        if self.authored_chroma.is_some() {
            return false;
        }
        // A weak authored tint must not become a stronger tint to pay for a
        // smaller lightness error. Preserve representable rounding: this same
        // RGB has a concrete, in-gamut source with no added authored chroma.
        // This witness is sufficient, not a full inverse-quantization search.
        let scale = self.chroma[1] / c;
        let bounded = oklab_to_srgb_linear([lab[0], lab[1] * scale, lab[2] * scale]);
        in_gamut(bounded) && srgb8_from_linear(bounded) == rgb
    }

    /// The a,b this color keeps at another lightness, as far as sRGB allows.
    /// Pure white and black therefore carry no tint.
    pub(crate) fn tint_at(&self, lightness: f64) -> [f64; 2] {
        if self.neutral {
            return [0.0; 2];
        }
        let lab = oklab(self.source);
        let [_, a, b] = lab;
        if in_gamut(oklab_to_srgb_linear([lightness, a, b])) {
            return [a, b];
        }
        let own = chroma(lab);
        if own == 0.0 {
            return [0.0; 2];
        }
        let scale = (crate::scale::max_chroma(lightness, hue(lab)) / own).min(1.0);
        [a * scale, b * scale]
    }

    /// The most saturated neighbours of the hue where the hue itself is short of chroma.
    pub(crate) fn turned(&self, lightness: f64) -> impl Iterator<Item = Srgb8> + use<> {
        let own = chroma(oklab(self.source));
        let (hue, deviation) = (self.hue, self.hue_deviation.min(DEFAULT_HUE_DEVIATION_DEGREES));
        let short = crate::scale::max_chroma(lightness, hue) < own;
        (-8..=8)
            .filter(move |&turn| short && turn != 0)
            .filter_map(move |turn| {
                let hue = hue + deviation * f64::from(turn) / 8.0;
                let c = crate::scale::max_chroma(lightness, hue).min(own);
                let (sin, cos) = hue.to_radians().sin_cos();
                let linear = oklab_to_srgb_linear([lightness, c * cos, c * sin]);
                in_gamut(linear).then(|| srgb8_from_linear(linear))
            })
    }

    pub(crate) fn tinted(&self, lightness: f64) -> Srgb8 {
        let [a, b] = self.tint_at(lightness);
        srgb8_from_linear(oklab_to_srgb_linear([lightness, a, b]))
    }

    /// Sample the representable part of the authored LCh interval on this ray.
    pub(crate) fn sample_source(&self, tone: f64, chroma: f64, angle: f64) -> Option<Srgb8> {
        let source_l = oklab(self.source)[0].clamp(self.lightness[0], self.lightness[1]);
        let end = if tone < 0.0 {
            self.lightness[0]
        } else {
            self.lightness[1]
        };
        let l = source_l + (end - source_l) * tone.abs();
        let hue = self.hue + self.hue_deviation * angle;
        let (sin, cos) = hue.to_radians().sin_cos();
        let [low, high] = self.chroma;
        let high = if in_gamut(oklab_to_srgb_linear([l, high * cos, high * sin])) {
            high
        } else {
            high.min(crate::scale::max_chroma(l, hue))
        };
        if high < low {
            return None;
        }
        let c = low + (high - low) * chroma;
        let linear = oklab_to_srgb_linear([l, c * cos, c * sin]);
        in_gamut(linear).then(|| srgb8_from_linear(linear))
    }

    /// Начальная краска для явно заданной области, которая исключает саму опору.
    /// После квантования граница может оказаться снаружи; тогда пробуем внутреннюю
    /// точку. Полный поиск и проверка конечной композиции сохраняются.
    pub(crate) fn source_in_authored_range(&self) -> Option<Srgb8> {
        if self.authored & !IdentityOptionsV1::HUE == 0 || self.contains(self.source) {
            return None;
        }
        let lab = oklab(self.source);
        let source_chroma = chroma(lab);
        let coordinate = |value: f64, [low, high]: [f64; 2], interior: bool| {
            if interior && !(low..=high).contains(&value) {
                (low + high) * 0.5
            } else {
                value.clamp(low, high)
            }
        };
        for interior in [false, true] {
            let l = coordinate(lab[0], self.lightness, interior);
            let scale = if self.neutral || source_chroma == 0.0 {
                0.0
            } else {
                coordinate(source_chroma, self.chroma, interior) / source_chroma
            };
            let source = source_tone(self.source, l, scale);
            if self.contains(source) {
                return Some(source);
            }
        }
        None
    }

    /// Консервативный ранний отказ; точный predicate остаётся у point-проверки.
    pub(crate) fn may_intersect_rgb_box(&self, lower: [u8; 3], upper: [u8; 3]) -> bool {
        if lower == upper {
            return self.contains(Srgb8::new(lower));
        }
        if self.neutral {
            let Some([first, last]) = self.neutral_extent else {
                return false;
            };
            let low = lower[0].max(lower[1]).max(lower[2]).max(first);
            let high = upper[0].min(upper[1]).min(upper[2]).min(last);
            return low <= high;
        }
        true
    }

    /// Только авторские данные и версия политики; derived floats не задают ID.
    pub(crate) fn identity_bytes(&self) -> [u8; 46] {
        let mut bytes = [0; 46];
        bytes[0] = IDENTITY_POLICY_VERSION;
        bytes[1] = u8::from(self.neutral);
        bytes[2..5].copy_from_slice(&self.source.bytes());
        bytes[5] = self.authored;
        let declared = |bound, value| {
            if self.authored & bound == 0 {
                0.0
            } else {
                value
            }
        };
        let chroma = self
            .authored_chroma
            .map_or([0.0; 2], AuthoredChroma::bounds);
        let values = [
            declared(IdentityOptionsV1::HUE, self.hue_deviation),
            chroma[0],
            chroma[1],
            declared(IdentityOptionsV1::LIGHTNESS, self.lightness[0]),
            declared(IdentityOptionsV1::LIGHTNESS, self.lightness[1]),
        ];
        for (slot, value) in bytes[6..].chunks_exact_mut(8).zip(values) {
            slot.copy_from_slice(&value.to_bits().to_le_bytes());
        }
        bytes
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToneSourceV1<T> {
    Input(T),
    Backdrop,
}

/// An explicit local tone either follows a response curve or retains the
/// visible color of this occurrence in the authored material composition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ToneIntentV1 {
    Curve(ToneCurveV1),
    Reference,
}

impl ToneIntentV1 {
    /// Ordered legacy selection scores emitted RGB8. A reference appearance
    /// or a curve on a moving backdrop needs the continuous composition.
    pub(crate) fn requires_joint_selection(&self) -> bool {
        match self {
            Self::Reference => true,
            Self::Curve(curve) => matches!(curve.source(), ToneSourceV1::Backdrop),
        }
    }

    pub(crate) fn curve(&self) -> Option<&ToneCurveV1> {
        match self {
            Self::Curve(curve) => Some(curve),
            Self::Reference => None,
        }
    }

    pub(crate) fn try_clone_v1(&self) -> Result<Self, std::collections::TryReserveError> {
        match self {
            Self::Curve(curve) => Ok(Self::Curve(curve.try_clone_v1()?)),
            Self::Reference => Ok(Self::Reference),
        }
    }
}

/// Map the lightness of the declared context to the preferred visible lightness.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ToneCurveV1 {
    source: ToneSourceV1<u32>,
    stops: Vec<[f64; 2]>,
}

impl Eq for ToneCurveV1 {}

impl ToneCurveV1 {
    pub(crate) fn try_clone_v1(&self) -> Result<Self, std::collections::TryReserveError> {
        let mut stops = Vec::new();
        stops.try_reserve_exact(self.stops.len())?;
        stops.extend_from_slice(&self.stops);
        Ok(Self {
            source: self.source,
            stops,
        })
    }

    pub(crate) fn new(input: u32, stops: Vec<[f64; 2]>) -> Result<Self, ColorIntentErrorV1> {
        Self::with_source(ToneSourceV1::Input(input), stops)
    }

    pub(crate) fn with_source(
        source: ToneSourceV1<u32>,
        mut stops: Vec<[f64; 2]>,
    ) -> Result<Self, ColorIntentErrorV1> {
        if stops.len() < 2 {
            return Err(ColorIntentErrorV1::InvalidCurve);
        }
        for stop in &mut stops {
            if !stop.iter().all(|v| v.is_finite()) {
                return Err(ColorIntentErrorV1::NonFinite);
            }
            if !stop.iter().all(|v| (0.0..=1.0).contains(v)) {
                return Err(ColorIntentErrorV1::InvalidCurve);
            }
            for value in stop {
                if *value == 0.0 {
                    *value = 0.0;
                }
            }
        }
        if stops[0][0] != 0.0
            || stops[stops.len() - 1][0] != 1.0
            || stops.windows(2).any(|pair| pair[0][0] >= pair[1][0])
        {
            return Err(ColorIntentErrorV1::InvalidCurve);
        }
        Ok(Self { source, stops })
    }

    pub(crate) fn replace_input(&mut self, port: u32) {
        self.source = ToneSourceV1::Input(port);
    }

    pub(crate) const fn source(&self) -> ToneSourceV1<u32> {
        self.source
    }

    pub(crate) fn stops(&self) -> &[[f64; 2]] {
        &self.stops
    }

    pub(crate) fn preferred_lightness(&self, backdrop: Srgb8) -> f64 {
        let lightness = oklab(backdrop)[0].clamp(0.0, 1.0);
        let upper = self.stops.partition_point(|stop| stop[0] < lightness);
        if upper == 0 {
            return self.stops[0][1];
        }
        if upper == self.stops.len() {
            return self.stops[upper - 1][1];
        }
        let [x0, y0] = self.stops[upper - 1];
        let [x1, y1] = self.stops[upper];
        let t = (lightness - x0) / (x1 - x0);
        // Convex interpolation prevents overshoot even for opposite-sign slope.
        (1.0 - t) * y0 + t * y1
    }

    pub(crate) fn preferred_color(&self, source: Srgb8, backdrop: Srgb8) -> Srgb8 {
        color_at_lightness(source, self.preferred_lightness(backdrop))
    }
}

fn in_gamut(rgb: [f64; 3]) -> bool {
    rgb.iter().all(|v| (0.0..=1.0).contains(v))
}

/// Численная опора поиска: переносит hue/chroma источника на заданную светлоту.
/// Gamut compression уменьшает chroma по одному лучу, не вращая hue.
///
/// Эта опора не сужает пространство решения и не является прошедшим result.
/// Solver проверяет полученные bytes теми же constraints, что любой RGB-кандидат.
pub(crate) fn color_at_lightness(source: Srgb8, lightness: f64) -> Srgb8 {
    source_tone(source, lightness, 1.0)
}

pub(crate) fn source_tone(source: Srgb8, lightness: f64, chroma_scale: f64) -> Srgb8 {
    debug_assert!(lightness.is_finite() && (0.0..=1.0).contains(&lightness));
    debug_assert!(chroma_scale.is_finite() && chroma_scale >= 0.0);
    if lightness == 0.0 {
        return Srgb8::new([0; 3]);
    }
    if lightness == 1.0 {
        return Srgb8::new([255; 3]);
    }
    if source.is_achromatic() || chroma_scale == 0.0 {
        return srgb8_from_linear([lightness * lightness * lightness; 3]);
    }
    let [_, a, b] = oklab(source);
    let project = |scale| oklab_to_srgb_linear([lightness, a * scale, b * scale]);
    let uncompressed = project(chroma_scale);
    if in_gamut(uncompressed) {
        return srgb8_from_linear(uncompressed);
    }
    let mut lower = 0.0;
    let mut upper = chroma_scale;
    let mut rgb = project(lower);
    // 64 bisections exceed the 53-bit significand on this bounded interval.
    // Stopping when adjacent endpoints share a midpoint avoids useless work.
    for _ in 0..64 {
        let middle = (lower + upper) * 0.5;
        if middle == lower || middle == upper {
            break;
        }
        let candidate = project(middle);
        if in_gamut(candidate) {
            lower = middle;
            rgb = candidate;
        } else {
            upper = middle;
        }
    }
    srgb8_from_linear(rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_character_keeps_independent_authorial_coordinates() -> Result<(), String> {
        let pigment = Srgb8::new([255, 59, 48]);
        let tone = Srgb8::new([16, 16, 18]);
        let derived = |pigment, strength, tone| {
            DerivedCharacterV1::new(pigment, strength, tone)
                .map_err(|e| format!("character: {e:?}"))
        };
        let character = derived(pigment, 0.12, Some(tone))?;
        // Reference fixture in tests/lcs_coordinates.rs is evaluated before
        // any Program constraint, at the documented sRGB viewing conditions.
        assert_eq!(character.anchor(), Srgb8::new([22, 14, 13]));
        let changed = character.with_pigment(Srgb8::new([0, 122, 255]));
        assert_ne!(changed.anchor(), character.anchor());
        assert_ne!(changed.identity_bytes(), character.identity_bytes());
        assert_eq!(derived(pigment, 1.0, None)?.anchor(), pigment);
        assert!(derived(pigment, 0.0, Some(tone))?.anchor().is_achromatic());
        assert!(derived(pigment, f64::NAN, Some(tone)).is_err());

        let gray = Srgb8::new([111; 3]);
        assert_eq!(derived(gray, 0.72, None)?.anchor(), gray);
        assert_eq!(
            derived(gray, 0.72, Some(tone))?.anchor(),
            derived(pigment, 0.0, Some(tone))?.anchor()
        );
        let at_pigment = derived(pigment, 0.12, None)?.anchor();
        assert!(!at_pigment.is_achromatic());
        for extreme in [Srgb8::new([0; 3]), Srgb8::new([255; 3])] {
            let retone = derived(pigment, 0.12, Some(extreme))?;
            assert_eq!(retone.anchor(), extreme);
            assert_eq!(retone.character_anchor(), at_pigment);
        }
        Ok(())
    }

    #[test]
    fn sampled_character_transports_tone_and_the_chromatic_ratio() -> Result<(), String> {
        let original = Srgb8::new([0, 144, 255]);
        let next = Srgb8::new([74, 130, 20]);
        let edited = |a, b, s| {
            DerivedCharacterV1::from_sample(b, a, s)
                .map_err(|error| format!("relative sample: {error:?}"))
        };
        let vc = ViewingConditions::srgb();
        let lcs = |rgb| LcsCoordinates::from_srgb8(rgb, &vc);
        let a = lcs(original);
        let b = lcs(next);
        let neutral = Srgb8::new([121; 3]);
        assert!(edited(neutral, next, original).is_err());
        assert_eq!(edited(neutral, next, neutral)?.anchor(), next);
        assert!(
            edited(neutral, next, Srgb8::new([60; 3]))?
                .anchor()
                .is_achromatic()
        );
        let to = |sample| LcsCoordinates::transferred_sample(original, next, sample);
        for code in [
            [4, 45, 94],
            [42, 130, 250],
            [197, 228, 255],
            [95; 3],
            [0; 3],
            [255; 3],
        ] {
            let sample = Srgb8::new(code);
            assert_eq!(edited(original, original, sample)?.anchor(), sample);
            assert_eq!(edited(original, next, original)?.anchor(), next);
            assert!(edited(original, neutral, sample)?.anchor().is_achromatic());
            let before = lcs(sample);
            let after = to(sample);
            // Independent polar representation checks rotation and dilation before gamut projection.
            let close = |x: f64, y: f64| (x - y).abs() < 1.0e-9;
            assert!(close(
                after.chroma() * a.chroma(),
                before.chroma() * b.chroma()
            ));
            if let (Some(h0), Some(h1), Some(ha), Some(hb)) =
                (before.hue(), after.hue(), a.hue(), b.hue())
            {
                let angle = (h1 - hb - h0 + ha).to_radians();
                assert!(close(angle.cos(), 1.0) && close(angle.sin(), 0.0));
            }
            let endpoint = if before.jp() < a.jp() { 0.0 } else { 100.0 };
            assert!(close(
                (before.jp() - endpoint) * (b.jp() - endpoint),
                (after.jp() - endpoint) * (a.jp() - endpoint)
            ));
            let recipe = edited(original, next, sample)?;
            assert_eq!(recipe.character_anchor(), recipe.anchor());
            assert_eq!(recipe.with_pigment(original).anchor(), sample);
        }
        let a = edited(original, next, neutral)?;
        let b = edited(Srgb8::new([0, 143, 255]), next, neutral)?;
        assert_ne!(a.identity_bytes(), b.identity_bytes());
        Ok(())
    }

    #[test]
    fn identity_preserves_source_direction_without_using_the_role_name() -> Result<(), String> {
        let blue = ColorIdentityDomainV1::new(
            Srgb8::new([0, 103, 244]),
            false,
            IdentityOptionsV1::default(),
        )
        .map_err(|error| format!("blue identity: {error:?}"))?;
        assert!(blue.contains(blue.source()));
        assert!(blue.contains(Srgb8::new([90, 155, 255])));
        assert!(!blue.contains(Srgb8::new([244, 103, 0])));
        assert!(!blue.contains(Srgb8::new([128; 3])));
        assert!(!blue.contains(Srgb8::new([0; 3])));
        Ok(())
    }

    #[test]
    fn identity_does_not_amplify_a_tint_without_an_authored_override() -> Result<(), String> {
        let source = Srgb8::new([239, 230, 216]);
        let expanded = Srgb8::new([222, 216, 189]);
        let identity = ColorIdentityDomainV1::new(source, false, Default::default())
            .map_err(|error| format!("authored tint: {error:?}"))?;
        assert!(identity.contains(source));
        assert!(identity.contains(Srgb8::new([222, 215, 202])));
        assert!(!identity.contains(expanded));
        let explicit = ColorIdentityDomainV1::new(
            source,
            false,
            IdentityOptionsV1 {
                chroma: Some(AuthoredChroma::Absolute([0.0, 1.0])),
                ..Default::default()
            },
        )
        .map_err(|error| format!("expanded authored domain: {error:?}"))?;
        assert!(explicit.contains(expanded));
        Ok(())
    }

    #[test]
    fn pigment_family_retains_authored_hue_and_chroma_across_lightness() -> Result<(), String> {
        let tint = Srgb8::new([239, 230, 216]);
        let admitted = Srgb8::new([222, 215, 202]);
        let expanded = Srgb8::new([222, 216, 189]);
        for (source, member, nonmember) in [
            (tint, admitted, expanded),
            (Srgb8::new([128; 3]), Srgb8::new([117; 3]), admitted),
        ] {
            let visible = ColorIdentityDomainV1::new(
                source,
                false,
                IdentityOptionsV1 {
                    lightness: Some([0.0, 0.1]),
                    ..Default::default()
                },
            )
            .map_err(|error| format!("authored identity: {error:?}"))?;
            assert!(!visible.contains(member));
            let family = visible.chromatic_family();
            assert!(family.contains(member));
            assert!(!family.contains(nonmember));
            assert!(family.may_intersect_rgb_box(member.bytes(), member.bytes()));
        }
        Ok(())
    }

    #[test]
    fn non_expansion_keeps_representable_dark_tints_without_a_numeric_slack() -> Result<(), String>
    {
        let source = Srgb8::new([250, 250, 251]);
        let identity = ColorIdentityDomainV1::new(source, false, Default::default())
            .map_err(|error| format!("weak tint: {error:?}"))?;
        let strict = ColorIdentityDomainV1::new(
            source,
            false,
            IdentityOptionsV1 {
                chroma: Some(AuthoredChroma::Absolute([0.0, chroma(oklab(source))])),
                ..Default::default()
            },
        )
        .map_err(|error| format!("strict encoded chroma: {error:?}"))?;
        for rgb in [[6, 6, 7], [10, 10, 11], [63, 63, 64], [128, 128, 129]] {
            let candidate = Srgb8::new(rgb);
            assert!(identity.contains(candidate), "{rgb:?}");
            assert!(!strict.contains(candidate), "{rgb:?}");
        }
        assert!(!identity.contains(Srgb8::new([63; 3])));
        Ok(())
    }

    #[test]
    fn relative_chroma_is_an_encoded_range_of_the_current_character() -> Result<(), String> {
        let range = [2.0 / 3.0, 1.0];
        let options = |chroma| IdentityOptionsV1 {
            chroma: Some(chroma),
            ..Default::default()
        };
        let relative = options(AuthoredChroma::Relative(range));
        for rgb in [[22, 138, 242], [98, 122, 135], [250, 250, 251], [119; 3]] {
            let source = Srgb8::new(rgb);
            let c = if source.is_achromatic() {
                0.0
            } else {
                chroma(oklab(source))
            };
            let absolute = options(AuthoredChroma::Absolute(range.map(|fraction| fraction * c)));
            for palette in [true, false] {
                let domain = |options| {
                    ColorIdentityDomainV1::from_source_domain(source, false, options, palette)
                        .map_err(|error| format!("identity: {error:?}"))
                };
                let rel = domain(relative)?.derived();
                let abs = domain(absolute)?.derived();
                assert!(rel.contains(source));
                assert_ne!(rel.identity_bytes(), abs.identity_bytes());
                for candidate in (0..=255).map(|v| [v; 3]).chain([
                    [6, 6, 7],
                    [98, 122, 135],
                    [202, 235, 255],
                    [22, 138, 242],
                ]) {
                    assert_eq!(
                        rel.contains(Srgb8::new(candidate)),
                        abs.contains(Srgb8::new(candidate)),
                        "{rgb:?}, {candidate:?}"
                    );
                }
                assert_eq!(rel.contains(Srgb8::new([0; 3])), source.is_achromatic());
            }
        }
        for range in [[0.8, 0.2], [-0.1, 0.3], [0.0, 1.1], [0.0, f64::NAN]] {
            assert!(
                ColorIdentityDomainV1::new(
                    Srgb8::new([128; 3]),
                    false,
                    options(AuthoredChroma::Relative(range))
                )
                .is_err()
            );
        }
        let blue = Srgb8::new([22, 138, 242]);
        assert_eq!(
            ColorIdentityDomainV1::new(blue, true, relative),
            Err(ColorIntentErrorV1::NeutralChroma)
        );
        let gray_domain =
            ColorIdentityDomainV1::new(blue, false, options(AuthoredChroma::Relative([0.0; 2])))
                .map_err(|error| format!("zero chroma: {error:?}"))?;
        assert!(gray_domain.neutral());
        assert!(!gray_domain.contains(blue));
        for v in 0..=255 {
            assert!(gray_domain.contains(Srgb8::new([v; 3])));
        }
        Ok(())
    }

    #[test]
    fn neutral_is_an_exact_gray_locus_not_a_noisy_angle() -> Result<(), String> {
        let neutral =
            ColorIdentityDomainV1::new(Srgb8::new([128; 3]), false, IdentityOptionsV1::default())
                .map_err(|error| format!("neutral identity: {error:?}"))?;
        for channel in 0..=255 {
            assert!(neutral.contains(Srgb8::new([channel; 3])));
        }
        assert!(!neutral.contains(Srgb8::new([128, 128, 129])));
        assert!(!neutral.may_intersect_rgb_box([0, 100, 200], [20, 120, 220]));
        assert!(neutral.may_intersect_rgb_box([100, 90, 80], [120, 130, 140]));
        Ok(())
    }

    #[test]
    fn neutral_region_admission_uses_exact_gray_codes() -> Result<(), String> {
        for gray in 0..=255_u8 {
            let point = Srgb8::new([gray; 3]);
            let lightness = oklab(point)[0];
            let domain = ColorIdentityDomainV1::new(
                Srgb8::new([128; 3]),
                false,
                IdentityOptionsV1 {
                    lightness: Some([lightness; 2]),
                    ..Default::default()
                },
            )
            .map_err(|error| format!("neutral identity: {error:?}"))?;
            assert!(domain.contains(point));
            for other in 0..=255_u8 {
                let expected = oklab(Srgb8::new([other; 3]))[0] == lightness;
                assert_eq!(domain.contains(Srgb8::new([other; 3])), expected);
                if expected {
                    assert!(domain.may_intersect_rgb_box([other, 0, 0], [255, other, 255]));
                }
            }
        }
        let empty = ColorIdentityDomainV1::new(
            Srgb8::new([128; 3]),
            false,
            IdentityOptionsV1 {
                lightness: Some([0.0001, 0.0002]),
                ..Default::default()
            },
        )
        .map_err(|error| format!("neutral identity: {error:?}"))?;
        assert!(!empty.may_intersect_rgb_box([0; 3], [255; 3]));
        Ok(())
    }

    #[test]
    fn hue_wrap_has_the_short_distance() {
        assert_eq!(hue_distance(-179.0, 179.0), 2.0);
        assert_eq!(hue_distance(179.0, -179.0), 2.0);
        assert_eq!(hue_distance(0.0, 180.0), 180.0);
    }

    #[test]
    fn invalid_identity_settings_do_not_become_a_default() {
        let source = Srgb8::new([0, 103, 244]);
        for value in [f64::NAN, f64::INFINITY, -f64::INFINITY] {
            assert_eq!(
                ColorIdentityDomainV1::new(
                    source,
                    false,
                    IdentityOptionsV1 {
                        hue_deviation: Some(value),
                        ..Default::default()
                    }
                ),
                Err(ColorIntentErrorV1::NonFinite),
            );
        }
        for range in [[0.8, 0.2], [-0.1, 0.5], [0.0, 1.1]] {
            assert_eq!(
                ColorIdentityDomainV1::new(
                    source,
                    false,
                    IdentityOptionsV1 {
                        lightness: Some(range),
                        ..Default::default()
                    }
                ),
                Err(ColorIntentErrorV1::InvalidRange),
            );
        }
        assert_eq!(
            ColorIdentityDomainV1::new(
                source,
                true,
                IdentityOptionsV1 {
                    chroma: Some(AuthoredChroma::Absolute([0.1, 0.2])),
                    ..Default::default()
                }
            ),
            Err(ColorIntentErrorV1::NeutralChroma),
        );
    }

    #[test]
    fn policy_identity_canonicalizes_zero_and_keeps_explicit_choices() -> Result<(), String> {
        let source = Srgb8::new([0, 103, 244]);
        let make = |value| -> Result<[u8; 46], String> {
            Ok(ColorIdentityDomainV1::new(
                source,
                false,
                IdentityOptionsV1 {
                    hue_deviation: Some(value),
                    chroma: Some(AuthoredChroma::Absolute([value, 1.0])),
                    lightness: Some([value, 1.0]),
                },
            )
            .map_err(|error| format!("explicit identity: {error:?}"))?
            .identity_bytes())
        };
        assert_eq!(make(0.0)?, make(-0.0)?);
        assert_ne!(
            make(0.0)?,
            ColorIdentityDomainV1::new(source, false, IdentityOptionsV1::default())
                .map_err(|error| format!("default identity: {error:?}"))?
                .identity_bytes()
        );
        Ok(())
    }

    #[test]
    fn client_curve_allows_different_surface_orders() -> Result<(), String> {
        let first = ToneCurveV1::new(7, vec![[0.0, 0.12], [1.0, 0.96]])
            .map_err(|error| format!("first curve: {error:?}"))?;
        let second = ToneCurveV1::new(7, vec![[0.0, 0.20], [1.0, 1.0]])
            .map_err(|error| format!("second curve: {error:?}"))?;
        let dark = Srgb8::new([0; 3]);
        let light = Srgb8::new([255; 3]);
        let neutral = Srgb8::new([128; 3]);
        assert!(
            first.preferred_color(neutral, dark).bytes()[0]
                < second.preferred_color(neutral, dark).bytes()[0]
        );
        assert!(
            first.preferred_color(neutral, light).bytes()[0]
                < second.preferred_color(neutral, light).bytes()[0]
        );
        assert_eq!(first.source(), ToneSourceV1::Input(7));
        assert_eq!(first.stops().len(), 2);
        Ok(())
    }

    #[test]
    fn curve_rejects_holes_duplicate_knots_and_nonfinite_values() {
        for stops in [
            vec![],
            vec![[0.0, 0.3]],
            vec![[0.1, 0.3], [1.0, 0.8]],
            vec![[0.0, 0.3], [0.5, 0.8]],
            vec![[0.0, 0.3], [0.0, 0.4], [1.0, 0.8]],
            vec![[0.0, 0.3], [1.0, 1.1]],
        ] {
            assert_eq!(
                ToneCurveV1::new(0, stops),
                Err(ColorIntentErrorV1::InvalidCurve)
            );
        }
        assert_eq!(
            ToneCurveV1::new(0, vec![[0.0, 0.3], [1.0, f64::NAN]]),
            Err(ColorIntentErrorV1::NonFinite)
        );
    }

    #[test]
    fn tonal_seeds_are_opaque_bytes_and_keep_a_useful_blue_path() -> Result<(), String> {
        let source = Srgb8::new([0, 103, 244]);
        let default_identity = ColorIdentityDomainV1::new(source, false, Default::default())
            .map_err(|error| format!("default blue identity: {error:?}"))?;
        assert!(!default_identity.contains(Srgb8::new([16, 111, 253])));
        assert!(default_identity.contains(Srgb8::new([16, 111, 252])));
        // A tonal hint is not an admitted result. Its encoded chroma can
        // exceed the source after quantization; the selector checks the
        // declared domain and can choose an adjacent, admissible RGB instead.
        let identity = ColorIdentityDomainV1::new(
            source,
            false,
            IdentityOptionsV1 {
                chroma: Some(AuthoredChroma::Absolute([0.0, 1.0])),
                ..Default::default()
            },
        )
        .map_err(|error| format!("blue identity: {error:?}"))?;
        let mut previous = 0.0;
        for step in 1..255 {
            let candidate = color_at_lightness(source, f64::from(step) / 255.0);
            let l = oklab(candidate)[0];
            // Quantization can merge adjacent lightness steps but cannot cause
            // an appreciable reversal on this fixed-hue path.
            assert!(l + 0.004 >= previous);
            previous = l;
            if (64..=230).contains(&step) {
                assert!(identity.contains(candidate), "step {step}: {candidate:?}");
            }
        }
        assert_eq!(color_at_lightness(source, 0.0), Srgb8::new([0; 3]));
        assert_eq!(color_at_lightness(source, 1.0), Srgb8::new([255; 3]));
        Ok(())
    }
}
