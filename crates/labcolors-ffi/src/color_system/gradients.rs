//! Named gradient inputs and witness positions for native authored programs.
use super::*;
use crate::{ProgramDiagnostic, ProgramGradientStop, ProgramGradientWitness};

/// Stop positions run from zero through one. Equal coordinate names share a spatial position.
#[derive(uniffi::Record)]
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
    program.resolve_context(
        &surfaces,
        ColorObservation::Gradients(gradients, &anchors),
        opacities.as_ref(),
        "resolveGradients",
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
    program.resolve_context_with(
        &surfaces,
        ColorObservation::Gradients(gradients, &anchors),
        opacities.as_ref(),
        host,
        "resolveGradientsWith",
    )
}

/// Coordinates at which to replay an authored violation in the nominal field.
#[derive(uniffi::Record)]
pub struct ColorFieldViolation {
    pub violation: ColorViolation,
    pub gradients: HashMap<String, ProgramGradientWitness>,
    /// Phase of the witness only when the violated constraint reads the material coordinate.
    pub material_byte: Option<u8>,
}

#[uniffi::export]
impl ColorFrame {
    #[uniffi::method(default(application = None))]
    pub fn field_violations(
        &self,
        application: Option<Arc<ColorUse>>,
    ) -> Result<Vec<ColorFieldViolation>> {
        self.applications.violations(
            self.snapshot.inner.diagnostics(),
            application.as_deref(),
            |_, violation| {
                let (material_row, spatial) = match &violation.detail {
                    ProgramDiagnostic::HardConstraint {
                        constraint_id,
                        case_index,
                        field_case,
                        ..
                    }
                    | ProgramDiagnostic::TonalHierarchy {
                        case_index,
                        field_case,
                        constraint_id,
                        ..
                    } => (
                        self.applications
                            .material_constraints
                            .contains(constraint_id)
                            .then_some(*case_index),
                        field_case.as_ref(),
                    ),
                    ProgramDiagnostic::ColorIdentity { field_case, .. }
                    | ProgramDiagnostic::MaxChange { field_case, .. } => {
                        (None, field_case.as_ref())
                    }
                    ProgramDiagnostic::TargetDomain { .. } => (None, None),
                };
                let mut gradients = HashMap::new();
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
                    material_byte: material_row
                        .and_then(|i| self.snapshot.inner.material_byte_at(i as usize)),
                    gradients,
                    violation,
                })
            },
        )
    }
}
