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
    /// Advisory mode for a complete patch presented separately on a fixed medium-gray surround.
    GraySurroundSwatch,
}

impl From<ColorFieldPresentation> for core::CleanlinessPresentation {
    fn from(value: ColorFieldPresentation) -> Self {
        match value {
            ColorFieldPresentation::Scene => Self::Scene,
            ColorFieldPresentation::IsolatedSwatch => Self::IsolatedSwatch,
            ColorFieldPresentation::GraySurroundSwatch => Self::GraySurroundSwatch,
        }
    }
}

/// The registered observational or advisory model for this field presentation.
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
        if self.applications.material_coordinate.is_some() {
            return Err(LabColorsError::new("color_unsupported_context", OP));
        }
        let error = |e| runtime_error(e, OP);
        let current = Arc::new(current);
        let mut session = enter(&self.session, OP, "color_busy")?;
        let ordinary = self.render_frame(&mut session, &current, None, OP)?;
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
        let definition = session.0.raster_definition().map_err(error)?;
        let revision = session.1;
        drop(session);

        let advisory = matches!(presentation, ColorFieldPresentation::GraySurroundSwatch);
        let observed_presentation = if advisory && ordinary.frame.state() != "ready" {
            ColorFieldPresentation::Scene
        } else {
            presentation
        };
        let observed = self
            .opacity_inputs
            .iter()
            .map(|(name, id)| (*id, current.opacities[name]))
            .collect::<Vec<_>>();
        let mut runtime = None;
        let selection = core::prefer_cleaner(
            observed_presentation.into(),
            ordinary,
            domains,
            |trial| {
                if runtime.is_none() {
                    let Some(program) = definition.composition_trial(&[]).map_err(error)? else {
                        return Ok(RasterPreparation::ProposalLimit);
                    };
                    runtime = Some((program, revision));
                }
                let ports = trial.bind_observed(observed.clone()).map_err(error)?;
                let next = self.render_frame(
                    runtime.as_mut().expect("initialized above"),
                    &current,
                    Some(&ports),
                    OP,
                )?;
                Ok(
                    if next.paints.is_some() && (!advisory || next.frame.state() == "ready") {
                        RasterPreparation::Ready(next)
                    } else if next.frame.snapshot.inner.reason() == Some("limit") {
                        RasterPreparation::SearchLimit
                    } else {
                        RasterPreparation::NotReady
                    },
                )
            },
            |input| {
                // Only scalar materials reach this operation. The sample byte has no effect.
                let host_error = || LabColorsError::new("program_host_protocol", DRAW);
                let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    renderer.draw(input.clone().sample(0))
                }))
                .map_err(|_| host_error())??;
                image.into_swatch(DRAW)
            },
        )?;
        Ok(ColorCleanlinessChoice {
            decision: selection.decision.as_str().into(),
            model,
            frame: selection.frame.frame.clone(),
            image: Some(selection.image.into()),
            rendering: Some(selection.frame.sample(0)),
            ordinary_rgb: selection.ordinary_rgb.map(Into::into),
            selected_rgb: selection.selected_rgb.map(Into::into),
        })
    }
}
