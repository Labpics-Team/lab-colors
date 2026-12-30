//! Draw immutable physical paints in the two environments at one registered material byte.
use super::core::{RasterAction, RasterPreparation};
use super::*;
use crate::MaterialRasterImage;

const OP: &str = "compareMaterialRaster";

#[derive(Default, Clone, uniffi::Record)]
pub struct ColorCompositionContext {
    pub surfaces: HashMap<String, ProgramRgb8>,
    pub gradients: HashMap<String, ColorGradient>,
    pub opacities: HashMap<String, f64>,
}

impl ColorCompositionContext {
    pub(super) fn reference(
        surfaces: HashMap<String, ProgramRgb8>,
        opacities: HashMap<String, f64>,
    ) -> Arc<Self> {
        Arc::new(Self {
            surfaces,
            opacities,
            gradients: HashMap::new(),
        })
    }
}

/// The renderer can read only its physical inputs. Trial diagnostics cannot change a draw.
#[derive(uniffi::Object)]
pub struct ColorMaterialRendering {
    pub(super) frame: Arc<ColorFrame>,
    environment: Arc<ColorCompositionContext>,
    scene: Option<Arc<ColorPixelScene>>,
    pub(super) paints: Option<core::ProgramRasterPaints>,
    operation: &'static str,
}

#[derive(uniffi::Object)]
pub struct ColorMaterialRenderInput {
    render: Arc<ColorMaterialRendering>,
    byte: u8,
    relation: core::RasterFieldRelation,
}

#[uniffi::export]
impl ColorMaterialRendering {
    /// Sample the selected immutable composition again when presenting a transition.
    pub fn sample(self: Arc<Self>, byte: u8) -> Arc<ColorMaterialRenderInput> {
        self.sample_with_relation(byte, core::RasterFieldRelation::Unavailable)
    }
}

impl ColorMaterialRendering {
    pub(super) fn sample_with_relation(
        self: Arc<Self>,
        byte: u8,
        relation: core::RasterFieldRelation,
    ) -> Arc<ColorMaterialRenderInput> {
        Arc::new(ColorMaterialRenderInput {
            render: self,
            byte,
            relation,
        })
    }
}

#[uniffi::export]
impl ColorMaterialRenderInput {
    /// Compare this selected complete image with the registered authored field.
    /// The host must establish that both images have the same viewing conditions.
    pub fn field_relation(&self, same_viewing_context: bool) -> String {
        if same_viewing_context {
            self.relation
        } else {
            core::RasterFieldRelation::Unavailable
        }
        .as_str()
        .into()
    }

    pub fn paint(&self, application: Arc<ColorUse>) -> Result<ColorPaint> {
        self.sample_paint(&application, None)
    }

    /// Resolve the local straight opacity of this paint at an absolute device pixel.
    pub fn paint_at(&self, application: Arc<ColorUse>, x: i32, y: i32) -> Result<ColorPaint> {
        self.sample_paint(&application, Some((x, y)))
    }

    /// Read the renderer-owned registered coverage, in the original grid and phase.
    pub fn pixel_opacity(&self, name: String) -> Option<Arc<ColorPixelCoverage>> {
        self.render.scene.as_ref()?.opacities.get(&name).cloned()
    }

    pub fn opacity(&self, handle: Arc<ColorOpacity>) -> Result<f64> {
        self.sample_opacity(&handle, None)
    }

    pub fn opacity_at(&self, handle: Arc<ColorOpacity>, x: i32, y: i32) -> Result<f64> {
        self.sample_opacity(&handle, Some((x, y)))
    }

    pub fn surface(&self, name: String) -> Option<ProgramRgb8> {
        self.render.environment.surfaces.get(&name).copied()
    }

    pub fn gradient(&self, name: String) -> Option<ColorGradient> {
        self.render.environment.gradients.get(&name).cloned()
    }

    /// Read the original registered substrate, including its latest rectangle edits.
    pub fn pixel_surface(&self, name: String) -> Option<Arc<ColorPixelPlane>> {
        pixels::PixelContext::Scene(self.render.scene.as_deref()?)
            .planes()
            .get(&name)
            .cloned()
    }
}

