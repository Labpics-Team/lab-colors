//! Present a ready composition to the application's renderer and keep the chosen image.
use super::core::RasterPreparation;
use super::*;
use crate::MaterialRasterImage;

const OP: &str = "preferCleaner";
const DRAW: &str = "ColorFieldRenderer.draw";

/// How the complete field is presented to the observer.
#[derive(Clone, Copy, uniffi::Enum)]
pub enum ColorFieldPresentation {
    Scene,
    IsolatedSwatch,
}

impl From<ColorFieldPresentation> for core::CleanlinessPresentation {
    fn from(value: ColorFieldPresentation) -> Self {
        match value {
            ColorFieldPresentation::Scene => Self::Scene,
            ColorFieldPresentation::IsolatedSwatch => Self::IsolatedSwatch,
        }
    }
}

/// The registered observational model for this field presentation.
#[uniffi::export]
pub fn presentation_model(presentation: ColorFieldPresentation) -> Option<String> {
    core::CleanlinessPresentation::from(presentation)
        .model()
        .map(str::to_owned)
}

#[uniffi::export(callback_interface)]
pub trait ColorFieldRenderer: Send + Sync {
    /// Render the complete current field as row-major sRGB8 RGBA.
    fn draw(&self, input: Arc<ColorMaterialRenderInput>) -> Result<MaterialRasterImage>;
}

#[derive(uniffi::Record)]
pub struct ColorCleanlinessChoice {
    pub decision: String,
    pub model: Option<String>,
    pub frame: Arc<ColorFrame>,
    pub image: Option<MaterialRasterImage>,
    pub rendering: Option<Arc<ColorMaterialRenderInput>>,
    pub ordinary_rgb: Option<ProgramRgb8>,
    pub selected_rgb: Option<ProgramRgb8>,
}

#[uniffi::export]
impl ColorProgram {
    /// Compare the rendered fills admitted by the current composition.
    pub fn prefer_cleaner(
        &self,
        current: ColorCompositionContext,
        presentation: ColorFieldPresentation,
        renderer: Box<dyn ColorFieldRenderer>,
    ) -> Result<ColorCleanlinessChoice> {
        self.choose_rendered_field(current, None, presentation, renderer, None)
    }

    /// Use the program's ready reference in the same registration, without a swatch model.
    pub fn prefer_authored_field(
        &self,
        current: ColorCompositionContext,
        renderer: Box<dyn ColorFieldRenderer>,
    ) -> Result<ColorCleanlinessChoice> {
        let original = self
            .raster
            .as_ref()
            .ok_or_else(|| LabColorsError::new("color_invalid_definition", OP))?;
        self.choose_rendered_field(
            current,
            None,
            ColorFieldPresentation::Scene,
            renderer,
            Some(original),
        )
    }

    /// Choose paints using all registered samples of this physical scene.
    pub fn prefer_cleaner_scene(
        &self,
        scene: Arc<ColorPixelScene>,
        opacities: HashMap<String, f64>,
        presentation: ColorFieldPresentation,
        renderer: Box<dyn ColorFieldRenderer>,
    ) -> Result<ColorCleanlinessChoice> {
        let current = ColorCompositionContext {
            surfaces: scene.surfaces.clone(),
            opacities,
            ..Default::default()
        };
        self.choose_rendered_field(current, Some(&scene), presentation, renderer, None)
    }

    /// Compare the registered physical scene to this program's authored field.
    pub fn prefer_authored_pixel_field(
        &self,
        scene: Arc<ColorPixelScene>,
        opacities: HashMap<String, f64>,
        renderer: Box<dyn ColorFieldRenderer>,
    ) -> Result<ColorCleanlinessChoice> {
        let original = self
            .raster
            .as_ref()
            .ok_or_else(|| LabColorsError::new("color_invalid_definition", OP))?;
        let current = ColorCompositionContext {
            surfaces: scene.surfaces.clone(),
            opacities,
            ..Default::default()
        };
        self.choose_rendered_field(
            current,
            Some(&scene),
            ColorFieldPresentation::Scene,
            renderer,
            Some(original),
        )
    }
}

