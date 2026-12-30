//! Selection against a complete opaque sRGB8 bitmap in one renderer's scope.

use crate::composition::source_over_channel_srgb8;
use crate::program_session::{OpacityInput, OpacitySourceV1};
use std::sync::Arc;

/// Complete authored field captured by a renderer in row-major RGBA8/sRGB.
#[derive(Debug)]
pub struct OpaqueRasterReference {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// An unusable renderer readback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RasterReferenceError {
    /// Empty extent, mismatched byte count, or a pixel with unresolved transparency.
    InvalidBitmap,
}

impl OpaqueRasterReference {
    pub(super) fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Takes ownership of a complete sRGB RGBA8 readback, without copying its pixels.
    pub fn capture(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, RasterReferenceError> {
        let length = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|pixels| pixels.checked_mul(4));
        if width == 0
            || height == 0
            || length != Some(rgba.len() as u64)
            || rgba.chunks_exact(4).any(|pixel| pixel[3] != 255)
        {
            return Err(RasterReferenceError::InvalidBitmap);
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    // For an exact restoration the captured bytes already establish opacity.
    // A mismatch rejects this proposal without inspecting the rest of its alpha channel.
    pub(super) fn matches(&self, width: u32, height: u32, rgba: &[u8]) -> bool {
        width == self.width && height == self.height && rgba == self.rgba
    }

    /// Sufficient evidence of preservation for the same viewing context.
    /// Byte equality covers every pixel including its alpha and position.
    #[must_use]
    pub fn same_field(&self, width: u32, height: u32, rgba: &[u8]) -> Option<bool> {
        if self.matches(width, height, rgba) {
            return Some(true);
        }
        if width != self.width || height != self.height || rgba.len() != self.rgba.len() {
            return None;
        }
        rgba.chunks_exact(4)
            .all(|pixel| pixel[3] == 255)
            .then_some(false)
    }

    /// Compare the complete selected field in the same observation and viewing context.
    #[must_use]
    pub fn field_relation(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        same_viewing_context: bool,
    ) -> RasterFieldRelation {
        if !same_viewing_context {
            return RasterFieldRelation::Unavailable;
        }
        match self.same_field(width, height, rgba) {
            Some(true) => RasterFieldRelation::NotDirtier,
            Some(false) => RasterFieldRelation::Incomparable,
            None => RasterFieldRelation::Unavailable,
        }
    }

    /// Compare an ordinary readback to this retained field. A partial readback
    /// leaves the reference available for fully rendered alternatives.
    #[must_use]
    pub fn start_selection(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        has_paints: bool,
        opacities: RasterOpacityDomains,
    ) -> RasterSelection {
        RasterSelection::against_reference(
            self.same_field(width, height, rgba),
            has_paints,
            opacities,
        )
    }
}

/// Inverts source-over on this specific opaque backdrop at this opacity in encoded sRGB8.
/// For each channel, chooses the byte closest to the continuous inverse at the center
/// of the visible byte's rounding interval, including reachable gamut endpoints.
/// A fully transparent paint cannot change this use. A derived backdrop can change
/// in a joint V3 trial and require a different paint. V3 checks all authored conditions;
/// only a comparable, identical renderer readback establishes restoration.
#[must_use]
pub fn raster_paint_proposal(desired: [u8; 3], backdrop: [u8; 3], alpha: f64) -> Option<[u8; 3]> {
    if !(alpha > 0.0 && alpha <= 1.0) {
        return None;
    }
    let mut source = [0; 3];
    for i in 0..3 {
        let base = f64::from(backdrop[i]);
        let inverse = base + (f64::from(desired[i]) - base) / alpha;
        // The saturating cast chooses the closest legal byte even at gamut edges.
        source[i] = inverse.round() as u8;
        if source_over_channel_srgb8(source[i], alpha, backdrop[i]) != desired[i] {
            return None;
        }
    }
    Some(source)
}

/// Outcome of submitting one proposal to V3 and rendering any ready result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RasterTrial {
    /// All pixels match the authored readback.
    SameField,
    /// Comparable geometry and opacity, different bytes.
    DifferentField,
    /// Missing comparable geometry or full opaque coverage.
    Incomparable,
    /// V3 stopped its search before a ready result.
    SearchLimit,
    /// The proposed graph exceeded V3's representable size.
    ProposalLimit,
    /// No usable proposal or no ready result from V3.
    NotReady,
}

impl From<Option<bool>> for RasterTrial {
    fn from(same_field: Option<bool>) -> Self {
        match same_field {
            Some(true) => Self::SameField,
            Some(false) => Self::DifferentField,
            None => Self::Incomparable,
        }
    }
}

/// Next proposal to render, or a final decision for this update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RasterAction {
    /// Ask V3 for the inverse source paints on the current backdrops.
    TryInverse,
    /// Ask V3 for colors reproducing the reference visible uses.
    TryVisible,
    /// Restore selected physical targets by inverse source, retaining the other visible conditions.
    TryMixed {
        /// Compiled physical pigment retained under its inverse condition.
        inverse_target: u32,
    },
    /// Render the next declared physical opacity tuple in the actual environment.
    TryOpacity,
    /// Keep the ordinary frame, whose rendered field matches the reference.
    Preserved,
    /// Select the last ready trial, whose rendered field matches the reference.
    Restored,
    /// Return the ordinary frame. A readback could not be compared.
    IncomparableBitmap,
    /// Return the ordinary frame. No authored paint targets were available.
    NoReferencePaints,
    /// Return the ordinary frame. A rendered trial differed.
    DifferentBitmap,
    /// Return the ordinary frame. A V3 search reached its limit.
    SearchLimit,
    /// Return the ordinary frame. A proposal exceeded the graph's structural limit.
    ProposalLimit,
    /// Return the ordinary frame. Neither trial supplied a ready frame.
    NoReadyProposal,
}