impl ColorMaterialRenderInput {
    fn sample_paint(
        &self,
        application: &ColorUse,
        pixel: Option<(i32, i32)>,
    ) -> Result<ColorPaint> {
        let op = self.render.operation;
        let occurrence = self.render.frame.applications.occurrence(application, op)?;
        let (rgb, opacity) = self
            .render
            .paints
            .as_ref()
            .and_then(|p| match pixel {
                Some((x, y)) => p.paint_at(occurrence, self.byte, x, y),
                None => p.paint(occurrence, self.byte),
            })
            .ok_or_else(|| LabColorsError::new("color_unsupported_context", op))?;
        Ok(ColorPaint {
            rgb: rgb.into(),
            opacity,
        })
    }

    fn sample_opacity(&self, handle: &ColorOpacity, pixel: Option<(i32, i32)>) -> Result<f64> {
        let operation = self.render.operation;
        if !Arc::ptr_eq(&self.render.frame.applications.identity, &handle.identity) {
            return Err(LabColorsError::new("color_foreign_reference", operation));
        }
        let id = self
            .render
            .frame
            .applications
            .opacity_ports
            .get(&handle.port)
            .ok_or_else(|| LabColorsError::new("color_invalid_context", operation))?;
        self.render
            .paints
            .as_ref()
            .and_then(|p| match pixel {
                Some((x, y)) => p.opacity_at(*id, self.byte, x, y),
                None => p.opacity(*id, self.byte),
            })
            .ok_or_else(|| LabColorsError::new("color_unsupported_context", operation))
    }
}

impl PartialEq for ColorMaterialRendering {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.environment, &other.environment) && self.paints == other.paints
    }
}
impl Eq for ColorMaterialRendering {}

#[uniffi::export(callback_interface)]
pub trait ColorMaterialRenderer: Send + Sync {
    fn draw(
        &self,
        input: Arc<ColorMaterialRenderInput>,
        reference: bool,
        byte: u8,
    ) -> Result<MaterialRasterImage>;
}

#[derive(uniffi::Record)]
pub struct ColorMaterialRasterResult {
    pub action: String,
    pub field_relation: String,
    pub frame: Arc<ColorFrame>,
    /// The authored reference proposal when its hard conditions or search prevent comparison.
    pub reference_frame: Option<Arc<ColorFrame>>,
    /// Full physical composition for rendering any registered byte. Present for every ready frame.
    pub rendering: Option<Arc<ColorMaterialRendering>>,
}

impl ColorProgram {
    pub(super) fn render_frame(
        &self,
        session: &mut (core::ProgramSessionV1, u64),
        environment: &Arc<ColorCompositionContext>,
        trial_ports: Option<&[(u32, f64)]>,
        operation: &'static str,
    ) -> Result<Arc<ColorMaterialRendering>> {
        self.render_field_frame(session, environment, None, trial_ports, operation)
    }

    pub(super) fn render_field_frame(
        &self,
        session: &mut (core::ProgramSessionV1, u64),
        environment: &Arc<ColorCompositionContext>,
        scene: Option<&Arc<ColorPixelScene>>,
        trial_ports: Option<&[(u32, f64)]>,
        operation: &'static str,
    ) -> Result<Arc<ColorMaterialRendering>> {
        let anchors = HashMap::new();
        let observation = match scene {
            Some(scene) => ColorObservation::Pixels(
                ColorResolutionPriority::Quality,
                pixels::PixelContext::Scene(scene),
                None,
            ),
            None => ColorObservation::Gradients(
                ColorResolutionPriority::Quality,
                environment.gradients.clone(),
                &anchors,
            ),
        };
        self.with_session_proposal(
            session,
            &environment.surfaces,
            observation,
            Some(&environment.opacities),
            trial_ports,
            operation,
            |prepared, missing| {
                let paints = prepared
                    .raster_paints()
                    .map_err(|e| runtime_error(e, operation))?;
                prepared.commit_with_result(|snapshot| {
                    Ok((
                        Arc::new(ColorMaterialRendering {
                            frame: self.frame(snapshot, missing),
                            environment: environment.clone(),
                            scene: scene.cloned(),
                            paints,
                            operation,
                        }),
                        false,
                    ))
                })
            },
        )
    }
}

