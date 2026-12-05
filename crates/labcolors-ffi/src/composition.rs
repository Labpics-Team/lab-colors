//! Native projection of the accepted source-over topology. Surface tokens register
//! the full substrate, including its coordinate, in one rendering environment.
use std::collections::HashMap;

use crate::{ColorPaint, LabColorsError, ProgramRgb8};
use labcolors_core::program_wire::{
    CompositionFrame, MaterialOpacityTrial, ProgramRasterDefinition, RasterOpacityDomains,
    RasterPreparation, SourceOverStack, select_source_over,
};

pub(crate) const MATCH: &str = "matchSourceOver";

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ProgramCompositionInput {
    Reference,
    Ordinary,
    Proposal,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgramSourceOverPass {
    pub surface: Option<u32>,
    pub coats: Vec<ColorPaint>,
}

#[derive(uniffi::Record)]
pub struct ProgramCompositionRegistration {
    /// Visible occurrence ids, in output order.
    pub roots: Vec<u32>,
    /// Accepted V3 surface port to complete registered substrate identity.
    pub reference_surfaces: HashMap<u32, u32>,
    pub current_surfaces: HashMap<u32, u32>,
}

#[uniffi::export(callback_interface)]
pub trait ProgramCompositionReader: Send + Sync {
    /// Physical paints of this ready frame, by accepted occurrence id.
    fn read(
        &self,
        input: ProgramCompositionInput,
    ) -> Result<HashMap<u32, ColorPaint>, LabColorsError>;
}

#[derive(uniffi::Enum)]
pub enum ProgramCompositionPreparation {
    Ready,
    NotReady,
    SearchLimit,
    ProposalLimit,
}

#[uniffi::export(callback_interface)]
pub trait ProgramCompositionPreparer: Send + Sync {
    fn prepare(
        &self,
        opacities: HashMap<u32, f64>,
        pigments: HashMap<u32, ProgramRgb8>,
    ) -> Result<ProgramCompositionPreparation, LabColorsError>;
}

#[derive(uniffi::Record)]
pub struct ProgramCompositionSelection {
    pub input: ProgramCompositionInput,
    pub passes: Vec<ProgramSourceOverPass>,
}

#[derive(uniffi::Record)]
pub struct ProgramCompositionResult {
    pub action: String,
    pub selected: Option<ProgramCompositionSelection>,
}

pub(super) fn project_paints<Surface>(pass: &SourceOverStack<Surface>) -> Vec<ColorPaint> {
    pass.coats()
        .iter()
        .map(|coat| ColorPaint {
            rgb: coat.paint().into(),
            opacity: coat.opacity(),
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn match_passes(
    definition: ProgramRasterDefinition,
    domains: RasterOpacityDomains,
    reference_ready: bool,
    ordinary_ready: bool,
    observed: HashMap<u32, f64>,
    read: &dyn ProgramCompositionReader,
    registration: ProgramCompositionRegistration,
    prepare: &dyn ProgramCompositionPreparer,
) -> Result<ProgramCompositionResult, LabColorsError> {
    let error = |e| crate::program::runtime_error(e, MATCH);
    let layout = definition
        .composition_layout(&registration.roots)
        .map_err(error)?;
    let observed: Vec<_> = observed.into_iter().collect();
    let ports =
        |trial: MaterialOpacityTrial<'_>| trial.bind_observed(observed.clone()).map_err(error);
    let resolved = |input| {
        let surfaces = if input == ProgramCompositionInput::Reference {
            &registration.reference_surfaces
        } else {
            &registration.current_surfaces
        };
        let paints = read.read(input)?;
        layout
            .resolved(
                |port| surfaces.get(&port).copied(),
                |id| {
                    paints
                        .get(&id)
                        .map(|paint| (paint.rgb.into(), paint.opacity))
                },
            )
            .map_err(error)
    };
    let frame = |input| -> Result<_, LabColorsError> {
        Ok(CompositionFrame {
            frame: input,
            passes: resolved(input)?,
        })
    };
    let reference = reference_ready
        .then(|| resolved(ProgramCompositionInput::Reference))
        .transpose()?;
    let ordinary = ordinary_ready
        .then(|| frame(ProgramCompositionInput::Ordinary))
        .transpose()?;
    let (outcome, selected) = select_source_over(
        reference.as_deref(),
        ordinary,
        domains,
        |trial| {
            layout
                .structure(
                    |port| registration.current_surfaces.get(&port).copied(),
                    &ports(trial)?,
                )
                .map_err(error)
        },
        |trial, pins| {
            let pigments = pins
                .iter()
                .map(|&(target, rgb)| (target, rgb.into()))
                .collect();
            Ok(
                match prepare.prepare(ports(trial)?.into_iter().collect(), pigments)? {
                    ProgramCompositionPreparation::Ready => {
                        RasterPreparation::Ready(frame(ProgramCompositionInput::Proposal)?)
                    }
                    ProgramCompositionPreparation::NotReady => RasterPreparation::NotReady,
                    ProgramCompositionPreparation::SearchLimit => RasterPreparation::SearchLimit,
                    ProgramCompositionPreparation::ProposalLimit => {
                        RasterPreparation::ProposalLimit
                    }
                },
            )
        },
    )?;
    Ok(ProgramCompositionResult {
        action: outcome.as_str().into(),
        selected: selected.map(|selection| ProgramCompositionSelection {
            input: selection.frame,
            passes: selection
                .passes
                .into_iter()
                .map(|pass| ProgramSourceOverPass {
                    surface: pass.surface().copied(),
                    coats: project_paints(&pass),
                })
                .collect(),
        }),
    })
}
