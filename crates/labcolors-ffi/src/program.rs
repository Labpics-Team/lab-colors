//! Нативная проекция общего Program API. Состояние и решения принадлежат Core.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};

use labcolors_core::program_wire as core;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum LabColorsError {
    #[error("{operation}: {code}")]
    Refused { code: String, operation: String },
}

impl LabColorsError {
    pub(crate) fn new(code: &str, operation: &str) -> Self {
        Self::Refused {
            code: code.into(),
            operation: operation.into(),
        }
    }
}

// UniFFI otherwise panics when a callback throws an undeclared foreign error.
// The normal host transaction must abort as a value even in panic=abort builds.
impl From<uniffi::UnexpectedUniFFICallbackError> for LabColorsError {
    fn from(_: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::new("program_host_protocol", "ProgramUpdateHost.accept")
    }
}

pub(crate) fn enter<'a, T>(
    owner: &'a Mutex<T>,
    operation: &str,
    busy_code: &str,
) -> Result<MutexGuard<'a, T>, LabColorsError> {
    owner.try_lock().map_err(|error| {
        LabColorsError::new(
            match error {
                TryLockError::WouldBlock => busy_code,
                TryLockError::Poisoned(_) => "program_internal_invariant",
            },
            operation,
        )
    })
}

pub(crate) fn storage<T>(length: usize, operation: &str) -> Result<Vec<T>, LabColorsError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(length)
        .map_err(|_| LabColorsError::new("program_resource_exhausted", operation))?;
    Ok(output)
}

pub(crate) fn runtime_error(error: core::ProgramRuntimeErrorV1, operation: &str) -> LabColorsError {
    use core::ProgramRuntimeErrorV1 as E;
    LabColorsError::new(
        match error {
            E::Wire => "program_wire",
            E::Compile => "program_compile",
            E::FamilyArtifactsRequired => "program_family_artifacts_required",
            E::Instantiate => "program_instantiate",
            E::Update => "program_update",
            E::MaterialFieldVersion => "program_material_field_version",
            E::MaterialFieldBindings => "program_material_field_bindings",
            E::MaterialFieldPort => "program_material_field_port",
            E::UnsupportedMaterialField => "program_unsupported_material_field",
            E::FieldCorrelationRequired => "program_field_correlation_required",
            E::ResourceExhausted => "program_resource_exhausted",
            E::InternalInvariant => "program_internal_invariant",
            _ => "program_runtime",
        },
        operation,
    )
}

fn attach_error(error: core::ProgramAttachErrorV1, operation: &str) -> LabColorsError {
    use core::ProgramAttachErrorV1 as E;
    LabColorsError::new(
        match error {
            E::Binding => "program_attachment_binding",
            E::Instantiate => "program_attachment_instantiate",
            E::SinkAdmission => "program_attachment_sink_admission",
            E::ResourceExhausted => "program_attachment_resource_exhausted",
            E::InternalInvariant => "program_attachment_internal_invariant",
            E::NonTerminalTarget => "program_attachment_non_terminal_target",
            _ => "program_attachment",
        },
        operation,
    )
}

fn update_error(error: core::ProgramAttachmentUpdateErrorV1, operation: &str) -> LabColorsError {
    use core::{
        ProgramAttachmentUpdateErrorV1 as E, ProgramPointSinkErrorV1 as S,
        ProgramPointSinkHostErrorV1 as H,
    };
    LabColorsError::new(
        match error {
            E::Update => "program_attachment_update",
            E::ResourceExhausted => "program_attachment_resource_exhausted",
            E::InternalInvariant => "program_attachment_internal_invariant",
            E::AlreadyDisposed => "program_attachment_already_disposed",
            E::Sink(S::PatchScopeMismatch) => "program_attachment_patch_scope_mismatch",
            E::Sink(S::StampMismatch) => "program_attachment_stamp_mismatch",
            E::Sink(S::RevisionMismatch) => "program_attachment_revision_mismatch",
            E::Sink(S::AlreadyInstalled) => "program_attachment_already_installed",
            E::Sink(S::Host(H::Rejected)) => "program_attachment_host_rejected",
            E::Sink(S::Host(H::Protocol)) => "program_attachment_host_protocol",
            _ => "program_attachment_update_unknown",
        },
        operation,
    )
}

fn authority_error(error: core::ProgramMaterializationAuthorityErrorV1) -> LabColorsError {
    use core::ProgramMaterializationAuthorityErrorV1 as E;
    LabColorsError::new(
        match error {
            E::NotReady => "program_materialization_not_ready",
            E::SourceOrIntermediatePaint => "program_materialization_paint_not_authority",
            E::StaleRevision => "program_materialization_stale_revision",
            E::StaleIdentity => "program_materialization_stale_identity",
            E::StaleSinkStamp => "program_materialization_stale_sink_stamp",
            E::ForeignBindingEpoch => "program_materialization_foreign_binding_epoch",
            E::TerminalBindingMismatch => "program_materialization_terminal_binding_mismatch",
            E::MissingPointAbsenceProof => "program_materialization_missing_point_absence_proof",
            E::AmbiguousObservationCases => "program_materialization_ambiguous_observation_cases",
            _ => "program_materialization_authority",
        },
        "materializationAuthority",
    )
}

fn observation<'a>(
    ids: &'a [u32],
    surfaces: &'a [u8],
    count: u32,
    operation: &str,
) -> Result<core::ProgramObservationV1<'a>, LabColorsError> {
    core::ProgramObservationV1::from_rgb8(ids, surfaces, count as usize).map_err(|_| {
        LabColorsError::new(
            if operation == "attachmentUpdateObserved" {
                "program_attachment_update"
            } else {
                "program_update"
            },
            operation,
        )
    })
}

/// Методы с `opacities` принимают текущие значения всех управляемых материалов
/// по их wire id в одной ревизии с поверхностями или пикселями.
#[derive(uniffi::Object)]
pub struct ProgramRuntime {
    inner: Mutex<core::ProgramSessionV1>,
    palette: Option<Arc<HashMap<String, Vec<u32>>>>,
}

/// Принимает подготовленный снимок после атомарного изменения принадлежащего
/// приложению контекста. false/Err сохраняют прежнюю принятую ревизию runtime.
/// Callback вызывается синхронно на потоке update и может сохранить снимок.
#[uniffi::export(callback_interface)]
pub trait ProgramUpdateHost: Send + Sync {
    fn accept(&self, snapshot: Arc<ProgramSnapshot>) -> Result<bool, LabColorsError>;
}

fn host_accepts(
    accept: &dyn ProgramUpdateHost,
    snapshot: Arc<ProgramSnapshot>,
    operation: &str,
) -> Result<bool, LabColorsError> {
    // Foreign exceptions use UniFFI conversion. Rust callbacks may also unwind.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| accept.accept(snapshot)))
        .map_err(|_| LabColorsError::new("program_host_protocol", operation))?
}

fn commit_with_host(
    prepared: core::PreparedProgramUpdateV1<'_>,
    accept: Box<dyn ProgramUpdateHost>,
    operation: &str,
) -> Result<bool, LabColorsError> {
    prepared.commit_with(|inner| {
        host_accepts(
            accept.as_ref(),
            Arc::new(ProgramSnapshot { inner }),
            operation,
        )
    })
}

/// Ссылки на неизменяемые зарегистрированные плоскости для низкоуровневой схемы.
#[derive(uniffi::Object)]
pub struct RegisteredPixelInputs {
    bindings: Mutex<core::ProgramPixelBindingsV1>,
}

impl RegisteredPixelInputs {
    pub(crate) fn new(bindings: core::ProgramPixelBindingsV1) -> Self {
        Self {
            bindings: Mutex::new(bindings),
        }
    }
}

#[uniffi::export]
impl RegisteredPixelInputs {
    pub fn bind_opacity(
        &self,
        port: u32,
        coverage: Arc<crate::ColorPixelCoverage>,
    ) -> Result<(), LabColorsError> {
        let op = "updateObservedPixels";
        enter(&self.bindings, op, "program_busy")?
            .bind_opacity(port, &coverage.plane)
            .map_err(|e| runtime_error(e, op))
    }
    pub fn place(
        &self,
        occurrence: u32,
        area: Arc<crate::ColorPixelArea>,
    ) -> Result<(), LabColorsError> {
        let operation = "updateObservedPixels";
        enter(&self.bindings, operation, "program_busy")?
            .bind_area(occurrence, &area.area)
            .map_err(|error| runtime_error(error, operation))
    }