impl RasterAction {
    /// Stable instruction or outcome shared by the renderer adapters.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TryInverse => "try-inverse",
            Self::TryVisible => "try-visible",
            Self::TryMixed { .. } => "try-mixed",
            Self::TryOpacity => "try-opacity",
            Self::Preserved => "preserved",
            Self::Restored => "restored",
            Self::IncomparableBitmap => "incomparable-bitmap",
            Self::NoReferencePaints => "no-reference-paints",
            Self::DifferentBitmap => "different-bitmap",
            Self::SearchLimit => "search-limit",
            Self::ProposalLimit => "proposal-limit",
            Self::NoReadyProposal => "no-ready-proposal",
        }
    }
}

/// Whole-field Cleanliness relative to the captured image, under the identity comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RasterFieldRelation {
    /// Every final pixel matches at its original position in the same viewing context.
    NotDirtier,
    /// Both complete, comparable fields were observed and differ; their order is unknown.
    Incomparable,
    /// No selected field, comparable observation, or common viewing context.
    Unavailable,
}

impl RasterFieldRelation {
    /// Stable spelling shared by renderer adapters.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotDirtier => "not-dirtier",
            Self::Incomparable => "incomparable",
            Self::Unavailable => "unavailable",
        }
    }
}

/// Admitted physical choices from the original compiled program, in port order.
#[derive(Clone, Debug, Default)]
pub struct RasterOpacityDomains(Arc<[OpacityInput]>);

impl RasterOpacityDomains {
    pub(crate) fn new(mut inputs: Vec<OpacityInput>) -> Self {
        inputs.sort_unstable_by_key(OpacityInput::id);
        Self(inputs.into())
    }

    pub(crate) fn inputs(&self) -> &[OpacityInput] {
        &self.0
    }

    pub(crate) fn count(input: &OpacityInput) -> usize {
        let OpacitySourceV1::Selected(alternatives) = &input.source else {
            unreachable!("compiled selectable material");
        };
        alternatives.len() + 1
    }

    pub(super) fn tuple_count(&self) -> usize {
        if self.0.is_empty() {
            return 0;
        }
        self.0
            .iter()
            .fold(1usize, |n, input| n.saturating_mul(Self::count(input)))
    }

    /// The original domain order and bounded physical trials also serve exact
    /// declared compositions. With no selectable port there is one empty tuple.
    pub(crate) fn physical_trials(&self) -> (impl Iterator<Item = MaterialOpacityTrial<'_>>, bool) {
        let count = self.tuple_count().max(1);
        (
            (0..count.min(MAX_RASTER_OPACITY_TRIALS)).map(|index| MaterialOpacityTrial {
                inputs: &self.0,
                ranks: TrialRanks::Ordinal(index),
            }),
            count > MAX_RASTER_OPACITY_TRIALS,
        )
    }