impl ColorProgram {
    fn choose_rendered_field(
        &self,
        current: ColorCompositionContext,
        scene: Option<&Arc<ColorPixelScene>>,
        presentation: ColorFieldPresentation,
        renderer: Box<dyn ColorFieldRenderer>,
        source: Option<&Arc<ColorCompositionContext>>,
    ) -> Result<ColorCleanlinessChoice> {
        if self.applications.material_coordinate.is_some() {
            return Err(LabColorsError::new("color_unsupported_context", OP));
        }
        let error = |e| runtime_error(e, OP);
        let current = Arc::new(current);
        let mut session = enter(&self.session, OP, "color_busy")?;
        let ordinary = self.render_field_frame(&mut session, &current, scene, None, OP)?;
        let model = presentation_model(presentation);
        if ordinary.paints.is_none() {
            return Ok(ColorCleanlinessChoice {
                decision: "unavailable".into(),
                model,
                frame: ordinary.frame.clone(),
                image: None,
                rendering: None,
                ordinary_rgb: None,
                selected_rgb: None,
            });
        }
        let domains = session.0.raster_opacities();
        let pigments = session.0.raster_pigments();
        let occurrences = session.0.raster_visible_occurrences();
        let definition = session.0.raster_definition().map_err(error)?;
        let original = source
            .map(|context| self.render_frame(&mut session, context, None, OP))
            .transpose()?;
        let reference_pigments = original.as_ref().map_or_else(Vec::new, |authored| {
            session.0.raster_reference_pigments(|id| {
                Some((
                    authored.paints.as_ref()?.source(id)?,
                    ordinary.paints.as_ref()?.source(id)?,
                ))
            })
        });
        let revision = session.1;
        drop(session);

        let observed = self
            .opacity_inputs
            .iter()
            .filter_map(|(name, id)| current.opacities.get(name).map(|&alpha| (*id, alpha)))
            .collect::<Vec<_>>();
        let draw = |input: &Arc<ColorMaterialRendering>| {
            // Registered coverages are read at device sites, independently of this phase byte.
            let host_error = || LabColorsError::new("program_host_protocol", DRAW);
            let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                renderer.draw(input.clone().sample(0))
            }))
            .map_err(|_| host_error())??;
            image.into_field(DRAW)
        };
        let authored = original.as_ref().filter(|input| input.paints.is_some());
        let reference = authored
            .map(draw)
            .transpose()?
            .and_then(core::SwatchRaster::into_reference);
        if source.is_some() && reference.is_none() {
            return Ok(ColorCleanlinessChoice {
                decision: "reference-unavailable".into(),
                model,
                frame: ordinary.frame.clone(),
                image: Some(draw(&ordinary)?.into()),
                rendering: Some(ordinary.sample(0)),
                ordinary_rgb: None,
                selected_rgb: None,
            });
        }
        let preference = reference.as_ref().map_or_else(
            || core::CleanlinessPresentation::from(presentation).into(),
            core::MaterialFieldPreference::TowardReference,
        );
        let restoration = authored
            .map(|frame| {
                definition.raster_proposals(
                    &frame.frame.snapshot.inner,
                    &ordinary.frame.snapshot.inner,
                    &observed,
                )
            })
            .transpose()
            .map_err(error)?;
        let mut runtime = None;
        let selection = draw(&ordinary)?.select_composition_with_restoration(
            preference,
            ordinary,
            domains,
            core::RasterPigmentTrials {
                palettes: &pigments,
                visible_occurrences: &occurrences,
                reference_pigments: &reference_pigments,
            },
            restoration.as_ref(),
            |trial, proposal| {
                let mut restored;
                let session = match proposal {
                    core::CompositionProposal::Restore(action) => {
                        let proposals = restoration
                            .as_ref()
                            .ok_or_else(|| error(core::ProgramRuntimeErrorV1::Update))?;
                        restored = match proposals.program_at_opacities(action).map_err(error)? {
                            RasterPreparation::Ready(runtime) => (runtime, revision),
                            RasterPreparation::NotReady => return Ok(RasterPreparation::NotReady),
                            RasterPreparation::ProposalLimit => {
                                return Ok(RasterPreparation::ProposalLimit);
                            }
                            RasterPreparation::SearchLimit => {
                                return Ok(RasterPreparation::SearchLimit);
                            }
                        };
                        &mut restored
                    }
                    core::CompositionProposal::Pigments { pins, visible } => {
                        if runtime
                            .as_ref()
                            .is_none_or(|(previous_pins, previous_visible, _)| {
                                previous_pins != pins || *previous_visible != visible
                            })
                        {
                            let Some(program) = definition
                                .composition_trial_with_visible(pins, visible)
                                .map_err(error)?
                            else {
                                return Ok(RasterPreparation::ProposalLimit);
                            };
                            runtime = Some((pins.to_vec(), visible, (program, revision)));
                        }
                        &mut runtime.as_mut().expect("initialized above").2
                    }
                };
                let ports = trial.bind_observed(observed.clone()).map_err(error)?;
                let next = self.render_field_frame(session, &current, scene, Some(&ports), OP)?;
                Ok(if next.paints.is_some() {
                    RasterPreparation::Ready(next)
                } else if next.frame.snapshot.inner.reason() == Some("limit") {
                    RasterPreparation::SearchLimit
                } else {
                    RasterPreparation::NotReady
                })
            },
            |input, _| draw(input).map(Some),
        )?;
        let relation = reference
            .as_ref()
            .map_or(core::RasterFieldRelation::Unavailable, |field| {
                selection.field_relation(field, true)
            });
        Ok(ColorCleanlinessChoice {
            decision: selection.decision.as_str().into(),
            model,
            frame: selection.frame.frame.clone(),
            image: Some(selection.image.into()),
            rendering: Some(selection.frame.sample_with_relation(0, relation)),
            ordinary_rgb: selection.ordinary_rgb.map(Into::into),
            selected_rgb: selection.selected_rgb.map(Into::into),
        })
    }
}