    pub fn bind(
        &self,
        slot: u32,
        plane: Arc<crate::ColorPixelPlane>,
    ) -> Result<(), LabColorsError> {
        let operation = "updateObservedPixels";
        enter(&self.bindings, operation, "program_busy")?
            .bind(slot, &plane.plane)
            .map_err(|error| runtime_error(error, operation))
    }

    #[uniffi::method(default(accept = None))]
    pub fn update(
        &self,
        runtime: Arc<ProgramRuntime>,
        revision: u64,
        accept: Option<Box<dyn ProgramUpdateHost>>,
    ) -> Result<Option<Arc<ProgramSnapshot>>, LabColorsError> {
        self.update_with_opacities(runtime, revision, HashMap::new(), accept)
    }

    #[uniffi::method(default(accept = None))]
    pub fn update_with_opacities(
        &self,
        runtime: Arc<ProgramRuntime>,
        revision: u64,
        opacities: HashMap<u32, f64>,
        accept: Option<Box<dyn ProgramUpdateHost>>,
    ) -> Result<Option<Arc<ProgramSnapshot>>, LabColorsError> {
        self.update_with_priority(
            runtime,
            revision,
            opacities,
            crate::ColorResolutionPriority::Quality,
            accept,
        )
    }

    #[uniffi::method(default(accept = None))]
    pub fn update_with_priority(
        &self,
        runtime: Arc<ProgramRuntime>,
        revision: u64,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
        accept: Option<Box<dyn ProgramUpdateHost>>,
    ) -> Result<Option<Arc<ProgramSnapshot>>, LabColorsError> {
        let operation = if accept.is_some() {
            "updateObservedPixelsWith"
        } else {
            "updateObservedPixels"
        };
        let mut runtime = enter(&runtime.inner, operation, "program_busy")?;
        let prepared = enter(&self.bindings, operation, "program_busy")?
            .prepare_with_goal(
                &mut runtime,
                revision,
                &ordered_opacities(opacities, operation)?,
                priority.into(),
            )
            .map_err(|error| runtime_error(error, operation))?;
        if let Some(host) = accept {
            return prepared
                .commit_with_result(|inner| {
                    let snapshot = Arc::new(ProgramSnapshot { inner });
                    let accepted = host_accepts(host.as_ref(), snapshot.clone(), operation)?;
                    Ok((accepted.then_some(snapshot), accepted))
                })
                .map(|(snapshot, _)| snapshot);
        }
        Ok(Some(commit_snapshot(prepared)))
    }
}

// В wire значения идут по возрастанию id. Порядок обхода словаря SDK произволен.
fn ordered_opacities(
    opacities: HashMap<u32, f64>,
    operation: &str,
) -> Result<Vec<(u32, f64)>, LabColorsError> {
    let mut values = storage(opacities.len(), operation)?;
    values.extend(opacities);
    values.sort_unstable_by_key(|&(id, _)| id);
    Ok(values)
}

fn prepare_field<'s>(
    session: &'s mut core::ProgramSessionV1,
    revision: u64,
    field: core::ProgramDeclaredFieldV1<'_>,
    opacities: HashMap<u32, f64>,
    priority: crate::ColorResolutionPriority,
    operation: &str,
) -> Result<core::PreparedProgramUpdateV1<'s>, LabColorsError> {
    session
        .prepare_declared_field_with_goal(
            revision,
            field,
            &ordered_opacities(opacities, operation)?,
            priority.into(),
        )
        .map_err(|error| runtime_error(error, operation))
}

fn commit_snapshot(prepared: core::PreparedProgramUpdateV1<'_>) -> Arc<ProgramSnapshot> {
    Arc::new(ProgramSnapshot {
        inner: prepared.commit(),
    })
}

#[uniffi::export]
pub fn compile_program_wire(
    bytes: Vec<u8>,
    stream_id: u32,
) -> Result<Arc<ProgramRuntime>, LabColorsError> {
    instantiate_runtime(
        core::compile_program_wire(&bytes),
        stream_id,
        "compileProgramWire",
    )
}

/// Retains the authored occurrences for subsequent renderer-supplied pixel placements.
#[uniffi::export]
pub fn compile_color_program(
    bytes: Vec<u8>,
    stream_id: u32,
) -> Result<Arc<ProgramRuntime>, LabColorsError> {
    instantiate_runtime(
        core::compile_color_program_owned(bytes),
        stream_id,
        "compileColorProgram",
    )
}

/// Open a role-editable declaration with the name table produced by the same encoder.
#[uniffi::export]
pub fn compile_color_system(
    bytes: Vec<u8>,
    stream_id: u32,
    anchors: HashMap<String, Vec<u32>>,
) -> Result<Arc<ProgramRuntime>, LabColorsError> {
    let op = "compileColorSystem";
    let session = core::compile_color_program_owned(bytes)
        .and_then(|program| program.instantiate(stream_id))
        .map_err(|e| runtime_error(e, op))?;
    if !anchors.is_empty() {
        session
            .validate_anchor_groups(anchors.values().map(Vec::as_slice))
            .map_err(|e| runtime_error(e, op))?;
    }
    Ok(Arc::new(ProgramRuntime {
        inner: Mutex::new(session),
        palette: Some(Arc::new(anchors)),
    }))
}

pub(crate) fn palette_edits(
    targets: &HashMap<String, Vec<u32>>,
    changes: &HashMap<String, crate::ProgramRgb8>,
    op: &str,
) -> Result<Vec<(u32, labcolors_core::Srgb8)>, LabColorsError> {
    let mut edits = Vec::new();
    for (name, &rgb) in changes {
        let group = targets
            .get(name)
            .ok_or_else(|| LabColorsError::new("color_invalid_context", op))?;
        edits.extend(group.iter().map(|&target| (target, rgb.into())));
    }
    Ok(edits)
}

/// Opens V3 with an already expanded material coordinate and the corresponding field-table budget.
#[uniffi::export]
pub fn compile_expanded_material_program(
    bytes: Vec<u8>,
    stream_id: u32,
) -> Result<Arc<ProgramRuntime>, LabColorsError> {
    instantiate_runtime(
        core::compile_expanded_material_program(bytes),
        stream_id,
        "compileExpandedMaterialProgram",
    )
}

fn instantiate_runtime(
    owner: Result<core::CompiledProgramV1, core::ProgramRuntimeErrorV1>,
    stream_id: u32,
    operation: &str,
) -> Result<Arc<ProgramRuntime>, LabColorsError> {
    let session = owner
        .and_then(|program| program.instantiate(stream_id))
        .map_err(|e| runtime_error(e, operation))?;
    Ok(Arc::new(ProgramRuntime {
        inner: Mutex::new(session),
        palette: None,
    }))
}

#[uniffi::export]
impl ProgramRuntime {
    /// Fork on a named palette edit. A no-op returns None and leaves the original runtime usable.
    pub fn with_palette(
        &self,
        changes: HashMap<String, crate::ProgramRgb8>,
    ) -> Result<Option<Arc<ProgramRuntime>>, LabColorsError> {
        let op = "withPalette";
        let groups = self
            .palette
            .as_ref()
            .ok_or_else(|| LabColorsError::new("color_invalid_context", op))?;
        let edits = palette_edits(groups, &changes, op)?;
        let next = enter(&self.inner, op, "program_busy")?
            .with_anchors(&edits)
            .map_err(|e| runtime_error(e, op))?;
        Ok(next.map(|session| {
            Arc::new(Self {
                inner: Mutex::new(session),
                palette: self.palette.clone(),
            })
        }))
    }

    /// Fork the complete authored document when a target's RGB actually changes.
    pub fn with_anchors(
        &self,
        targets: Vec<u32>,
        colors: Vec<u8>,
    ) -> Result<Option<Arc<ProgramRuntime>>, LabColorsError> {
        let operation = "withAnchors";
        let next = enter(&self.inner, operation, "program_busy")?
            .with_anchor_bytes(&targets, &colors)
            .map_err(|error| runtime_error(error, operation))?;
        Ok(next.map(|session| {
            Arc::new(Self {
                inner: Mutex::new(session),
                palette: self.palette.clone(),
            })
        }))
    }

