//! **Labpics Colors Space (LCS)**: neutral-centred, editable SDR geometry.
//!
//! [`LcsCoordinates`] binds one triple to its viewing conditions. The deprecated
//! [`LcsColor`] below retains the numeric contract of the old solver curves;
//! it is not another editable geometry.

use crate::spaces::srgb::{
    D65_WHITE, srgb_linear_from_srgb8, srgb_to_xyz, srgb8_from_linear, xyz_to_srgb,
};
use crate::spaces::{cam16, oklab, vc::ViewingConditions};
use crate::{CurvePosition, Srgb8};

mod sdk;
pub use sdk::{LcsPoint, LcsViewing};

/// D65-relative sRGB geometry in the viewing conditions used to form the point.
/// `J′` is CAM16-UCS lightness; `(u, v)` is its rectangular chromatic vector
/// measured from the physical D65 gray at the same `J′`. No source RGB, second
/// hue, or profile-dependent output mapping is stored in the point.
#[derive(Debug, Clone, Copy)]
pub struct LcsCoordinates {
    jp: f64,
    uv: [f64; 2],
    vc: ViewingConditions,
}

/// An editable request need not have a physical inverse or fit the sRGB gamut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LcsCoordinateError {
    /// J′ was outside [0, 100], or the chromatic magnitude was non-finite.
    InvalidCoordinates,
    /// The arbitrary linear input was not a finite point of the sRGB cube.
    InvalidLinearSrgb,
    /// No finite XYZ on the invertible CAM16 branch corresponds to the request.
    OutsideModelDomain,
    /// Interpolation requires two points expressed under the same conditions.
    DifferentViewingConditions,
    /// A raw interpolation fraction was non-finite or outside [0, 1].
    InvalidInterpolationPosition,
}

impl std::fmt::Display for LcsCoordinateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidCoordinates => "LCS requires finite coordinates and J′ in [0, 100]",
            Self::InvalidLinearSrgb => "LCS requires linear sRGB channels in [0, 1]",
            Self::OutsideModelDomain => "coordinates are outside the invertible CAM16 domain",
            Self::DifferentViewingConditions => {
                "cannot interpolate between different viewing conditions"
            }
            Self::InvalidInterpolationPosition => "LCS interpolation requires a fraction in [0, 1]",
        })
    }
}

impl std::error::Error for LcsCoordinateError {}

impl LcsCoordinates {
    /// An unquantised coordinate request. A finite request is not by itself a
    /// physical colour; use `to_xyz` for the unprojected, fallible inverse.
    pub fn new(jp: f64, uv: [f64; 2], vc: &ViewingConditions) -> Result<Self, LcsCoordinateError> {
        if !(0.0..=100.0).contains(&jp) || !uv[0].hypot(uv[1]).is_finite() {
            return Err(LcsCoordinateError::InvalidCoordinates);
        }
        Ok(Self { jp, uv, vc: *vc })
    }

    pub fn from_srgb8(rgb: Srgb8, vc: &ViewingConditions) -> Self {
        Self::from_unit_linear_srgb(srgb_linear_from_srgb8(rgb), vc)
    }

