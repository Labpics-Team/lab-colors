//! Match the declared output applications over complete registered surfaces.
use super::core::{CompositionFrame, CompositionMatch, RasterPreparation};
use super::*;
use crate::composition::project_paints;

const OP: &str = "matchComposition";

#[derive(Clone, PartialEq, uniffi::Enum)]
pub enum ColorCompositionBackdrop {
    Solid {
        input: String,
        rgb: ProgramRgb8,
    },
    Gradient {
        input: String,
        gradient: ColorGradient,
    },
}

#[derive(uniffi::Record)]
pub struct ColorCompositionPass {
    pub application: Arc<ColorUse>,
    pub backdrop: Option<ColorCompositionBackdrop>,
    pub coats: Vec<ColorPaint>,
}

#[derive(uniffi::Record)]
pub struct ColorCompositionResult {
    pub action: String,
    pub basis: Option<String>,
    pub field_relation: String,
    pub frame: Arc<ColorFrame>,
    pub reference_frame: Option<Arc<ColorFrame>>,
    pub composition: Option<Vec<ColorCompositionPass>>,
}

impl ColorCompositionContext {
    fn backdrop(&self, name: &str) -> Option<ColorCompositionBackdrop> {
        if let Some(&rgb) = self.surfaces.get(name) {
            Some(ColorCompositionBackdrop::Solid {
                input: name.into(),
                rgb,
            })
        } else {
            self.gradients
                .get(name)
                .cloned()
                .map(|gradient| ColorCompositionBackdrop::Gradient {
                    input: name.into(),
                    gradient,
                })
        }
    }
}

#[uniffi::export]
impl ColorProgram {
    /// Select a single accepted assignment to replay the declared source-over
    /// outputs across their whole registered gradients. Pixel rendering remains unobserved.
    pub fn match_composition(
        &self,
        reference: ColorCompositionContext,
        current: ColorCompositionContext,
    ) -> Result<ColorCompositionResult> {
        if self.applications.material_coordinate.is_some() {
            return Err(LabColorsError::new("color_unsupported_context", OP));
        }
        let error = |e| runtime_error(e, OP);
        let reference = Arc::new(reference);
        let current = Arc::new(current);
        let mut session = enter(&self.session, OP, "color_busy")?;
        let original = self.render_frame(&mut session, &reference, None, OP)?;
        let ordinary = self.render_frame(&mut session, &current, None, OP)?;
        let unavailable = |action: &str| ColorCompositionResult {
            action: action.into(),
            basis: None,
            field_relation: "unavailable".into(),
            frame: ordinary.frame.clone(),
            reference_frame: None,
            composition: None,
        };
        if ordinary.paints.is_none()
            && (original.paints.is_none()
                || ordinary.frame.snapshot.inner.state()
                    != core::ProgramSnapshotStateV1::Incomplete)
        {
            return Ok(unavailable("unavailable"));
        }
        let definition = session.0.raster_definition().map_err(error)?;
        let domains = session.0.raster_opacities();
        let revision = session.1;
        drop(session);
        let mut seen = HashSet::new();
        let outputs: Vec<_> = self
            .outputs
            .iter()
            .filter(|output| seen.insert(output.node))
            .collect();
        let roots = outputs
            .iter()
            .map(|output| self.applications.occurrence(output, OP))
            .collect::<Result<Vec<_>>>()?;
        let layout = definition.composition_layout(&roots).map_err(error)?;
        let ports = layout.surface_ports();
        let inputs = &self.applications.inputs;
        if inputs.len() != ports.len() {
            return Err(error(core::ProgramRuntimeErrorV1::InternalInvariant));
        }
        // Equal registrations refer to the same port, coordinate, stops and colors.
        // A changed source has a distinct token even if its endpoints agree.
        let same: Vec<_> = inputs
            .iter()
            .map(|name| {
                reference.surfaces.get(name) == current.surfaces.get(name)
                    && reference.gradients.get(name) == current.gradients.get(name)
            })
            .collect();
        let current_key = |port| ports.binary_search(&port).ok().map(|index| (index, true));
        let source = original
            .paints
            .as_ref()
            .map(|paints| {
                layout.resolved(
                    |port| {
                        ports
                            .binary_search(&port)
                            .ok()
                            .map(|index| (index, same[index]))
                    },
                    |id| paints.paint(id, 0),
                )
            })
            .transpose()
            .map_err(error)?;
        let resolved = |input: Arc<ColorMaterialRendering>| -> Result<_> {
            let Some(paints) = input.paints.as_ref() else {
                return Ok(None);
            };
            let passes = layout
                .resolved(current_key, |id| paints.paint(id, 0))
                .map_err(error)?;
            Ok(Some(CompositionFrame {
                frame: input.frame.clone(),
                passes,
            }))
        };
        let observed = self
            .opacity_inputs
            .iter()
            .filter_map(|(name, id)| current.opacities.get(name).map(|&alpha| (*id, alpha)))
            .collect::<Vec<_>>();
        let mut previous = None;
        let (outcome, selected) = core::select_source_over(
            source.as_deref(),
            resolved(ordinary.clone())?,
            domains,
            |trial| {
                layout
                    .structure(
                        current_key,
                        &trial.bind_observed(observed.clone()).map_err(error)?,
                    )
                    .map_err(error)
            },
            |trial, pins| {
                if previous.as_ref().is_none_or(|(last, _)| last != pins) {
                    let Some(runtime) = definition.composition_trial(pins).map_err(error)? else {
                        return Ok(RasterPreparation::ProposalLimit);
                    };
                    previous = Some((pins.to_vec(), (runtime, revision)));
                }
                let ports = trial.bind_observed(observed.clone()).map_err(error)?;
                let (_, runtime) = previous.as_mut().expect("prepared above");
                let next = self.render_frame(runtime, &current, Some(&ports), OP)?;
                if next.frame.reason().as_deref() == Some("limit") {
                    return Ok(RasterPreparation::SearchLimit);
                }
                Ok(resolved(next)?.map_or(RasterPreparation::NotReady, RasterPreparation::Ready))
            },
        )?;
        let Some(selected) = selected else {
            return Ok(unavailable(outcome.as_str()));
        };
        let composition = outputs
            .into_iter()
            .zip(selected.passes)
            .map(|(application, pass)| {
                let backdrop = pass
                    .surface()
                    .map(|&(i, _)| {
                        current
                            .backdrop(&inputs[i])
                            .ok_or_else(|| error(core::ProgramRuntimeErrorV1::InternalInvariant))
                    })
                    .transpose()?;
                Ok(ColorCompositionPass {
                    application: application.clone(),
                    backdrop,
                    coats: project_paints(&pass),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(ColorCompositionResult {
            action: outcome.as_str().into(),
            basis: matches!(
                outcome,
                CompositionMatch::Preserved | CompositionMatch::Restored
            )
            .then(|| "identical-composition-inputs".into()),
            field_relation: "unavailable".into(),
            frame: selected.frame,
            reference_frame: (outcome == CompositionMatch::ReferenceUnavailable)
                .then(|| original.frame.clone()),
            composition: Some(composition),
        })
    }
}
