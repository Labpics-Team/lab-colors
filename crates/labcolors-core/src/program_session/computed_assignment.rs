//! Вычисляемый selection существующего Program. Политика не знает смысл ID.
//! Области сокращаются до полного выбора; физика остаётся у Program.

use super::*;
use crate::appearance::SourceOverCertificateV1;
use crate::color_intent::character::HueChromaReferenceV1;
use crate::color_intent::{ColorIdentityDomainV1, ToneCurveV1, ToneIntentV1, ToneSourceV1};
use crate::composition::AdmittedOpacityV1;
use crate::program_wire::{ProgramSelectionComponentV1, ProgramSelectionModeV1};
use std::cmp::Ordering;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ComputedIdentityV1(pub(super) [u8; 32]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SourceDomainV1<P> {
    Cube { lower: [u8; 3], upper: [u8; 3] },
    Gray { lower: u8, upper: u8 },
    Palette(P),
}

pub(crate) type AssignmentDomainV1<'a> = SourceDomainV1<&'a [Srgb8]>;

impl<P: AsRef<[Srgb8]>> SourceDomainV1<P> {
    fn as_view(&self) -> AssignmentDomainV1<'_> {
        match self {
            Self::Cube { lower, upper } => AssignmentDomainV1::Cube {
                lower: *lower,
                upper: *upper,
            },
            Self::Gray { lower, upper } => AssignmentDomainV1::Gray {
                lower: *lower,
                upper: *upper,
            },
            Self::Palette(colors) => AssignmentDomainV1::Palette(colors.as_ref()),
        }
    }
}

impl<P: Into<Arc<[Srgb8]>>> SourceDomainV1<P> {
    fn into_owned(self) -> SourceDomainV1<Arc<[Srgb8]>> {
        match self {
            Self::Cube { lower, upper } => SourceDomainV1::Cube { lower, upper },
            Self::Gray { lower, upper } => SourceDomainV1::Gray { lower, upper },
            Self::Palette(colors) => SourceDomainV1::Palette(colors.into()),
        }
    }
}

