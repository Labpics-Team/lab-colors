//! Draw immutable physical paints in the two environments at one registered material byte.
use super::core::{RasterAction, RasterPreparation};
use super::*;
use crate::MaterialRasterImage;

const OP: &str = "compareMaterialRaster";

struct RenderEnvironment {
    surfaces: HashMap<String, ProgramRgb8>,
    gradients: HashMap<String, ColorGradient>,
    opacities: HashMap<String, f64>,
}

struct MaterialPorts {
    coordinate: HashMap<usize, core::ProgramByteOpacityV1>,
    scalar: HashMap<usize, String>,
}

pub(super) struct MaterialReference {
    environment: Arc<RenderEnvironment>,
    ports: Arc<MaterialPorts>,
}

impl MaterialReference {
    pub(super) fn new(
        surfaces: HashMap<String, ProgramRgb8>,
        opacities: HashMap<String, f64>,
        coordinate: HashMap<usize, core::ProgramByteOpacityV1>,
        scalar: HashMap<usize, String>,
    ) -> Self {
        Self {
            environment: Arc::new(RenderEnvironment {
                surfaces,
                opacities,
                gradients: HashMap::new(),
            }),
            ports: Arc::new(MaterialPorts { coordinate, scalar }),
        }
    }
}

/// The renderer can read only its physical inputs. Trial diagnostics cannot change a draw.
struct RenderFrame {
    frame: Arc<ColorFrame>,
    environment: Arc<RenderEnvironment>,
    ports: Arc<MaterialPorts>,
}

#[derive(uniffi::Object)]
pub struct ColorMaterialRenderInput {
    render: Arc<RenderFrame>,
    byte: u8,
}

#[uniffi::export]
impl ColorMaterialRenderInput {
    pub fn paint(&self, application: Arc<ColorUse>) -> Result<ColorPaint> {
        self.render
            .frame
            .paint(application)?
            .ok_or_else(|| LabColorsError::new("program_internal_invariant", OP))
    }

    pub fn surface(&self, name: String) -> Option<ProgramRgb8> {
        self.render.environment.surfaces.get(&name).copied()
    }

    pub fn gradient(&self, name: String) -> Option<ColorGradient> {
        self.render.environment.gradients.get(&name).cloned()
    }

    pub fn opacity(&self, handle: Arc<ColorOpacity>) -> Result<f64> {
        if !Arc::ptr_eq(&self.render.frame.applications.identity, &handle.identity) {
            return Err(LabColorsError::new("color_foreign_reference", OP));
        }
        if let Some(&direction) = self.render.ports.coordinate.get(&handle.port) {
            return Ok(direction.opacity(self.byte));
        }
        self.render
            .ports
            .scalar
            .get(&handle.port)
            .and_then(|name| self.render.environment.opacities.get(name))
            .copied()
            .ok_or_else(|| LabColorsError::new("color_invalid_context", OP))
    }
}

impl PartialEq for RenderFrame {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.environment, &other.environment)
            && self.frame.snapshot.inner.outputs() == other.frame.snapshot.inner.outputs()
    }
}
impl Eq for RenderFrame {}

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
}

impl ColorProgram {
    fn render_frame(
        &self,
        session: &mut (core::ProgramSessionV1, u64),
        environment: &RenderEnvironment,
        trial_ports: Option<&[(u32, f64)]>,
    ) -> Result<Arc<ColorFrame>> {
        self.with_session_proposal(
            session,
            &environment.surfaces,
            ColorObservation::Gradients(
                ColorResolutionPriority::Quality,
                environment.gradients.clone(),
                &HashMap::new(),
            ),
            Some(&environment.opacities),
            trial_ports,
            OP,
            |prepared, missing| {
                prepared.commit_with_result(|snapshot| Ok((self.frame(snapshot, missing), false)))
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
            .ok_or_else(|| LabColorsError::new("color_invalid_definition", OP))?;
        let current = Arc::new(RenderEnvironment {
            surfaces,
            gradients: gradients.unwrap_or_default(),
            opacities: opacities.unwrap_or_default(),
        });
        let mut session = enter(&self.session, OP, "color_busy")?;
        let reference = self.render_frame(&mut session, &source.environment, None)?;
        if reference.snapshot.inner.state() != core::ProgramSnapshotStateV1::Ready {
            return Err(LabColorsError::new("color_invalid_context", OP));
        }
        let ordinary = self.render_frame(&mut session, &current, None)?;
        if ordinary.snapshot.inner.state() != core::ProgramSnapshotStateV1::Ready {
            return Ok(ColorMaterialRasterResult {
                action: "unavailable".into(),
                field_relation: "unavailable".into(),
                frame: ordinary,
            });
        }
        let domains = session.0.raster_opacities();
        let definition = session
            .0
            .raster_definition()
            .map_err(|e| runtime_error(e, OP))?;
        let revision = session.1;
        drop(session);
        let input = |frame, environment| {
            Arc::new(RenderFrame {
                frame,
                environment,
                ports: source.ports.clone(),
            })
        };
        let original = input(reference.clone(), source.environment.clone());
        let observed = self
            .opacity_inputs
            .iter()
            .map(|(name, id)| (*id, current.opacities[name]))
            .collect::<Vec<_>>();
        let has_paints = reference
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
            input(ordinary.clone(), current.clone()),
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
                                    &reference.snapshot.inner,
                                    &ordinary.snapshot.inner,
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
                )?;
                Ok(match frame.snapshot.inner.state() {
                    core::ProgramSnapshotStateV1::Ready => {
                        RasterPreparation::Ready(input(frame, current.clone()))
                    }
                    _ if frame.snapshot.inner.reason() == Some("limit") => {
                        RasterPreparation::SearchLimit
                    }
                    _ => RasterPreparation::NotReady,
                })
            },
            |selected, byte, storage| {
                let sample = Arc::new(ColorMaterialRenderInput {
                    render: selected.unwrap_or(&original).clone(),
                    byte,
                });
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
        })
    }
}