    pub(crate) fn requested(&self) -> MaterialOpacityTrial<'_> {
        MaterialOpacityTrial {
            inputs: &self.0,
            ranks: TrialRanks::Ordinal(0),
        }
    }

    pub(crate) fn trial<'a>(&'a self, ranks: &'a [usize]) -> MaterialOpacityTrial<'a> {
        debug_assert_eq!(self.0.len(), ranks.len());
        MaterialOpacityTrial {
            inputs: &self.0,
            ranks: TrialRanks::PerPort(ranks),
        }
    }
}

/// One tuple drawn from the original compiled material domains.
#[derive(Clone, Copy)]
pub struct MaterialOpacityTrial<'a> {
    inputs: &'a [OpacityInput],
    ranks: TrialRanks<'a>,
}

#[derive(Clone, Copy)]
enum TrialRanks<'a> {
    Ordinal(usize),
    PerPort(&'a [usize]),
}

impl<'a> MaterialOpacityTrial<'a> {
    pub(crate) fn ports(self) -> impl ExactSizeIterator<Item = (u32, f64)> + 'a {
        let mut ranks = self.ranks;
        self.inputs.iter().enumerate().map(move |(i, input)| {
            let rank = match &mut ranks {
                TrialRanks::Ordinal(index) => {
                    let count = RasterOpacityDomains::count(input);
                    let rank = *index % count;
                    *index /= count;
                    rank
                }
                TrialRanks::PerPort(ranks) => ranks[i],
            };
            (input.id().value(), input.choice_at(rank).value())
        })
    }
}

// Each ready trial can request a full renderer readback.
pub(crate) const MAX_RASTER_OPACITY_TRIALS: usize = u32::BITS as usize;

/// Finite selection protocol for one ready ordinary frame and its reference.
#[derive(Debug)]
pub struct RasterSelection {
    action: RasterAction,
    ordinary: Option<bool>,
    failure: RasterTrial,
    opacities: RasterOpacityDomains,
    tuple: usize,
    tuple_count: usize,
}

impl RasterSelection {
    /// Starts from the complete ordinary readback, before any alternative is proposed.
    #[must_use]
    pub fn start(ordinary: Option<bool>, has_paints: bool) -> Self {
        Self::with_opacities(ordinary, has_paints, RasterOpacityDomains::default())
    }

    /// RGB and physical opacity can vary independently under the original declaration.
    #[must_use]
    pub fn with_opacities(
        ordinary: Option<bool>,
        has_paints: bool,
        opacities: RasterOpacityDomains,
    ) -> Self {
        // Without a retained reference, a missing comparison cannot start a trial.
        if ordinary.is_none() {
            return Self::against_reference(None, false, RasterOpacityDomains::default());
        }
        Self::against_reference(ordinary, has_paints, opacities)
    }

    fn against_reference(
        ordinary: Option<bool>,
        has_paints: bool,
        opacities: RasterOpacityDomains,
    ) -> Self {
        let tuple_count = if ordinary == Some(true) {
            0
        } else {
            opacities.tuple_count()
        };
        let action = match ordinary {
            Some(true) => RasterAction::Preserved,
            _ if has_paints => RasterAction::TryInverse,
            _ if tuple_count > 0 => RasterAction::TryOpacity,
            None => RasterAction::IncomparableBitmap,
            Some(false) => RasterAction::NoReferencePaints,
        };
        Self {
            action,
            ordinary,
            failure: RasterTrial::NotReady,
            opacities,
            tuple: 0,
            tuple_count,
        }
    }

    /// Port/value pairs in the current tuple. Each shared port occurs exactly once.
    #[must_use]
    pub fn opacity_trial(&self) -> Vec<(u32, f64)> {
        self.opacity_trial_ports().collect()
    }

