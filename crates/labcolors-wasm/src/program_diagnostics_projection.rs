//! Структурная проекция immutable witness. Все решения уже приняты Core.

use super::{
    diagnostic_color, diagnostic_constraint, diagnostic_domain, diagnostic_field_case,
    diagnostic_subject, diagnostic_target, diagnostic_tonal_hierarchy, diagnostic_witness,
    diagnostics_projection, empty_diagnostic_cases, report_array, report_array_push,
};
use labcolors_core::program_wire::TonalPolarityV1;
use labcolors_core::program_wire::{
    ProgramAttemptWitnessV1, ProgramDiagnosticSubjectV1, ProgramDiagnosticV1, ProgramDiagnosticsV1,
    ProgramFieldCaseV1,
};
use wasm_bindgen::prelude::*;

pub(super) fn project(value: Option<&ProgramDiagnosticsV1>) -> Result<JsValue, JsValue> {
    let Some(value) = value else {
        return Ok(JsValue::NULL);
    };
    let witness = if let Some(witness) = value.witness() {
        let ids = witness.case_scenario_ids();
        let cases = if ids.iter().all(Vec::is_empty) {
            // Modeled positions have no observed scenario ID. Keep the public
            // row count with one immutable empty array instead of one per row.
            empty_diagnostic_cases(ids.len())?
        } else {
            let cases = report_array()?;
            for ids in ids {
                let case = report_array()?;
                for id in ids {
                    report_array_push(&case, &JsValue::from(*id))?;
                }
                report_array_push(&cases, case.as_ref())?;
            }
            cases
        };
        let targets = report_array()?;
        for target in witness.targets() {
            let [r, g, b] = target.source().bytes();
            report_array_push(&targets, &diagnostic_target(target.target_id(), r, g, b)?)?;
        }
        let violations = report_array()?;
        for (index, violation) in witness.violations().iter().enumerate() {
            report_array_push(
                &violations,
                &project_violation(*violation, witness, witness.material_phase(index))?,
            )?;
        }
        diagnostic_witness(&cases, &targets, &violations)?
    } else {
        JsValue::NULL
    };
    diagnostics_projection(
        value.search_visited(),
        value.search_budget(),
        &witness,
        value.stopped_after_initial_proposals(),
    )
}

fn project_violation(
    value: ProgramDiagnosticV1,
    witness: &ProgramAttemptWitnessV1,
    phase: Option<u8>,
) -> Result<JsValue, JsValue> {
    match value {
        ProgramDiagnosticV1::HardConstraint {
            constraint_id,
            case_index,
            field_case,
            subject,
        } => {
            let (kind, a, b, c) = match subject {
                ProgramDiagnosticSubjectV1::Target { target_id } => ("target", target_id, 0, 0),
                ProgramDiagnosticSubjectV1::Occurrence { occurrence_id } => {
                    ("occurrence", occurrence_id, 0, 0)
                }
                ProgramDiagnosticSubjectV1::IntrinsicRelation {
                    reference_target_id,
                } => ("intrinsic-relation", reference_target_id, 0, 0),
                ProgramDiagnosticSubjectV1::VisibleRelation {
                    reference_occurrence_id,
                } => ("visible-relation", reference_occurrence_id, 0, 0),
                ProgramDiagnosticSubjectV1::ComputedVisibleRelation => {
                    ("computed-visible-relation", 0, 0, 0)
                }
                ProgramDiagnosticSubjectV1::Presentation {
                    root_id,
                    occurrence_id,
                    terminal_id,
                } => ("presentation", root_id, occurrence_id, terminal_id),
            };
            let range = witness.pair_separation_range(constraint_id);
            diagnostic_constraint(
                constraint_id,
                case_index,
                &project_field_case(field_case)?,
                phase,
                &diagnostic_subject(kind, a, b, c)?,
                range.map(|bounds| bounds[0]),
                range.map(|bounds| bounds[1]),
            )
        }
        ProgramDiagnosticV1::TargetDomain { target_id, source } => {
            let [r, g, b] = source.bytes();
            diagnostic_domain(target_id, r, g, b)
        }
        ProgramDiagnosticV1::ColorIdentity {
            target_id,
            case_index,
            field_case,
            occurrence_id,
            actual,
        } => {
            let [r, g, b] = actual.bytes();
            diagnostic_color(
                "color-identity",
                target_id,
                case_index,
                &project_field_case(field_case)?,
                phase,
                occurrence_id,
                r,
                g,
                b,
                0.0,
                0.0,
            )
        }
        ProgramDiagnosticV1::MaxChange {
            target_id,
            case_index,
            field_case,
            occurrence_id,
            actual,
            distance_squared,
            maximum_distance,
        } => {
            let [r, g, b] = actual.bytes();
            diagnostic_color(
                "max-change",
                target_id,
                case_index,
                &project_field_case(field_case)?,
                phase,
                occurrence_id,
                r,
                g,
                b,
                distance_squared,
                maximum_distance,
            )
        }
        ProgramDiagnosticV1::TonalHierarchy {
            constraint_id,
            case_index,
            field_case,
            stronger_occurrence_id,
            weaker_occurrence_id,
            required_ratio,
            actual_ratio,
            required_gap,
            actual_gap,
            stronger_polarity,
            weaker_polarity,
        } => diagnostic_tonal_hierarchy(
            constraint_id,
            case_index,
            &project_field_case(field_case)?,
            phase,
            stronger_occurrence_id,
            weaker_occurrence_id,
            required_ratio,
            actual_ratio,
            required_gap,
            actual_gap,
            polarity_key(stronger_polarity),
            polarity_key(weaker_polarity),
        ),
    }
}

fn project_field_case(value: Option<ProgramFieldCaseV1>) -> Result<JsValue, JsValue> {
    value.map_or(Ok(JsValue::NULL), |case| {
        diagnostic_field_case(case.input_index(), case.case_index())
    })
}

pub(super) const fn polarity_key(value: TonalPolarityV1) -> &'static str {
    match value {
        TonalPolarityV1::Darker => "darker",
        TonalPolarityV1::Equal => "equal",
        TonalPolarityV1::Lighter => "lighter",
    }
}