    pub fn from_linear_srgb(
        rgb: [f64; 3],
        vc: &ViewingConditions,
    ) -> Result<Self, LcsCoordinateError> {
        if !rgb.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err(LcsCoordinateError::InvalidLinearSrgb);
        }
        Ok(Self::from_unit_linear_srgb(rgb, vc))
    }

    fn from_unit_linear_srgb(rgb: [f64; 3], vc: &ViewingConditions) -> Self {
        let (jp, a, b) = Self::raw_ucs(rgb, vc);
        let uv = if rgb[0] == rgb[1] && rgb[0] == rgb[2] {
            [0.0; 2]
        } else {
            let y = Self::gray_y(jp, vc);
            let [na, nb] = Self::neutral_uv(y, vc);
            [a - na, b - nb]
        };
        Self { jp, uv, vc: *vc }
    }

    fn raw_ucs(rgb: [f64; 3], vc: &ViewingConditions) -> (f64, f64, f64) {
        let xyz = if rgb[0] == rgb[1] && rgb[0] == rgb[2] {
            D65_WHITE.map(|w| w * rgb[0])
        } else {
            srgb_to_xyz(rgb)
        };
        let (j, m, h) = cam16::forward(xyz, vc);
        // CAT16 × sRGB has positive entries, so J′ on the cube is monotone in
        // every channel. The clamp only removes arithmetic endpoint round-off.
        let jp = cam16::ucs_j(j).clamp(0.0, 100.0);
        let [a, b] = cam16::ucs_ab(cam16::ucs_m(m), h);
        (jp, a, b)
    }

    /// Retone in this coordinate system, retaining the centred chromatic vector.
    pub fn with_srgb8_tone(self, sample: Srgb8) -> Self {
        let (jp, _, _) = Self::raw_ucs(srgb_linear_from_srgb8(sample), &self.vc);
        Self { jp, ..self }
    }

    /// Retain tone position on either side of the reference and map its centred
    /// chromatic vector to the edited pigment by a similarity in the LCS plane.
    pub(crate) fn transferred_sample(reference: Srgb8, edited: Srgb8, sample: Srgb8) -> Self {
        let vc = ViewingConditions::srgb();
        let from = Self::from_srgb8(reference, &vc);
        let to = Self::from_srgb8(edited, &vc);
        let sample = Self::from_srgb8(sample, &vc);
        let jp = if sample.jp < from.jp {
            (sample.jp / from.jp) * to.jp
        } else if sample.jp > from.jp {
            to.jp + ((sample.jp - from.jp) / (100.0 - from.jp)) * (100.0 - to.jp)
        } else {
            to.jp
        };
        let uv = if sample.uv == [0.0; 2] || to.uv == [0.0; 2] {
            [0.0; 2]
        } else {
            let [a, b] = from.uv;
            let [x, y] = sample.uv;
            let norm_squared = a * a + b * b;
            // Admission rejects a chromatic sample relative to an achromatic pigment.
            debug_assert!(norm_squared > 0.0);
            let real = (x * a + y * b) / norm_squared;
            let imag = (y * a - x * b) / norm_squared;
            [
                to.uv[0] * real - to.uv[1] * imag,
                to.uv[1] * real + to.uv[0] * imag,
            ]
        };
        Self { jp, uv, vc }
    }

    /// Scale the centred vector by an already admitted fraction in [0, 1].
    pub(crate) fn attenuate(self, strength: f64) -> Self {
        debug_assert!((0.0..=1.0).contains(&strength));
        Self {
            uv: self.uv.map(|v| v * strength),
            ..self
        }
    }

    pub const fn jp(self) -> f64 {
        self.jp
    }

    pub const fn uv(self) -> [f64; 2] {
        self.uv
    }

    pub fn chroma(self) -> f64 {
        self.uv[0].hypot(self.uv[1])
    }

    /// Hue of the centred vector in degrees [0, 360), absent at the origin.
    pub fn hue(self) -> Option<f64> {
        if self.uv == [0.0; 2] {
            return None;
        }
        let angle = self.uv[1].atan2(self.uv[0]).to_degrees().rem_euclid(360.0);
        Some(if angle == 0.0 || angle == 360.0 {
            0.0
        } else {
            angle
        })
    }

    /// Cartesian interpolation: the straight segment need not lie in gamut.
    /// Mixing viewing conditions requires an explicit choice of stimulus or
    /// appearance to preserve; this operation never makes that choice.
    pub fn interpolate(
        self,
        other: Self,
        position: CurvePosition,
    ) -> Result<Self, LcsCoordinateError> {
        if !self.vc.same_appearance_as(other.vc) {
            return Err(LcsCoordinateError::DifferentViewingConditions);
        }
        let t = position.get();
        let lerp = |a: f64, b: f64| (1.0 - t) * a + t * b;
        Self::new(
            lerp(self.jp, other.jp).clamp(0.0, 100.0),
            std::array::from_fn(|i| lerp(self.uv[i], other.uv[i])),
            &self.vc,
        )
    }

    /// Analytic CAM16 inverse with the neutral offset restored. The result is
    /// D65-relative XYZ (white Y = 1) on the mathematical model branch. This
    /// does not imply that the stimulus can be emitted by sRGB or any device.
    pub fn to_xyz(self) -> Result<[f64; 3], LcsCoordinateError> {
        let y = Self::gray_y(self.jp, &self.vc);
        if self.uv == [0.0; 2] {
            return Ok(D65_WHITE.map(|w| w * y));
        }
        if self.jp == 0.0 {
            return Err(LcsCoordinateError::OutsideModelDomain);
        }
        self.inverse_at(self.uv, Self::neutral_uv(y, &self.vc))
            .ok_or(LcsCoordinateError::OutsideModelDomain)
    }

    /// Deliberately lossy gamut mapping. Keep J′ and the centred hue; if needed
    /// reduce chroma along the ray to a feasible point near a gamut boundary.
    /// This is not a claim that every slice is convex or of a global maximum.
    pub fn project_linear_srgb(self) -> [f64; 3] {
        let y = Self::gray_y(self.jp, &self.vc);
        if self.uv == [0.0; 2] || self.jp == 0.0 || self.jp == 100.0 {
            return [y; 3];
        }
        let offset = Self::neutral_uv(y, &self.vc);
        let project = |uv| {
            let rgb = xyz_to_srgb(self.inverse_at(uv, offset)?);
            // SSOT-TRACKED: empirical inventory #55, numerical margin only.
            const FACE_ROUNDOFF: f64 = 1.0e-12;
            rgb.iter()
                .all(|v| (-FACE_ROUNDOFF..=1.0 + FACE_ROUNDOFF).contains(v))
                .then(|| rgb.map(|v| v.clamp(0.0, 1.0)))
        };
        if let Some(rgb) = project(self.uv) {
            return rgb;
        }
        let extent = self.uv[0].abs().max(self.uv[1].abs());
        let direction = self.uv.map(|v| v / extent);
        let at = |radius| project(direction.map(|v| v * radius));
        let mut rgb = [y; 3];
        let (mut lower, mut upper) = (0.0, extent);
        if extent > 128.0 {
            // Very large authored requests need an exponential bracket before
            // the usual bisection can resolve a display-sized chroma.
            let (mut low_exp, mut high_exp) = (0, extent.log2().ceil() as i32);
            while high_exp - low_exp > 1 {
                let exp = (low_exp + high_exp) / 2;
                let trial = 2.0_f64.powi(exp);
                if let Some(candidate) = at(trial) {
                    low_exp = exp;
                    lower = trial;
                    rgb = candidate;
                } else {
                    high_exp = exp;
                    upper = trial;
                }
            }
        }
        for _ in 0..32 {
            let middle = lower + (upper - lower) * 0.5;
            if let Some(candidate) = at(middle) {
                lower = middle;
                rgb = candidate;
            } else {
                upper = middle;
            }
        }
        rgb
    }

    /// Quantise the explicitly projected linear result through the output profile.
    pub fn project_srgb8(self) -> Srgb8 {
        srgb8_from_linear(self.project_linear_srgb())
    }

    fn gray_y(jp: f64, vc: &ViewingConditions) -> f64 {
        if jp == 100.0 {
            1.0
        } else {
            cam16::gray_y(cam16::ucs_j_inv(jp), vc)
        }
    }

    fn neutral_uv(y: f64, vc: &ViewingConditions) -> [f64; 2] {
        let (_, m, h) = cam16::forward(D65_WHITE.map(|v| y * v), vc);
        cam16::ucs_ab(cam16::ucs_m(m), h)
    }

    fn inverse_at(self, [u, v]: [f64; 2], [na, nb]: [f64; 2]) -> Option<[f64; 3]> {
        let [a, b] = [u + na, v + nb];
        let j = cam16::ucs_j_inv(self.jp);
        let m = cam16::ucs_m_inv(a.hypot(b));
        cam16::inverse(j, m, b.atan2(a).to_degrees(), &self.vc)
    }
}

