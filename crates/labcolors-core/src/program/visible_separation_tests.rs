use super::*;
use crate::program_wire::{
    ProgramAssessmentVerdictV1, ProgramConstraintAssessmentV1, ProgramOptimalityV1,
    ProgramRuntimeErrorV1, ProgramScenarioV1, ProgramSnapshotStateV1, compile_program_wire,
};

fn declaration(minimum: f64, maximum: f64, hard: bool) -> ProgramWireBuilderV1 {
    let mut builder = ProgramWireBuilderV1::new();
    builder
        .computed_gray_target(2, 128, 128, Srgb8::new([128; 3]), 2.0)
        .surface_input_port(6)
        .solid_paint(3, 2)
        .input_surface(7, 6)
        .source_over_occurrence(8, 3, 7, 64.0, 0.2, 1)
        .visible_separation(hard, 10, 8, minimum, maximum)
        .output(17, 3);
    builder
}

fn wire(builder: ProgramWireBuilderV1, targets: &[u32]) -> Result<Vec<u8>, String> {
    builder
        .finish_assignment(targets)
        .map_err(|error| format!("wire: {error:?}"))
}

#[test]
fn raw_wire_rejects_nonfinite_reversed_and_out_of_range_bounds() -> Result<(), String> {
    for (minimum, maximum) in [
        (f64::NAN, 1.0),
        (0.0, f64::NAN),
        (f64::NEG_INFINITY, 1.0),
        (0.0, f64::INFINITY),
        (-0.01, 1.0),
        (0.2, 0.1),
        (0.0, 2.0001),
    ] {
        assert!(matches!(
            compile_program_wire(&wire(declaration(minimum, maximum, true), &[2])?),
            Err(ProgramRuntimeErrorV1::Wire)
        ));
    }
    Ok(())
}

#[test]
fn pair_separation_wire_rejects_invalid_members_bounds_modes_and_versions() -> Result<(), String> {
    let bytes = |right, minimum: f64, maximum: f64, hard| -> Result<Vec<u8>, String> {
        let mut builder = declaration(0.0, 2.0, true);
        builder.source_over_occurrence(9, 3, 7, 64.0, 0.2, 1);
        let section = builder.constraint_section(hard);
        push_u32(section, 12);
        section.push(KIND_VISIBLE_PAIR_SEPARATION);
        push_u32(section, 8);
        push_u32(section, right);
        section.extend(minimum.to_le_bytes());
        section.extend(maximum.to_le_bytes());
        wire(builder, &[2])
    };
    let pair_bytes = bytes(9, 0.0, 2.0, true)?;
    assert!(compile_program_wire(&pair_bytes).is_ok());
    let pair = decode_program_wire(&pair_bytes)
        .map_err(|error| format!("pair wire: {error:?}"))?
        .compile()
        .map_err(|error| format!("pair compile: {error:?}"))?;
    assert_eq!(pair.tonal_hierarchy_pair_bound(usize::MAX), Some(0));
    for wire in [
        bytes(8, 0.0, 2.0, true)?,
        bytes(9, f64::NAN, 2.0, true)?,
        bytes(9, -0.1, 2.0, true)?,
        bytes(9, 1.0, 0.5, true)?,
        bytes(9, 0.0, 2.1, true)?,
        bytes(9, 0.0, 2.0, false)?,
    ] {
        assert!(matches!(
            compile_program_wire(&wire),
            Err(ProgramRuntimeErrorV1::Wire)
        ));
    }
    for version in [1_u16, 2] {
        let mut builder = ProgramWireBuilderV1::new();
        let section = builder.constraint_section(true);
        push_u32(section, 12);
        section.push(KIND_VISIBLE_PAIR_SEPARATION);
        push_u32(section, 8);
        push_u32(section, 9);
        section.extend(0.0_f64.to_le_bytes());
        section.extend(2.0_f64.to_le_bytes());
        let mut bytes = builder.finish().map_err(|e| format!("wire: {e:?}"))?;
        bytes[4..6].copy_from_slice(&version.to_le_bytes());
        assert!(matches!(
            compile_program_wire(&bytes),
            Err(ProgramRuntimeErrorV1::Wire)
        ));
    }
    Ok(())
}

#[test]
fn reference_pair_wire_requires_an_authored_reference_and_two_distinct_members()
-> Result<(), String> {
    for (right, hard) in [(9, true), (8, true), (9, false)] {
        let mut builder = declaration(0.0, 2.0, true);
        builder.source_over_occurrence(9, 3, 7, 64.0, 0.2, 1);
        let section = builder.constraint_section(hard);
        push_u32(section, 12);
        section.push(KIND_REFERENCE_PAIR_SEPARATION);
        push_u32(section, 8);
        push_u32(section, right);
        let encoded = wire(builder, &[2])?;
        let result = compile_program_wire(&encoded);
        if right != 8 && hard {
            assert!(matches!(result, Err(ProgramRuntimeErrorV1::Compile)));
        } else {
            assert!(matches!(result, Err(ProgramRuntimeErrorV1::Wire)));
        }
    }
    Ok(())
}