impl AssignmentDomainV1<'_> {
    /// The same kind of domain holding one of its own members.
    fn only(self, rgb: Srgb8) -> Self {
        match self {
            Self::Palette(colors) => {
                let index = colors.partition_point(|&color| color < rgb);
                Self::Palette(&colors[index..=index])
            }
            Self::Gray { .. } => Self::Gray {
                lower: rgb.bytes()[0],
                upper: rgb.bytes()[0],
            },
            Self::Cube { .. } => Self::Cube {
                lower: rgb.bytes(),
                upper: rgb.bytes(),
            },
        }
    }

    fn bounds(self) -> ([u8; 3], [u8; 3]) {
        match self {
            Self::Palette(colors) => colors.iter().fold(([255; 3], [0; 3]), |(lo, hi), rgb| {
                let value = rgb.bytes();
                (
                    std::array::from_fn(|i| lo[i].min(value[i])),
                    std::array::from_fn(|i| hi[i].max(value[i])),
                )
            }),
            Self::Cube { lower, upper } => (lower, upper),
            Self::Gray { lower, upper } => ([lower; 3], [upper; 3]),
        }
    }

    fn lower_score(self, anchor: [f64; 3]) -> f64 {
        let (lower, upper) = self.bounds();
        let (lower, upper) = crate::spaces::oklab::srgb8_box_oklab_bounds(lower, upper);
        let nearest = std::array::from_fn(|i| {
            if anchor[i] < lower[i] {
                lower[i]
            } else if anchor[i] > upper[i] {
                upper[i]
            } else {
                anchor[i]
            }
        });
        squared_distance(nearest, anchor)
    }

    fn split(self) -> (Self, Self) {
        match self {
            Self::Palette(colors) => {
                let (left, right) = colors.split_at(colors.len().div_ceil(2));
                (Self::Palette(left), Self::Palette(right))
            }
            Self::Gray { lower, upper } => {
                let middle = lower + (upper - lower) / 2;
                (
                    Self::Gray {
                        lower,
                        upper: middle,
                    },
                    Self::Gray {
                        lower: middle + 1,
                        upper,
                    },
                )
            }
            Self::Cube { lower, upper } => {
                let mut axis = 0;
                for i in 1..3 {
                    if upper[i] - lower[i] > upper[axis] - lower[axis] {
                        axis = i;
                    }
                }
                let middle = lower[axis] + (upper[axis] - lower[axis]) / 2;
                let mut left_upper = upper;
                let mut right_lower = lower;
                left_upper[axis] = middle;
                right_lower[axis] = middle + 1;
                (
                    Self::Cube {
                        lower,
                        upper: left_upper,
                    },
                    Self::Cube {
                        lower: right_lower,
                        upper,
                    },
                )
            }
        }
    }

    // Целочисленное деление пополам требует не более ceil(log2 длины) шагов на ось.
    fn split_depth(self) -> usize {
        let axis_depth = |lower, upper| {
            (u16::from(upper) - u16::from(lower) + 1)
                .next_power_of_two()
                .trailing_zeros() as usize
        };
        match self {
            Self::Palette(colors) => colors.len().next_power_of_two().trailing_zeros() as usize,
            Self::Cube { lower, upper } => (0..3).map(|i| axis_depth(lower[i], upper[i])).sum(),
            Self::Gray { lower, upper } => axis_depth(lower, upper),
        }
    }

    fn cardinality(self) -> Option<u64> {
        match self {
            Self::Palette(colors) => Some(colors.len() as u64),
            Self::Cube { lower, upper } => (0..3).try_fold(1_u64, |count, i| {
                count.checked_mul(u64::from(upper[i].checked_sub(lower[i])?) + 1)
            }),
            Self::Gray { lower, upper } => Some(u64::from(upper.checked_sub(lower)?) + 1),
        }
    }

    fn value(self, ordinal: u64) -> Srgb8 {
        match self {
            Self::Palette(colors) => colors[ordinal as usize],
            Self::Gray { lower, .. } => Srgb8::new([lower + ordinal as u8; 3]),
            Self::Cube { lower, upper } => {
                let blue = u64::from(upper[2]) - u64::from(lower[2]) + 1;
                let green = u64::from(upper[1]) - u64::from(lower[1]) + 1;
                Srgb8::new([
                    lower[0] + (ordinal / (blue * green)) as u8,
                    lower[1] + ((ordinal / blue) % green) as u8,
                    lower[2] + (ordinal % blue) as u8,
                ])
            }
        }
    }

    fn contains(self, rgb: Srgb8) -> bool {
        let [r, g, b] = rgb.bytes();
        match self {
            Self::Palette(colors) => colors.binary_search(&rgb).is_ok(),
            Self::Gray { lower, upper } => r == g && g == b && lower <= r && r <= upper,
            Self::Cube { lower, upper } => rgb
                .bytes()
                .iter()
                .enumerate()
                .all(|(i, value)| lower[i] <= *value && *value <= upper[i]),
        }
    }

    fn gray_intersection(self) -> Option<Self> {
        if let Self::Palette(_) = self {
            // Preserve its members. The identity condition will check each physical source.
            return Some(self);
        }
        let (lower, upper) = self.bounds();
        let lower = lower[0].max(lower[1]).max(lower[2]);
        let upper = upper[0].min(upper[1]).min(upper[2]);
        (lower <= upper).then_some(Self::Gray { lower, upper })
    }

    pub(super) fn identity_bytes(self) -> [u8; 7] {
        match self {
            Self::Cube { lower, upper } => [
                0, lower[0], lower[1], lower[2], upper[0], upper[1], upper[2],
            ],
            Self::Palette(_) => [2, 0, 0, 0, 0, 0, 0],
            Self::Gray { lower, upper } => [1, lower, lower, lower, upper, upper, upper],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum ColorAppearanceV1 {
    Authored = 1,
    Reference = 2,
    AuthoredHueChroma = 3,
    ReferenceHueChroma = 4,
    PhysicalHueChroma = 5,
}

impl ColorAppearanceV1 {
    pub(crate) fn new(
        reference: bool,
        prefer: Option<crate::program_wire::ColorRolePreference>,
    ) -> Self {
        use crate::program_wire::ColorRolePreference::{HueAndChroma, Pigment};
        match (reference, prefer) {
            (false, None) => Self::Authored,
            (true, None) => Self::Reference,
            (false, Some(HueAndChroma)) => Self::AuthoredHueChroma,
            (true, Some(HueAndChroma)) => Self::ReferenceHueChroma,
            (_, Some(Pigment)) => Self::PhysicalHueChroma,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ComputedTargetV1 {
    domain: SourceDomainV1<Arc<[Srgb8]>>,
    anchor: Srgb8,
    max_delta_bits: u64,
    preference: u64,
    intent: Option<ColorUseIntentV1>,
    appearance: Option<ColorAppearanceV1>,
    derived_character: Option<crate::color_intent::DerivedCharacterV1>,
    clean_radius: Option<std::num::NonZeroU64>,
    /// Tried before the ordinary color, while the grounds can give way to it.
    preferred: Option<Srgb8>,
}

/// Геометрия авторского характера без знания имён ролей. Explicit appearance
/// проверяет visible; reference appearance сохраняет identity исходного материала.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ColorUseIntentV1 {
    pub(crate) identity: ColorIdentityDomainV1,
    pub(crate) appearance: Option<OccurrenceId>,
    pub(crate) tone: Option<ToneIntentV1>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComputedAdmissionErrorV1 {
    InvalidDomain,
    InvalidTolerance,
    MixedSelection,
    InvalidPreferenceOrder,
    InvalidColorIntent,
    MissingColorAppearance,
    MissingToneInput,
    InvalidReferenceComposition,
    InvalidTonalHierarchy,
}

// Предел одной связанной задачи синхронного профиля; не клиентская политика.
pub(crate) const EXECUTION_NODE_LIMIT_V1: u64 = 65_536;

pub(super) fn execution_profile_identity(budget: u64) -> [u8; 32] {
    const DOMAIN: &[u8] =
        b"labcolors.assignment-execution.v5.nominal-visible-boxes.independent-components.anytime.direct-oklab-f64.lex-rgb.region-dfs.leaf64.region-plus-point-budget.full-recheck\0";
    execution_identity_with_budget(DOMAIN, budget)
}

fn execution_identity_with_budget(domain: &[u8], budget: u64) -> [u8; 32] {
    let mut hash = crate::sha256::Hasher::new();
    hash.update(domain);
    hash.update(&budget.to_le_bytes());
    hash.update(contrast_bounds::IDENTITY);
    hash.update(crate::spaces::oklab::SRGB8_OKLAB_PROJECTION_IDENTITY);
    *hash.finalize().as_bytes()
}

impl ComputedTargetV1 {
    fn try_clone_v1(&self) -> Result<Self, ProgramCompileError> {
        let intent = self
            .intent
            .as_ref()
            .map(|intent| -> Result<_, ProgramCompileError> {
                Ok(ColorUseIntentV1 {
                    identity: intent.identity,
                    appearance: intent.appearance,
                    tone: intent
                        .tone
                        .as_ref()
                        .map(ToneIntentV1::try_clone_v1)
                        .transpose()
                        .map_err(|_| ProgramCompileError::ResourceExhausted)?,
                })
            })
            .transpose()?;
        Ok(Self {
            domain: self.domain.clone(),
            anchor: self.anchor,
            max_delta_bits: self.max_delta_bits,
            preference: self.preference,
            intent,
            appearance: self.appearance,
            derived_character: self.derived_character,
            clean_radius: self.clean_radius,
            preferred: self.preferred,
        })
    }

    pub(crate) fn declared<P: Into<Arc<[Srgb8]>>>(
        domain: SourceDomainV1<P>,
        anchor: Srgb8,
        max_delta: f64,
    ) -> Self {
        Self {
            domain: domain.into_owned(),
            anchor,
            max_delta_bits: if max_delta == 0.0 {
                0
            } else {
                max_delta.to_bits()
            },
            preference: u64::MAX,
            intent: None,
            appearance: None,
            derived_character: None,
            clean_radius: None,
            preferred: None,
        }
    }

    fn source_domain(&self) -> AssignmentDomainV1<'_> {
        self.domain.as_view()
    }

    pub(super) fn restrict_to_authored_source(&mut self, rgb: Srgb8) {
        if self.source_domain().contains(rgb) {
            self.domain = SourceDomainV1::Cube {
                lower: rgb.bytes(),
                upper: rgb.bytes(),
            };
        }
    }

    pub(crate) fn ordered_identity_bytes(&self) -> Result<Vec<u8>, ProgramCompileError> {
        self.identity_bytes_for(identity::CanonicalPreferenceV1::Ordered(self.preference))
    }

    pub(crate) fn color(anchor: Srgb8, max_delta: f64, intent: ColorUseIntentV1) -> Self {
        let domain = if intent.appearance.is_none() && intent.identity.neutral() {
            AssignmentDomainV1::Gray {
                lower: 0,
                upper: 255,
            }
        } else {
            AssignmentDomainV1::Cube {
                lower: [0; 3],
                upper: [255; 3],
            }
        };
        let mut value = Self::declared(domain, anchor, max_delta);
        value.intent = Some(intent);
        value
    }

    pub(crate) fn with_palette_domain(mut self, colors: Option<Vec<Srgb8>>) -> Self {
        if let Some(colors) = colors {
            self.domain = SourceDomainV1::Palette(colors.into());
        }
        self
    }

    pub(crate) fn with_appearance(mut self, appearance: Option<ColorAppearanceV1>) -> Self {
        self.appearance = appearance;
        self
    }

    pub(crate) fn with_clean_radius(mut self, radius: Option<f64>) -> Self {
        self.clean_radius = radius.and_then(|v| std::num::NonZeroU64::new(v.to_bits()));
        self
    }

    pub(crate) fn with_preferred(mut self, preferred: Option<Srgb8>) -> Self {
        self.preferred = preferred;
        self
    }

    fn measures_source(&self) -> bool {
        self.appearance == Some(ColorAppearanceV1::PhysicalHueChroma)
    }

    /// Point preference and maxChange share an operand. Identity uses identity_point; contrast uses the composite.
    fn operand<T>(&self, source: T, visible: T) -> T {
        if self.measures_source() {
            source
        } else {
            visible
        }
    }

    fn reference_appearance(&self) -> bool {
        matches!(
            self.appearance,
            Some(ColorAppearanceV1::Reference | ColorAppearanceV1::ReferenceHueChroma)
        )
    }

    fn source_identity(&self) -> bool {
        self.measures_source() || self.reference_appearance()
    }

    fn prefer_hue_chroma(&self) -> bool {
        matches!(
            self.appearance,
            Some(
                ColorAppearanceV1::AuthoredHueChroma
                    | ColorAppearanceV1::ReferenceHueChroma
                    | ColorAppearanceV1::PhysicalHueChroma
            )
        )
    }

    pub(crate) fn with_derived_character(
        mut self,
        character: Option<crate::color_intent::DerivedCharacterV1>,
    ) -> Self {
        self.derived_character = character;
        self
    }

    pub(crate) fn color_intent_mut(&mut self) -> Option<&mut ColorUseIntentV1> {
        self.intent.as_mut()
    }

    pub(crate) fn color_intent(&self) -> Option<&ColorUseIntentV1> {
        self.intent.as_ref()
    }

    /// Оpaque IDs связывает canonical graph; здесь только собственные данные.
    pub(crate) fn color_identity_hash(&self) -> Result<[u8; 32], ProgramCompileError> {
        self.color_identity_hash_for(identity::CanonicalPreferenceV1::Ordered(self.preference))
    }

    pub(crate) fn color_identity_hash_for(
        &self,
        preference: identity::CanonicalPreferenceV1,
    ) -> Result<[u8; 32], ProgramCompileError> {
        let intent = self
            .intent
            .as_ref()
            .ok_or(ProgramCompileError::InternalInvariant)?;
        let curve = intent.tone.as_ref().and_then(ToneIntentV1::curve);
        let stops = curve.map_or(0, |tone| tone.stops().len());
        let size =
            (27 + self.palette_identity_len() + usize::from(self.clean_radius.is_some()) * 8)
                .checked_add(46 + 1 + 4)
                .and_then(|n| stops.checked_mul(16).and_then(|s| n.checked_add(s)))
                .ok_or(ProgramCompileError::ResourceExhausted)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(size)
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        self.append_identity_bytes_for(&mut bytes, preference);
        bytes.extend_from_slice(&intent.identity.identity_bytes());
        let appearance = self
            .appearance
            .map_or(u8::from(intent.appearance.is_some()), |kind| kind as u8);
        bytes.push(appearance | if self.clean_radius.is_some() { 0x80 } else { 0 });
        if let Some(radius) = self.clean_radius {
            bytes.extend_from_slice(&radius.get().to_le_bytes());
        }
        if self.source_identity() {
            bytes.push(u8::from(intent.identity.force_neutral()));
        }
        // An admitted curve has at least two stops. One is reserved for the
        // reference tone so existing program identities stay byte-for-byte stable.
        let tone_length = if matches!(intent.tone, Some(ToneIntentV1::Reference)) {
            1
        } else {
            stops
        };
        bytes.extend_from_slice(
            &u32::try_from(tone_length)
                .map_err(|_| ProgramCompileError::ResourceExhausted)?
                .to_le_bytes(),
        );
        if let Some(tone) = curve {
            for stop in tone.stops() {
                for component in stop {
                    bytes.extend_from_slice(&component.to_bits().to_le_bytes());
                }
            }
        }
        if let Some(character) = self.derived_character {
            bytes
                .try_reserve_exact(15 + b"derived-character.v1".len())
                .map_err(|_| ProgramCompileError::ResourceExhausted)?;
            bytes.extend_from_slice(b"derived-character.v1");
            bytes.extend_from_slice(&character.identity_bytes());
        }
        if let Some(preferred) = self.preferred {
            bytes.extend_from_slice(b"preferred-paint.v1");
            bytes.extend_from_slice(&preferred.bytes());
        }
        Ok(*crate::sha256::digest(&bytes).as_bytes())
    }

    #[cfg(test)]
    fn new(
        domain: AssignmentDomainV1<'_>,
        anchor: Srgb8,
        max_delta: f64,
        preference: u64,
    ) -> Result<Self, ComputedAdmissionErrorV1> {
        domain
            .cardinality()
            .ok_or(ComputedAdmissionErrorV1::InvalidDomain)?;
        if !max_delta.is_finite() || max_delta < 0.0 || !(max_delta * max_delta).is_finite() {
            return Err(ComputedAdmissionErrorV1::InvalidTolerance);
        }
        let mut target = Self::declared(domain, anchor, max_delta);
        target.preference = preference;
        Ok(target)
    }

    pub(super) const fn anchor(&self) -> Srgb8 {
        self.anchor
    }

    pub(super) fn identity_bytes(&self) -> [u8; 26] {
        let mut bytes = [0; 26];
        bytes[..7].copy_from_slice(&self.source_domain().identity_bytes());
        bytes[7..10].copy_from_slice(&self.anchor.bytes());
        bytes[10..18].copy_from_slice(&self.max_delta_bits.to_le_bytes());
        bytes[18..].copy_from_slice(&self.preference.to_le_bytes());
        bytes
    }

    pub(crate) fn identity_bytes_for(
        &self,
        preference: identity::CanonicalPreferenceV1,
    ) -> Result<Vec<u8>, ProgramCompileError> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(32_usize.max(27 + self.palette_identity_len()))
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        self.append_identity_bytes_for(&mut bytes, preference);
        if matches!(self.domain, SourceDomainV1::Palette(_)) {
            // A graph vertex has a fixed key; every admissible physical color
            // contributes even when two sets have identical channel bounds.
            let mut digest = crate::sha256::Hasher::new();
            digest.update(b"labcolors.computed-pigment-set.v1\0");
            digest.update(&bytes);
            bytes.clear();
            bytes.extend_from_slice(digest.finalize().as_bytes());
        }
        Ok(bytes)
    }

    fn palette_identity_len(&self) -> usize {
        match &self.domain {
            SourceDomainV1::Palette(rgb) => 4 + 3 * rgb.len(),
            _ => 0,
        }
    }

    fn append_identity_bytes_for(
        &self,
        bytes: &mut Vec<u8>,
        preference: identity::CanonicalPreferenceV1,
    ) {
        let mut value = self.identity_bytes();
        match preference {
            identity::CanonicalPreferenceV1::Ordered(rank) => {
                value[18..].copy_from_slice(&rank.to_le_bytes());
                bytes.extend_from_slice(&value);
            }
            identity::CanonicalPreferenceV1::JointPoint => {
                bytes.extend_from_slice(&value[..18]);
                bytes.push(1);
            }
            identity::CanonicalPreferenceV1::JointReferencePeers => {
                bytes.extend_from_slice(&value[..18]);
                bytes.push(3);
            }
            identity::CanonicalPreferenceV1::LegacyReferenceOrdered(rank) => {
                value[18..].copy_from_slice(&rank.to_le_bytes());
                bytes.extend_from_slice(&value);
                bytes.push(2);
            }
        }
        if let SourceDomainV1::Palette(palette) = &self.domain {
            bytes.extend_from_slice(&(palette.len() as u32).to_le_bytes());
            for color in palette.iter() {
                bytes.extend_from_slice(&color.bytes());
            }
        }
    }
}

struct CompiledComputedTargetV1 {
    id: TargetId,
    binding: CompiledPaintInputSlotV1,
    declaration: ComputedTargetV1,
    // Source recourse stays anchored before compositing. Reference compilation
    // updates only the effective appearance used by visible-space conditions.
    source_anchor_lab: [f64; 3],
    character: Option<Arc<SourceCharacterV1>>,
    anchor_lab: [f64; 3],
    effective_anchor: Srgb8,
    reference_backdrop: Option<Srgb8>,
    independent_backdrop: bool,
    // Longest path of selected paints read by this preference. A cycle has no
    // dependency-first position, even though each appearance renders in order.
    backdrop_level: Option<usize>,
    /// Grounds below this paint across all its uses. None inside a cycle.
    depth: Option<usize>,
    /// Other chosen paints it lies on, in any of its uses.
    grounds: Box<[usize]>,
    /// Everything this paint may become. One path serves every use of a pigment.
    paints: Arc<[Srgb8]>,
    /// What is true of those paints on any background, and of a denser list
    /// used only when the ordinary one holds no answer.
    known: std::sync::OnceLock<Box<[fit::Known]>>,
    known_wide: std::sync::OnceLock<Box<[fit::Known]>>,
    // A local curve downstream of a selected paint without an explicit tone.
    dependent_tone: bool,
    shared_paint: SharedPaintExposureV1,
    appearance: Option<CompiledOccurrenceSlotV1>,
    appearance_inputs: Box<[usize]>,
    appearance_materials: Box<[usize]>,
    tone_input: Option<ToneSourceV1<usize>>,
    opaque: bool,
}

#[derive(PartialEq, Eq)]
enum SharedPaintExposureV1 {
    Always,
    Observed(Vec<PaintExposureComparisonV1>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PaintExposureComparisonV1 {
    independent_primary: Option<ExposureOpacityV1>,
    repeat: ExposureOpacityV1,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExposureOpacityV1 {
    Fixed(AdmittedOpacityV1),
    Bound(CompiledPaintSlotV1, OccurrenceId),
}

impl ExposureOpacityV1 {
    fn read(self, paints: &PreparedAppearancePaints<'_, '_, '_>) -> Option<AdmittedOpacityV1> {
        match self {
            Self::Fixed(value) => Some(value),
            Self::Bound(slot, _) => paints.paint_opacity(slot),
        }
    }
}

impl SharedPaintExposureV1 {
    fn observed(&self) -> &[PaintExposureComparisonV1] {
        match self {
            Self::Always => &[],
            Self::Observed(slots) => slots,
        }
    }
}

struct ExactCharacterSourcesV1 {
    colors: Box<[Srgb8]>,
    work: u64,
}

struct SourceCharacterV1 {
    reference: HueChromaReferenceV1,
    exact: std::sync::OnceLock<ExactCharacterSourcesV1>,
}

impl SourceCharacterV1 {
    // Reuse the same finite source set across applications of one color and
    // across observations. Constant authored frames never need to build it.
    fn exact_sources(&self) -> Result<&[Srgb8], ()> {
        let mut work = u64::MAX;
        self.exact_sources_within(&mut work)?.ok_or(())
    }

    /// The same logical charge applies to a cold and a cached enumeration.
    /// Exhaustion returns no restriction, never a partial exact domain.
    fn exact_sources_within(&self, work: &mut u64) -> Result<Option<&[Srgb8]>, ()> {
        if let Some(exact) = self.exact.get() {
            if let Some(rest) = work.checked_sub(exact.work) {
                *work = rest;
                return Ok(Some(&exact.colors));
            }
            *work = 0;
            return Ok(None);
        }
        fn collect(
            reference: HueChromaReferenceV1,
            domain: AssignmentDomainV1,
            colors: &mut Vec<Srgb8>,
            work: &mut u64,
        ) -> Result<bool, ()> {
            let Some(rest) = work.checked_sub(1) else {
                return Ok(false);
            };
            *work = rest;
            let (low, high) = domain.bounds();
            if reference.lower_bound(low, high) > 0.0 {
                return Ok(true);
            }
            if low == high {
                colors.try_reserve(1).map_err(|_| ())?;
                colors.push(Srgb8::new(low));
            } else {
                let (left, right) = domain.split();
                if !collect(reference, left, colors, work)?
                    || !collect(reference, right, colors, work)?
                {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        let mut colors = Vec::new();
        let domain = AssignmentDomainV1::Cube {
            lower: [0; 3],
            upper: [255; 3],
        };
        let initial = *work;
        if !collect(self.reference, domain, &mut colors, work)? {
            return Ok(None);
        }
        colors.sort_unstable();
        let _ = self.exact.set(ExactCharacterSourcesV1 {
            colors: colors.into_boxed_slice(),
            work: initial - *work,
        });
        Ok(Some(
            &self.exact.get().expect("initialized source set").colors,
        ))
    }
}

/// The declared preference is separate from source identity and maxChange.
/// Each numeric interpreter resolves the same origin in its own model.
enum CompiledPreferredIntentV1<'a> {
    Point {
        anchor: PreferredPointAnchorV1,
        tone: Option<(&'a ToneCurveV1, ToneSourceV1<usize>)>,
    },
    ImplicitReference,
}

#[derive(Clone, Copy)]
enum PreferredPointAnchorV1 {
    AuthoredSource,
    ReferenceVisible,
}

struct EffectiveColorIntentV1<'a> {
    identity: ColorIdentityDomainV1,
    appearance: Option<OccurrenceId>,
    tone: Option<&'a ToneCurveV1>,
}

impl CompiledComputedTargetV1 {
    fn has_fixed_source_preference(&self) -> bool {
        (self.opaque
            || self.declaration.measures_source() && self.declaration.clean_radius.is_none())
            && !self.declaration.reference_appearance()
            && !self.has_explicit_tone()
    }

    fn observes_backdrop(&self) -> bool {
        self.declaration.reference_appearance()
            || self.backdrop_curve().is_some()
            || self.declaration.clean_radius.is_some() && !self.opaque
    }

    fn backdrop_curve(&self) -> Option<&ToneCurveV1> {
        match self.preferred_intent() {
            CompiledPreferredIntentV1::Point {
                tone: Some((curve, ToneSourceV1::Backdrop)),
                ..
            } => Some(curve),
            _ => None,
        }
    }

    fn has_explicit_tone(&self) -> bool {
        self.declaration
            .intent
            .as_ref()
            .is_some_and(|intent| intent.tone.is_some())
    }

    fn preferred_intent(&self) -> CompiledPreferredIntentV1<'_> {
        let tone = self
            .declaration
            .intent
            .as_ref()
            .and_then(|intent| intent.tone.as_ref()?.curve().zip(self.tone_input));
        if self.declaration.reference_appearance() && !self.has_explicit_tone() {
            CompiledPreferredIntentV1::ImplicitReference
        } else {
            CompiledPreferredIntentV1::Point {
                anchor: if self.declaration.reference_appearance() {
                    PreferredPointAnchorV1::ReferenceVisible
                } else {
                    PreferredPointAnchorV1::AuthoredSource
                },
                tone,
            }
        }
    }

    fn effective_intent(&self) -> Option<EffectiveColorIntentV1<'_>> {
        let authored = self.declaration.intent.as_ref()?;
        Some(EffectiveColorIntentV1 {
            identity: authored.identity,
            appearance: authored.appearance,
            tone: authored.tone.as_ref().and_then(ToneIntentV1::curve),
        })
    }
    /// For an ordinary source this equals its authored physical anchor.
    /// A derived paint has independent chromatic and tonal references.
    fn character_source(&self) -> Srgb8 {
        self.declaration
            .intent
            .as_ref()
            .map_or(self.declaration.anchor, |intent| intent.identity.source())
    }

    fn effective_anchor(&self) -> Srgb8 {
        self.effective_anchor
    }

    fn admits_displacement(&self, visible_lab: [f64; 3]) -> bool {
        let limit = f64::from_bits(self.declaration.max_delta_bits);
        squared_distance(visible_lab, self.anchor_lab) <= limit * limit
    }

    /// Every preferred tone and every available source follow the same gray
    /// axis. A chromatic anchor keeps its a,b preference even when the author
    /// restricts its actual source colors to gray.
    fn has_unrestricted_gray_tone(&self) -> bool {
        if self.backdrop_curve().is_none()
            || !self.opaque
            || !self.effective_anchor().is_achromatic()
            || !matches!(
                self.search_domain(),
                AssignmentDomainV1::Gray {
                    lower: 0,
                    upper: 255
                }
            )
        {
            return false;
        }
        let intent = self.effective_intent();
        // Through an opaque paint every source gray is its own visible point.
        // A raw Gray domain alone does not account for identity or maxChange.
        (0..=u8::MAX).all(|gray| {
            let rgb = Srgb8::new([gray; 3]);
            intent
                .as_ref()
                .is_none_or(|intent| intent.identity.contains(rgb))
                && self.admits_displacement(lab(rgb))
        })
    }

    fn shared_chromatic_family(&self) -> Option<ColorIdentityDomainV1> {
        if matches!(&self.shared_paint, SharedPaintExposureV1::Observed(slots) if slots.is_empty())
        {
            return None;
        }
        Some(
            self.declaration
                .intent
                .as_ref()?
                .identity
                .chromatic_family(),
        )
    }

    // Reference composition describes the use's appearance. It never changes
    // the material's authored source identity, even when compositing cancels
    // its hue. The older explicit-appearance mode keeps its visible contract.
    fn identity_point(&self, source: Srgb8, visible: Srgb8) -> Srgb8 {
        if self.declaration.source_identity() {
            source
        } else {
            visible
        }
    }

    fn exact_visible_goal(&self) -> bool {
        !self.opaque && !self.declaration.measures_source() && self.declaration.max_delta_bits == 0
    }

    fn search_domain(&self) -> AssignmentDomainV1<'_> {
        let domain = self.declaration.source_domain();
        let anchor = self.declaration.anchor;
        // The RGB8 → Oklab projection is injective. At zero physical displacement
        // only the authored paint can pass, including through a transparent layer.
        // An opaque paint is its own visible color.
        if (self.declaration.measures_source() || self.opaque && self.effective_anchor() == anchor)
            && f64::from_bits(self.declaration.max_delta_bits) == 0.0
            && domain.contains(anchor)
        {
            return AssignmentDomainV1::Palette(std::slice::from_ref(&self.declaration.anchor));
        }
        if (self.opaque || self.declaration.source_identity())
            && self
                .effective_intent()
                .is_some_and(|intent| intent.identity.neutral())
        {
            // Source identity remains neutral through a transparent use.
            // Explicit visible identity narrows the source only if opaque.
            domain.gray_intersection().unwrap_or(domain)
        } else {
            domain
        }
    }
}

impl ComputedSelectionV1 {
    fn profile_for(&self, goal: ProgramResolutionGoalV1) -> [u8; 32] {
        match goal {
            ProgramResolutionGoalV1::Quality => self.execution_profile,
            ProgramResolutionGoalV1::FirstFrame => {
                let mut hash = crate::sha256::Hasher::new();
                hash.update(b"labcolors.composition.initial-proposals.v5");
                hash.update(&self.execution_profile);
                *hash.finalize().as_bytes()
            }
        }
    }

    fn can_reuse_profile(
        &self,
        accepted: [u8; 32],
        requested: [u8; 32],
        goal: ProgramResolutionGoalV1,
    ) -> bool {
        accepted == requested
            || goal == ProgramResolutionGoalV1::FirstFrame && accepted == self.execution_profile
    }

    pub(super) fn bind_minimum_materials(
        &self,
        bindings: &mut AdmittedAppearanceBindings,
    ) -> Result<(), BindingError> {
        for &index in &self.material_components {
            for input in self.components[index].choices.iter() {
                let OpacitySourceV1::Selected(alternatives) = &input.source else {
                    unreachable!("compiled material")
                };
                let minimum = (0..=alternatives.len())
                    .map(|rank| input.choice_at(rank))
                    .min_by_key(|alpha| alpha.bits())
                    .expect("nonempty authored domain");
                bindings.set_opacity(input.id, minimum)?;
            }
        }
        Ok(())
    }

    pub(super) fn raster_adjustable_sources(
        &self,
    ) -> std::collections::BTreeMap<PaintInputId, u32> {
        self.targets
            .iter()
            .filter(|target| {
                let domain = target.declaration.source_domain();
                !matches!(domain, SourceDomainV1::Palette(_))
                    && domain.cardinality().is_some_and(|count| count > 1)
            })
            .map(|target| (target_paint_input_id(target.id), target.id.value()))
            .collect()
    }

    pub(super) fn raster_pigments(&self) -> Vec<(u32, Arc<[Srgb8]>)> {
        self.targets
            .iter()
            .filter_map(|target| match &target.declaration.domain {
                SourceDomainV1::Palette(colors) if colors.len() > 1 => {
                    Some((target.id.value(), Arc::clone(colors)))
                }
                _ => None,
            })
            .collect()
    }

    pub(super) fn raster_opacities(&self) -> crate::program_wire::RasterOpacityDomains {
        crate::program_wire::RasterOpacityDomains::new(
            self.material_components
                .iter()
                .flat_map(|&index| self.components[index].choices.iter().cloned())
                .collect(),
        )
    }

    pub(super) fn supports_material_coordinate(
        &self,
        varies: &impl Fn(OpacityInputId) -> bool,
    ) -> bool {
        !self.single_state_materials.iter().copied().any(varies)
    }

    pub(super) fn supports_registered_exposure(
        &self,
        graph: &CompiledAppearanceGraph,
        varies: &impl Fn(OpacityInputId) -> bool,
    ) -> bool {
        self.targets.iter().all(|target| {
            target.shared_paint.observed().iter().all(|pair| {
                pair.independent_primary.into_iter().chain([pair.repeat]).all(|exposure| {
                    !matches!(exposure, ExposureOpacityV1::Bound(slot, _) if graph.paint_reads_opacity(slot, varies))
                })
            })
        })
    }

    pub(super) fn independent_material_surfaces(
        &self,
        spatial: impl Fn(usize) -> bool,
        byte: impl Fn(usize) -> bool,
    ) -> bool {
        let separate = |inputs: &[usize], materials: &[usize]| {
            !inputs.iter().copied().any(&spatial) || !materials.iter().copied().any(&byte)
        };
        self.components
            .iter()
            .all(|c| separate(&c.inputs, &c.material_inputs))
            && self
                .factors
                .iter()
                .chain(&*self.report_only_factors)
                .all(|f| separate(&f.inputs, &f.material_inputs))
    }

    pub(super) fn largest_component(&self) -> usize {
        self.components
            .iter()
            .map(|c| c.targets.len())
            .max()
            .unwrap_or(0)
    }

    pub(super) fn has_material_choices(&self) -> bool {
        !self.material_components.is_empty()
    }

    pub(super) fn bind_preferred_materials(
        &self,
        bindings: &mut AdmittedAppearanceBindings,
    ) -> Result<(), BindingError> {
        for &index in &self.material_components {
            self.components[index].bind_choice(bindings, &[])?;
        }
        Ok(())
    }
    /// Constraint factors retain compiled constraint order in both phases.
    /// Objectives occupy the tail of the hard-factor array.
    fn constraint_factor(&self, constraint: usize) -> Option<&ComputedFactorV1> {
        let count = self.factors.len().checked_sub(self.targets.len())?;
        for factors in [&self.factors[..count], self.report_only_factors.as_ref()] {
            if let Ok(index) =
                factors.binary_search_by_key(&Some(constraint), |factor| factor.constraint())
            {
                return Some(&factors[index]);
            }
        }
        None
    }

    pub(super) fn constraint_inputs(&self, constraint: usize) -> Option<(&[usize], &[usize])> {
        let factor = self.constraint_factor(constraint)?;
        Some((&factor.inputs, &factor.material_inputs))
    }

    pub(super) fn identity_preferences(
        &self,
        partition: &components::ComponentPartitionV1,
    ) -> Result<Vec<identity::ComputedTargetIdentityPreferenceV1>, ProgramCompileError> {
        let mut result = Vec::new();
        result
            .try_reserve_exact(self.targets.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        for component in &partition.groups {
            for (rank, &index) in component.targets.iter().enumerate() {
                let target = &self.targets[index];
                let preference = match component.mode {
                    ProgramSelectionModeV1::OrderedV1 => {
                        identity::CanonicalPreferenceV1::Ordered(target.declaration.preference)
                    }
                    ProgramSelectionModeV1::JointPointV1 => {
                        identity::CanonicalPreferenceV1::JointPoint
                    }
                    ProgramSelectionModeV1::JointReferencePeersV1 => {
                        identity::CanonicalPreferenceV1::JointReferencePeers
                    }
                    ProgramSelectionModeV1::OrderedReferenceV1 => {
                        identity::CanonicalPreferenceV1::LegacyReferenceOrdered(rank as u64)
                    }
                };
                result.push(identity::ComputedTargetIdentityPreferenceV1 {
                    target: target.id,
                    preference,
                });
            }
        }
        result.sort_unstable_by_key(|value| value.target);
        Ok(result)
    }

    /// Apply the canonical schedule to the existing partition. Dependencies are
    /// physical facts and do not change when target ordinals are permuted.
    pub(super) fn canonicalize_execution(
        &mut self,
        layout: &identity::CanonicalExecutionLayoutV1,
        partition: &mut components::ComponentPartitionV1,
    ) -> Result<(), ProgramCompileError> {
        let allocation = |_| ProgramCompileError::ResourceExhausted;
        let mut ranks = Vec::new();
        ranks
            .try_reserve_exact(layout.targets.len())
            .map_err(allocation)?;
        ranks.extend(
            layout
                .targets
                .iter()
                .enumerate()
                .map(|(rank, &id)| (id, rank)),
        );
        ranks.sort_unstable_by_key(|entry| entry.0);
        let mut target_ranks = Vec::new();
        target_ranks
            .try_reserve_exact(self.targets.len())
            .map_err(allocation)?;
        for target in &self.targets {
            let position = ranks
                .binary_search_by_key(&target.id, |entry| entry.0)
                .map_err(|_| ProgramCompileError::InternalInvariant)?;
            target_ranks.push(ranks[position].1);
        }
        let mut old_to_new =
            buffer(self.targets.len(), 0).map_err(|_| ProgramCompileError::ResourceExhausted)?;
        for group in &mut partition.groups {
            if group.mode.symmetric() {
                group
                    .targets
                    .sort_unstable_by_key(|&target| target_ranks[target]);
            }
            let Some(&first) = group.targets.first() else {
                continue;
            };
            old_to_new[first] = group
                .targets
                .iter()
                .map(|&target| target_ranks[target])
                .min()
                .ok_or(ProgramCompileError::InternalInvariant)?;
        }
        partition
            .groups
            .sort_by_key(|group| group.targets.first().map_or(usize::MAX, |&i| old_to_new[i]));
        for (next, index) in partition
            .groups
            .iter_mut()
            .flat_map(|group| &mut group.targets)
            .enumerate()
        {
            old_to_new[*index] = next;
            *index = next;
        }
        for factor in partition
            .factors
            .iter_mut()
            .chain(&mut partition.report_only_factors)
        {
            for target in &mut factor.targets {
                *target = old_to_new[*target];
            }
            for target in factor.subjects.iter_mut().flatten() {
                *target = old_to_new[*target];
            }
        }
        for target in &mut self.targets {
            for ground in target.grounds.iter_mut() {
                *ground = old_to_new[*ground];
            }
        }
        // An objective travels with its target. Each swap places one target,
        // its physical objective, and its binding at their final ordinal.
        let first = partition
            .factors
            .len()
            .checked_sub(self.targets.len())
            .ok_or(ProgramCompileError::InternalInvariant)?;
        let objectives = &mut partition.factors[first..];
        for index in 0..self.targets.len() {
            while old_to_new[index] != index {
                let next = old_to_new[index];
                self.targets.swap(index, next);
                objectives.swap(index, next);
                old_to_new.swap(index, next);
            }
            objectives[index].kind = ComputedFactorKindV1::Objective(index);
        }
        Ok(())
    }

    fn objective_factor(&self, target: usize) -> Option<usize> {
        let index = self
            .factors
            .len()
            .checked_sub(self.targets.len())?
            .checked_add(target)?;
        (self.factors.get(index)?.kind == ComputedFactorKindV1::Objective(target)).then_some(index)
    }

    pub(super) fn compile_peer_schedules<T>(
        &mut self,
        topology: &identity::ProgramIdentityGraphV1,
        graph: &CompiledAppearanceGraph,
        constraints: &[CompiledPointConstraint<T>],
    ) -> Result<(), ProgramCompileError> {
        let mut ports = Vec::new();
        ports
            .try_reserve_exact(graph.surface_input_ports().len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        ports.extend(graph.surface_input_ports());
        for component in &mut self.components {
            if component.mode != ProgramSelectionModeV1::JointReferencePeersV1
                || component.inputs.len() < 2
            {
                continue;
            }
            component.peer_graph = topology.peer_component(
                component.targets.iter().map(|&i| (i, self.targets[i].id)),
                component.inputs.iter().map(|&i| (i, ports[i])),
                component
                    .constraints
                    .iter()
                    .map(|&i| (i, constraints[i].id)),
            )?;
        }
        Ok(())
    }

    pub(super) fn canonicalize_inputs(
        &mut self,
        layout: &identity::CanonicalExecutionLayoutV1,
        graph: &CompiledAppearanceGraph,
    ) -> Result<(), ProgramCompileError> {
        let mut ranks = Vec::new();
        ranks
            .try_reserve_exact(layout.inputs.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        ranks.extend(
            layout
                .inputs
                .iter()
                .enumerate()
                .map(|(rank, &id)| (id, rank)),
        );
        ranks.sort_unstable_by_key(|entry| entry.0);
        let mut schema_ranks = Vec::new();
        schema_ranks
            .try_reserve_exact(ranks.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        for id in graph.surface_input_ports() {
            let index = ranks
                .binary_search_by_key(&id, |entry| entry.0)
                .map_err(|_| ProgramCompileError::InternalInvariant)?;
            schema_ranks.push(ranks[index].1);
        }
        for component in &mut self.components {
            if component.mode.symmetric() {
                component
                    .inputs
                    .sort_unstable_by_key(|&input| schema_ranks[input]);
            }
        }
        Ok(())
    }

    pub(super) fn compile_reference(
        &mut self,
        reference: Option<&reference::ReferenceCompositionV1>,
    ) -> Result<(), ProgramCompileError> {
        for target in &mut self.targets {
            if !target.declaration.reference_appearance() {
                continue;
            }
            let invalid = || {
                ProgramCompileError::InvalidComputedAssignment(
                    ComputedAdmissionErrorV1::InvalidReferenceComposition,
                )
            };
            let occurrence = target
                .declaration
                .intent
                .as_ref()
                .and_then(|intent| intent.appearance)
                .ok_or_else(invalid)?;
            let (visible, backdrop) = reference
                .and_then(|value| value.occurrence(occurrence))
                .ok_or_else(invalid)?;
            target.effective_anchor = visible;
            target.anchor_lab = lab(visible);
            target.reference_backdrop = Some(backdrop);
        }
        Ok(())
    }
}

pub(super) struct ComputedSelectionV1 {
    targets: Box<[CompiledComputedTargetV1]>,
    components: Box<[ComputedComponentV1]>,
    factors: Box<[ComputedFactorV1]>,
    report_only_factors: Box<[ComputedFactorV1]>,
    material_components: Box<[usize]>,
    material_layers: Box<[components::MaterialLayerV1]>,
    /// A varying port cannot define one constant reference requirement or preference.
    single_state_materials: Box<[OpacityInputId]>,
    fixed_constraints: Box<[usize]>,
    budget: u64,
    total_budget: u64,
    execution_profile: [u8; 32],
    selection_components: Arc<[ProgramSelectionComponentV1]>,
    point_anchors: Option<Arc<contextual::reference_completion::CompiledPointAnchorsV1>>,
    prior_components: std::collections::HashMap<usize, components::ComponentReuseEntryV1>,
}

impl ComputedSelectionV1 {
    /// Marginals of different axes are sufficient exactly when each component
    /// and factor reads at most one axis. Its members vary together by construction.
    pub(super) fn accepts_field_coordinates(
        &self,
        coordinate: impl Fn(usize) -> Option<usize>,
    ) -> bool {
        let one_axis = |inputs: &[usize]| {
            let mut varying = inputs.iter().filter_map(|&input| coordinate(input));
            let first = varying.next();
            varying.all(|axis| Some(axis) == first)
        };
        self.sampling_dependencies().all(one_axis)
    }

    pub(super) fn placed_dependencies<Invocation>(
        &self,
        constraints: &[CompiledPointConstraint<Invocation>],
        mut visit: impl FnMut(&[usize], Option<[u32; 2]>),
    ) {
        for component in &*self.components {
            visit(&component.inputs, None);
        }
        for factor in self.factors.iter().chain(&*self.report_only_factors) {
            if let Some(index) = factor.constraint() {
                if let CompiledProgramConstraintBodyV1::ComputedVisibleRelation {
                    occurrences,
                    ..
                } = &constraints[index].body
                {
                    for pair in occurrences.windows(2) {
                        visit(
                            &factor.inputs,
                            Some([pair[0].occurrence.value(), pair[1].occurrence.value()]),
                        );
                    }
                    continue;
                }
            }
            visit(&factor.inputs, None);
        }
    }

    pub(super) fn sampling_dependencies(&self) -> impl Iterator<Item = &[usize]> {
        self.components.iter().map(|c| c.inputs.as_ref()).chain(
            self.factors
                .iter()
                .chain(&*self.report_only_factors)
                .map(|f| f.inputs.as_ref()),
        )
    }
}

/// Ascending indices into the compiled target schedule: authored preference
/// for ordered selection, canonical execution order for Point composition.
struct ComputedComponentV1 {
    choices: Arc<[OpacityInput]>,
    choice_classes: Box<[usize]>,
    targets: Box<[usize]>,
    constraints: Box<[usize]>,
    inputs: Box<[usize]>,
    physical: CompiledAppearanceConeV1,
    material_inputs: Arc<[usize]>,
    visible_materials: Option<Arc<components::VisibleMaterialsV1>>,
    mode: ProgramSelectionModeV1,
    point_equivalence: Option<PointEquivalenceV1>,
    backdrop_order: Option<PointBackdropOrderV1>,
    peer_graph: Option<identity::PeerSearchGraph>,
}

/// Physical order is independent of authoring IDs and of the symmetric
/// comparison. Only variables with their own source appear in `locals`.
struct PointBackdropOrderV1 {
    locals: Box<[usize]>,
    ranks: Box<[usize]>,
    requires_single_context: bool,
}

/// A substitution proof, not graph symmetry: every grouped source has the
/// same local feasible set and Point preference for every value of the rest.
struct PointEquivalenceV1 {
    representatives: Box<[usize]>,
    variables: Box<[usize]>,
    constraints: Box<[usize]>,
}

impl ComputedComponentV1 {
    fn uses_reference_search(&self, selection: &ComputedSelectionV1) -> bool {
        match self.mode {
            ProgramSelectionModeV1::JointReferencePeersV1 => true,
            ProgramSelectionModeV1::JointPointV1 => self.targets.iter().any(|&index| {
                let paint = &selection.targets[index].declaration;
                paint.prefer_hue_chroma() || paint.clean_radius.is_some()
            }),
            _ => self
                .targets
                .iter()
                .any(|&index| selection.targets[index].declaration.reference_appearance()),
        }
    }

    fn bind_choice(
        &self,
        bindings: &mut AdmittedAppearanceBindings,
        ranks: &[usize],
    ) -> Result<(), BindingError> {
        debug_assert!(ranks.is_empty() || ranks.len() == self.choices.len());
        for (i, input) in self.choices.iter().enumerate() {
            let rank = if ranks.is_empty() { 0 } else { ranks[i] };
            bindings.set_opacity(input.id, input.choice_at(rank))?;
        }
        Ok(())
    }

    fn matches_choice(&self, bindings: &AdmittedAppearanceBindings, ranks: &[usize]) -> bool {
        (ranks.is_empty() || ranks.len() == self.choices.len())
            && self.choices.iter().enumerate().all(|(i, input)| {
                let rank = if ranks.is_empty() { 0 } else { ranks[i] };
                bindings.opacity_bits(input.id) == Some(input.choice_at(rank).bits())
            })
    }
    fn point_representative(&self, local: usize) -> usize {
        self.point_equivalence
            .as_ref()
            .map_or(local, |equivalence| equivalence.representatives[local])
    }

    fn point_variable_count(&self) -> usize {
        self.point_equivalence
            .as_ref()
            .map_or(self.targets.len(), |equivalence| {
                equivalence.variables.len()
            })
    }

    fn point_variable(&self, ordinal: usize) -> usize {
        self.point_equivalence
            .as_ref()
            .map_or(ordinal, |equivalence| equivalence.variables[ordinal])
    }

    fn point_constraints(&self) -> &[usize] {
        self.point_equivalence
            .as_ref()
            .map_or(&self.constraints, |equivalence| &equivalence.constraints)
    }
}

/// The same compiled cone supports both initial and conditional independence.
struct ComputedFactorV1 {
    material_inputs: Box<[usize]>,
    targets: Box<[usize]>,
    inputs: Box<[usize]>,
    kind: ComputedFactorKindV1,
    /// The selected paint of every visible use, in the constraint's own order.
    subjects: Box<[Option<usize>]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ComputedFactorKindV1 {
    Constraint(usize),
    Objective(usize),
}

impl ComputedFactorV1 {
    fn constraint(&self) -> Option<usize> {
        match self.kind {
            ComputedFactorKindV1::Constraint(index) => Some(index),
            ComputedFactorKindV1::Objective(_) => None,
        }
    }
}

/// Borrowed projections keep one owner of target declarations and bindings.
#[derive(Clone, Copy)]
struct ComputedTargetsV1<'a> {
    all: &'a [CompiledComputedTargetV1],
    indices: Option<&'a [usize]>,
}

impl<'a> ComputedTargetsV1<'a> {
    fn new(selection: &'a ComputedSelectionV1, component: Option<&'a ComputedComponentV1>) -> Self {
        Self {
            all: &selection.targets,
            indices: component.map(|component| component.targets.as_ref()),
        }
    }

    fn len(self) -> usize {
        self.indices.map_or(self.all.len(), <[usize]>::len)
    }

    /// Copy committed sources into the incoming component's execution order.
    /// The caller tests the resulting tuple against this observation.
    fn propose_retained(self, prior: Option<&[Srgb8]>, values: &mut [Srgb8]) -> bool {
        let Some(prior) = prior else {
            return false;
        };
        debug_assert_eq!(self.all.len(), prior.len());
        debug_assert_eq!(self.len(), values.len());
        let mut changed = false;
        for (local, value) in values.iter_mut().enumerate() {
            let next = prior[self.indices.map_or(local, |indices| indices[local])];
            changed |= *value != next;
            *value = next;
        }
        changed
    }

    fn iter(
        self,
    ) -> impl ExactSizeIterator<Item = &'a CompiledComputedTargetV1> + DoubleEndedIterator {
        (0..self.len())
            .map(move |index| &self.all[self.indices.map_or(index, |indices| indices[index])])
    }
}

impl core::ops::Index<usize> for ComputedTargetsV1<'_> {
    type Output = CompiledComputedTargetV1;

    fn index(&self, index: usize) -> &Self::Output {
        &self.all[self.indices.map_or(index, |indices| indices[index])]
    }
}

pub(super) fn assign_preference(
    targets: &mut [Target],
    order: Option<&[TargetId]>,
) -> Result<(), ProgramCompileError> {
    let invalid = |error| ProgramCompileError::InvalidComputedAssignment(error);
    let computed = targets
        .iter()
        .filter(|target| matches!(target.intent, TargetIntentV1::Computed(_)))
        .count();
    let Some(order) = order else {
        return if computed == 0 {
            Ok(())
        } else {
            Err(invalid(ComputedAdmissionErrorV1::InvalidPreferenceOrder))
        };
    };
    if targets
        .iter()
        .any(|target| matches!(target.intent, TargetIntentV1::Finite(_)))
    {
        return Err(invalid(ComputedAdmissionErrorV1::MixedSelection));
    }
    if order.len() != computed {
        return Err(invalid(ComputedAdmissionErrorV1::InvalidPreferenceOrder));
    }
    for (ordinal, id) in order.iter().enumerate() {
        if order[..ordinal].contains(id) {
            return Err(invalid(ComputedAdmissionErrorV1::InvalidPreferenceOrder));
        }
        let Some(Target {
            intent: TargetIntentV1::Computed(value),
            ..
        }) = targets.iter_mut().find(|target| target.id == *id)
        else {
            return Err(invalid(ComputedAdmissionErrorV1::InvalidPreferenceOrder));
        };
        value.preference = ordinal as u64;
    }
    Ok(())
}

/// Small boxes are listed whole; wider ones are sampled along their paths.
const CUBE_ENUMERATION_LIMIT: u64 = 4_096;
const SAMPLE_TONES: i32 = 32;
/// Closer than one gray code, or a gray would win over the tint by rounding.
const TINT_TONES: u32 = 512;
const SAMPLE_CHROMAS: [f64; 3] = [0.0, 0.5, 1.0];
const SAMPLE_ANGLES: [f64; 5] = [-1.0, -0.5, 0.0, 0.5, 1.0];

fn cube_count(lower: [u8; 3], upper: [u8; 3]) -> u64 {
    (0..3).fold(1_u64, |count, axis| {
        count * (u64::from(upper[axis]) - u64::from(lower[axis]) + 1)
    })
}

fn sampled_cube(
    declaration: &ComputedTargetV1,
    lower: [u8; 3],
    upper: [u8; 3],
    path: &[Srgb8],
) -> Vec<Srgb8> {
    let fits = |rgb: Srgb8| {
        let bytes = rgb.bytes();
        (0..3).all(|axis| lower[axis] <= bytes[axis] && bytes[axis] <= upper[axis])
    };
    let mut colors: Vec<Srgb8> = path.iter().copied().filter(|&rgb| fits(rgb)).collect();
    if let Some(identity) = declaration
        .intent
        .as_ref()
        .map(|intent| intent.identity)
    {
        if !identity.neutral() {
            for step in 0..=TINT_TONES {
                let lightness = f64::from(step) / f64::from(TINT_TONES);
                let rgb = identity.tinted(lightness);
                if fits(rgb) {
                    colors.push(rgb);
                }
                // Where sRGB cannot hold the authored chroma, a slightly
                // turned hue may stay closer to it than the exact one.
                if declaration.prefer_hue_chroma() && step % 2 == 0 {
                    colors.extend(identity.turned(lightness).filter(|&rgb| fits(rgb)));
                }
            }
        }
        for step in -SAMPLE_TONES..=SAMPLE_TONES {
            let tone = f64::from(step) / f64::from(SAMPLE_TONES);
            for chroma in SAMPLE_CHROMAS {
                for angle in SAMPLE_ANGLES {
                    if let Some(rgb) = identity.sample_source(tone, chroma, angle) {
                        if fits(rgb) {
                            colors.push(rgb);
                        }
                    }
                }
            }
        }
    } else {
        for gray in 0..=u8::MAX {
            colors.push(Srgb8::new([gray; 3]));
        }
        for r in (0..=255_u8).step_by(32).chain([255]) {
            for g in (0..=255_u8).step_by(32).chain([255]) {
                for b in (0..=255_u8).step_by(32).chain([255]) {
                    let rgb = Srgb8::new([r, g, b]);
                    if fits(rgb) {
                        colors.push(rgb);
                    }
                }
            }
        }
    }
    colors.sort_unstable();
    colors.dedup();
    colors
}

pub(super) fn compile_selection(
    graph: &CompiledAppearanceGraph,
    targets: &[Target],
    finite: Option<&MaterialisedSelectionV1>,
    budget: u64,
) -> Result<ComputedSelectionV1, ProgramCompileError> {
    let invalid = ProgramCompileError::InvalidComputedAssignment;
    if finite.is_some()
        || targets
            .iter()
            .any(|target| matches!(target.intent, TargetIntentV1::Finite(_)))
    {
        return Err(invalid(ComputedAdmissionErrorV1::MixedSelection));
    }
    let mut compiled = Vec::new();
    let mut characters = std::collections::HashMap::new();
    let mut paths: std::collections::HashMap<Srgb8, Arc<[Srgb8]>> = Default::default();
    compiled
        .try_reserve_exact(targets.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for target in targets {
        let TargetIntentV1::Computed(declaration) = &target.intent else {
            continue;
        };
        declaration
            .source_domain()
            .cardinality()
            .ok_or(invalid(ComputedAdmissionErrorV1::InvalidDomain))?;
        let delta = f64::from_bits(declaration.max_delta_bits);
        if !delta.is_finite() || delta < 0.0 || !(delta * delta).is_finite() {
            return Err(invalid(ComputedAdmissionErrorV1::InvalidTolerance));
        }
        let character_source = declaration.derived_character.map_or(
            declaration.anchor,
            crate::color_intent::DerivedCharacterV1::character_anchor,
        );
        if declaration
            .intent
            .as_ref()
            .is_some_and(|intent| intent.identity.source() != character_source)
        {
            return Err(invalid(ComputedAdmissionErrorV1::InvalidColorIntent));
        }
        let source_anchor_lab = lab(declaration.anchor);
        let character = if declaration.prefer_hue_chroma() {
            characters
                .try_reserve(1)
                .map_err(|_| ProgramCompileError::ResourceExhausted)?;
            Some(Arc::clone(
                characters.entry(character_source).or_insert_with(|| {
                    Arc::new(SourceCharacterV1 {
                        reference: HueChromaReferenceV1::new(character_source),
                        exact: std::sync::OnceLock::new(),
                    })
                }),
            ))
        } else {
            None
        };
        compiled.push(CompiledComputedTargetV1 {
            id: target.id,
            binding: graph
                .bind_paint_input(target_paint_input_id(target.id))
                .ok_or(ProgramCompileError::InternalInvariant)?,
            declaration: declaration.try_clone_v1()?,
            effective_anchor: declaration.anchor,
            reference_backdrop: None,
            independent_backdrop: false,
            backdrop_level: Some(0),
            depth: Some(0),
            grounds: Box::new([]),
            paints: match &declaration.domain {
                SourceDomainV1::Palette(colors) => Arc::clone(colors),
                SourceDomainV1::Gray { lower, upper } => {
                    (*lower..=*upper).map(|v| Srgb8::new([v; 3])).collect()
                }
                SourceDomainV1::Cube { lower, upper } if lower == upper => {
                    Arc::from([Srgb8::new(*lower)])
                }
                SourceDomainV1::Cube { lower, upper }
                    if cube_count(*lower, *upper) <= CUBE_ENUMERATION_LIMIT =>
                {
                    let count = cube_count(*lower, *upper) as usize;
                    let mut colors = Vec::with_capacity(count);
                    for r in lower[0]..=upper[0] {
                        for g in lower[1]..=upper[1] {
                            for b in lower[2]..=upper[2] {
                                colors.push(Srgb8::new([r, g, b]));
                            }
                        }
                    }
                    Arc::from(colors)
                }
                SourceDomainV1::Cube { lower, upper } => {
                    let path = match paths.entry(declaration.anchor) {
                        std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                        std::collections::hash_map::Entry::Vacant(entry) => {
                            entry.insert(Arc::from(
                                crate::color_intent::path::pigment_path(declaration.anchor, &[])
                                    .map_err(|_| ProgramCompileError::InternalInvariant)?,
                            ))
                        }
                    };
                    Arc::from(sampled_cube(declaration, *lower, *upper, path))
                }
            },
            known: std::sync::OnceLock::new(),
            known_wide: std::sync::OnceLock::new(),
            dependent_tone: false,
            shared_paint: SharedPaintExposureV1::Observed(Vec::new()),
            appearance_inputs: Box::new([]),
            appearance_materials: Box::new([]),
            source_anchor_lab,
            character,
            anchor_lab: source_anchor_lab,
            appearance: declaration
                .intent
                .as_ref()
                .and_then(|v| v.appearance)
                .map(|id| {
                    graph
                        .bind_occurrence(id)
                        .ok_or(invalid(ComputedAdmissionErrorV1::MissingColorAppearance))
                })
                .transpose()?,
            tone_input: declaration
                .intent
                .as_ref()
                .and_then(|v| v.tone.as_ref()?.curve())
                .map(|tone| match tone.source() {
                    ToneSourceV1::Input(port) => graph
                        .surface_input_index(SurfaceInputPortId::new(port))
                        .map(ToneSourceV1::Input)
                        .ok_or(invalid(ComputedAdmissionErrorV1::MissingToneInput)),
                    ToneSourceV1::Backdrop
                        if declaration
                            .intent
                            .as_ref()
                            .and_then(|intent| intent.appearance)
                            .is_some() =>
                    {
                        Ok(ToneSourceV1::Backdrop)
                    }
                    ToneSourceV1::Backdrop => {
                        Err(invalid(ComputedAdmissionErrorV1::MissingColorAppearance))
                    }
                })
                .transpose()?,
            opaque: true,
        });
        if let Some(appearance) = declaration.intent.as_ref().and_then(|v| v.appearance) {
            if graph.occurrence_source_input(appearance) != Some(target_paint_input_id(target.id)) {
                return Err(invalid(ComputedAdmissionErrorV1::InvalidColorIntent));
            }
        }
    }
    for index in 0..compiled.len() {
        loop {
            let preference = compiled[index].declaration.preference;
            if preference == index as u64 {
                break;
            }
            // Сначала проверяем u64: на wasm32 преобразование индекса усечёт старшие биты.
            if preference >= compiled.len() as u64
                || compiled[preference as usize].declaration.preference == preference
            {
                return Err(invalid(ComputedAdmissionErrorV1::InvalidPreferenceOrder));
            }
            // Каждый обмен окончательно ставит один ранг вместе со всей записью на его место.
            compiled.swap(index, preference as usize);
        }
    }
    let contextual = compiled
        .iter()
        .any(|target| target.declaration.intent.is_some());
    let reference = compiled
        .iter()
        .any(|target| target.declaration.reference_appearance());
    Ok(ComputedSelectionV1 {
        targets: compiled.into_boxed_slice(),
        components: Box::new([]),
        factors: Box::new([]),
        report_only_factors: Box::new([]),
        material_components: Box::new([]),
        material_layers: Box::new([]),
        single_state_materials: Box::new([]),
        fixed_constraints: Box::new([]),
        budget,
        total_budget: budget,
        execution_profile: if reference {
            contextual::reference_execution_profile_identity(budget)
        } else if contextual {
            contextual::execution_profile_identity(budget)
        } else {
            execution_profile_identity(budget)
        },
        selection_components: Arc::from([]),
        point_anchors: None,
        prior_components: Default::default(),
    })
}

fn lab(rgb: Srgb8) -> [f64; 3] {
    crate::spaces::oklab::srgb8_to_oklab(rgb)
}

fn squared_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let [l, a, b] = std::array::from_fn::<_, 3, _>(|i| a[i] - b[i]);
    (l * l + a * a) + b * b
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompletionV1 {
    AmbiguousPreference,
    AuthoredExact,
    Complete,
    BudgetExhausted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SearchEvidenceV1 {
    completion: CompletionV1,
    // Domain traversal can be complete even when feasible objective
    // profiles could not be ordered. This is separate from open regions.
    numerical_order_unresolved: bool,
    visited: u64,
    regions: u64,
    points: u64,
    endpoint_evaluations: u64,
    examined: u64,
    // Учёт незавершённых областей обхода не зависит от мощности произведения.
    // Каждая новая область расходует посещение: open_regions <= regions <= visited <= budget.
    open_regions: u64,
}

impl SearchEvidenceV1 {
    fn close_region(&mut self) -> Result<(), ()> {
        self.open_regions = self.open_regions.checked_sub(1).ok_or(())?;
        Ok(())
    }
}

struct SearchResultV1 {
    evidence: SearchEvidenceV1,
    values: Option<Vec<Srgb8>>,
    reference_selections:
        Option<std::sync::Arc<[crate::program_wire::ProgramReferenceSelectionV1]>>,
}

#[derive(Clone, Copy)]
struct RegionNodeV1<'a> {
    depth: usize,
    domain: AssignmentDomainV1<'a>,
    lower_score: f64,
    ordinal: Option<u64>,
}

fn region_node<'a>(
    depth: usize,
    domain: AssignmentDomainV1<'a>,
    budget: u64,
    preference: [f64; 3],
    evidence: &mut SearchEvidenceV1,
) -> Option<RegionNodeV1<'a>> {
    if evidence.visited >= budget {
        return None;
    }
    evidence.visited += 1;
    evidence.regions += 1;
    evidence.open_regions += 1;
    Some(RegionNodeV1 {
        depth,
        domain,
        lower_score: domain.lower_score(preference),
        ordinal: None,
    })
}

#[derive(Clone, Copy)]
enum RegionConstraintV1 {
    TonalHierarchy {
        slot: CompiledOccurrenceSlotV1,
        weaker: CompiledOccurrenceSlotV1,
        required: f64,
        weaker_contrast: Option<Wcag22CriterionV1>,
    },
    Wcag {
        slot: CompiledOccurrenceSlotV1,
        criterion: Wcag22CriterionV1,
    },
    Exact {
        slot: CompiledOccurrenceSlotV1,
        expected: Srgb8,
    },
    NominalSrgb8Visible {
        slot: CompiledOccurrenceSlotV1,
    },
    ContrastOrder {
        slot: CompiledOccurrenceSlotV1,
        weaker: CompiledOccurrenceSlotV1,
        allow_ties: bool,
    },
    Lpc {
        slot: CompiledOccurrenceSlotV1,
        bounds: crate::constraints::VisibleLpcBoundsV1,
    },
    LightnessOrder {
        slot: CompiledOccurrenceSlotV1,
        lighter: CompiledOccurrenceSlotV1,
        allow_ties: bool,
    },
    Separation {
        slot: CompiledOccurrenceSlotV1,
        other: Option<CompiledOccurrenceSlotV1>,
        bounds: crate::constraints::VisibleSeparationBoundsV1,
    },
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct RegionPointV1 {
    visible: [u8; 3],
    backdrop: [u8; 3],
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct RegionConstraintPointV1 {
    subject: SourceOverCertificateV1,
    comparison: [u8; 3],
    weaker: [u8; 3],
    weaker_backdrop: [u8; 3],
}

impl RegionConstraintV1 {
    fn point(
        self,
        evaluation: &AppearanceEvaluationView<'_, '_>,
    ) -> Option<RegionConstraintPointV1> {
        let slot = match self {
            Self::Wcag { slot, .. }
            | Self::Lpc { slot, .. }
            | Self::Exact { slot, .. }
            | Self::NominalSrgb8Visible { slot }
            | Self::ContrastOrder { slot, .. }
            | Self::LightnessOrder { slot, .. }
            | Self::Separation { slot, .. }
            | Self::TonalHierarchy { slot, .. } => slot,
        };
        let point = evaluation.occurrence_at(slot)?;
        let (weaker, weaker_backdrop) = match self {
            Self::TonalHierarchy { weaker, .. } | Self::ContrastOrder { weaker, .. } => {
                let pixel = evaluation.occurrence_at(weaker)?;
                (pixel.visible(), pixel.certificate().backdrop_rgb())
            }
            _ => ([0; 3], [0; 3]),
        };
        Some(RegionConstraintPointV1 {
            subject: *point.certificate(),
            comparison: match self {
                Self::Separation {
                    other: Some(peer), ..
                }
                | Self::LightnessOrder { lighter: peer, .. } => {
                    evaluation.occurrence_at(peer)?.visible()
                }
                _ => point.certificate().backdrop_rgb(),
            },
            weaker,
            weaker_backdrop,
        })
    }
    fn may_pass(
        self,
        lower: RegionConstraintPointV1,
        upper: RegionConstraintPointV1,
    ) -> Result<bool, ()> {
        let visible = (lower.subject.output_rgb(), upper.subject.output_rgb());
        let backdrop = (lower.comparison, upper.comparison);
        match self {
            Self::Wcag { criterion, .. } => {
                contrast_bounds::source_over_may_pass(lower.subject, upper.subject, criterion)
            }
            Self::Exact { expected, .. } => Ok(expected
                .bytes()
                .iter()
                .enumerate()
                .all(|(i, value)| visible.0[i] <= *value && *value <= visible.1[i])),
            Self::NominalSrgb8Visible { .. } => {
                Ok(crate::clean_set::ExactNominalSrgb8CleanSetV2
                    .intersects_box(visible.0, visible.1))
            }
            Self::Lpc { bounds, .. } => Ok(bounds.may_contain(visible, backdrop)),
            Self::ContrastOrder { allow_ties, .. } => {
                let bound = crate::constraints::visible_contrast_order::contrast_box;
                let stronger = bound([visible.0, visible.1], [backdrop.0, backdrop.1]);
                let weaker = bound(
                    [lower.weaker, upper.weaker],
                    [lower.weaker_backdrop, upper.weaker_backdrop],
                );
                Ok(if allow_ties {
                    stronger[1] >= weaker[0]
                } else {
                    stronger[1] > weaker[0]
                })
            }
            Self::LightnessOrder { allow_ties, .. } => {
                // A passing emission includes a passing nominal point. Exclude the whole
                // box only if even its lightest right and darkest left cannot be ordered.
                let (darkest, _) =
                    crate::spaces::oklab::srgb8_box_oklab_bounds(visible.0, visible.1);
                let (_, lightest) =
                    crate::spaces::oklab::srgb8_box_oklab_bounds(backdrop.0, backdrop.1);
                Ok(
                    crate::constraints::ProgramVisibleLightnessOrderMeasurementV1::permits(
                        lightest[0] - darkest[0],
                        allow_ties,
                    ),
                )
            }
            Self::Separation { bounds, .. } => {
                let [minimum, maximum] =
                    crate::spaces::oklab::srgb8_boxes_distance_bounds(visible, backdrop);
                Ok(minimum <= bounds.maximum() && maximum >= bounds.minimum())
            }
            Self::TonalHierarchy {
                required,
                weaker_contrast,
                ..
            } => {
                let luminance = |lower, upper| {
                    [lower, upper].map(|rgb| {
                        crate::color_intent::reference_transport::luminance(Srgb8::new(rgb))
                    })
                };
                let stronger = luminance(visible.0, visible.1);
                let weaker = luminance(lower.weaker, upper.weaker);
                let background = luminance(backdrop.0, backdrop.1);
                if let Some(criterion) = weaker_contrast {
                    let limits =
                        crate::color_intent::reference_transport::wcag_weak_luminance_limits(
                            [Srgb8::new(backdrop.0), Srgb8::new(backdrop.1)],
                            criterion,
                        );
                    Ok(CompiledTonalHierarchyV1::pair_possible_with_weak_limits(
                        required, stronger, weaker, background, limits,
                    ))
                } else {
                    Ok(CompiledTonalHierarchyV1::pair_possible_ratio(
                        required, stronger, weaker, background,
                    ))
                }
            }
        }
    }
}

fn region_constraints<Evaluation: ProgramConstraintEvaluatorSetV1>(
    epoch: &ProgramEpochV1<Evaluation>,
    constraint_indices: Option<&[usize]>,
) -> Result<Vec<RegionConstraintV1>, ()> {
    let mut result = Vec::new();
    if !epoch.graph.supports_rgb_box_endpoints() {
        return Ok(result);
    }
    let count = constraint_indices.map_or(epoch.constraints.len(), <[usize]>::len);
    let capacity = (0..count).try_fold(0_usize, |total, ordinal| {
        let index = constraint_indices.map_or(ordinal, |indices| indices[ordinal]);
        let constraint = &epoch.constraints[index];
        let entries = if !ProgramEvaluationPhaseV1::Hard.includes(constraint.mode) {
            0
        } else {
            match &constraint.body {
                CompiledProgramConstraintBodyV1::ComputedVisibleRelation {
                    occurrences, ..
                } => occurrences.len().checked_sub(1).ok_or(())?,
                CompiledProgramConstraintBodyV1::VisibleUnary { .. }
                | CompiledProgramConstraintBodyV1::VisibleRelation {
                    invocation:
                        CompiledCoreRelationInvocationV1::PairSeparation(_)
                        | CompiledCoreRelationInvocationV1::VisibleLightnessOrder { .. }
                        | CompiledCoreRelationInvocationV1::VisibleContrastOrder { .. },
                    ..
                } => 1,
                _ => 0,
            }
        };
        total.checked_add(entries).ok_or(())
    })?;
    result.try_reserve_exact(capacity).map_err(|_| ())?;
    for ordinal in 0..count {
        let index = constraint_indices.map_or(ordinal, |indices| indices[ordinal]);
        let constraint = &epoch.constraints[index];
        if !ProgramEvaluationPhaseV1::Hard.includes(constraint.mode) {
            continue;
        }
        if let CompiledProgramConstraintBodyV1::VisibleRelation {
            reference,
            candidates,
            invocation,
        } = &constraint.body
        {
            match invocation {
                CompiledCoreRelationInvocationV1::PairSeparation(bounds) => {
                    let [peer] = candidates.as_ref() else {
                        return Err(());
                    };
                    result.push(RegionConstraintV1::Separation {
                        slot: reference.slot,
                        other: Some(peer.slot),
                        bounds: *bounds,
                    });
                }
                CompiledCoreRelationInvocationV1::VisibleContrastOrder { allow_ties } => {
                    let [peer] = candidates.as_ref() else {
                        return Err(());
                    };
                    result.push(RegionConstraintV1::ContrastOrder {
                        slot: reference.slot,
                        weaker: peer.slot,
                        allow_ties: *allow_ties,
                    });
                }
                CompiledCoreRelationInvocationV1::VisibleLightnessOrder { allow_ties } => {
                    let [peer] = candidates.as_ref() else {
                        return Err(());
                    };
                    result.push(RegionConstraintV1::LightnessOrder {
                        slot: reference.slot,
                        lighter: peer.slot,
                        allow_ties: *allow_ties,
                    });
                }
                _ => {}
            }
        }
        if let CompiledProgramConstraintBodyV1::ComputedVisibleRelation {
            occurrences,
            hierarchy,
        } = &constraint.body
        {
            for (pair, &required) in occurrences.windows(2).zip(hierarchy.ratios()) {
                // The interval proof cancels one physical backdrop. Separate
                // positions retain their individual backdrops in the point check.
                if !epoch.graph.share_backdrop(pair[0].slot, pair[1].slot) {
                    continue;
                }
                result.push(RegionConstraintV1::TonalHierarchy {
                    slot: pair[0].slot,
                    weaker: pair[1].slot,
                    required,
                    weaker_contrast: None,
                });
            }
        }
        let CompiledProgramConstraintBodyV1::VisibleUnary {
            slot, invocation, ..
        } = constraint.body
        else {
            continue;
        };
        match epoch.evaluator.constraint_content(invocation) {
            ProgramConstraintContentV1::Wcag22Srgb8 { criterion, .. } => {
                result.push(RegionConstraintV1::Wcag { slot, criterion })
            }
            ProgramConstraintContentV1::ExactSrgb8 { expected, .. } => {
                result.push(RegionConstraintV1::Exact { slot, expected })
            }
            ProgramConstraintContentV1::NominalSrgb8Visible {
                release: crate::clean_set::EXACT_NOMINAL_SRGB8_CLEAN_SET_RELEASE_SHA256_V2,
            } => result.push(RegionConstraintV1::NominalSrgb8Visible { slot }),
            ProgramConstraintContentV1::VisibleLpc { bounds } => {
                result.push(RegionConstraintV1::Lpc { slot, bounds })
            }
            ProgramConstraintContentV1::VisibleSeparation { bounds, .. } => {
                result.push(RegionConstraintV1::Separation {
                    slot,
                    other: None,
                    bounds,
                })
            }
            _ => {}
        }
    }
    bind_weaker_contrast(&mut result);
    Ok(result)
}

/// A hierarchy pair and a WCAG requirement can share a stronger bound only
/// when they address the same sealed occurrence (including its backdrop).
/// Index the WCAG prefix in place, strongest criterion first for each slot.
/// Preparation is O(n + w log w + h log w) without a second allocation.
fn bind_weaker_contrast(constraints: &mut [RegionConstraintV1]) {
    if !constraints
        .iter()
        .any(|constraint| matches!(constraint, RegionConstraintV1::TonalHierarchy { .. }))
    {
        return;
    }
    let mut wcag_count = 0;
    for index in 0..constraints.len() {
        if matches!(constraints[index], RegionConstraintV1::Wcag { .. }) {
            constraints.swap(index, wcag_count);
            wcag_count += 1;
        }
    }
    if wcag_count == 0 {
        return;
    }
    let (wcag, other) = constraints.split_at_mut(wcag_count);
    wcag.sort_unstable_by_key(|constraint| match *constraint {
        RegionConstraintV1::Wcag { slot, criterion } => Some((
            slot,
            std::cmp::Reverse(crate::wcag22::twice_minimum_contrast(criterion)),
        )),
        _ => None,
    });
    for constraint in other {
        let RegionConstraintV1::TonalHierarchy {
            weaker,
            weaker_contrast,
            ..
        } = constraint
        else {
            continue;
        };
        let index = wcag.partition_point(|constraint| {
            matches!(*constraint, RegionConstraintV1::Wcag { slot, .. } if slot < *weaker)
        });
        *weaker_contrast = match wcag.get(index) {
            Some(RegionConstraintV1::Wcag { slot, criterion }) if slot == weaker => {
                Some(*criterion)
            }
            _ => None,
        };
    }
}

struct RegionPruningV1<'scope> {
    constraints: Vec<RegionConstraintV1>,
    lower: Vec<Option<RegionConstraintPointV1>>,
    endpoint_evaluations: u64,
    physical: &'scope CompiledAppearanceConeV1,
}

impl<'scope> RegionPruningV1<'scope> {
    fn new<E: ProgramConstraintEvaluatorSetV1>(
        epoch: &ProgramEpochV1<E>,
        component: &'scope ComputedComponentV1,
    ) -> Result<Self, ()> {
        let constraints = region_constraints(epoch, Some(&component.constraints))?;
        Ok(Self {
            physical: &component.physical,
            lower: buffer(constraints.len(), None)?,
            constraints,
            endpoint_evaluations: 0,
        })
    }

    fn may_pass<Evaluation: ProgramConstraintEvaluatorSetV1>(
        &mut self,
        targets: ComputedTargetsV1<'_>,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<Evaluation>,
        scenario_set: NonEmptyScenarioSetV1<'_>,
        branch: Option<(RegionNodeV1, &[Srgb8])>,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>> {
        if self.constraints.is_empty() {
            return Ok(true);
        }
        let schema = epoch.observation_group.schema.as_slice();
        for case_index in 0..scenario_set.len().get() {
            let observed = scenario_set
                .physical_values(case_index)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            if observed.len() != schema.len() {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            }
            for high in [false, true] {
                for (i, target) in targets.iter().enumerate() {
                    let value = match branch {
                        Some((node, values)) if i < node.depth => values[i],
                        _ => {
                            let (lo, hi) = match branch {
                                Some((node, _)) if i == node.depth => node.domain,
                                _ => target.declaration.source_domain(),
                            }
                            .bounds();
                            Srgb8::new(if high { hi } else { lo })
                        }
                    };
                    runtime
                        .bindings
                        .overwrite_paint_input_at(
                            target.binding,
                            EncodedPointPaintValueV1::opaque(value),
                        )
                        .map_err(map_program_execution_binding_error)?;
                }
                let mut paints = epoch
                    .graph
                    .prepare_scoped_surface_cases(
                        self.physical,
                        runtime.bindings,
                        runtime.workspace,
                    )
                    .map_err(map_program_execution_binding_error)?;
                let evaluation = paints.evaluate_physical_case(observed);
                self.endpoint_evaluations += 1;
                for (index, constraint) in self.constraints.iter().enumerate() {
                    let point = constraint
                        .point(&evaluation)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    if !high {
                        self.lower[index] = Some(point);
                        continue;
                    }
                    let possible = constraint
                        .may_pass(
                            self.lower[index]
                                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?,
                            point,
                        )
                        .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                    if !possible {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
thread_local! {
    static CORRUPT_FINAL_SOURCE: std::cell::Cell<Option<Srgb8>> = const { std::cell::Cell::new(None) };
}

fn buffer<T: Clone>(len: usize, value: T) -> Result<Vec<T>, ()> {
    let mut result = Vec::new();
    result.try_reserve_exact(len).map_err(|_| ())?;
    result.resize(len, value);
    Ok(result)
}

fn select_component<Evaluation>(
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<Evaluation>,
    scenario_set: NonEmptyScenarioSetV1<'_>,
    budget: u64,
    retained: Option<&[Srgb8]>,
) -> Result<SearchResultV1, ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let targets = ComputedTargetsV1::new(selection, Some(component));
    let count = targets.len();
    let allocate = |_| ProgramSessionEvaluationError::ResourceExhausted;
    let mut values = buffer(count, Srgb8::new([0; 3])).map_err(allocate)?;
    let mut evidence = SearchEvidenceV1 {
        completion: CompletionV1::BudgetExhausted,
        numerical_order_unresolved: false,
        visited: 0,
        regions: 0,
        points: 0,
        endpoint_evaluations: 0,
        examined: 0,
        open_regions: 0,
    };
    if budget == 0 {
        return Ok(SearchResultV1 {
            reference_selections: None,
            evidence,
            values: None,
        });
    }
    values
        .iter_mut()
        .zip(targets.iter())
        .for_each(|(value, target)| *value = target.declaration.anchor);
    let mut authored = true;
    loop {
        evidence.visited += 1;
        evidence.points += 1;
        if targets
            .iter()
            .zip(&values)
            .all(|(target, &value)| target.declaration.source_domain().contains(value))
        {
            evidence.examined += 1;
            apply_targets::<Evaluation>(targets, runtime, &values)?;
            if !scan_program_candidate_scoped(
                runtime,
                epoch,
                scenario_set,
                0,
                ProgramEvaluationPhaseV1::Hard,
                ProgramCandidateCollectionV1::none(),
                ProgramCandidateScanV1::Constraints {
                    indices: &component.constraints,
                    physical: Some(&component.physical),
                },
            )? {
                if authored {
                    evidence.completion = CompletionV1::AuthoredExact;
                }
                return Ok(SearchResultV1 {
                    reference_selections: None,
                    evidence,
                    values: Some(values),
                });
            }
        }
        if !authored
            || evidence.visited >= budget
            || !targets.propose_retained(retained, &mut values)
        {
            break;
        }
        authored = false;
    }
    if runtime.goal == ProgramResolutionGoalV1::FirstFrame {
        return Ok(SearchResultV1 {
            reference_selections: None,
            evidence,
            values: None,
        });
    }
    let mut best_values = buffer(count, Srgb8::new([0; 3])).map_err(allocate)?;
    let mut scores = buffer(count, 0.0).map_err(allocate)?;
    let mut best_scores = buffer(count, 0.0).map_err(allocate)?;
    let mut pruning = RegionPruningV1::new(epoch, component).map_err(allocate)?;
    let mut stack = Vec::new();
    // DFS хранит не более одной второй ветви на каждый шаг деления и одного
    // продолжения листа на target. Граница следует длинам осей, не произведению.
    let stack_limit = targets
        .iter()
        .try_fold(1_usize, |capacity, target| {
            capacity.checked_add(target.declaration.source_domain().split_depth() + 1)
        })
        .ok_or(ProgramSessionEvaluationError::ResourceExhausted)?;
    stack
        .try_reserve_exact(stack_limit)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    let mut has_best = false;
    let Some(root) = region_node(
        0,
        targets[0].declaration.source_domain(),
        budget,
        targets[0].anchor_lab,
        &mut evidence,
    ) else {
        return Ok(SearchResultV1 {
            reference_selections: None,
            evidence,
            values: has_best.then_some(best_values),
        });
    };
    stack.push(root);
    while let Some(mut node) = stack.pop() {
        let depth = node.depth;
        let target = &targets[depth];
        let volume = node
            .domain
            .cardinality()
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        if node.ordinal.is_none() {
            scores[depth] = node.lower_score;
            let delta = f64::from_bits(target.declaration.max_delta_bits);
            let worse = node.lower_score > delta * delta
                || has_best
                    && compare_scores(&scores[..=depth], &best_scores[..=depth])
                        == Ordering::Greater;
            let possible = !worse
                && pruning.may_pass(
                    targets,
                    runtime,
                    epoch,
                    scenario_set,
                    Some((node, &values)),
                )?;
            evidence.endpoint_evaluations = pruning.endpoint_evaluations;
            if !possible {
                evidence
                    .close_region()
                    .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                continue;
            }
            if volume > 64 {
                let (left, right) = node.domain.split();
                let Some(left) = region_node(depth, left, budget, target.anchor_lab, &mut evidence)
                else {
                    return Ok(SearchResultV1 {
                        reference_selections: None,
                        evidence,
                        values: has_best.then_some(best_values),
                    });
                };
                let Some(right) =
                    region_node(depth, right, budget, target.anchor_lab, &mut evidence)
                else {
                    return Ok(SearchResultV1 {
                        reference_selections: None,
                        evidence,
                        values: has_best.then_some(best_values),
                    });
                };
                let (first, second) = if left.lower_score <= right.lower_score {
                    (left, right)
                } else {
                    (right, left)
                };
                // Обе непересекающиеся ветви уже приняты; теперь закрываем родителя.
                evidence
                    .close_region()
                    .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                stack.push(second);
                stack.push(first);
                continue;
            }
            node.ordinal = Some(0);
            stack.push(node);
            continue;
        }
        if evidence.visited == budget {
            return Ok(SearchResultV1 {
                reference_selections: None,
                evidence,
                values: has_best.then_some(best_values),
            });
        }
        evidence.visited += 1;
        evidence.points += 1;
        let ordinal = node
            .ordinal
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        let value = node.domain.value(ordinal);
        if ordinal + 1 < volume {
            // Продолжение сохраняет открытое обязательство всей листовой области.
            stack.push(RegionNodeV1 {
                ordinal: Some(ordinal + 1),
                ..node
            });
        } else {
            evidence
                .close_region()
                .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
        }
        values[depth] = value;
        scores[depth] = squared_distance(lab(value), target.anchor_lab);
        let delta = f64::from_bits(target.declaration.max_delta_bits);
        let worse_prefix = has_best
            && compare_scores(&scores[..=depth], &best_scores[..=depth]) == Ordering::Greater;
        if scores[depth] > delta * delta || worse_prefix {
            continue;
        }
        if depth + 1 < count {
            let Some(next) = region_node(
                depth + 1,
                targets[depth + 1].declaration.source_domain(),
                budget,
                targets[depth + 1].anchor_lab,
                &mut evidence,
            ) else {
                return Ok(SearchResultV1 {
                    reference_selections: None,
                    evidence,
                    values: has_best.then_some(best_values),
                });
            };
            stack.push(next);
            continue;
        }
        evidence.examined += 1;
        apply_targets::<Evaluation>(targets, runtime, &values)?;
        if !scan_program_candidate_scoped(
            runtime,
            epoch,
            scenario_set,
            0,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1::none(),
            ProgramCandidateScanV1::Constraints {
                indices: &component.constraints,
                physical: Some(&component.physical),
            },
        )? && (!has_best
            || compare_scores(&scores, &best_scores).then_with(|| values.cmp(&best_values))
                == Ordering::Less)
        {
            best_values.copy_from_slice(&values);
            best_scores.copy_from_slice(&scores);
            has_best = true;
        }
    }
    // Пустой стек не доказывает полноту: потерянная ветвь оставит обязательство.
    if evidence.open_regions != 0 {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }
    evidence.completion = CompletionV1::Complete;
    Ok(SearchResultV1 {
        reference_selections: None,
        evidence,
        values: has_best.then_some(best_values),
    })
}

fn compare_scores(left: &[f64], right: &[f64]) -> Ordering {
    left.iter()
        .zip(right)
        .map(|(a, b)| a.total_cmp(b))
        .find(|order| *order != Ordering::Equal)
        .unwrap_or(Ordering::Equal)
}

fn apply<Evaluation>(
    selection: &ComputedSelectionV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    values: &[Srgb8],
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    apply_targets::<Evaluation>(ComputedTargetsV1::new(selection, None), runtime, values)
}

fn apply_targets<Evaluation>(
    targets: ComputedTargetsV1<'_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    values: &[Srgb8],
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    if values.len() != targets.len() {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }
    for (target, &value) in targets.iter().zip(values) {
        runtime
            .bindings
            .overwrite_paint_input_at(target.binding, EncodedPointPaintValueV1::opaque(value))
            .map_err(map_program_execution_binding_error)?;
    }
    Ok(())
}

pub(crate) struct ComputedStoppedV1 {
    pub(super) diagnostics: crate::program_diagnostics::ProgramDiagnosticsV1,
    pub(super) identity: ComputedIdentityV1,
    pub(super) observation: RevisionBoundObservationV1,
    search: SearchEvidenceV1,
    execution_profile: [u8; 32],
}

impl session_private::EvidenceSealed for ComputedStoppedV1 {}
impl ComputedStoppedV1 {
    pub(crate) const fn diagnostics(&self) -> &crate::program_diagnostics::ProgramDiagnosticsV1 {
        &self.diagnostics
    }
}
impl SessionEvidenceV1 for ComputedStoppedV1 {
    fn observation(&self) -> &RevisionBoundObservationV1 {
        &self.observation
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComputedOptimalityV1 {
    Exact,
    Unfinished,
}

pub(super) fn prepare_point_anchors<E: ProgramConstraintEvaluatorSetV1>(
    epoch: &mut ProgramEpochV1<E>,
    previous: Option<(
        PriorCompilationV1<'_, E>,
        crate::appearance::ChangedAppearanceInputsV1,
    )>,
) -> Result<(), ProgramCompileError> {
    let (points, prior_components) = match previous {
        Some(((old, verified), changed)) => {
            components::unchanged_anchors(old, epoch, verified, &changed)?
        }
        None => Default::default(),
    };
    let needed = matches!(&epoch.target_selection, CompiledTargetSelectionV1::Computed(selection) if selection.components.iter().any(|component| matches!(component.mode, ProgramSelectionModeV1::JointPointV1 | ProgramSelectionModeV1::JointReferencePeersV1)));
    if needed {
        let anchors = contextual::reference_completion::CompiledPointAnchorsV1::new(epoch, &points)
            .map_err(|error| match error {
                contextual::reference_completion::ReferenceCompletionErrorV1::ResourceExhausted => {
                    ProgramCompileError::ResourceExhausted
                }
                _ => ProgramCompileError::InternalInvariant,
            })?;
        if let CompiledTargetSelectionV1::Computed(selection) = &mut epoch.target_selection {
            selection.point_anchors = Some(Arc::new(anchors));
        }
    }
    if let CompiledTargetSelectionV1::Computed(selection) = &mut epoch.target_selection {
        selection.prior_components = prior_components;
    }
    Ok(())
}

pub(crate) struct ComputedVerifiedV1<Evaluation: ProgramConstraintEvaluatorSetV1> {
    pub(super) identity: ComputedIdentityV1,
    execution_profile: [u8; 32],
    pub(super) observation: RevisionBoundObservationV1,
    pub(super) proof: crate::shared::Shared<ComputedProofV1<Evaluation>>,
}

/// Exact evidence of one physical input, assignment and execution profile.
/// Several admitted revisions may share this proof and its evaluation arena.
pub(crate) struct ComputedProofV1<Evaluation: ProgramConstraintEvaluatorSetV1> {
    pub(super) pixel_report: std::sync::OnceLock<crate::program_wire::ProgramAssessmentReportV1>,
    values: Box<[Srgb8]>,
    search: SearchEvidenceV1,
    reference_selections:
        Option<std::sync::Arc<[crate::program_wire::ProgramReferenceSelectionV1]>>,
    components: std::sync::Arc<[components::VerifiedComponentV1]>,
    selection_components: Arc<[ProgramSelectionComponentV1]>,
    pub(super) arena: ProgramEvaluationArenaLeaseV1<Evaluation>,
}

impl<E: ProgramConstraintEvaluatorSetV1> std::ops::Deref for ComputedVerifiedV1<E> {
    type Target = ComputedProofV1<E>;
    fn deref(&self) -> &Self::Target {
        &self.proof
    }
}

impl<Evaluation: ProgramConstraintEvaluatorSetV1> ComputedVerifiedV1<Evaluation> {
    fn bind_raster_paints(
        &self,
        selection: &ComputedSelectionV1,
        bindings: &mut AdmittedAppearanceBindings,
    ) -> Result<(), BindingError> {
        for (component, solved) in selection.components.iter().zip(self.components.iter()) {
            component.bind_choice(bindings, solved.ranks.as_deref().unwrap_or_default())?;
        }
        for (target, &value) in selection.targets.iter().zip(&self.values) {
            bindings.overwrite_paint_input_at(
                target.binding,
                EncodedPointPaintValueV1::opaque(value),
            )?;
        }
        Ok(())
    }
    pub(crate) fn pixel_report_cache(
        &self,
    ) -> Option<&std::sync::OnceLock<crate::program_wire::ProgramAssessmentReportV1>> {
        self.observation.pixel_capture().map(|_| &self.pixel_report)
    }
    pub(crate) fn selection_components(&self) -> &Arc<[ProgramSelectionComponentV1]> {
        &self.selection_components
    }
    pub(crate) fn reference_selections(
        &self,
    ) -> Option<&std::sync::Arc<[crate::program_wire::ProgramReferenceSelectionV1]>> {
        self.reference_selections.as_ref()
    }
    pub(super) fn optimality(&self) -> ComputedOptimalityV1 {
        // Each verified component retains its own search proof through observation reuse.
        // Completing the byte domain suffices only for a discrete selection policy.
        if self
            .components
            .iter()
            .zip(self.selection_components.iter())
            .all(|(verified, component)| verified.proves_optimum(component.mode()))
        {
            ComputedOptimalityV1::Exact
        } else {
            ComputedOptimalityV1::Unfinished
        }
    }
}

impl CompiledCoreProgramV1 {
    pub(crate) fn can_reuse_pixel_proof(
        &self,
        state: &ProgramVerifiedOutcomeV1<CoreProgramEvaluatorsV1>,
        goal: ProgramResolutionGoalV1,
    ) -> bool {
        matches!((&self.owner_generation.target_selection, state),
            (CompiledTargetSelectionV1::Computed(selection), ProgramVerifiedOutcomeV1::Computed(verified))
                if selection.can_reuse_profile(verified.execution_profile, selection.profile_for(goal), goal))
    }

    pub(crate) fn raster_paints(
        &self,
        state: &ProgramVerifiedOutcomeV1<CoreProgramEvaluatorsV1>,
        coverage: &[(u32, crate::program_wire::ProgramPixelCoverageV1)],
    ) -> Result<crate::program_wire::ProgramRasterPaints, crate::program_wire::ProgramRuntimeErrorV1>
    {
        use crate::program_wire::ProgramRuntimeErrorV1 as Error;
        let epoch = &self.owner_generation;
        let (
            CompiledTargetSelectionV1::Computed(selection),
            ProgramVerifiedOutcomeV1::Computed(verified),
        ) = (&epoch.target_selection, state)
        else {
            return Err(Error::Update);
        };
        let error = |e| match e {
            BindingError::ResourceExhausted => Error::ResourceExhausted,
            _ => Error::InternalInvariant,
        };
        let mut bindings = epoch.binding_template.try_clone_v1().map_err(error)?;
        epoch
            .bind_materials(&mut bindings, &verified.observation)
            .map_err(error)?;
        verified
            .bind_raster_paints(selection, &mut bindings)
            .map_err(error)?;
        let phases = verified
            .observation
            .materials()
            .and_then(|m| m.byte_ports())
            .unwrap_or_default();
        let sources = match verified.observation.materials() {
            Some(crate::observation::ObservedOpacitiesV1::Pixels { source_ports, .. }) => {
                source_ports.as_ref()
            }
            _ => &[],
        };
        epoch
            .graph
            .raster_paints(&bindings, phases, sources, coverage)
            .map_err(error)
    }
}

impl<Evaluation: ProgramConstraintEvaluatorSetV1> session_private::EvidenceSealed
    for ComputedVerifiedV1<Evaluation>
{
}
impl<Evaluation: ProgramConstraintEvaluatorSetV1> SessionEvidenceV1
    for ComputedVerifiedV1<Evaluation>
{
    fn observation(&self) -> &RevisionBoundObservationV1 {
        &self.observation
    }
}

pub(super) fn evaluate<Evaluation>(
    plan: &mut ProgramSessionPlan<Evaluation>,
    epoch: &ProgramEpochV1<Evaluation>,
    observation: RevisionBoundObservationV1,
    previous: Option<&ComputedVerifiedV1<Evaluation>>,
) -> ProgramSessionEvaluationResult<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    let (
        ProgramOwnerIdentityV1::Computed(identity),
        CompiledTargetSelectionV1::Computed(selection),
    ) = (epoch.content_identity, &epoch.target_selection)
    else {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    };
    let profile = selection.profile_for(plan.goal);
    let supports_goal = |previous: &ComputedVerifiedV1<Evaluation>| {
        selection.can_reuse_profile(previous.execution_profile, profile, plan.goal)
    };
    epoch
        .bind_materials(&mut plan.bindings, &observation)
        .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
    if let Some(accepted) = previous.filter(|accepted| {
        accepted.identity == identity
            && supports_goal(accepted)
            && accepted
                .observation
                .shares_observation_backing(&observation)
    }) {
        return Ok(SessionDecision::Verified(
            ProgramVerifiedOutcomeV1::Computed(ComputedVerifiedV1 {
                identity,
                execution_profile: accepted.execution_profile,
                observation,
                proof: accepted.proof.clone(),
            }),
        ));
    }
    let mut arena = plan
        .evaluation_arenas
        .guard(observation.arena_slot())
        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    let mut runtime = ProgramEvaluationRuntimeV1 {
        goal: plan.goal,
        bindings: &mut plan.bindings,
        workspace: &mut plan.workspace,
        presentation_cache: &mut plan.presentation_cache,
        family_artifacts: &plan.family_artifacts,
    };
    let scenarios = NonEmptyScenarioSetV1::from_admitted(&observation)
        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    let counts = prepare_program_evaluation_arena(epoch, scenarios, arena.storage_mut())?;
    let reusable = previous.filter(|previous| {
        previous.identity == identity
            && supports_goal(previous)
            && previous.values.len() == selection.targets.len()
            && previous.components.len() == selection.components.len()
            && previous
                .observation
                .shares_schema_backing_with(&epoch.observation_group.schema)
            && observation.shares_schema_backing_with(&epoch.observation_group.schema)
    });
    let unchanged = reusable.filter(|previous| {
        previous.observation.materials() == observation.materials()
            && previous.observation.physical_case_count() == scenarios.len().get()
            && observation
                .added_pixel_cases_since(&previous.observation)
                .map_or_else(
                    || {
                        (0..scenarios.len().get()).all(|index| {
                            previous.observation.physical_values(index)
                                == observation.physical_values(index)
                        })
                    },
                    // These are distinct canonical tuples. Equal cardinality and no additions
                    // prove set equality even when retained tuples acquire earlier witnesses.
                    <[usize]>::is_empty,
                )
    });
    let accepted_profile = unchanged.map_or(profile, |previous| previous.execution_profile);
    let (selected, components) = if let Some(previous) = unchanged {
        // Only this stronger equality preserves global report case indexes.
        // All paths still restore the committed tuple and certify it below.
        let mut values = Vec::new();
        values
            .try_reserve_exact(previous.values.len())
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        values.extend_from_slice(&previous.values);
        (
            SearchResultV1 {
                reference_selections: previous.reference_selections.clone(),
                evidence: previous.search,
                values: Some(values),
            },
            previous.components.clone(),
        )
    } else {
        let (selected, components) = components::select(
            selection,
            &mut runtime,
            epoch,
            scenarios,
            arena.storage_mut(),
            reusable,
            &mut plan.reuse_history,
            &mut plan.reference_completion,
            &observation,
        )?;
        (selected, components.into())
    };
    arena.storage_mut().clear();
    match selected.values {
        Some(values) => {
            for (component, solved) in selection.components.iter().zip(components.iter()) {
                component
                    .bind_choice(
                        runtime.bindings,
                        solved.ranks.as_deref().unwrap_or_default(),
                    )
                    .map_err(map_program_execution_binding_error)?;
            }
            apply::<Evaluation>(selection, &mut runtime, &values)?;
            if selection
                .targets
                .iter()
                .any(|target| target.declaration.intent.is_some())
            {
                contextual::recheck_intents(selection, &mut runtime, epoch, scenarios, &values)?;
            }
            #[cfg(test)]
            if let Some(corrupted) = CORRUPT_FINAL_SOURCE.with(|value| value.take()) {
                runtime
                    .bindings
                    .overwrite_paint_input_at(
                        selection.targets[0].binding,
                        EncodedPointPaintValueV1::opaque(corrupted),
                    )
                    .map_err(map_program_execution_binding_error)?;
            }
            let previous_rows = reusable
                .filter(|accepted| {
                    accepted.values.as_ref() == values.as_slice()
                        && accepted
                            .components
                            .iter()
                            .zip(components.iter())
                            .all(|(a, b)| a.ranks == b.ranks)
                        && observation
                            .added_pixel_cases_since(&accepted.observation)
                            .is_some()
                })
                .map(|accepted| (&accepted.observation, &accepted.arena.storage));
            let origin = CandidateOriginV1::Computed {
                identity,
                values: values.into_boxed_slice(),
            };
            let result = collect_program_candidate_into(
                &mut runtime,
                epoch,
                scenarios,
                origin,
                0,
                arena.storage_mut(),
                counts,
                previous_rows,
            )?;
            let ProgramEvaluationOutcomeV1::Verified { origin } = result else {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            };
            let CandidateOriginV1::Computed {
                identity: selected_identity,
                values,
            } = origin
            else {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            };
            // Допустимость другого RGB не доказывает обещанное preference.
            // После полного physical recheck проверяем тот же tuple в тех
            // же compiled slots, которые потребляла реальная композиция.
            if selected_identity != identity
                || selection
                    .components
                    .iter()
                    .zip(components.iter())
                    .any(|(component, solved)| {
                        !component.matches_choice(
                            runtime.bindings,
                            solved.ranks.as_deref().unwrap_or_default(),
                        )
                    })
                || selection
                    .targets
                    .iter()
                    .zip(values.iter())
                    .any(|(target, &value)| {
                        runtime.bindings.paint_input_at(target.binding)
                            != Some(EncodedPointPaintValueV1::opaque(value))
                    })
            {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            }
            Ok(SessionDecision::Verified(
                ProgramVerifiedOutcomeV1::Computed(ComputedVerifiedV1 {
                    identity,
                    execution_profile: accepted_profile,
                    observation,
                    proof: crate::shared::Shared::new(ComputedProofV1 {
                        pixel_report: std::sync::OnceLock::new(),
                        values,
                        search: selected.evidence,
                        reference_selections: selected.reference_selections,
                        components,
                        selection_components: selection.selection_components.clone(),
                        arena: arena.into_lease(),
                    }),
                }),
            ))
        }
        None => {
            selection
                .bind_preferred_materials(runtime.bindings)
                .map_err(map_program_execution_binding_error)?;
            let diagnostics = witness::capture(
                selection,
                &mut runtime,
                epoch,
                scenarios,
                arena.storage_mut(),
                selected.evidence,
            )?;
            let evidence = ComputedStoppedV1 {
                diagnostics,
                identity,
                execution_profile: profile,
                observation,
                search: selected.evidence,
            };
            if selected.evidence.completion == CompletionV1::Complete {
                Ok(SessionDecision::Violation(
                    ProgramViolationOutcomeV1::Computed(evidence),
                ))
            } else {
                Ok(SessionDecision::Incomplete(evidence))
            }
        }
    }
}

mod components;
mod contextual;
mod contrast_bounds;
mod fit;
pub(super) use components::{ComponentReuseHistoryV1, compile_components, partition_components};
pub(super) use contextual::reference_completion::ReferenceCompletionScratchV1;
#[cfg(test)]
pub(super) use contextual::reference_completion::tests::incoming_test_hook as reference_completion_incoming_test_hook;
mod witness;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod qualification_tests;

#[cfg(test)]
mod color_tests;

#[cfg(test)]
mod color_context_oracle;

#[cfg(test)]
mod material_choice_tests;

#[cfg(test)]
mod reuse_tests;

#[cfg(test)]
mod component_tests;

#[cfg(test)]
mod refinement_tests;

#[cfg(test)]
mod reference_tests;