/// Физическое подмногообразие, сохраняемое преобразованиями до эмиссии.
///
/// Тип закрыт: клиент описывает стимул, а не флаги реализации. Locus не даёт
/// матричному округлению изобрести хроматическое направление там, где его нет в
/// точном encoded-источнике.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PhysicalLocus {
    General,
    SrgbGrayAxis,
}

/// Все поля оттенка (`h_ok`, `h_cam`) хранятся в **градусах** `[0, 360)`.
/// Радианы используются только непосредственно в тригонометрических вызовах.
///
/// Координаты доступны извне только для чтения: `locus` фиксирует физический
/// инвариант представления. Независимое изменение одной координаты заставило бы
/// преобразование и измерение видеть разные цвета.
///
/// ```compile_fail
/// use labcolors_core::LcsColor;
/// let mut color = LcsColor::from_hex("#808080").unwrap();
/// color.s = 1.0;
/// ```
///
/// # Граница применения
/// `LcsColor` сохраняется для интерполяции кривых решателя. Новые проверяемые
/// цветовые графы создаются через публичный
/// [`crate::program_wire::compile_program_wire_v1`]. Контекстное представление
/// цвета внутри Program не является отдельным публичным API.
#[deprecated(
    since = "0.0.0-f01",
    note = "For new color-contract graphs use program_wire::compile_program_wire_v1; \
            LcsColor remains available for solver curve interpolation."
)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LcsColor {
    jp: f64,
    h_ok: f64,
    /// Internal reparameterisation of CAM16-UCS colourfulness `M′`:
    /// `s = M′ / (J′ + 1)`. The `+ 1` is a regulariser against division by zero
    /// as `J′ → 0`; `LcsColor::mp` applies the analytical inverse
    /// `s · (J′ + 1)`, subject to ordinary binary64 round-off. This is NOT the
    /// CAM16 saturation correlate.
    s: f64,
    h_cam: f64,
    locus: PhysicalLocus,
}