#[test]
fn separation_is_v3_only_and_both_bounds_change_content_identity() -> Result<(), String> {
    let make = |minimum, maximum| -> Result<_, String> {
        compile_program_wire(&wire(declaration(minimum, maximum, true), &[2])?)
            .map_err(|error| format!("compile: {error:?}"))
    };
    let baseline = make(0.0, 0.5)?.content_identity();
    assert_eq!(baseline, make(-0.0, 0.5)?.content_identity());
    assert_ne!(baseline, make(0.01, 0.5)?.content_identity());
    assert_ne!(baseline, make(0.0, 0.51)?.content_identity());
    for version in [1_u16, 2] {
        let mut builder = ProgramWireBuilderV1::new();
        builder
            .source(1, Srgb8::new([128; 3]))
            .fixed_target(2, 1)
            .surface_input_port(6)
            .solid_paint(3, 2)
            .input_surface(7, 6)
            .source_over_occurrence(8, 3, 7, 64.0, 0.2, 1)
            .visible_separation(true, 10, 8, 0.0, 0.5)
            .output(17, 3);
        let mut bytes = builder
            .finish()
            .map_err(|error| format!("wire: {error:?}"))?;
        bytes[4..6].copy_from_slice(&version.to_le_bytes());
        assert!(matches!(
            compile_program_wire(&bytes),
            Err(ProgramRuntimeErrorV1::Wire)
        ));
    }
    Ok(())
}

#[test]
fn hard_conflict_has_no_outputs_and_report_only_never_vetoes() -> Result<(), String> {
    for hard in [true, false] {
        let owner = compile_program_wire(&wire(declaration(0.1, 0.2, hard), &[2])?)
            .map_err(|error| format!("compile: {error:?}"))?;
        let mut session = owner
            .instantiate(4)
            .map_err(|error| format!("instantiate: {error:?}"))?;
        let snapshot = session
            .update_observed(1, &[ProgramScenarioV1::new(9, vec![Srgb8::new([128; 3])])])
            .map_err(|error| format!("update: {error:?}"))?;
        if hard {
            assert_eq!(snapshot.state(), ProgramSnapshotStateV1::Unsatisfied);
            assert!(snapshot.outputs().is_empty());
            assert!(snapshot.optimality().is_none());
        } else {
            assert_eq!(snapshot.state(), ProgramSnapshotStateV1::Ready);
            assert_eq!(snapshot.optimality(), Some(ProgramOptimalityV1::Exact));
            let report = snapshot.assessment_report().ok_or("ready report")?;
            let cell = report.cells().first().ok_or("one report cell")?;
            assert!(!cell.hard());
            let ProgramConstraintAssessmentV1::VisibleSeparation {
                verdict,
                measurement,
            } = cell.assessment()
            else {
                return Err("typed separation report".into());
            };
            assert_eq!(verdict, ProgramAssessmentVerdictV1::Violation);
            assert_eq!(measurement.distance(), 0.0);
            assert_eq!(measurement.visible(), measurement.backdrop());
        }
    }
    Ok(())
}

#[test]
fn zero_separation_on_fixed_program_accepts_equal_and_rejects_different_backdrop()
-> Result<(), String> {
    let mut builder = ProgramWireBuilderV1::new();
    builder
        .source(1, Srgb8::new([128; 3]))
        .fixed_target(2, 1)
        .surface_input_port(6)
        .solid_paint(3, 2)
        .input_surface(7, 6)
        .source_over_occurrence(8, 3, 7, 64.0, 0.2, 1)
        .visible_separation(true, 10, 8, 0.0, 0.0)
        .output(17, 3);
    let owner = compile_program_wire(&wire(builder, &[])?)
        .map_err(|error| format!("fixed V3 compile: {error:?}"))?;
    let mut session = owner
        .instantiate(4)
        .map_err(|error| format!("instantiate: {error:?}"))?;
    for (revision, background, state) in [
        (1, 128, ProgramSnapshotStateV1::Ready),
        (2, 255, ProgramSnapshotStateV1::Unsatisfied),
        (3, 128, ProgramSnapshotStateV1::Ready),
    ] {
        let result = session
            .update_observed(
                revision,
                &[ProgramScenarioV1::new(9, vec![Srgb8::new([background; 3])])],
            )
            .map_err(|error| format!("update: {error:?}"))?;
        assert_eq!(result.state(), state);
        if state == ProgramSnapshotStateV1::Ready {
            assert_eq!(result.optimality(), Some(ProgramOptimalityV1::Exact));
            assert_eq!(result.outputs()[0].source(), Srgb8::new([128; 3]));
        } else {
            assert!(result.outputs().is_empty());
        }
    }
    Ok(())
}

