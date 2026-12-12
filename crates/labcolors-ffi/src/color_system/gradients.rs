//! Named gradient inputs and witness positions for native authored programs.
use super::*;
use crate::{ProgramDiagnostic, ProgramGradientStop, ProgramGradientWitness};

/// Stop positions run from zero through one. Equal coordinate names share a spatial position.
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct ColorGradient {
    pub stops: Vec<ProgramGradientStop>,
    #[uniffi(default = None)]
    pub coordinate: Option<String>,
}

#[uniffi::export]
pub fn resolve_color_gradients(
    program: Arc<ColorProgram>,
    surfaces: HashMap<String, ProgramRgb8>,
    gradients: HashMap<String, ColorGradient>,
    anchors: HashMap<String, ProgramRgb8>,
    opacities: Option<HashMap<String, f64>>,
) -> Result<Arc<ColorFrame>> {
    resolve_gradient_colors_with_priority(
        program,
        surfaces,
        gradients,
        anchors,
        opacities,
        ColorResolutionPriority::Quality,
    )
}

#[uniffi::export]
pub fn resolve_color_gradients_with(
    program: Arc<ColorProgram>,
    surfaces: HashMap<String, ProgramRgb8>,
    gradients: HashMap<String, ColorGradient>,
    anchors: HashMap<String, ProgramRgb8>,
    opacities: Option<HashMap<String, f64>>,
    host: Box<dyn ColorUpdateHost>,
) -> Result<ColorUpdate> {
    resolve_gradient_colors_with_host_and_priority(
        program,
        surfaces,
        gradients,
        anchors,
        opacities,
        ColorResolutionPriority::Quality,
        host,
    )
}

#[uniffi::export]
pub fn resolve_gradient_colors_with_priority(
    program: Arc<ColorProgram>,
    surfaces: HashMap<String, ProgramRgb8>,
    gradients: HashMap<String, ColorGradient>,
    anchors: HashMap<String, ProgramRgb8>,
    opacities: Option<HashMap<String, f64>>,
    priority: ColorResolutionPriority,
) -> Result<Arc<ColorFrame>> {
    program.resolve_context(
        &surfaces,
        ColorObservation::Gradients(priority, gradients, &anchors),
        opacities.as_ref(),
        "resolveGradients",
    )
}

#[uniffi::export]
pub fn resolve_gradient_colors_with_host_and_priority(
    program: Arc<ColorProgram>,
    surfaces: HashMap<String, ProgramRgb8>,
    gradients: HashMap<String, ColorGradient>,
    anchors: HashMap<String, ProgramRgb8>,
    opacities: Option<HashMap<String, f64>>,
    priority: ColorResolutionPriority,
    host: Box<dyn ColorUpdateHost>,
) -> Result<ColorUpdate> {
    program.resolve_context_with(
        &surfaces,
        ColorObservation::Gradients(priority, gradients, &anchors),
        opacities.as_ref(),
        host,
        "resolveGradientsWith",
    )
}

/// Exact boundary on the original segment of a named input.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ColorGradientEvent {
    pub input: String,
    pub segment_index: u32,
    pub numerator: u16,
    pub denominator: u16,
}

/// A point or an open interval in the common coordinate of several gradients.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ColorGradientRegion {
    At {
        at: ColorGradientEvent,
    },
    Between {
        lower: ColorGradientEvent,
        upper: ColorGradientEvent,
    },
}

fn named_region(
    region: core::ProgramGradientRegionV1,
    inputs: &[String],
) -> Result<ColorGradientRegion> {
    let event = |boundary: core::ProgramGradientEventV1| -> Result<ColorGradientEvent> {
        let invariant = || LabColorsError::new("program_internal_invariant", "fieldViolations");
        Ok(ColorGradientEvent {
            input: inputs
                .get(boundary.input_index)
                .ok_or_else(invariant)?
                .clone(),
            segment_index: u32::try_from(boundary.segment_index).map_err(|_| invariant())?,
            numerator: boundary.numerator,
            denominator: boundary.denominator,
        })
    };
    Ok(match region {
        core::ProgramGradientRegionV1::At(at) => ColorGradientRegion::At { at: event(at)? },
        core::ProgramGradientRegionV1::Between { lower, upper } => ColorGradientRegion::Between {
            lower: event(lower)?,
            upper: event(upper)?,
        },
    })
}

/// Coordinates at which to replay an authored violation in the nominal field.
#[derive(uniffi::Record)]
pub struct ColorFieldViolation {
    pub violation: ColorViolation,
    pub gradients: HashMap<String, ProgramGradientWitness>,
    /// Phase of the witness only when the violated constraint reads the material coordinate.
    pub material_byte: Option<u8>,
    /// With different stop grids this is the simultaneous address; gradients carry each input's nominal witness.
    #[uniffi(default = None)]
    pub shared_region: Option<ColorGradientRegion>,
}

#[uniffi::export]
impl ColorFrame {
    #[uniffi::method(default(application = None))]
    pub fn field_violations(
        &self,
        application: Option<Arc<ColorUse>>,
    ) -> Result<Vec<ColorFieldViolation>> {
        let report = self.snapshot.inner.diagnostics();
        let witness = report.and_then(|report| report.witness());
        self.applications
            .violations(report, application.as_deref(), |index, violation| {
                let spatial = match &violation.detail {
                    ProgramDiagnostic::HardConstraint { field_case, .. }
                    | ProgramDiagnostic::TonalHierarchy { field_case, .. }
                    | ProgramDiagnostic::ColorIdentity { field_case, .. }
                    | ProgramDiagnostic::MaxChange { field_case, .. } => field_case.as_ref(),
                    ProgramDiagnostic::TargetDomain { .. } => None,
                };
                let mut gradients = HashMap::new();
                let mut shared_region = None;
                let invariant =
                    || LabColorsError::new("program_internal_invariant", "fieldViolations");
                if let Some(site) = spatial {
                    for field in self
                        .snapshot
                        .inner
                        .field_assessments()
                        .iter()
                        .filter(|field| field.coordinate_input_index() as u64 == site.input_index)
                    {
                        if !field.shared_regions().is_empty() {
                            let region = field
                                .shared_regions()
                                .get(site.case_index as usize)
                                .ok_or_else(invariant)?;
                            shared_region = Some(named_region(*region, &self.applications.inputs)?);
                        }
                        let witness = field
                            .witnesses()
                            .get(site.case_index as usize)
                            .ok_or_else(invariant)?;
                        let name = self
                            .applications
                            .inputs
                            .get(field.input_index())
                            .ok_or_else(invariant)?;
                        gradients.insert(
                            name.clone(),
                            crate::program_reports::gradient_witness(*witness, "fieldViolations")?,
                        );
                    }
                    if gradients.is_empty() {
                        return Err(invariant());
                    }
                }
                Ok(ColorFieldViolation {
                    material_byte: witness.and_then(|w| w.material_phase(index)),
                    gradients,
                    shared_region,
                    violation,
                })
            })
    }
}