// Представление нужно действующим кривым решателя; Program владеет своим
// контекстным представлением без преобразования через этот тип.
#[allow(deprecated)]
impl LcsColor {
    /// Координата CAM16-UCS `J′` в условиях просмотра построения.
    pub fn jp(&self) -> f64 {
        self.jp
    }

    /// Угол оттенка Oklab в градусах; для точных серых sRGB каноничен ноль.
    pub fn h_ok(&self) -> f64 {
        self.h_ok
    }

    /// Внутренняя перепараметризация хромы, а не клиентская ось намерения.
    pub fn s(&self) -> f64 {
        self.s
    }

    /// Parse from hex using standard sRGB viewing conditions (average surround).
    pub fn from_hex(hex: &str) -> Result<Self, String> {
        Self::from_hex_with_vc(hex, &ViewingConditions::srgb())
    }

    /// Parse from hex using the given viewing conditions.
    ///
    /// The stored CAM16-UCS/Oklab coordinates are evaluated under the provided
    /// VC (e.g. [`ViewingConditions::dim_surround`] for dark themes). They are
    /// implementation inputs, not universal perceptual-attribute scales.
    pub fn from_hex_with_vc(hex: &str, vc: &ViewingConditions) -> Result<Self, String> {
        let encoded = Srgb8::new(crate::srgb8::hex_bytes(hex)?);
        Ok(Self::from_srgb8_with_vc(encoded, vc))
    }

    /// Строит appearance-представление точного эмитированного стимула sRGB8.
    ///
    /// Парсинг и результат решателя проходят через эту границу, поэтому точная
    /// серая ось не расходится между представлениями одних байтов.
    pub(crate) fn from_srgb8_with_vc(encoded: Srgb8, vc: &ViewingConditions) -> Self {
        let rgb = srgb_linear_from_srgb8(encoded);
        let xyz = srgb_to_xyz(rgb);
        let h_ok = oklab::oklab_hue(rgb);
        let mut color = Self::from_xyz_with_hok(xyz, h_ok, vc);
        if encoded.is_achromatic() {
            // На точной encoded-серой оси оттенок не определён. Матричное
            // округление Oklab иначе превращает его отсутствие в разрывный
            // числовой угол у заданных байтовых якорей, хотя интерполированные
            // серые точки несут канонический ноль.
            color.h_ok = 0.0;
            color.locus = PhysicalLocus::SrgbGrayAxis;
        }
        color
    }

    /// Convert to hex using standard sRGB viewing conditions.
    pub fn to_hex(&self) -> String {
        self.to_hex_with_vc(&ViewingConditions::srgb())
    }

    /// Convert to hex using the given viewing conditions.
    ///
    /// Must use the same VC that was used to construct this colour, otherwise
    /// the round-trip will introduce drift.
    pub fn to_hex_with_vc(&self, vc: &ViewingConditions) -> String {
        self.to_srgb8_with_vc(vc).to_hex()
    }

    /// Квантует через общую с кривыми типизированную границу эмиссии.
    pub(crate) fn to_srgb8_with_vc(self, vc: &ViewingConditions) -> crate::Srgb8 {
        crate::spaces::srgb::srgb8_from_linear(self.to_linear_srgb_with_vc(vc))
    }

    /// Строит значение из уже корректных координат кривой или решателя.
    /// Неконечный внутренний результат нарушает инвариант и не преобразуется в
    /// правдоподобный display-байт.
    pub(crate) fn new(jp: f64, h_ok: f64, s: f64, h_cam: f64) -> Self {
        assert!(
            [jp, h_ok, s, h_cam].into_iter().all(f64::is_finite),
            "internal LCS coordinates must be finite"
        );
        Self {
            jp,
            h_ok,
            s,
            h_cam,
            locus: PhysicalLocus::General,
        }
    }