#[uniffi::export]
impl ColorProgram {
    /// Compare complete opaque sRGB8 readbacks at all 256 registered material positions.
    #[uniffi::method(default(gradients = None, opacities = None, same_viewing_context = false))]
    pub fn compare_material_raster(
        &self,
        surfaces: HashMap<String, ProgramRgb8>,
        renderer: Box<dyn ColorMaterialRenderer>,
        gradients: Option<HashMap<String, ColorGradient>>,
        opacities: Option<HashMap<String, f64>>,
        same_viewing_context: bool,
    ) -> Result<ColorMaterialRasterResult> {
        let source = self
            .raster
            .as_ref()
            .filter(|_| self.applications.material_coordinate.is_some())
            .ok_or_else(|| LabColorsError::new("color_invalid_definition", OP))?;
        let current = Arc::new(ColorCompositionContext {
            surfaces,
            gradients: gradients.unwrap_or_default(),
            opacities: opacities.unwrap_or_default(),
        });
        let mut session = enter(&self.session, OP, "color_busy")?;
        let ordinary = self.render_frame(&mut session, &current, None, OP)?;
        if ordinary.paints.is_none() {
            return Ok(ColorMaterialRasterResult {
                action: "unavailable".into(),
                field_relation: "unavailable".into(),
                frame: ordinary.frame.clone(),
                reference_frame: None,
                rendering: None,
            });
        }
        let reference = self.render_frame(&mut session, source, None, OP)?;
        if reference.paints.is_none() {
            return Ok(ColorMaterialRasterResult {
                action: "reference-unavailable".into(),
                field_relation: "unavailable".into(),
                frame: ordinary.frame.clone(),
                reference_frame: Some(reference.frame.clone()),
                rendering: Some(ordinary),
            });
        }
        let domains = session.0.raster_opacities();
        let definition = session
            .0
            .raster_definition()
            .map_err(|e| runtime_error(e, OP))?;
        let revision = session.1;
        drop(session);
        let observed = self
            .opacity_inputs
            .iter()
            .map(|(name, id)| (*id, current.opacities[name]))
            .collect::<Vec<_>>();
        let has_paints = reference
            .frame
            .snapshot
            .inner
            .assessment_report()
            .is_some_and(|report| !report.reference_selections().is_empty());
        let mut programs = None;
        let mut physical = None;
        let core_error = |e| runtime_error(e, OP);
        let (decision, chosen) = core::select_material_rasters(
            domains,
            has_paints,
            ordinary.clone(),
            |choice, _| {
                let action = choice.action();
                let mut local;
                let trial = if action == RasterAction::TryOpacity {
                    &mut physical
                } else {
                    local = None;
                    &mut local
                };
                if trial.is_none() {
                    if programs.is_none() {
                        programs = Some(
                            definition
                                .raster_proposals(
                                    &reference.frame.snapshot.inner,
                                    &ordinary.frame.snapshot.inner,
                                    &observed,
                                )
                                .map_err(core_error)?,
                        );
                    }
                    match programs
                        .as_ref()
                        .expect("initialized above")
                        .program(action)
                        .map_err(core_error)?
                    {
                        RasterPreparation::Ready(program) => *trial = Some((program, revision)),
                        RasterPreparation::NotReady => return Ok(RasterPreparation::NotReady),
                        RasterPreparation::ProposalLimit => {
                            return Ok(RasterPreparation::ProposalLimit);
                        }
                        RasterPreparation::SearchLimit => {
                            return Ok(RasterPreparation::SearchLimit);
                        }
                    }
                }
                let ports = (action == RasterAction::TryOpacity)
                    .then(|| choice.bind_opacity_trial(observed.clone()))
                    .transpose()
                    .map_err(core_error)?;
                let frame = self.render_frame(
                    trial.as_mut().expect("initialized above"),
                    &current,
                    ports.as_deref(),
                    OP,
                )?;
                Ok(match frame.frame.snapshot.inner.state() {
                    core::ProgramSnapshotStateV1::Ready => RasterPreparation::Ready(frame),
                    _ if frame.frame.snapshot.inner.reason() == Some("limit") => {
                        RasterPreparation::SearchLimit
                    }
                    _ => RasterPreparation::NotReady,
                })
            },
            |selected, byte, storage| {
                let sample = selected.unwrap_or(&reference).clone().sample(byte);
                let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    renderer.draw(sample, selected.is_none(), byte)
                }))
                .unwrap_or_else(|_| {
                    Err(LabColorsError::new(
                        "program_host_protocol",
                        "ColorMaterialRenderer.draw",
                    ))
                })?;
                *storage = image.rgba;
                Ok::<_, LabColorsError>(Some((image.width, image.height)))
            },
        )?;
        Ok(ColorMaterialRasterResult {
            action: decision.action().as_str().into(),
            field_relation: decision
                .field_relation(same_viewing_context)
                .as_str()
                .into(),
            frame: chosen.frame.clone(),
            reference_frame: None,
            rendering: Some(chosen),
        })
    }
}