    pub(crate) fn opacity_trial_ports(&self) -> impl ExactSizeIterator<Item = (u32, f64)> + '_ {
        let inputs = if self.action == RasterAction::TryOpacity {
            self.opacities.0.as_ref()
        } else {
            &[]
        };
        MaterialOpacityTrial {
            inputs,
            ranks: TrialRanks::Ordinal(self.tuple),
        }
        .ports()
    }

    /// Current instruction for the renderer adapter.
    #[must_use]
    pub fn action(&self) -> RasterAction {
        self.action
    }

    /// Assesses only the selected field, conditional on its viewing context.
    #[must_use]
    pub fn field_relation(&self, same_viewing_context: bool) -> RasterFieldRelation {
        if !same_viewing_context {
            return RasterFieldRelation::Unavailable;
        }
        match self.action {
            RasterAction::TryInverse | RasterAction::TryVisible | RasterAction::TryOpacity => {
                RasterFieldRelation::Unavailable
            }
            RasterAction::Preserved | RasterAction::Restored => RasterFieldRelation::NotDirtier,
            _ if self.ordinary == Some(false) => RasterFieldRelation::Incomparable,
            _ => RasterFieldRelation::Unavailable,
        }
    }

    /// Records one requested trial. A terminal decision cannot be changed.
    pub fn observe(&mut self, trial: RasterTrial) {
        use RasterAction::{TryInverse, TryOpacity, TryVisible};
        if !matches!(self.action, TryInverse | TryVisible | TryOpacity) {
            return;
        }
        if trial == RasterTrial::SameField {
            self.action = RasterAction::Restored;
            return;
        }
        self.failure = self.failure.combine(trial);
        if self.action == TryOpacity {
            // Every physical tuple uses the same graph, with different actual inputs.
            if trial == RasterTrial::ProposalLimit {
                self.tuple = self.tuple_count;
            } else {
                self.tuple += 1;
            }
        }
        if self.action == TryInverse {
            self.action = TryVisible;
        } else if self.tuple < self.tuple_count && self.tuple < MAX_RASTER_OPACITY_TRIALS {
            self.action = TryOpacity;
        } else {
            if self.tuple < self.tuple_count {
                self.failure = self.failure.combine(RasterTrial::ProposalLimit);
            }
            self.action = match self.failure {
                _ if self.ordinary.is_none() => RasterAction::IncomparableBitmap,
                RasterTrial::DifferentField => RasterAction::DifferentBitmap,
                RasterTrial::Incomparable => RasterAction::IncomparableBitmap,
                RasterTrial::SearchLimit => RasterAction::SearchLimit,
                RasterTrial::ProposalLimit => RasterAction::ProposalLimit,
                _ => RasterAction::NoReadyProposal,
            };
        }
    }
}

impl RasterTrial {
    fn combine(self, other: Self) -> Self {
        use RasterTrial::*;
        match (self, other) {
            (SearchLimit, _) | (_, SearchLimit) => SearchLimit,
            (ProposalLimit, _) | (_, ProposalLimit) => ProposalLimit,
            (Incomparable, _) | (_, Incomparable) => Incomparable,
            (DifferentField, _) | (_, DifferentField) => DifferentField,
            _ => NotReady,
        }
    }
}

/// Result of preparing a proposal under the original graph's hard conditions.
pub enum RasterPreparation<Frame> {
    /// The immutable input to draw and, if selected, to display.
    Ready(Frame),
    /// The constrained program did not produce a ready assignment.
    NotReady,
    /// The program search stopped at its budget.
    SearchLimit,
    /// The additional conditions exceeded the program's structural bounds.
    ProposalLimit,
}