    /// Строит непрерывную физическую точку серой оси sRGB со светлотой
    /// CAM16-UCS `jp` в условиях `vc`.
    ///
    /// Точка не привязывается к байту. Locus ограничивает только финальное
    /// преобразование одним общим каналом перед обычным округлением sRGB.
    pub(crate) fn from_srgb_gray_axis_jp(jp: f64, vc: &ViewingConditions) -> Self {
        let y = srgb_gray_linear_at_jp(jp, vc);
        let mut color = Self::from_xyz_with_hok(srgb_to_xyz([y; 3]), 0.0, vc);
        // `y` — аналитическая инверсия запрошенной координаты. Сохраняем саму
        // координату точно, не возвращая погрешность Newton/прямого хода в
        // непрерывный каркас кривой.
        color.jp = jp;
        color.locus = PhysicalLocus::SrgbGrayAxis;
        color
    }

    /// CAM16-UCS colourfulness correlate `M'`, recovered through the analytical
    /// inverse of the stored reparameterisation (see the `s` field doc).
    pub(crate) fn mp(&self) -> f64 {
        self.s * (self.jp + 1.0)
    }

    /// The CAM16-UCS colourfulness `M'` of an in-gamut **linear** sRGB colour,
    /// computed straight through the forward CAM16 path with no hex round-trip.
    ///
    /// `M'` does not depend on the Oklab hue carried alongside it, so this skips
    /// the `oklab_hue` step too: it is purely `rgb → XYZ → CAM16 → M'`. It is the
    /// allocation-free equivalent of `from_hex_with_vc(hex_from_srgb(rgb))?.mp()`
    /// for callers that have already quantised `rgb` to the display grid.
    #[cfg(test)]
    pub(crate) fn mp_of_linear_srgb(rgb: [f64; 3], vc: &ViewingConditions) -> f64 {
        let xyz = srgb_to_xyz(rgb);
        // h_ok is irrelevant to M'; pass 0.0 to avoid the oklab_hue computation.
        Self::from_xyz_with_hok(xyz, 0.0, vc).mp()
    }

    /// CAM16 hue in degrees. Field is private (accessor-only) so the two hue
    /// spaces can't be mixed up: `h_ok` (Oklab) is the geometric hue, `h_cam`
    /// feeds only CAM16 inverse/appearance maths.
    pub(crate) fn h_cam(&self) -> f64 {
        self.h_cam
    }

    pub(crate) fn from_xyz_with_hok(xyz: [f64; 3], h_ok: f64, vc: &ViewingConditions) -> Self {
        // Single shared CIECAM16 forward pass (issue #19); the UCS rescale is the
        // only step `lcs` adds on top of it.
        let (j, m, h) = cam16::forward(xyz, vc);
        Self::from_cam16(j, m, h, h_ok)
    }

    /// Build from already-computed CIECAM16 correlates `(J, M, h_cam)` plus the
    /// Oklab hue. The UCS rescale is the only work here — no forward pass — so a
    /// caller that already ran [`cam16::forward`] (e.g. [`crate::solve`]'s
    /// `finish`) reuses that result instead of recomputing it.
    pub(crate) fn from_cam16(j: f64, m: f64, h_cam: f64, h_ok: f64) -> Self {
        // Перешкалирование CAM16-UCS (Li et al. 2017,
        // DOI 10.1002/col.22131) — аналитически обратимое преобразование для
        // цветовых различий. Тесты с общим допуском покрывают округление
        // binary64; отдельным J′/M′ здесь не приписывается универсальный смысл.
        // Обратный путь использует те же функции.
        let jp = cam16::ucs_j(j);
        let mp = cam16::ucs_m(m);
        let s = mp / (jp + 1.0);

        Self::new(jp, h_ok, s, h_cam)
    }

    fn to_linear_srgb_with_vc(self, vc: &ViewingConditions) -> [f64; 3] {
        match self.locus {
            PhysicalLocus::General => xyz_to_srgb(self.to_xyz_general(vc)),
            PhysicalLocus::SrgbGrayAxis => [srgb_gray_linear_at_jp(self.jp, vc); 3],
        }
    }

    fn to_xyz_general(self, vc: &ViewingConditions) -> [f64; 3] {
        cam16::inverse_legacy_curve(
            cam16::ucs_j_inv(self.jp),
            cam16::ucs_m_inv(self.mp()),
            self.h_cam,
            vc,
        )
    }
}