    /// Pin intrinsic target pigments on the accepted graph. Selected opacity ports become observed.
    pub fn composition_trial(
        &self,
        pigments: HashMap<u32, crate::ProgramRgb8>,
    ) -> Result<Option<Arc<ProgramRuntime>>, LabColorsError> {
        self.composition_trial_with_visible(pigments, None)
    }

    /// Pin source pigments and optionally one occurrence's nominal visible color together.
    pub fn composition_trial_with_visible(
        &self,
        pigments: HashMap<u32, crate::ProgramRgb8>,
        visible: Option<crate::ProgramVisibleColor>,
    ) -> Result<Option<Arc<ProgramRuntime>>, LabColorsError> {
        let op = "compositionTrial";
        let definition = enter(&self.inner, op, "program_busy")?
            .raster_definition()
            .map_err(|e| runtime_error(e, op))?;
        let pins = pigments
            .into_iter()
            .map(|(target, rgb)| (target, rgb.into()))
            .collect::<Vec<_>>();
        definition
            .composition_trial_with_visible(
                &pins,
                visible.map(|pin| (pin.occurrence, pin.rgb.into())),
            )
            .map(|trial| {
                trial.map(|inner| {
                    Arc::new(Self {
                        inner: Mutex::new(inner),
                        palette: None,
                    })
                })
            })
            .map_err(|e| runtime_error(e, op))
    }

    /// Compare the physical instructions of each ready frame on the same registered surfaces.
    pub fn match_source_over(
        &self,
        reference_ready: bool,
        ordinary_ready: bool,
        observed: HashMap<u32, f64>,
        read: Box<dyn crate::ProgramCompositionReader>,
        registration: crate::ProgramCompositionRegistration,
        prepare: Box<dyn crate::ProgramCompositionPreparer>,
    ) -> Result<crate::ProgramCompositionResult, LabColorsError> {
        let op = crate::composition::MATCH;
        let session = enter(&self.inner, op, "program_busy")?;
        let definition = session
            .raster_definition()
            .map_err(|e| runtime_error(e, op))?;
        drop(session);
        // A host can prepare its trial through this same ProgramRuntime.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::composition::match_passes(
                definition,
                reference_ready,
                ordinary_ready,
                observed,
                read.as_ref(),
                registration,
                prepare.as_ref(),
            )
        }))
        .map_err(|_| LabColorsError::new("program_host_protocol", op))?
    }

    /// Capture the renderer's pixels together with this graph's selectable material domains.
    pub fn capture_raster(
        &self,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> Result<Option<Arc<crate::RasterReference>>, LabColorsError> {
        let domains =
            enter(&self.inner, "captureRasterReference", "program_busy")?.raster_opacities();
        Ok(crate::RasterReference::capture(
            width, height, rgba, domains,
        ))
    }

    /// Register the author's field and the ready frames used for joint source-over restoration.
    #[allow(clippy::too_many_arguments)]
    pub fn capture_composition_reference(
        &self,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        authored: Arc<ProgramSnapshot>,
        ordinary: Arc<ProgramSnapshot>,
        observed: HashMap<u32, f64>,
        same_viewing_context: bool,
        prepare: Box<dyn crate::ProgramRestorationPreparer>,
    ) -> Result<Option<Arc<crate::RasterReference>>, LabColorsError> {
        let op = "captureCompositionReference";
        if [authored.inner.state(), ordinary.inner.state()]
            != [core::ProgramSnapshotStateV1::Ready; 2]
        {
            return Ok(None);
        }
        let Ok(bitmap) = core::OpaqueRasterReference::capture(width, height, rgba) else {
            return Ok(None);
        };
        let observed = ordered_opacities(observed, op)?;
        let session = enter(&self.inner, op, "program_busy")?;
        let plan = session
            .raster_definition()
            .and_then(|definition| {
                definition.raster_proposals(&authored.inner, &ordinary.inner, &observed)
            })
            .map_err(|e| runtime_error(e, op))?;
        Ok(Some(crate::RasterReference::registered(
            bitmap,
            session.raster_opacities(),
            crate::raster_reference::RegisteredRestoration {
                plan,
                prepare,
                same_viewing_context,
            },
        )))
    }

    /// Compare the registered UNORM8 states through the platform's own renderer.
    /// The runtime lock is released before foreign code prepares or draws a frame.
    pub fn compare_material_rasters(
        &self,
        has_paints: bool,
        same_view: bool,
        observed: HashMap<u32, f64>,
        prepare: Box<dyn crate::MaterialRasterProposals>,
        draw: Box<dyn crate::MaterialRasterRenderer>,
    ) -> Result<crate::MaterialRasterResult, LabColorsError> {
        let op = "compareMaterialRasters";
        let domains = enter(&self.inner, op, "program_busy")?.raster_opacities();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::raster_reference::compare_material(
                domains,
                has_paints,
                same_view,
                observed,
                prepare.as_ref(),
                draw.as_ref(),
            )
        }))
        .map_err(|_| LabColorsError::new("program_host_protocol", op))?
    }

    /// Select a verified scalar material, retaining the exact image of the returned input.
    pub fn prefer_cleaner_material(
        &self,
        presentation: crate::ColorFieldPresentation,
        ordinary: u32,
        observed: HashMap<u32, f64>,
        prepare: Box<dyn crate::ProgramFieldPreparer>,
        draw: Box<dyn crate::ProgramFieldRenderer>,
    ) -> Result<crate::ProgramFieldChoice, LabColorsError> {
        self.choose_rendered_field(
            core::CleanlinessPresentation::from(presentation).into(),
            ordinary,
            observed,
            FieldPreparer::Material(prepare),
            draw,
            "preferCleanerMaterial",
        )
    }

    /// Preview progress toward a complete reference retained by this renderer.
    pub fn prefer_reference_material(
        &self,
        reference: Arc<crate::RasterReference>,
        ordinary: u32,
        observed: HashMap<u32, f64>,
        prepare: Box<dyn crate::ProgramFieldPreparer>,
        draw: Box<dyn crate::ProgramFieldRenderer>,
    ) -> Result<crate::ProgramFieldChoice, LabColorsError> {
        self.choose_rendered_field(
            core::MaterialFieldPreference::TowardReference(&reference.bitmap),
            ordinary,
            observed,
            FieldPreparer::Material(prepare),
            draw,
            "preferReferenceMaterial",
        )
    }

    /// Select over the declared source pigments and scalar material ranks.
    pub fn prefer_cleaner_composition(
        &self,
        presentation: crate::ColorFieldPresentation,
        ordinary: u32,
        observed: HashMap<u32, f64>,
        prepare: Box<dyn crate::ProgramFieldCompositionPreparer>,
        draw: Box<dyn crate::ProgramFieldRenderer>,
    ) -> Result<crate::ProgramFieldChoice, LabColorsError> {
        self.choose_rendered_field(
            core::CleanlinessPresentation::from(presentation).into(),
            ordinary,
            observed,
            FieldPreparer::Composition(prepare, HashMap::new(), None),
            draw,
            "preferCleanerComposition",
        )
    }

    /// Compare the complete render with the retained reference under the same registration.
    #[uniffi::method(default(reference_paints = None))]
    pub fn prefer_reference_composition(
        &self,
        reference: Arc<crate::RasterReference>,
        ordinary: u32,
        observed: HashMap<u32, f64>,
        prepare: Box<dyn crate::ProgramFieldCompositionPreparer>,
        draw: Box<dyn crate::ProgramFieldRenderer>,
        reference_paints: Option<HashMap<u32, crate::ProgramReferencePaint>>,
    ) -> Result<crate::ProgramFieldChoice, LabColorsError> {
        self.choose_rendered_field(
            core::MaterialFieldPreference::TowardReference(&reference.bitmap),
            ordinary,
            observed,
            FieldPreparer::Composition(
                prepare,
                reference_paints.unwrap_or_default(),
                reference.restoration.as_ref(),
            ),
            draw,
            "preferReferenceComposition",
        )
    }
}

enum FieldPreparer<'a> {
    Material(Box<dyn crate::ProgramFieldPreparer>),
    Composition(
        Box<dyn crate::ProgramFieldCompositionPreparer>,
        HashMap<u32, crate::ProgramReferencePaint>,
        Option<&'a crate::raster_reference::RegisteredRestoration>,
    ),
}

