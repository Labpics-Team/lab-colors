use labcolors_core::program_wire::{
    ProgramAssessmentVerdictV1, ProgramByteOpacityV1 as Byte, ProgramConstraintAssessmentV1,
    ProgramDiagnosticV1, ProgramMaterialValueV1 as Material, ProgramObservationV1,
    ProgramResolutionGoalV1 as Goal, ProgramRuntimeErrorV1 as Error,
    ProgramSnapshotStateV1 as State, compile_program_wire,
};

const ADAPTIVE: &[u8] = include_bytes!("fixtures/material-coordinate-adaptive.lcpw");
const FIXED: &[u8] = include_bytes!("fixtures/material-coordinate-fixed.lcpw");
const VARYING_OUTPUT: &[u8] = include_bytes!("fixtures/material-coordinate-varying-output.lcpw");
const FIELD: &[(u32, Material)] = &[
    (7, Material::Byte(Byte::Complement)),
    (13, Material::Byte(Byte::Direct)),
];

fn matte(rgb: &[u8; 3]) -> ProgramObservationV1<'_> {
    ProgramObservationV1::from_rgb8(&[1], rgb, 1).expect("one matte sample")
}

#[test]
fn one_pigment_passes_every_byte_and_replay_distinguishes_ports() -> Result<(), Error> {
    let owner = compile_program_wire(ADAPTIVE)?;
    assert!(owner.supports_byte_material_field(&[7, 13]));
    let mut session = owner.instantiate(1)?;
    let point = [(7, 1.0), (13, 0.0)];
    let background = [18; 3];
    let scalar = session
        .prepare_observed_view_with_opacities(1, matte(&background), &point)?
        .commit();
    assert_eq!(scalar.outputs()[0].source().bytes(), [141, 187, 206]);
    assert!(
        session
            .prepare_byte_material_field(1, matte(&background), FIELD, Goal::Quality)
            .is_err()
    );
    let stable = session
        .prepare_byte_material_field(2, matte(&background), FIELD, Goal::Quality)?
        .commit();
    assert_eq!(stable.outputs()[0].source().bytes(), [121, 166, 185]);
    let cells = stable.assessment_report().expect("verified field").cells();
    assert_eq!(cells.len(), 256);
    for (byte, cell) in cells.iter().enumerate() {
        assert_eq!(cell.case_index(), byte);
        assert!(matches!(
            cell.assessment(),
            ProgramConstraintAssessmentV1::VisibleSeparation {
                verdict: ProgramAssessmentVerdictV1::Pass,
                ..
            }
        ));
    }
    let replay = session
        .prepare_byte_material_field(2, matte(&background), FIELD, Goal::Quality)?
        .commit();
    assert_eq!(replay.outputs(), stable.outputs());
    let swapped = [
        (7, Material::Byte(Byte::Direct)),
        (13, Material::Byte(Byte::Complement)),
    ];
    assert!(
        session
            .prepare_byte_material_field(2, matte(&background), &swapped, Goal::Quality)
            .is_err()
    );
    let changed =
        session.prepare_byte_material_field(3, matte(&[32, 32, 34]), FIELD, Goal::Quality)?;
    assert_eq!(
        changed.snapshot().outputs()[0].source().bytes(),
        [124, 170, 189]
    );
    drop(changed);
    assert_eq!(
        session
            .prepare_observed_view_with_opacities(3, matte(&background), &point)?
            .commit()
            .outputs(),
        scalar.outputs()
    );
    assert_eq!(
        session
            .prepare_byte_material_field(4, matte(&background), FIELD, Goal::Quality)?
            .commit()
            .outputs(),
        stable.outputs()
    );
    session.update_unknown(5, 1)?;
    assert!(
        session
            .prepare_byte_material_field(4, matte(&background), FIELD, Goal::Quality)
            .is_err()
    );
    Ok(())
}

#[test]
fn each_fixed_failure_matches_the_corresponding_scalar_composition() -> Result<(), Error> {
    let mut field_session = compile_program_wire(FIXED)?.instantiate(1)?;
    let mut scalar_session = compile_program_wire(FIXED)?.instantiate(2)?;
    let background = [18; 3];
    let field = field_session
        .prepare_byte_material_field(1, matte(&background), FIELD, Goal::Quality)?
        .commit();
    assert_eq!(field.state(), State::Unsatisfied);
    let violations = field
        .diagnostics()
        .expect("fixed conflict")
        .witness()
        .expect("fixed source tuple")
        .violations();
    let mut failed = [false; 256];
    for diagnostic in violations {
        let ProgramDiagnosticV1::HardConstraint { case_index, .. } = *diagnostic else {
            panic!("unexpected diagnostic {diagnostic:?}")
        };
        failed[case_index] = true;
    }
    for byte in 0..=u8::MAX {
        let alphas = [
            (7, f64::from(255 - byte) / 255.0),
            (13, f64::from(byte) / 255.0),
        ];
        let scalar = scalar_session
            .prepare_observed_view_with_opacities(u64::from(byte) + 1, matte(&background), &alphas)?
            .commit();
        assert_eq!(
            failed[usize::from(byte)],
            scalar.state() == State::Unsatisfied,
            "byte {byte}"
        );
    }
    assert_eq!(failed.iter().filter(|flag| **flag).count(), 154);
    Ok(())
}

#[test]
fn scalar_hidden_at_the_first_byte_remains_in_component_reuse_support() -> Result<(), Error> {
    let mut warm = compile_program_wire(ADAPTIVE)?.instantiate(1)?;
    let matte_rgb = [18; 3];
    for (revision, alpha) in [(1, 1.0), (2, 0.5), (3, 0.3), (4, 1.0)] {
        // At byte zero the top paint is opaque and completely hides this input.
        let ports = [
            (7, Material::Constant(alpha)),
            (13, Material::Byte(Byte::Complement)),
        ];
        let frame = warm
            .prepare_byte_material_field(revision, matte(&matte_rgb), &ports, Goal::Quality)?
            .commit();
        let mut fresh = compile_program_wire(ADAPTIVE)?.instantiate(2)?;
        let reference = fresh
            .prepare_byte_material_field(1, matte(&matte_rgb), &ports, Goal::Quality)?
            .commit();
        assert_eq!(frame.state(), State::Ready);
        assert_eq!(frame.outputs(), reference.outputs());
        assert_eq!(
            frame.outputs()[0].source().bytes() == [141, 187, 206],
            alpha == 1.0
        );
    }
    Ok(())
}

#[test]
fn graph_cannot_expose_a_coordinate_port_as_one_scalar_output() -> Result<(), Error> {
    let owner = compile_program_wire(VARYING_OUTPUT)?;
    assert!(!owner.supports_byte_material_field(&[7, 13]));
    assert!(!owner.supports_byte_material_field(&[]));
    assert!(!owner.supports_byte_material_field(&[13, 7]));
    assert!(!owner.supports_byte_material_field(&[100]));
    let mut session = owner.instantiate(1)?;
    assert!(matches!(
        session.prepare_byte_material_field(1, matte(&[18; 3]), FIELD, Goal::Quality),
        Err(Error::UnsupportedMaterialField)
    ));
    Ok(())
}
