//! Replayable source-over inputs over registered surfaces.
//! Equality is scoped to this drawing operation over the whole common coordinate.

use super::{MaterialOpacityTrial, RasterOpacityDomains, RasterPreparation};
use super::{ProgramCompositionLayout, ProgramRuntimeErrorV1};
use crate::Srgb8;
use crate::composition::AdmittedOpacityV1;
mod material_choices;
mod scalar_support;
use material_choices::MatchingTrials;

/// One straight-alpha application. The paint can be a resolved pigment or
/// the appearance graph's identifier for a pigment to solve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompositionCoat<Paint = Srgb8> {
    paint: Paint,
    opacity: AdmittedOpacityV1,
}

impl<Paint: Copy> CompositionCoat<Paint> {
    /// Admit alpha under the same binary64 contract as the material graph.
    pub fn new(paint: Paint, opacity: f64) -> Option<Self> {
        Some(Self {
            paint,
            opacity: AdmittedOpacityV1::new(opacity).ok()?,
        })
    }

    pub(crate) fn from_admitted(paint: Paint, opacity: AdmittedOpacityV1) -> Self {
        Self { paint, opacity }
    }
    pub(crate) fn opaque(self) -> bool {
        self.opacity == AdmittedOpacityV1::OPAQUE
    }
    /// The pigment or pigment slot for this source-over operation.
    pub fn paint(self) -> Paint {
        self.paint
    }
    /// The physical opacity used by the appearance graph.
    pub fn opacity(self) -> f64 {
        self.opacity.value()
    }
}

/// Reduced draw commands. The renderer consumes the retained registered
/// substrate and these paints in order, from backdrop to observer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceOverStack<Surface, Paint = Srgb8> {
    surface: Option<Surface>,
    coats: Vec<CompositionCoat<Paint>>,
}

impl<Surface, Paint> SourceOverStack<Surface, Paint> {
    pub(crate) fn from_opaque(paint: Paint) -> Self {
        Self {
            surface: None,
            coats: vec![CompositionCoat {
                paint,
                opacity: AdmittedOpacityV1::OPAQUE,
            }],
        }
    }
    /// Start from a complete opaque substrate.
    pub fn new(surface: Surface) -> Self {
        Self {
            surface: Some(surface),
            coats: Vec::new(),
        }
    }

    /// Skip an exact transparent coat. An opaque coat hides its entire prefix.
    pub fn push(&mut self, coat: CompositionCoat<Paint>) {
        if coat.opacity == AdmittedOpacityV1::TRANSPARENT {
            return;
        }
        if coat.opacity == AdmittedOpacityV1::OPAQUE {
            self.surface = None;
            self.coats.clear();
        }
        self.coats.push(coat);
    }

    /// Substrate still read by this pass.
    pub fn surface(&self) -> Option<&Surface> {
        self.surface.as_ref()
    }
    /// Every operation still needed to display this pass.
    pub fn coats(&self) -> &[CompositionCoat<Paint>] {
        &self.coats
    }
}

/// Ready assignment and the actual drawing instructions for its visible roots.
pub struct CompositionFrame<Frame, Surface> {
    /// Assignment verified by the original Program.
    pub frame: Frame,
    /// One stack per registered output in declaration order.
    pub passes: Vec<SourceOverStack<Surface>>,
}

/// Outcome for the declared drawing instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositionMatch {
    /// The ordinary frame can be replayed, but no usable original field was supplied.
    ReferenceUnavailable,
    /// The ordinary assignment already emits the authored instructions.
    Preserved,
    /// Another ready material reproduces the authored instructions.
    Restored,
    /// No matching instruction stream was verified.
    Unconfirmed,
    /// An otherwise suitable V3 search remained incomplete.
    SearchLimit,
    /// The bounded domain or constrained graph could not be checked fully.
    ProposalLimit,
}

impl CompositionMatch {
    /// Cross-language result spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReferenceUnavailable => "reference-unavailable",
            Self::Preserved => "preserved",
            Self::Restored => "restored",
            Self::Unconfirmed => "different-composition",
            Self::SearchLimit => "search-limit",
            Self::ProposalLimit => "proposal-limit",
        }
    }
}

fn same_structure<Surface: Eq>(
    reference: &SourceOverStack<Surface>,
    trial: &SourceOverStack<Surface, u32>,
) -> bool {
    scalar_support::position(reference, trial).is_eq()
}

/// Determine the necessary observable pigments for this physical tuple. Hidden
/// applications stay free to satisfy other hard conditions in the same solve.
fn required_pigments<Surface: Eq>(
    reference: &[SourceOverStack<Surface>],
    trial: &[SourceOverStack<Surface, u32>],
) -> Option<Vec<(u32, Srgb8)>> {
    if reference.len() != trial.len() {
        return None;
    }
    let mut required = Vec::new();
    for (reference, trial) in reference.iter().zip(trial) {
        if !same_structure(reference, trial) {
            return None;
        }
        for (old, new) in reference.coats.iter().zip(&trial.coats) {
            required.push((new.paint, old.paint));
        }
    }
    required.sort_unstable_by_key(|(slot, _)| *slot);
    required.dedup();
    if required.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return None;
    }
    Some(required)
}