impl crate::raster_reference::RegisteredRestoration {
    fn prepare_trial(
        &self,
        action: core::RasterAction,
        ports: HashMap<u32, f64>,
        operation: &'static str,
    ) -> Result<core::RasterPreparation<u32>, LabColorsError> {
        use core::RasterPreparation::*;
        let trial = self
            .plan
            .program_at_opacities(action)
            .map_err(|e| runtime_error(e, operation))?;
        match trial {
            Ready(inner) => {
                let runtime = Arc::new(ProgramRuntime {
                    inner: Mutex::new(inner),
                    palette: None,
                });
                Ok(self.prepare.prepare(runtime, ports)?.into())
            }
            NotReady => Ok(NotReady),
            SearchLimit => Ok(SearchLimit),
            ProposalLimit => Ok(ProposalLimit),
        }
    }
}

impl ProgramRuntime {
    fn choose_rendered_field(
        &self,
        preference: core::MaterialFieldPreference<'_>,
        ordinary: u32,
        observed: HashMap<u32, f64>,
        prepare: FieldPreparer<'_>,
        draw: Box<dyn crate::ProgramFieldRenderer>,
        op: &'static str,
    ) -> Result<crate::ProgramFieldChoice, LabColorsError> {
        let observed = ordered_opacities(observed, op)?;
        let (domains, pigments, occurrences, reference_pigments, restoration) = {
            let session = enter(&self.inner, op, "program_busy")?;
            let (pigments, occurrences, reference_pigments, restoration) = match &prepare {
                FieldPreparer::Material(_) => (Vec::new(), Vec::new(), Vec::new(), None),
                FieldPreparer::Composition(_, reference, capture) => (
                    session.raster_pigments(),
                    session.raster_visible_occurrences(),
                    if reference.is_empty() {
                        Vec::new()
                    } else {
                        session.raster_reference_pigments(|id| {
                            reference
                                .get(&id)
                                .map(|p| (p.authored.into(), p.current.into()))
                        })
                    },
                    capture.filter(|r| r.plan.applies_to(&session, &observed)),
                ),
            };
            (
                session.raster_opacities(),
                pigments,
                occurrences,
                reference_pigments,
                restoration,
            )
        };
        let selected = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let field = draw.draw(ordinary)?.into_field(op)?;
            field.select_composition_with_restoration(
                preference,
                ordinary,
                domains,
                core::RasterPigmentTrials {
                    palettes: &pigments,
                    visible_occurrences: &occurrences,
                    reference_pigments: &reference_pigments,
                },
                restoration.map(|capture| &capture.plan),
                |trial, proposal| {
                    let ports = trial
                        .bind_observed(observed.clone())
                        .map_err(|e| runtime_error(e, op))?;
                    let ports = ports.into_iter().collect();
                    match proposal {
                        core::CompositionProposal::Restore(action) => {
                            let capture = restoration.ok_or_else(|| {
                                LabColorsError::new("program_internal_invariant", op)
                            })?;
                            capture.prepare_trial(action, ports, op)
                        }
                        core::CompositionProposal::Pigments { pins, visible } => {
                            Ok(match &prepare {
                                FieldPreparer::Material(host) => host.prepare(ports)?,
                                FieldPreparer::Composition(host, _, _) => host.prepare(
                                    ports,
                                    pins.iter().map(|&(slot, rgb)| (slot, rgb.into())).collect(),
                                    visible.map(|(occurrence, rgb)| crate::ProgramVisibleColor {
                                        occurrence,
                                        rgb: rgb.into(),
                                    }),
                                )?,
                            }
                            .into())
                        }
                    }
                },
                |key, _| draw.draw(*key)?.into_field(op).map(Some),
            )
        }))
        .map_err(|_| LabColorsError::new("program_host_protocol", op))??;
        Ok(crate::ProgramFieldChoice {
            input: selected.frame,
            decision: selected.decision.as_str().into(),
            ordinary_rgb: selected.ordinary_rgb.map(Into::into),
            selected_rgb: selected.selected_rgb.map(Into::into),
            image: selected.image.into(),
        })
    }
}