/// Compare complete opaque renderer readbacks at every registered UNORM8 byte.
/// First compare just the ordinary field. After a mismatch, restart with a fresh
/// complete reference and admit the ordinary and all other ready inputs against it.
/// `draw` writes registered RGBA8/sRGB pixels and returns their extent.
/// `None` requests the author's field. The return value is the actual input used
/// by the renderer for the selected field. Equality of frames must cover every
/// input to that renderer except the common material byte.
pub fn select_material_rasters<Frame: Eq, E>(
    opacities: RasterOpacityDomains,
    has_paints: bool,
    ordinary_frame: Frame,
    mut prepare: impl FnMut(&RasterSelection, usize) -> Result<RasterPreparation<Frame>, E>,
    mut draw: impl FnMut(Option<&Frame>, u8, &mut Vec<u8>) -> Result<Option<(u32, u32)>, E>,
) -> Result<(RasterSelection, Frame), E> {
    let mut renders = vec![(ordinary_frame, RasterTrial::SameField)];
    let mut reference_storage = Vec::new();
    let mut scratch = Vec::new();
    let mut inspect = |renders: &mut [(Frame, RasterTrial)], preflight: bool| -> Result<bool, E> {
        for byte in u8::MIN..=u8::MAX {
            let extent = draw(None, byte, &mut reference_storage)?;
            let Some(original) = extent.and_then(|(w, h)| {
                OpaqueRasterReference::capture(w, h, std::mem::take(&mut reference_storage)).ok()
            }) else {
                return Ok(false);
            };
            for (index, (frame, report)) in renders.iter_mut().enumerate() {
                // One different pixel excludes an alternative. A different
                // ordinary field also needs full coverage before it can be ordered.
                if *report != RasterTrial::SameField
                    && (index != 0 || *report == RasterTrial::Incomparable)
                {
                    continue;
                }
                let extent = draw(Some(frame), byte, &mut scratch)?;
                match extent.and_then(|(w, h)| original.same_field(w, h, &scratch)) {
                    None => *report = RasterTrial::Incomparable,
                    Some(false) if *report == RasterTrial::SameField => {
                        *report = RasterTrial::DifferentField
                    }
                    _ => {}
                }
            }
            reference_storage = original.rgba;
            if preflight && renders[0].1 != RasterTrial::SameField {
                break;
            }
        }
        Ok(true)
    };
    let reference_valid = inspect(&mut renders, true)?;
    if !reference_valid || renders[0].1 == RasterTrial::SameField {
        return Ok((
            RasterSelection::with_opacities(reference_valid.then_some(true), has_paints, opacities),
            renders.swap_remove(0).0,
        ));
    }
    renders[0].1 = RasterTrial::SameField;
    let mut plan = RasterSelection::with_opacities(Some(false), has_paints, opacities.clone());
    let mut proposals = Vec::new();
    while matches!(
        plan.action(),
        RasterAction::TryInverse | RasterAction::TryVisible | RasterAction::TryOpacity
    ) {
        let prepared = match prepare(&plan, proposals.len() + 1)? {
            RasterPreparation::Ready(key) => Ok(key),
            RasterPreparation::NotReady => Err(RasterTrial::NotReady),
            RasterPreparation::SearchLimit => Err(RasterTrial::SearchLimit),
            RasterPreparation::ProposalLimit => Err(RasterTrial::ProposalLimit),
        };
        let measured = prepared.map(|key| {
            if let Some(index) = renders.iter().position(|(frame, _)| *frame == key) {
                return index;
            }
            renders.push((key, RasterTrial::SameField));
            renders.len() - 1
        });
        proposals.push(measured);
        // Request every remaining alternative that can still win. The ordered
        // decision below uses only the observations from this comparison.
        plan.observe(measured.err().unwrap_or(RasterTrial::NotReady));
    }
    if !inspect(&mut renders, false)? {
        return Ok((
            RasterSelection::with_opacities(None, has_paints, opacities),
            renders.swap_remove(0).0,
        ));
    }
    let ordinary = match renders[0].1 {
        RasterTrial::SameField => Some(true),
        RasterTrial::DifferentField => Some(false),
        _ => None,
    };
    // A partial ordinary readback cannot certify that input. An independently
    // ready alternative may still restore the complete reference.
    let mut selection = RasterSelection::against_reference(ordinary, has_paints, opacities);
    let mut selected = 0;
    if ordinary != Some(true) {
        for prepared in proposals {
            let report = prepared
                .map(|index| renders[index].1)
                .unwrap_or_else(|failure| failure);
            selection.observe(report);
            if selection.action() == RasterAction::Restored {
                selected = prepared.expect("only a rendered frame can be restored");
                break;
            }
        }
    }
    Ok((selection, renders.swap_remove(selected).0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_trials_keep_independent_ports_and_report_an_unfinished_domain() {
        use crate::appearance::OpacityInputId;
        use crate::program_session::OpacityAlternativesV1::Unorm8;
        let input = |port, from, through| {
            OpacityInput::selected(
                OpacityInputId::new(port),
                f64::from(from) / 255.0,
                Unorm8 { from, through },
            )
        };
        let domains = RasterOpacityDomains::new(vec![input(8, 5, 4), input(3, 0, 1)]);
        let mut choice = RasterSelection::with_opacities(Some(false), false, domains);
        for (a, b) in [(0., 5.), (1., 5.), (0., 4.), (1., 4.)] {
            assert_eq!(choice.action(), RasterAction::TryOpacity);
            assert_eq!(choice.opacity_trial(), vec![(3, a / 255.), (8, b / 255.)]);
            choice.observe(RasterTrial::DifferentField);
        }
        assert_eq!(choice.action(), RasterAction::DifferentBitmap);
        let domains = RasterOpacityDomains::new(vec![input(5, 255, 0)]);
        let mut limited = RasterSelection::with_opacities(Some(false), true, domains);
        limited.observe(RasterTrial::NotReady);
        limited.observe(RasterTrial::NotReady);
        for _ in 0..MAX_RASTER_OPACITY_TRIALS {
            assert_eq!(limited.action(), RasterAction::TryOpacity);
            limited.observe(RasterTrial::DifferentField);
        }
        assert_eq!(limited.action(), RasterAction::ProposalLimit);
        assert_eq!(
            limited.field_relation(true),
            RasterFieldRelation::Incomparable
        );
    }

    #[test]
    fn comparison_keeps_geometry_opaque_pixels_and_the_immutable_reference()
    -> Result<(), RasterReferenceError> {
        let mut pixels = [20, 40, 60, 255, 10, 30, 50, 255];
        let owned = pixels.to_vec();
        let allocation = owned.as_ptr();
        let reference = OpaqueRasterReference::capture(2, 1, owned)?;
        assert_eq!(reference.rgba.as_ptr(), allocation);
        assert_eq!(reference.same_field(2, 1, &pixels), Some(true));
        assert_eq!(reference.same_field(1, 2, &pixels), None);
        assert_eq!(reference.same_field(2, 1, &pixels[..4]), None);
        pixels[0] += 1;
        assert_eq!(reference.same_field(2, 1, &pixels), Some(false));
        pixels[7] = 254;
        assert_eq!(reference.same_field(2, 1, &pixels), None);
        assert!(matches!(
            OpaqueRasterReference::capture(2, 1, pixels.to_vec()),
            Err(RasterReferenceError::InvalidBitmap)
        ));
        assert!(matches!(
            OpaqueRasterReference::capture(u32::MAX, u32::MAX, vec![]),
            Err(RasterReferenceError::InvalidBitmap)
        ));
        for (w, h, len) in [(0, 1, 0), (1, 0, 0), (2, 1, 4), (1, 1, 5)] {
            assert!(OpaqueRasterReference::capture(w, h, vec![255; len]).is_err());
        }
        Ok(())
    }

    #[test]
    fn inverse_uses_the_center_instead_of_the_canvas_rounding_edge() {
        // 80 and 81 both pass V3 on this backdrop. 80 produced 119 in Canvas.
        assert_eq!(source_over_channel_srgb8(80, 0.5, 159), 120);
        assert_eq!(
            raster_paint_proposal([1, 120, 200], [0, 159, 255], 0.5),
            Some([2, 81, 145])
        );
        assert_eq!(
            raster_paint_proposal([0, 120, 200], [255, 159, 255], 0.5),
            None
        );
        assert_eq!(raster_paint_proposal([128; 3], [0; 3], 0.5), Some([255; 3]));
        assert_eq!(
            raster_paint_proposal([0, 128, 255], [255, 10, 0], 1.0),
            Some([0, 128, 255])
        );
        for alpha in [0.0, -0.5, 1.01, f64::NAN, f64::INFINITY] {
            assert_eq!(raster_paint_proposal([80; 3], [80; 3], alpha), None);
        }
    }

    #[test]
    fn proposals_cover_the_quantized_range_on_the_supplied_backdrop() {
        // Independent oracle: enumerate every paint using integer dyadic opacity.
        for numerator in [1_u32, 16, 123, 128, 255, 256] {
            for b in [0_u8, 1, 63, 127, 159, 254, 255] {
                let visible = |s: u8| {
                    ((numerator * u32::from(s) + (256 - numerator) * u32::from(b) + 128) / 256)
                        as u8
                };
                let mut reachable = [false; 256];
                for source in 0..=255 {
                    reachable[usize::from(visible(source))] = true;
                }
                for desired in 0..=255 {
                    let proposal =
                        raster_paint_proposal([desired; 3], [b; 3], f64::from(numerator) / 256.0);
                    assert_eq!(
                        proposal.map(|p| p.map(visible)),
                        reachable[usize::from(desired)].then_some([desired; 3])
                    );
                }
            }
        }
    }

    #[test]
    fn only_a_matching_render_can_replace_the_ordinary_frame() {
        for (ordinary, paints, action) in [
            (Some(true), false, RasterAction::Preserved),
            (None, true, RasterAction::IncomparableBitmap),
            (Some(false), false, RasterAction::NoReferencePaints),
        ] {
            let mut selection = RasterSelection::start(ordinary, paints);
            assert_eq!(selection.action(), action);
            selection.observe(RasterTrial::SameField);
            assert_eq!(selection.action(), action);
        }
        let mut selection = RasterSelection::start(Some(false), true);
        assert_eq!(selection.action(), RasterAction::TryInverse);
        selection.observe(RasterTrial::SameField);
        assert_eq!(selection.action(), RasterAction::Restored);
        selection.observe(RasterTrial::SearchLimit);
        assert_eq!(selection.action(), RasterAction::Restored);
    }

    #[test]
    fn visible_trial_can_restore_after_every_inverse_failure_and_preserves_failure_reasons() {
        use RasterTrial::{
            DifferentField, Incomparable, NotReady, ProposalLimit, SameField, SearchLimit,
        };
        for (inverse, visible, action) in [
            (DifferentField, SameField, RasterAction::Restored),
            (Incomparable, SameField, RasterAction::Restored),
            (NotReady, SameField, RasterAction::Restored),
            (SearchLimit, SameField, RasterAction::Restored),
            (ProposalLimit, SameField, RasterAction::Restored),
            (NotReady, NotReady, RasterAction::NoReadyProposal),
            (DifferentField, NotReady, RasterAction::DifferentBitmap),
            (NotReady, DifferentField, RasterAction::DifferentBitmap),
            (
                DifferentField,
                Incomparable,
                RasterAction::IncomparableBitmap,
            ),
            (
                Incomparable,
                DifferentField,
                RasterAction::IncomparableBitmap,
            ),
            (SearchLimit, DifferentField, RasterAction::SearchLimit),
            (DifferentField, SearchLimit, RasterAction::SearchLimit),
            (ProposalLimit, ProposalLimit, RasterAction::ProposalLimit),
            (ProposalLimit, DifferentField, RasterAction::ProposalLimit),
            (NotReady, ProposalLimit, RasterAction::ProposalLimit),
            (SearchLimit, ProposalLimit, RasterAction::SearchLimit),
        ] {
            let mut selection = RasterSelection::start(Some(false), true);
            selection.observe(inverse);
            assert_eq!(selection.action(), RasterAction::TryVisible);
            selection.observe(visible);
            assert_eq!(selection.action(), action);
            selection.observe(SameField);
            assert_eq!(selection.action(), action);
        }
    }

    #[test]
    fn field_relation_belongs_to_the_returned_bitmap_in_the_declared_viewing_context() {
        use RasterFieldRelation::{Incomparable, NotDirtier, Unavailable};

        for (ordinary, paints, expected) in [
            (Some(true), false, NotDirtier),
            (Some(false), false, Incomparable),
            (None, true, Unavailable),
        ] {
            let choice = RasterSelection::start(ordinary, paints);
            assert_eq!(choice.field_relation(true), expected);
            assert_eq!(choice.field_relation(false), Unavailable);
        }
        for trial in [
            RasterTrial::DifferentField,
            RasterTrial::Incomparable,
            RasterTrial::SearchLimit,
            RasterTrial::ProposalLimit,
            RasterTrial::NotReady,
            RasterTrial::SameField,
        ] {
            let mut choice = RasterSelection::start(Some(false), true);
            assert_eq!(choice.field_relation(true), Unavailable);
            choice.observe(RasterTrial::NotReady);
            assert_eq!(choice.field_relation(true), Unavailable);
            choice.observe(trial);
            let expected = if trial == RasterTrial::SameField {
                NotDirtier
            } else {
                Incomparable
            };
            assert_eq!(choice.field_relation(true), expected);
            assert_eq!(choice.field_relation(false), Unavailable);
        }
    }
}