/// Try the compiled program's admitted physical domains. Each proposal is one
/// joint V3 assignment under the original conditions and necessary pigments.
/// Final equality includes every returned root and each binary64 opacity.
pub fn select_source_over<Frame, Surface: Eq, E>(
    reference: Option<&[SourceOverStack<Surface>]>,
    ordinary: Option<CompositionFrame<Frame, Surface>>,
    opacities: RasterOpacityDomains,
    structure: impl FnMut(MaterialOpacityTrial<'_>) -> Result<Vec<SourceOverStack<Surface, u32>>, E>,
    prepare: impl FnMut(
        MaterialOpacityTrial<'_>,
        &[(u32, Srgb8)],
    ) -> Result<RasterPreparation<CompositionFrame<Frame, Surface>>, E>,
) -> Result<(CompositionMatch, Option<CompositionFrame<Frame, Surface>>), E> {
    select_materials(
        reference,
        ordinary,
        &opacities,
        structure,
        |_, _| Ok(None),
        prepare,
    )
}

impl ProgramCompositionLayout {
    /// Match the registered outputs using this layout both for their dependencies
    /// and for the final rendering instructions. Independent material choices can
    /// be checked in parallel rows; all necessary pigments still enter one V3 trial.
    pub fn match_source_over<Frame, Surface: Eq, E>(
        &self,
        reference: Option<&[SourceOverStack<Surface>]>,
        ordinary: Option<CompositionFrame<Frame, Surface>>,
        observed: &[(u32, f64)],
        surface: impl Fn(u32) -> Option<Surface>,
        error: impl Fn(ProgramRuntimeErrorV1) -> E,
        prepare: impl FnMut(
            MaterialOpacityTrial<'_>,
            &[(u32, Srgb8)],
        ) -> Result<RasterPreparation<CompositionFrame<Frame, Surface>>, E>,
    ) -> Result<(CompositionMatch, Option<CompositionFrame<Frame, Surface>>), E> {
        select_materials(
            reference,
            ordinary,
            &self.domains,
            |trial| {
                let ports = trial.bind_observed(observed.to_vec()).map_err(&error)?;
                self.structure(&surface, &ports).map_err(&error)
            },
            |reference, structure| {
                let routes = self.material_groups(observed).map_err(&error)?;
                MatchingTrials::new(self, routes, reference, structure)
            },
            prepare,
        )
    }
}

fn select_materials<Frame, Surface: Eq, E, Structure>(
    reference: Option<&[SourceOverStack<Surface>]>,
    ordinary: Option<CompositionFrame<Frame, Surface>>,
    opacities: &RasterOpacityDomains,
    mut structure: Structure,
    refine: impl FnOnce(
        &[SourceOverStack<Surface>],
        &mut Structure,
    ) -> Result<Option<MatchingTrials>, E>,
    mut prepare: impl FnMut(
        MaterialOpacityTrial<'_>,
        &[(u32, Srgb8)],
    ) -> Result<RasterPreparation<CompositionFrame<Frame, Surface>>, E>,
) -> Result<(CompositionMatch, Option<CompositionFrame<Frame, Surface>>), E>
where
    Structure: FnMut(MaterialOpacityTrial<'_>) -> Result<Vec<SourceOverStack<Surface, u32>>, E>,
{
    let Some(reference) = reference else {
        return Ok((CompositionMatch::ReferenceUnavailable, ordinary));
    };
    if ordinary
        .as_ref()
        .is_some_and(|frame| frame.passes == reference)
    {
        return Ok((CompositionMatch::Preserved, ordinary));
    }
    let (mut trials, mut limited) = opacities.physical_trials();
    let mut independent = if limited {
        refine(reference, &mut structure)?
    } else {
        None
    };
    if let Some(choices) = &independent {
        limited = choices.limited;
    }
    let mut failure = if limited {
        CompositionMatch::ProposalLimit
    } else {
        CompositionMatch::Unconfirmed
    };
    loop {
        let next = match &mut independent {
            Some(choices) => choices.next().map(|ranks| opacities.trial(ranks)),
            None => trials.next(),
        };
        let Some(trial) = next else { break };
        let Some(pins) = required_pigments(reference, &structure(trial)?) else {
            continue;
        };
        match prepare(trial, &pins)? {
            RasterPreparation::Ready(proposal) if proposal.passes == reference => {
                return Ok((CompositionMatch::Restored, Some(proposal)));
            }
            RasterPreparation::SearchLimit => failure = CompositionMatch::SearchLimit,
            RasterPreparation::ProposalLimit if failure != CompositionMatch::SearchLimit => {
                failure = CompositionMatch::ProposalLimit
            }
            _ => {}
        }
    }
    Ok((failure, ordinary))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coat<Paint: Copy>(paint: Paint, alpha: f64) -> CompositionCoat<Paint> {
        CompositionCoat::new(paint, alpha)
            .expect("fixture alpha must be finite and in the unit interval")
    }

    #[test]
    fn required_pigments_follow_the_surviving_operations_at_full_alpha_precision() {
        let white = Srgb8::new([255; 3]);
        let mut original = SourceOverStack::new("clock");
        let tiny = f64::from_bits(1);
        original.push(coat(white, tiny));
        let mut trial = SourceOverStack::new("clock");
        trial.push(coat(12, 0.0));
        trial.push(coat(7, tiny));
        let required =
            |trial| required_pigments(std::slice::from_ref(&original), std::slice::from_ref(trial));
        assert_eq!(required(&trial), Some(vec![(7, white)]));
        let mut other_clock = SourceOverStack::new("other clock");
        other_clock.push(coat(7, tiny));
        assert_eq!(required(&other_clock), None);
        let mut other_alpha = SourceOverStack::new("clock");
        other_alpha.push(coat(7, f64::from_bits(2)));
        assert_eq!(required(&other_alpha), None);

        original.push(coat(white, 1.0));
        other_clock.push(coat(9, 1.0));
        assert_eq!(
            required_pigments(&[original], &[other_clock]),
            Some(vec![(9, white)])
        );
    }
}