#[test]
fn shared_gradient_relation_accepts_exact_reachable_pairs_and_rejects_an_isolated_tie() {
    use crate::program_diagnostics::ProgramDiagnosticV1;
    use crate::program_wire::ProgramDeclaredFieldV1;

    fn session(minimum: f64) -> crate::program_wire::ProgramSessionV1 {
        let mut b = ProgramWireBuilderV1::new();
        b.source(1, Srgb8::new([255; 3]))
            .fixed_target(2, 1)
            .solid_paint(3, 2)
            .opacity_input(4, 0.0)
            .opacity_paint(5, 3, 4)
            .surface_input_port(6)
            .input_surface(7, 6)
            .source_over_occurrence(8, 5, 7, 64.0, 0.2, 1)
            .surface_input_port(16)
            .input_surface(17, 16)
            .source_over_occurrence(18, 5, 17, 64.0, 0.2, 1)
            .output(20, 5);
        let constraint = b.constraint_section(true);
        push_u32(constraint, 21);
        constraint.push(KIND_VISIBLE_PAIR_SEPARATION);
        push_u32(constraint, 8);
        push_u32(constraint, 18);
        push_f64_bits(constraint, minimum);
        push_f64_bits(constraint, 2.0);
        let wire = b.finish_assignment(&[]).expect("no adaptive paints");
        compile_program_wire(&wire)
            .expect("pair of transparent occurrences")
            .instantiate(1)
            .expect("new session")
    }

    fn fields<'a>(coordinates: &'a [u32], colors: &'a [u8]) -> ProgramDeclaredFieldV1<'a> {
        ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
            &[0; 6],
            &[0, 1],
            coordinates,
            &[0, 2, 4],
            &[0.0, 1.0, 0.0, 1.0],
            colors,
        )
        .expect("two valid gradient descriptors")
    }

    let colors = [[48; 3], [112; 3], [80; 3], [144; 3]].concat();
    let mut p = session(0.08);
    assert_eq!(
        p.update_declared_field(1, fields(&[0, 1], &colors)),
        Err(ProgramRuntimeErrorV1::FieldCorrelationRequired)
    );
    let accepted = p
        .update_declared_field(1, fields(&[0, 0], &colors))
        .expect("common coordinate known");
    assert_eq!(accepted.state(), ProgramSnapshotStateV1::Ready);
    assert_eq!(accepted.field_assessments().len(), 2);
    for field in accepted.field_assessments() {
        assert_eq!(
            (field.coordinate_input_index(), field.case_offset()),
            (0, 0)
        );
        assert_eq!((field.witnesses().len(), field.region_count()), (65, 131));
    }
    let mismatched = ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
        &[0; 6],
        &[0, 1],
        &[0, 0],
        &[0, 3, 6],
        &[0.0, 0.25, 1.0, 0.0, 0.75, 1.0],
        &[0; 18],
    )
    .expect("different, individually valid stop grids");
    let proposal = p
        .prepare_declared_field(2, mismatched)
        .expect("one shared coordinate");
    let snapshot = proposal.snapshot();
    assert_eq!(snapshot.state(), ProgramSnapshotStateV1::Unsatisfied);
    assert_eq!(snapshot.field_assessments()[0].shared_regions().len(), 1);
    assert!(snapshot.field_assessments()[1].shared_regions().is_empty());
    drop(proposal);
    assert_eq!(
        p.update_declared_field(1, fields(&[0, 0], &colors))
            .expect("previous revision still exact"),
        accepted
    );
    let observed: Vec<_> = (48..=112)
        .map(|v| {
            ProgramScenarioV1::new(
                u32::from(v),
                vec![Srgb8::new([v; 3]), Srgb8::new([v + 32; 3])],
            )
        })
        .collect();
    let finite = p.update_observed(2, &observed).expect("all 65 exact pairs");
    assert_eq!(finite.outputs(), accepted.outputs());
    assert_eq!(finite.optimality(), accepted.optimality());

    let colors = [[63; 3], [64; 3], [64; 3], [63; 3]].concat();
    let mut p = session(0.001);
    let conflict = p
        .update_declared_field(1, fields(&[0, 0], &colors))
        .expect("all positions checked");
    assert_eq!(conflict.state(), ProgramSnapshotStateV1::Unsatisfied);
    let report = conflict
        .diagnostics()
        .expect("conflicting diagnostic")
        .witness()
        .expect("real rejected case");
    let mut found = false;
    for item in report.violations() {
        if let ProgramDiagnosticV1::HardConstraint {
            field_case: Some(case),
            ..
        } = item
        {
            found = true;
            assert_eq!(case.input_index(), 0);
            for field in conflict.field_assessments() {
                let witness = field.witnesses()[case.case_index()];
                assert_eq!(witness.coordinate(), (1, 2));
                assert_eq!(witness.nominal(), Srgb8::new([64; 3]));
            }
        }
    }
    assert!(found, "the violation must name the joint tie coordinate");
}