#[uniffi::export]
impl ProgramRuntime {
    /// Prepare a model result using the same atomic acceptance protocol as points.
    pub fn update_declared_field_with(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        from: crate::ProgramRgb8,
        to: crate::ProgramRgb8,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_declared_field_with_opacities_and_host(
            revision,
            surfaces,
            varying_input,
            from,
            to,
            HashMap::new(),
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_declared_field_with_opacities_and_host(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        from: crate::ProgramRgb8,
        to: crate::ProgramRgb8,
        opacities: HashMap<u32, f64>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_declared_field_with_priority_and_host(
            revision,
            surfaces,
            varying_input,
            from,
            to,
            opacities,
            crate::ColorResolutionPriority::Quality,
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_declared_field_with_priority_and_host(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        from: crate::ProgramRgb8,
        to: crate::ProgramRgb8,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        let operation = "updateDeclaredFieldWith";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let rgb = |value: crate::ProgramRgb8| {
            labcolors_core::Srgb8::new([value.red, value.green, value.blue])
        };
        let field = core::ProgramDeclaredFieldV1::from_rgb8(
            &surfaces,
            varying_input as usize,
            rgb(from),
            rgb(to),
        )
        .map_err(|_| LabColorsError::new("program_update", operation))?;
        let prepared = prepare_field(&mut inner, revision, field, opacities, priority, operation)?;
        commit_with_host(prepared, accept, operation)
    }
    /// Solves the entire declared nominal field. The snapshot retains unknown
    /// renderer coverage rather than turning a model result into a pixel claim.
    pub fn update_declared_field(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        from: crate::ProgramRgb8,
        to: crate::ProgramRgb8,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_declared_field_with_opacities(
            revision,
            surfaces,
            varying_input,
            from,
            to,
            HashMap::new(),
        )
    }

    pub fn update_declared_field_with_opacities(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        from: crate::ProgramRgb8,
        to: crate::ProgramRgb8,
        opacities: HashMap<u32, f64>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_declared_field_with_priority(
            revision,
            surfaces,
            varying_input,
            from,
            to,
            opacities,
            crate::ColorResolutionPriority::Quality,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_declared_field_with_priority(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        from: crate::ProgramRgb8,
        to: crate::ProgramRgb8,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        let operation = "updateDeclaredField";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let rgb = |value: crate::ProgramRgb8| {
            labcolors_core::Srgb8::new([value.red, value.green, value.blue])
        };
        let field = core::ProgramDeclaredFieldV1::from_rgb8(
            &surfaces,
            varying_input as usize,
            rgb(from),
            rgb(to),
        )
        .map_err(|_| LabColorsError::new("program_update", operation))?;
        prepare_field(&mut inner, revision, field, opacities, priority, operation)
            .map(commit_snapshot)
    }
    /// Solves a single nominal composition for all segments in authored order.
    pub fn update_gradient(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        positions: Vec<f64>,
        colors: Vec<u8>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_gradient_with_opacities(
            revision,
            surfaces,
            varying_input,
            positions,
            colors,
            HashMap::new(),
        )
    }

    pub fn update_gradient_with_opacities(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_gradient_with_priority(
            revision,
            surfaces,
            varying_input,
            positions,
            colors,
            opacities,
            crate::ColorResolutionPriority::Quality,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_gradient_with_priority(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        let operation = "updateGradient";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let field = core::ProgramDeclaredFieldV1::from_gradient_rgb8(
            &surfaces,
            varying_input as usize,
            &positions,
            &colors,
        )
        .map_err(|_| LabColorsError::new("program_update", operation))?;
        prepare_field(&mut inner, revision, field, opacities, priority, operation)
            .map(commit_snapshot)
    }

    /// The host accepts or rejects the whole proposed gradient and its paints.
    pub fn update_gradient_with(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        positions: Vec<f64>,
        colors: Vec<u8>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_gradient_with_opacities_and_host(
            revision,
            surfaces,
            varying_input,
            positions,
            colors,
            HashMap::new(),
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_gradient_with_opacities_and_host(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_gradient_with_priority_and_host(
            revision,
            surfaces,
            varying_input,
            positions,
            colors,
            opacities,
            crate::ColorResolutionPriority::Quality,
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_gradient_with_priority_and_host(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        varying_input: u32,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        let operation = "updateGradientWith";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let field = core::ProgramDeclaredFieldV1::from_gradient_rgb8(
            &surfaces,
            varying_input as usize,
            &positions,
            &colors,
        )
        .map_err(|_| LabColorsError::new("program_update", operation))?;
        let prepared = prepare_field(&mut inner, revision, field, opacities, priority, operation)?;
        commit_with_host(prepared, accept, operation)
    }

    /// Updates several independent input fields in one atomic Program revision.
    #[allow(clippy::too_many_arguments)]
    pub fn update_independent_gradients(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_independent_gradients_with_opacities(
            revision,
            surfaces,
            inputs,
            offsets,
            positions,
            colors,
            HashMap::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_independent_gradients_with_opacities(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_independent_gradients_with_priority(
            revision,
            surfaces,
            inputs,
            offsets,
            positions,
            colors,
            opacities,
            crate::ColorResolutionPriority::Quality,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_independent_gradients_with_priority(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        let operation = "updateIndependentGradients";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let field = core::ProgramDeclaredFieldV1::from_independent_gradients_rgb8(
            &surfaces, &inputs, &offsets, &positions, &colors,
        )
        .map_err(|_| LabColorsError::new("program_update", operation))?;
        prepare_field(&mut inner, revision, field, opacities, priority, operation)
            .map(commit_snapshot)
    }

    /// Host acceptance and Program publication cover every independent field together.
    #[allow(clippy::too_many_arguments)]
    pub fn update_independent_gradients_with(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_independent_gradients_with_opacities_and_host(
            revision,
            surfaces,
            inputs,
            offsets,
            positions,
            colors,
            HashMap::new(),
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_independent_gradients_with_opacities_and_host(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_independent_gradients_with_priority_and_host(
            revision,
            surfaces,
            inputs,
            offsets,
            positions,
            colors,
            opacities,
            crate::ColorResolutionPriority::Quality,
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_independent_gradients_with_priority_and_host(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        let operation = "updateIndependentGradientsWith";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let field = core::ProgramDeclaredFieldV1::from_independent_gradients_rgb8(
            &surfaces, &inputs, &offsets, &positions, &colors,
        )
        .map_err(|_| LabColorsError::new("program_update", operation))?;
        let prepared = prepare_field(&mut inner, revision, field, opacities, priority, operation)?;
        commit_with_host(prepared, accept, operation)
    }

    /// Each coordinate index names the first schema input sharing that coordinate.
    #[allow(clippy::too_many_arguments)]
    pub fn update_coordinate_gradients(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        coordinate_inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_coordinate_gradients_with_opacities(
            revision,
            surfaces,
            inputs,
            coordinate_inputs,
            offsets,
            positions,
            colors,
            HashMap::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_coordinate_gradients_with_opacities(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        coordinate_inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_coordinate_gradients_with_priority(
            revision,
            surfaces,
            inputs,
            coordinate_inputs,
            offsets,
            positions,
            colors,
            opacities,
            crate::ColorResolutionPriority::Quality,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_coordinate_gradients_with_priority(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        coordinate_inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        let operation = "updateCoordinateGradients";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let field = core::ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
            &surfaces,
            &inputs,
            &coordinate_inputs,
            &offsets,
            &positions,
            &colors,
        )
        .map_err(|_| LabColorsError::new("program_update", operation))?;
        prepare_field(&mut inner, revision, field, opacities, priority, operation)
            .map(commit_snapshot)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_coordinate_gradients_with(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        coordinate_inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_coordinate_gradients_with_opacities_and_host(
            revision,
            surfaces,
            inputs,
            coordinate_inputs,
            offsets,
            positions,
            colors,
            HashMap::new(),
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_coordinate_gradients_with_opacities_and_host(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        coordinate_inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_coordinate_gradients_with_priority_and_host(
            revision,
            surfaces,
            inputs,
            coordinate_inputs,
            offsets,
            positions,
            colors,
            opacities,
            crate::ColorResolutionPriority::Quality,
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_coordinate_gradients_with_priority_and_host(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        inputs: Vec<u32>,
        coordinate_inputs: Vec<u32>,
        offsets: Vec<u32>,
        positions: Vec<f64>,
        colors: Vec<u8>,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        let operation = "updateCoordinateGradientsWith";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let field = core::ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
            &surfaces,
            &inputs,
            &coordinate_inputs,
            &offsets,
            &positions,
            &colors,
        )
        .map_err(|_| LabColorsError::new("program_update", operation))?;
        let prepared = prepare_field(&mut inner, revision, field, opacities, priority, operation)?;
        commit_with_host(prepared, accept, operation)
    }

    /// Updates all declared gradients together on their named or independent coordinates.
    pub fn update_gradient_fields(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        fields: Vec<crate::ProgramGradientField>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_gradient_fields_with_opacities(revision, surfaces, fields, HashMap::new())
    }

    pub fn update_gradient_fields_with_opacities(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        fields: Vec<crate::ProgramGradientField>,
        opacities: HashMap<u32, f64>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        let operation = "updateGradientFields";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        crate::program_gradients::with_coordinate_gradients(
            &surfaces,
            fields,
            operation,
            "program_update",
            |field| {
                prepare_field(
                    &mut inner,
                    revision,
                    field,
                    opacities,
                    crate::ColorResolutionPriority::Quality,
                    operation,
                )
                .map(commit_snapshot)
            },
        )
    }

    /// The host accepts the complete shared-coordinate proposal before publication.
    pub fn update_gradient_fields_with(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        fields: Vec<crate::ProgramGradientField>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_gradient_fields_with_opacities_and_host(
            revision,
            surfaces,
            fields,
            HashMap::new(),
            accept,
        )
    }

    pub fn update_gradient_fields_with_opacities_and_host(
        &self,
        revision: u64,
        surfaces: Vec<u8>,
        fields: Vec<crate::ProgramGradientField>,
        opacities: HashMap<u32, f64>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        let operation = "updateGradientFieldsWith";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        crate::program_gradients::with_coordinate_gradients(
            &surfaces,
            fields,
            operation,
            "program_update",
            |field| {
                let prepared = prepare_field(
                    &mut inner,
                    revision,
                    field,
                    opacities,
                    crate::ColorResolutionPriority::Quality,
                    operation,
                )?;
                commit_with_host(prepared, accept, operation)
            },
        )
    }

    pub fn update_observed(
        &self,
        revision: u64,
        scenario_ids: Vec<u32>,
        surfaces: Vec<u8>,
        surface_count: u32,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_observed_with_opacities(
            revision,
            scenario_ids,
            surfaces,
            surface_count,
            HashMap::new(),
        )
    }

    pub fn update_observed_with_opacities(
        &self,
        revision: u64,
        scenario_ids: Vec<u32>,
        surfaces: Vec<u8>,
        surface_count: u32,
        opacities: HashMap<u32, f64>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_observed_with_priority(
            revision,
            scenario_ids,
            surfaces,
            surface_count,
            opacities,
            crate::ColorResolutionPriority::Quality,
        )
    }

    pub fn update_observed_with_priority(
        &self,
        revision: u64,
        scenario_ids: Vec<u32>,
        surfaces: Vec<u8>,
        surface_count: u32,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        let operation = "updateObserved";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let values = observation(&scenario_ids, &surfaces, surface_count, operation)?;
        inner
            .prepare_observed_view_with_goal(
                revision,
                values,
                &ordered_opacities(opacities, operation)?,
                priority.into(),
            )
            .map(commit_snapshot)
            .map_err(|e| runtime_error(e, operation))
    }

    /// Одна общая зарегистрированная область и построчные RGBA8-плоскости в порядке plane_slots.
    pub fn update_observed_pixels(
        &self,
        revision: u64,
        region: crate::ColorObservedPixelRegion,
        solids: Vec<u8>,
        plane_slots: Vec<u32>,
        rgba: Vec<u8>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        self.update_observed_pixels_with_opacities(
            revision,
            region,
            solids,
            plane_slots,
            rgba,
            HashMap::new(),
        )
    }

    pub fn update_observed_pixels_with_opacities(
        &self,
        revision: u64,
        region: crate::ColorObservedPixelRegion,
        solids: Vec<u8>,
        plane_slots: Vec<u32>,
        rgba: Vec<u8>,
        opacities: HashMap<u32, f64>,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        let operation = "updateObservedPixels";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let grid = region
            .grid()
            .map_err(|error| runtime_error(error, operation))?;
        let proposal = inner
            .prepare_packed_observed_pixels_with_opacities(
                revision,
                &grid,
                &solids,
                &plane_slots,
                &rgba,
                &ordered_opacities(opacities, operation)?,
            )
            .map_err(|error| runtime_error(error, operation))?;
        Ok(commit_snapshot(proposal))
    }

    pub fn update_observed_pixels_with(
        &self,
        revision: u64,
        region: crate::ColorObservedPixelRegion,
        solids: Vec<u8>,
        plane_slots: Vec<u32>,
        rgba: Vec<u8>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_observed_pixels_with_opacities_and_host(
            revision,
            region,
            solids,
            plane_slots,
            rgba,
            HashMap::new(),
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_observed_pixels_with_opacities_and_host(
        &self,
        revision: u64,
        region: crate::ColorObservedPixelRegion,
        solids: Vec<u8>,
        plane_slots: Vec<u32>,
        rgba: Vec<u8>,
        opacities: HashMap<u32, f64>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        let operation = "updateObservedPixelsWith";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let grid = region
            .grid()
            .map_err(|error| runtime_error(error, operation))?;
        let proposal = inner
            .prepare_packed_observed_pixels_with_opacities(
                revision,
                &grid,
                &solids,
                &plane_slots,
                &rgba,
                &ordered_opacities(opacities, operation)?,
            )
            .map_err(|error| runtime_error(error, operation))?;
        commit_with_host(proposal, accept, operation)
    }

    /// Поиск, final recheck и создание owned-снимка завершаются до callback.
    /// true принимает уже подготовленный переход; false сохраняет прежний.
    /// Host удерживает нужный ему снимок из callback. Примитивный bool проходит
    /// UniFFI без сериализации RustBuffer после принятия внешней записи.
    pub fn update_observed_with(
        &self,
        revision: u64,
        scenario_ids: Vec<u32>,
        surfaces: Vec<u8>,
        surface_count: u32,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_observed_with_opacities_and_host(
            revision,
            scenario_ids,
            surfaces,
            surface_count,
            HashMap::new(),
            accept,
        )
    }

    pub fn update_observed_with_opacities_and_host(
        &self,
        revision: u64,
        scenario_ids: Vec<u32>,
        surfaces: Vec<u8>,
        surface_count: u32,
        opacities: HashMap<u32, f64>,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        self.update_observed_with_priority_and_host(
            revision,
            scenario_ids,
            surfaces,
            surface_count,
            opacities,
            crate::ColorResolutionPriority::Quality,
            accept,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_observed_with_priority_and_host(
        &self,
        revision: u64,
        scenario_ids: Vec<u32>,
        surfaces: Vec<u8>,
        surface_count: u32,
        opacities: HashMap<u32, f64>,
        priority: crate::ColorResolutionPriority,
        accept: Box<dyn ProgramUpdateHost>,
    ) -> Result<bool, LabColorsError> {
        let operation = "updateObservedWith";
        let mut inner = enter(&self.inner, operation, "program_busy")?;
        let values = observation(&scenario_ids, &surfaces, surface_count, operation)?;
        let prepared = inner
            .prepare_observed_view_with_goal(
                revision,
                values,
                &ordered_opacities(opacities, operation)?,
                priority.into(),
            )
            .map_err(|error| runtime_error(error, operation))?;
        commit_with_host(prepared, accept, operation)
    }

    pub fn update_unknown(
        &self,
        revision: u64,
        reason_id: u32,
    ) -> Result<Arc<ProgramSnapshot>, LabColorsError> {
        let operation = "updateUnknown";
        enter(&self.inner, operation, "program_busy")?
            .update_unknown(revision, reason_id)
            .map(|inner| Arc::new(ProgramSnapshot { inner }))
            .map_err(|e| runtime_error(e, operation))
    }
}

#[derive(uniffi::Object)]
pub struct ProgramSnapshot {
    pub(crate) inner: core::ProgramSnapshotV1,
}

fn output(
    snapshot: &core::ProgramSnapshotV1,
    index: u32,
) -> Result<core::ProgramPaintOutputV1, LabColorsError> {
    snapshot
        .outputs()
        .get(index as usize)
        .copied()
        .ok_or_else(|| LabColorsError::new("invalid_output_index", "readProgramOutput"))
}

fn output_table_storage(output_count: usize) -> Result<Vec<f64>, LabColorsError> {
    let exhausted = || {
        runtime_error(
            core::ProgramRuntimeErrorV1::ResourceExhausted,
            "copyOutputTable",
        )
    };
    let length = output_count.checked_mul(5).ok_or_else(exhausted)?;
    let mut table = Vec::new();
    table.try_reserve_exact(length).map_err(|_| exhausted())?;
    Ok(table)
}

fn copy_snapshot_outputs(snapshot: &core::ProgramSnapshotV1) -> Result<Vec<f64>, LabColorsError> {
    let mut table = output_table_storage(snapshot.outputs().len())?;
    for output in snapshot.outputs() {
        let [red, green, blue] = output.source().bytes();
        table.extend_from_slice(&[
            f64::from(output.slot()),
            f64::from(red),
            f64::from(green),
            f64::from(blue),
            output.opacity(),
        ]);
    }
    Ok(table)
}

#[uniffi::export]
impl ProgramSnapshot {
    pub fn located_pixel_region(&self) -> Option<crate::ColorObservedPixelRegion> {
        self.inner.located_pixel_region().map(Into::into)
    }

    pub fn placed_pixel_witness(
        &self,
        violation: u32,
        occurrence: u32,
    ) -> Option<crate::ColorDevicePixel> {
        self.inner
            .placed_pixel_witness(violation as usize, occurrence)
            .map(Into::into)
    }

    pub fn observed_pixel_region(&self) -> Option<crate::ColorObservedPixelRegion> {
        self.inner.observed_pixel_region().map(Into::into)
    }

    pub fn observed_pixel_witness(&self, violation: u32) -> Option<crate::ColorDevicePixel> {
        self.inner
            .observed_pixel_witness(violation as usize)
            .map(Into::into)
    }

    /// Physical UNORM8 position of a row in a material-field snapshot.
    pub fn material_byte_at(&self, case_index: u32) -> Option<u8> {
        self.inner.material_byte_at(case_index as usize)
    }

    /// Per-input assessments in schema order.
    pub fn field_assessments(
        &self,
    ) -> Result<Vec<crate::ProgramGradientAssessment>, LabColorsError> {
        crate::program_reports::field_assessments(self.inner.field_assessments())
    }

    /// Identifies each field's normalized coordinate and its global witness case range.
    pub fn coordinate_field_assessments(
        &self,
    ) -> Result<Vec<crate::ProgramCoordinateFieldAssessment>, LabColorsError> {
        crate::program_reports::coordinate_field_assessments(self.inner.field_assessments())
    }

    /// Joint region per physical case for an axis with different authored grids.
    /// Use its first schema input. Other inputs and equal grids have no separate region list.
    pub fn shared_gradient_regions(
        &self,
        coordinate_input_index: u32,
    ) -> Result<Option<Vec<crate::ProgramGradientRegion>>, LabColorsError> {
        self.inner
            .field_assessments()
            .iter()
            .find(|field| {
                field.input_index() == coordinate_input_index as usize
                    && !field.shared_regions().is_empty()
            })
            .map(|field| crate::program_reports::shared_gradient_regions(field.shared_regions()))
            .transpose()
    }

    /// Scope and exact diagnostic coordinates for positive or negative model results.
    pub fn field_assessment(
        &self,
    ) -> Result<Option<crate::ProgramFieldAssessment>, LabColorsError> {
        self.inner
            .field_assessment()
            .map(crate::program_reports::field_assessment)
            .transpose()
    }
    /// Full stop positions and exact segment-local witnesses for either field form.
    pub fn gradient_assessment(
        &self,
    ) -> Result<Option<crate::ProgramGradientAssessment>, LabColorsError> {
        self.inner
            .field_assessment()
            .map(crate::program_reports::gradient_assessment)
            .transpose()
    }

    pub fn snapshot_version(&self) -> u32 {
        self.inner.snapshot_version()
    }
    pub fn revision(&self) -> u64 {
        self.inner.revision()
    }
    pub fn reason(&self) -> Option<String> {
        self.inner.reason().map(str::to_owned)
    }
    pub fn optimality(&self) -> Option<String> {
        self.inner.optimality().map(|value| value.key().to_owned())
    }
    /// Независимая типизированная копия финальных оценок текущего Ready.
    pub fn assessment_report(
        &self,
    ) -> Result<Option<crate::ProgramAssessmentReport>, LabColorsError> {
        crate::program_reports::assessment_report(self.inner.assessment_report())
    }
    /// Та же Core-сводка без копирования полного массива оценок.
    pub fn cleanliness_assessment(
        &self,
    ) -> Result<Option<crate::ProgramCleanlinessAssessment>, LabColorsError> {
        self.inner
            .cleanliness_assessment()
            .map(|assessment| {
                crate::program_reports::cleanliness_assessment(assessment, "cleanlinessAssessment")
            })
            .transpose()
    }
    /// Объяснение адаптации без копирования остальных assessment cells.
    pub fn reference_selections(
        &self,
    ) -> Result<Option<Vec<crate::ProgramReferenceSelection>>, LabColorsError> {
        self.inner
            .assessment_report()
            .map(|report| {
                crate::program_reports::reference_selections(
                    report.reference_selections(),
                    "referenceSelections",
                )
            })
            .transpose()
    }
    /// Дополнительное предпочтение применения в историческом reference-отчёте.
    pub fn reference_prefers_hue_chroma(&self, target_id: u32) -> Option<bool> {
        self.inner
            .assessment_report()?
            .reference_selections()
            .iter()
            .find(|selection| selection.target_id() == target_id)
            .map(|selection| selection.prefers_hue_chroma())
    }

    /// Core-selected component policies without copying all assessment cells.
    pub fn selection_components(
        &self,
    ) -> Result<Option<Vec<crate::ProgramSelectionComponent>>, LabColorsError> {
        self.inner
            .assessment_report()
            .map(|report| {
                crate::program_reports::selection_components(
                    report.selection_components(),
                    "selectionComponents",
                )
            })
            .transpose()
    }
    /// Pair range for a constraint ID in this snapshot's diagnostic witness.
    pub fn pair_separation_range(&self, constraint_id: u32) -> Option<ProgramPairSeparationRange> {
        let [minimum, maximum] = self
            .inner
            .diagnostics()?
            .witness()?
            .pair_separation_range(constraint_id)?;
        Some(ProgramPairSeparationRange { minimum, maximum })
    }
    /// Независимая типизированная копия witness текущего отказа или поиска.
    pub fn diagnostics(&self) -> Result<Option<crate::ProgramDiagnostics>, LabColorsError> {
        crate::program_reports::diagnostics(self.inner.diagnostics())
    }
    pub fn state(&self) -> String {
        self.inner.state().key().into()
    }
    pub fn output_count(&self) -> u64 {
        self.inner.outputs().len() as u64
    }
    /// Независимая таблица `[slot, red, green, blue, opacity]` в порядке
    /// поштучных геттеров. Целые поля и исходная f64 opacity сохраняются точно.
    pub fn copy_output_table(&self) -> Result<Vec<f64>, LabColorsError> {
        copy_snapshot_outputs(&self.inner)
    }
    pub fn output_slot(&self, index: u32) -> Result<u32, LabColorsError> {
        Ok(output(&self.inner, index)?.slot())
    }
    pub fn output_rgb(&self, index: u32) -> Result<Vec<u8>, LabColorsError> {
        Ok(output(&self.inner, index)?.source().bytes().to_vec())
    }
    pub fn output_opacity(&self, index: u32) -> Result<f64, LabColorsError> {
        Ok(output(&self.inner, index)?.opacity())
    }
}

/// Included Oklab interval for two visible applications in a program witness.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ProgramPairSeparationRange {
    pub minimum: f64,
    pub maximum: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ProgramPointSinkOperation {
    SetAll,
    RevokeAll,
    ConfirmExact,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ProgramPointPaint {
    pub slot: u32,
    pub source: Vec<u8>,
    pub opacity: f64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ProgramPointSinkIntent {
    pub operation: ProgramPointSinkOperation,
    pub revision: u64,
    pub expected_sequence: u64,
    pub desired_sequence: u64,
    pub binding_epoch: u64,
    pub sink_output: u32,
    pub point: Option<ProgramPointPaint>,
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ProgramPointSinkCallbackError {
    #[error("host callback failed")]
    InvocationFailed,
}

impl From<uniffi::UnexpectedUniFFICallbackError> for ProgramPointSinkCallbackError {
    fn from(_: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::InvocationFailed
    }
}

/// Возвращает true только после атомарной установки всей команды. false и ошибка
/// оставляют прежний внешний scope. Callback исполняется на вызывающем потоке.
#[uniffi::export(callback_interface)]
pub trait ProgramPointSinkHost: Send + Sync {
    fn try_install(
        &self,
        intent: ProgramPointSinkIntent,
    ) -> Result<bool, ProgramPointSinkCallbackError>;
}

struct NativeHost {
    callback: Box<dyn ProgramPointSinkHost>,
}

impl core::ProgramPointSinkHostV1 for NativeHost {
    fn try_install(
        &mut self,
        intent: core::ProgramPointSinkIntentV1,
    ) -> Result<(), core::ProgramPointSinkHostErrorV1> {
        use core::ProgramPointSinkHostErrorV1 as E;
        let operation = match intent.operation() {
            core::ProgramPointSinkOperationV1::SetAll => ProgramPointSinkOperation::SetAll,
            core::ProgramPointSinkOperationV1::RevokeAll => ProgramPointSinkOperation::RevokeAll,
            core::ProgramPointSinkOperationV1::ConfirmExact => {
                ProgramPointSinkOperation::ConfirmExact
            }
            _ => return Err(E::Protocol),
        };
        let point = intent.point().map(|point| ProgramPointPaint {
            slot: point.slot(),
            source: point.source().bytes().to_vec(),
            opacity: point.opacity(),
        });
        let projected = ProgramPointSinkIntent {
            operation,
            revision: intent.revision(),
            expected_sequence: intent.expected_stamp().sequence(),
            desired_sequence: intent.desired_stamp().sequence(),
            binding_epoch: intent.expected_stamp().binding_epoch(),
            sink_output: intent.sink_output(),
            point,
        };
        match self.callback.try_install(projected) {
            Ok(true) => Ok(()),
            Ok(false) => Err(E::Rejected),
            Err(_) => Err(E::Protocol),
        }
    }
}

#[derive(uniffi::Object)]
pub struct ProgramAttachment {
    inner: Mutex<core::ProgramAttachmentV1<NativeHost>>,
}

#[uniffi::export]
pub fn attach_program_wire(
    bytes: Vec<u8>,
    stream_id: u32,
    output_slot: u32,
    sink_output: u32,
    presentation_root: u32,
    occurrence: u32,
    host: Box<dyn ProgramPointSinkHost>,
) -> Result<Arc<ProgramAttachment>, LabColorsError> {
    let operation = "attachProgramWire";
    let owner = core::compile_program_wire(&bytes).map_err(|e| runtime_error(e, operation))?;
    let inner = owner
        .attach(
            stream_id,
            output_slot,
            sink_output,
            presentation_root,
            occurrence,
            NativeHost { callback: host },
        )
        .map_err(|e| attach_error(e, operation))?;
    Ok(Arc::new(ProgramAttachment {
        inner: Mutex::new(inner),
    }))
}

#[uniffi::export]
impl ProgramAttachment {
    pub fn update_observed(
        &self,
        revision: u64,
        scenario_ids: Vec<u32>,
        surfaces: Vec<u8>,
        surface_count: u32,
    ) -> Result<Arc<ProgramAttachedSnapshot>, LabColorsError> {
        let operation = "attachmentUpdateObserved";
        let mut inner = enter(&self.inner, operation, "program_attachment_busy")?;
        let values = observation(&scenario_ids, &surfaces, surface_count, operation)?;
        inner
            .update_observed_view(revision, values)
            .map(|inner| Arc::new(ProgramAttachedSnapshot { inner }))
            .map_err(|e| update_error(e, operation))
    }

    pub fn update_unknown(
        &self,
        revision: u64,
        reason_id: u32,
    ) -> Result<Arc<ProgramAttachedSnapshot>, LabColorsError> {
        let operation = "attachmentUpdateUnknown";
        enter(&self.inner, operation, "program_attachment_busy")?
            .update_unknown(revision, reason_id)
            .map(|inner| Arc::new(ProgramAttachedSnapshot { inner }))
            .map_err(|e| update_error(e, operation))
    }

    pub fn materialization_authority(
        &self,
    ) -> Result<Arc<AttachedMaterializationAuthority>, LabColorsError> {
        enter(
            &self.inner,
            "materializationAuthority",
            "program_attachment_busy",
        )?
        .current_materialization_authority()
        .map(|inner| Arc::new(AttachedMaterializationAuthority { inner }))
        .map_err(authority_error)
    }

    pub fn materialization_authority_for(
        &self,
        revision: u64,
        content_identity: Vec<u8>,
        binding_epoch: u64,
    ) -> Result<Arc<AttachedMaterializationAuthority>, LabColorsError> {
        let inner = enter(
            &self.inner,
            "materializationAuthority",
            "program_attachment_busy",
        )?;
        let render = inner.current_render().ok_or_else(|| {
            authority_error(core::ProgramMaterializationAuthorityErrorV1::NotReady)
        })?;
        let identity: [u8; 32] = content_identity.as_slice().try_into().map_err(|_| {
            authority_error(core::ProgramMaterializationAuthorityErrorV1::StaleIdentity)
        })?;
        let expected = render
            .expectation()
            .with_revision(revision)
            .with_content_identity(identity)
            .with_binding_epoch(binding_epoch);
        inner
            .materialization_authority(
                core::ProgramMaterializationCandidateV1::AttachedCommit,
                expected,
            )
            .map(|inner| Arc::new(AttachedMaterializationAuthority { inner }))
            .map_err(authority_error)
    }

    /// Освобождение памяти через ARC не отзывает внешний scope. Его владелец
    /// сначала отзывает scope, затем передаёт true; false сохраняет attachment.
    pub fn dispose(&self, confirmed: bool) -> Result<(), LabColorsError> {
        let operation = "attachmentDispose";
        enter(&self.inner, operation, "program_attachment_busy")?
            .dispose(|| if confirmed { Ok(()) } else { Err(()) })
            .map_err(|error| {
                LabColorsError::new(
                    match error {
                        core::ProgramDisposeErrorV1::AlreadyDisposed => {
                            "program_attachment_already_disposed"
                        }
                        core::ProgramDisposeErrorV1::Confirmation(()) => {
                            "program_attachment_revoke_unconfirmed"
                        }
                        _ => "program_attachment_dispose",
                    },
                    operation,
                )
            })
    }
}

#[derive(uniffi::Object)]
pub struct ProgramAttachedSnapshot {
    inner: core::ProgramAttachedSnapshotV1,
}

#[uniffi::export]
impl ProgramAttachedSnapshot {
    pub fn state(&self) -> String {
        self.inner.snapshot().state().key().into()
    }
    pub fn output_count(&self) -> u64 {
        self.inner.snapshot().outputs().len() as u64
    }
    /// Независимая таблица `[slot, red, green, blue, opacity]` в порядке
    /// поштучных геттеров. Целые поля и исходная f64 opacity сохраняются точно.
    pub fn copy_output_table(&self) -> Result<Vec<f64>, LabColorsError> {
        copy_snapshot_outputs(self.inner.snapshot())
    }
    pub fn output_slot(&self, index: u32) -> Result<u32, LabColorsError> {
        Ok(output(self.inner.snapshot(), index)?.slot())
    }
    pub fn output_rgb(&self, index: u32) -> Result<Vec<u8>, LabColorsError> {
        Ok(output(self.inner.snapshot(), index)?
            .source()
            .bytes()
            .to_vec())
    }
    pub fn output_opacity(&self, index: u32) -> Result<f64, LabColorsError> {
        Ok(output(self.inner.snapshot(), index)?.opacity())
    }
    pub fn has_render(&self) -> bool {
        self.inner.render().is_some()
    }
    pub fn render(&self) -> Option<Arc<ProgramAttachedRender>> {
        self.inner
            .render()
            .map(|inner| Arc::new(ProgramAttachedRender { inner }))
    }
}

fn physical_identity(
    value: Option<core::ProgramPhysicalIdentityV1>,
) -> Result<String, LabColorsError> {
    match value {
        Some(core::ProgramPhysicalIdentityV1::EncodedSrgb8SourceOverV1) => {
            Ok("encoded-srgb8-source-over-v1".into())
        }
        None => Ok("unknown".into()),
        Some(_) => Err(LabColorsError::new(
            "program_physical_identity",
            "physicalIdentity",
        )),
    }
}

#[derive(uniffi::Object)]
pub struct ProgramAttachedRender {
    inner: core::ProgramAttachedRenderV1,
}

#[uniffi::export]
impl ProgramAttachedRender {
    pub fn output_slot(&self) -> u32 {
        self.inner.output().slot()
    }
    pub fn sink_output(&self) -> u32 {
        self.inner.sink_output()
    }
    pub fn output_rgb(&self) -> Vec<u8> {
        self.inner.output().source().bytes().to_vec()
    }
    pub fn output_opacity(&self) -> f64 {
        self.inner.output().opacity()
    }
    pub fn revision(&self) -> u64 {
        self.inner.revision()
    }
    pub fn sink_sequence(&self) -> u64 {
        self.inner.sink_stamp().sequence()
    }
    pub fn binding_epoch(&self) -> u64 {
        self.inner.sink_stamp().binding_epoch()
    }
    pub fn content_identity(&self) -> Vec<u8> {
        self.inner.content_identity().to_vec()
    }
    pub fn context_identity(&self) -> Vec<u8> {
        self.inner.context().identity_bytes().to_vec()
    }
    pub fn presentation_root(&self) -> u32 {
        self.inner.presentation_root()
    }
    pub fn occurrence(&self) -> u32 {
        self.inner.occurrence()
    }
    pub fn physical_identity(&self) -> Result<String, LabColorsError> {
        physical_identity(self.inner.physical_identity())
    }
    pub fn terminal_composite_rgb(&self) -> Option<Vec<u8>> {
        self.inner
            .terminal_composite()
            .map(|rgb| rgb.bytes().to_vec())
    }
}

#[derive(uniffi::Object)]
pub struct AttachedMaterializationAuthority {
    inner: core::AttachedMaterializationAuthorityV1,
}

#[uniffi::export]
impl AttachedMaterializationAuthority {
    pub fn output_slot(&self) -> u32 {
        self.inner.output().slot()
    }
    pub fn output_rgb(&self) -> Vec<u8> {
        self.inner.output().source().bytes().to_vec()
    }
    pub fn output_opacity(&self) -> f64 {
        self.inner.output().opacity()
    }
    pub fn revision(&self) -> u64 {
        self.inner.revision()
    }
    pub fn sink_sequence(&self) -> u64 {
        self.inner.sink_stamp().sequence()
    }
    pub fn binding_epoch(&self) -> u64 {
        self.inner.sink_stamp().binding_epoch()
    }
    pub fn content_identity(&self) -> Vec<u8> {
        self.inner.content_identity().to_vec()
    }
    pub fn context_identity(&self) -> Vec<u8> {
        self.inner.context().identity_bytes().to_vec()
    }
    pub fn presentation_root(&self) -> u32 {
        self.inner.presentation_root()
    }
    pub fn occurrence(&self) -> u32 {
        self.inner.occurrence()
    }
    pub fn physical_identity(&self) -> Result<String, LabColorsError> {
        physical_identity(self.inner.physical_identity())
    }
    pub fn renderer_provenance(&self) -> Result<String, LabColorsError> {
        match self.inner.renderer_provenance() {
            core::ProgramRendererProvenanceV1::Unverified => Ok("unverified".into()),
            _ => Err(LabColorsError::new(
                "program_materialization_authority",
                "rendererProvenance",
            )),
        }
    }
    pub fn terminal_composite_rgb(&self) -> Vec<u8> {
        self.inner.terminal_composite().bytes().to_vec()
    }
}

#[cfg(test)]
mod output_table_tests {
    use super::*;

    #[test]
    fn output_table_allocation_refuses_element_and_byte_overflow() {
        let byte_overflow = (isize::MAX as usize / std::mem::size_of::<f64>()) / 5 + 1;
        for count in [usize::MAX, byte_overflow] {
            let LabColorsError::Refused { code, operation } =
                output_table_storage(count).expect_err("impossible table must be refused");
            assert_eq!(code, "program_resource_exhausted");
            assert_eq!(operation, "copyOutputTable");
        }
        assert!(
            output_table_storage(0)
                .expect("empty table requires no allocation")
                .is_empty()
        );
    }
}