/// Инвертирует светлоту CAM16-UCS на ахроматическом луче D65.
///
/// Инверсия определяется только CAM16 `J` на сером луче D65 и не вызывает
/// отдельную H-K-диагностику appearance-яркости. CAM16 может сохранять малый
/// остаток `M` у численно ахроматического стимула, поэтому нулевая хроматическая
/// коррелята не заявляется. Этот скаляр — SSOT для XYZ, непрерывного линейного
/// sRGB и последующей серой эмиссии sRGB8.
fn srgb_gray_linear_at_jp(jp: f64, vc: &ViewingConditions) -> f64 {
    assert!(jp.is_finite(), "internal gray-axis J′ must be finite");
    if jp <= 0.0 {
        return 0.0;
    }
    let j = cam16::ucs_j_inv(jp);
    assert!(
        j.is_finite() && j > 0.0,
        "internal CAM16 gray-axis J must be finite and positive"
    );
    cam16::gray_y(j, vc)
}

// F-01: LcsColor tests exercise the deprecated solver-path type to verify
// round-trip and coordinate stability. These are not new usage.
#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_neutral_base() {
        let original = "#787880";
        let lcs = LcsColor::from_hex(original).unwrap();
        let back = lcs.to_hex();
        assert!(
            back.eq_ignore_ascii_case(original),
            "roundtrip drift: expected {original}, got {back}"
        );
    }

    #[test]
    fn roundtrip_white() {
        let original = "#FFFFFF";
        let lcs = LcsColor::from_hex(original).unwrap();
        let back = lcs.to_hex();
        assert!(
            back.eq_ignore_ascii_case(original),
            "roundtrip drift: expected {original}, got {back}"
        );
    }

    #[test]
    fn roundtrip_dark() {
        let original = "#101012";
        let lcs = LcsColor::from_hex(original).unwrap();
        let back = lcs.to_hex();
        assert!(
            back.eq_ignore_ascii_case(original),
            "roundtrip drift: expected {original}, got {back}"
        );
    }

    #[test]
    fn from_hex_rejects_short_string() {
        assert!(LcsColor::from_hex("#fff").is_err());
    }

    #[test]
    fn h_ok_stable_across_roundtrip() {
        let original = "#787880";
        let lcs1 = LcsColor::from_hex(original).unwrap();
        let back = lcs1.to_hex();
        let lcs2 = LcsColor::from_hex(&back).unwrap();
        assert!(
            (lcs1.h_ok - lcs2.h_ok).abs() < 1e-6,
            "h_ok drift: {} vs {}",
            lcs1.h_ok,
            lcs2.h_ok
        );
    }

    #[test]
    fn roundtrip_dim_surround_midgrey() {
        let vc = ViewingConditions::dim_surround();
        let original = "#787880";
        let lcs = LcsColor::from_hex_with_vc(original, &vc).unwrap();
        let back = lcs.to_hex_with_vc(&vc);
        assert!(
            back.eq_ignore_ascii_case(original),
            "dim roundtrip drift: expected {original}, got {back}"
        );
    }

    #[test]
    fn dim_jp_differs_from_srgb() {
        let vc = ViewingConditions::dim_surround();
        let avg = LcsColor::from_hex("#787880").unwrap();
        let dim = LcsColor::from_hex_with_vc("#787880", &vc).unwrap();
        assert!(
            (avg.jp - dim.jp).abs() > 0.1,
            "same stimulus should produce different J' across VCs: avg={} dim={}",
            avg.jp,
            dim.jp,
        );
    }

    #[test]
    fn wrong_vc_roundtrip_drifts() {
        // Construct with dim VC, convert with srgb VC → should drift
        let dim_vc = ViewingConditions::dim_surround();
        let lcs = LcsColor::from_hex_with_vc("#787880", &dim_vc).unwrap();
        let wrong_hex = lcs.to_hex(); // uses srgb VC — mismatch!
        // The hex will still be valid sRGB, just not matching the original
        assert!(
            !wrong_hex.eq_ignore_ascii_case("#787880"),
            "VC mismatch should cause drift, got {}",
            wrong_hex,
        );
    }

    #[test]
    fn h_cam_stored_in_degrees() {
        // CAM16 hue of sRGB red is tens of degrees; a value below 2π would
        // mean radians leaked into storage.
        let red = LcsColor::from_hex("#FF0000").expect("#FF0000 is a valid hex colour");
        let h = red.h_cam();
        assert!((0.0..360.0).contains(&h), "h_cam out of range: {}", h);
        assert!(
            h > 7.0,
            "red CAM16 hue should be tens of degrees, got {} — radians leak?",
            h
        );
    }
}
