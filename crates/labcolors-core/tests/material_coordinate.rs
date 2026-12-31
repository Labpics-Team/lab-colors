use labcolors_core::program_wire::{
    ProgramAssessmentVerdictV1, ProgramByteOpacityV1 as Byte, ProgramConstraintAssessmentV1,
    ProgramDiagnosticV1, ProgramMaterialValueV1 as Material, ProgramObservationV1,
    ProgramResolutionGoalV1 as Goal, ProgramRuntimeErrorV1 as Error,
    ProgramSnapshotStateV1 as State, compile_program_wire,
};

const ADAPTIVE: &[u8] = include_bytes!("fixtures/material-coordinate-adaptive.lcpw");
const FIXED: &[u8] = include_bytes!("fixtures/material-coordinate-fixed.lcpw");
const VARYING_OUTPUT: &[u8] = include_bytes!("fixtures/material-coordinate-varying-output.lcpw");

fn outline(context: &str) -> [u8; 3] {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../conformance/program-runtime-v1.json"))
            .expect("shared program samples must be JSON");
    serde_json::from_value(fixture["materialOutline"][context].clone())
        .unwrap_or_else(|error| panic!("missing or invalid outline for {context}: {error}"))
}

#[test]
fn native_material_renderer_compares_registered_bytes_once_per_immutable_input() -> Result<(), Error>
{
    use labcolors_core::program_wire::{
        RasterAction, RasterFieldRelation, RasterPreparation, select_material_rasters,
    };
    let mut session =
        compile_program_wire(&document(ADAPTIVE, &[(7, 2), (13, 1)]))?.instantiate(1)?;
    let field = session.update_observed_view(1, matte(&[18; 3]))?;
    let pigment = field.outputs()[0].source().bytes();
    for missing_coverage in [false, true] {
        let mut authored = Vec::new();
        let mut ordinary = Vec::new();
        let mut alternate = Vec::new();
        let (selected, slot) = select_material_rasters(
            session.raster_opacities(),
            true,
            0,
            |choice, _| {
                Ok::<_, Error>(RasterPreparation::Ready(
                    if choice.action() == RasterAction::TryInverse {
                        0
                    } else {
                        1
                    },
                ))
            },
            |key, byte, pixels| {
                pixels.clear();
                pixels.extend_from_slice(&[pigment[0], byte, pigment[2], 255]);
                match key {
                    None => authored.push(byte),
                    Some(0) => {
                        ordinary.push(byte);
                        if byte == 37 {
                            pixels[0] ^= 1;
                        }
                        if byte == 255 && missing_coverage {
                            pixels[3] = 0;
                        }
                    }
                    Some(1) => alternate.push(byte),
                    _ => unreachable!(),
                }
                Ok(Some((1, 1)))
            },
        )?;
        let all: Vec<_> = (u8::MIN..=u8::MAX).collect();
        let reads: Vec<_> = (0..=37).chain(all.iter().copied()).collect();
        assert_eq!(authored, reads);
        assert_eq!(ordinary, reads);
        assert_eq!(alternate, all);
        assert_eq!(slot, 1);
        assert_eq!(selected.action(), RasterAction::Restored);
        assert_eq!(
            selected.field_relation(true),
            RasterFieldRelation::NotDirtier
        );
    }
    Ok(())
}

#[test]
fn unchanged_ordinary_needs_no_proposals_and_a_restarted_comparison_owns_its_reference()
-> Result<(), Error> {
    use labcolors_core::program_wire::{RasterAction, RasterPreparation, select_material_rasters};
    for first_difference in [None, Some(0u8), Some(255)] {
        let mut preparations = 0;
        let mut reference_pass = 0;
        let mut draws = 0;
        let (choice, frame) = select_material_rasters(
            Default::default(),
            true,
            0,
            |_, slot| {
                preparations += 1;
                Ok::<_, Error>(RasterPreparation::Ready(slot))
            },
            |frame, byte, pixels| {
                draws += 1;
                if frame.is_none() && byte == 0 {
                    reference_pass += 1;
                }
                // The first pass differs once. The second pass sees one new
                // registered field matching ordinary at every byte.
                let changed =
                    frame.is_none() && reference_pass == 1 && first_difference == Some(byte);
                pixels.clear();
                pixels.extend_from_slice(&[u8::from(changed), 9, byte, 255]);
                Ok(Some((1, 1)))
            },
        )?;
        assert_eq!((choice.action(), frame), (RasterAction::Preserved, 0));
        assert_eq!(
            reference_pass,
            if first_difference.is_some() { 2 } else { 1 }
        );
        if first_difference.is_none() {
            assert_eq!((preparations, draws), (0, 512));
        }
    }
    let (choice, _) = select_material_rasters(
        Default::default(),
        false,
        (),
        |_, _| unreachable!(),
        |input, byte, pixels| {
            pixels.clear();
            pixels.extend_from_slice(&[
                1,
                2,
                3,
                if input.is_some() && byte == 255 {
                    126
                } else {
                    255
                },
            ]);
            Ok::<_, Error>(Some((1, 1)))
        },
    )?;
    assert_eq!(choice.action(), RasterAction::IncomparableBitmap);
    Ok(())
}
const FIELD: &[(u32, Material)] = &[
    (7, Material::Byte(Byte::Complement)),
    (13, Material::Byte(Byte::Direct)),
];

fn document(graph: &[u8], bindings: &[(u32, u32)]) -> Vec<u8> {
    let mut bytes = b"LCMF\x01\x00\x00\x00".to_vec();
    bytes.extend_from_slice(&(bindings.len() as u32).to_le_bytes());
    for &(port, direction) in bindings {
        bytes.extend_from_slice(&port.to_le_bytes());
        bytes.extend_from_slice(&direction.to_le_bytes());
    }
    bytes.extend_from_slice(graph);
    bytes
}

fn endpoint_document(graph: &[u8], bindings: &[(u32, f64, f64)]) -> Vec<u8> {
    let mut bytes = b"LCMF\x02\x00\x00\x00".to_vec();
    bytes.extend_from_slice(&(bindings.len() as u32).to_le_bytes());
    for (port, from, to) in bindings {
        bytes.extend_from_slice(&port.to_le_bytes());
        bytes.extend_from_slice(&from.to_le_bytes());
        bytes.extend_from_slice(&to.to_le_bytes());
    }
    bytes.extend_from_slice(graph);
    bytes
}

#[test]
fn opposite_material_paths_agree_at_reflected_bytes_and_preserve_exact_endpoints()
-> Result<(), Error> {
    assert_eq!(Byte::range(-0.0, 1.0), Some(Byte::Direct));
    assert_eq!(Byte::range(1.0, -0.0), Some(Byte::Complement));
    for invalid in [f64::NAN, f64::INFINITY, -0.01, 1.000001] {
        assert!(Byte::range(0.0, invalid).is_none() && Byte::range(invalid, 0.0).is_none());
    }
    for (low, high) in [
        (0.0, 0.5),
        (0.123, 0.731),
        (0.4, 0.4),
        (0.0, f64::from_bits(17)),
        (f64::from_bits(0.75f64.to_bits() - 1), 0.75),
        (0.0, 1.0),
    ] {
        let ascending = Byte::range(low, high).ok_or(Error::Update)?;
        let descending = Byte::range(high, low).ok_or(Error::Update)?;
        assert_eq!(ascending.opacity(0).to_bits(), low.to_bits());
        assert_eq!(ascending.opacity(255).to_bits(), high.to_bits());
        let mut previous = low;
        for k in 0..=255 {
            let value = ascending.opacity(k);
            assert!((previous..=high).contains(&value));
            assert_eq!(value.to_bits(), descending.opacity(255 - k).to_bits());
            previous = value;
        }
    }
    Ok(())
}

#[test]
fn canonical_endpoint_document_binds_the_same_path_to_renderer_and_assessor() -> Result<(), Error> {
    use labcolors_core::program_wire::{
        ProgramWireCheckErrorV1::Wire, check_program_wire, compile_color_program_with_byte_material,
    };
    let definition = |from, to| endpoint_document(ADAPTIVE, &[(7, 1.0, 0.0), (13, from, to)]);
    let path = Byte::range(0.125, 0.625).ok_or(Error::Update)?;
    let owner =
        compile_color_program_with_byte_material(ADAPTIVE, &[(7, Byte::Complement), (13, path)])?;
    let identity = owner.content_identity();
    assert_eq!(check_program_wire(&definition(0.125, 0.625)), Ok(identity));
    for (from, to) in [(0.625, 0.125), (0.0, 0.625), (0.125, 1.0)] {
        assert!(check_program_wire(&definition(from, to)).is_ok_and(|actual| actual != identity));
    }
    let legacy = compile_color_program_with_byte_material(
        ADAPTIVE,
        &[
            (7, Byte::Complement),
            (13, Byte::range(0.0, 1.0).ok_or(Error::Update)?),
        ],
    )?;
    assert_eq!(
        check_program_wire(&document(ADAPTIVE, &[(7, 2), (13, 1)])),
        Ok(legacy.content_identity())
    );
    for (from, to, offset) in [
        (0.0, 1.0, 12),
        (-0.0, 0.25, 36),
        (f64::NAN, 0.25, 36),
        (0.25, 1.01, 44),
    ] {
        assert_eq!(
            check_program_wire(&definition(from, to)),
            Err(Wire {
                section: "material-field-bindings",
                offset
            })
        );
    }
    let mut session = owner.instantiate(1)?;
    let update = session.prepare_observed_view(1, matte(&[18; 3]))?;
    let paints = update
        .raster_paints()?
        .expect("whole material domain has a ready pigment");
    for k in 0..=255 {
        assert_eq!(paints.opacity(7, k), Some(f64::from(255 - k) / 255.0));
        assert_eq!(
            paints.opacity(13, k),
            Some(0.125 + 0.5 * (f64::from(k) / 255.0))
        );
    }
    let report = update.snapshot().assessment_report().ok_or(Error::Update)?;
    assert_eq!(report.content_identity(), identity);
    assert_eq!(report.cells().len(), 256);
    Ok(())
}

#[test]
fn document_binds_all_point_entry_points_and_rejected_updates_keep_the_accepted_revision()
-> Result<(), Error> {
    use labcolors_core::program_wire::{check_program_wire, compile_color_program_owned};
    let doc = document(ADAPTIVE, &[(7, 2), (13, 1)]);
    let owner = compile_program_wire(&doc)?;
    assert!(!owner.supports_byte_material_field(&[7, 13]));
    assert_eq!(
        check_program_wire(&doc).expect("check the complete material document"),
        owner.content_identity()
    );
    assert_ne!(
        check_program_wire(ADAPTIVE).expect("check the unbound graph"),
        owner.content_identity()
    );
    let reversed = compile_program_wire(&document(ADAPTIVE, &[(7, 1), (13, 2)]))?;
    let reversed_id = reversed.content_identity();
    assert_ne!(reversed_id, owner.content_identity());
    let mut session = compile_color_program_owned(doc)?.instantiate(1)?;
    let rgb = [18; 3];
    let current = session.update_observed_view(1, matte(&rgb))?;
    assert_eq!(current.outputs()[0].source().bytes(), outline("dark"));
    let report = current
        .assessment_report()
        .expect("ready field carries its assessments");
    assert_eq!(report.cells().len(), 256);
    assert_eq!(report.content_identity(), owner.content_identity());
    let reversed_frame = reversed
        .instantiate(1)?
        .update_observed_view(1, matte(&rgb))?;
    assert_eq!(
        reversed_frame
            .assessment_report()
            .expect("reversed field is ready")
            .content_identity(),
        reversed_id
    );
    let update = session.prepare_observed_view(2, matte(&[32, 32, 34]))?;
    assert_eq!(
        update.snapshot().outputs()[0].source().bytes(),
        outline("slate")
    );
    assert!(
        !update
            .commit_with(|_| Ok::<_, ()>(false))
            .expect("host returned rejection")
    );
    assert!(matches!(
        session.prepare_observed_view_with_opacities(2, matte(&rgb), &[(7, 1.0), (13, 0.0)]),
        Err(Error::Update)
    ));
    assert!(matches!(
        session.prepare_byte_material_field(2, matte(&rgb), FIELD, Goal::Quality),
        Err(Error::UnsupportedMaterialField)
    ));
    let field = labcolors_core::program_wire::ProgramDeclaredFieldV1::from_rgb8(
        &rgb,
        0,
        labcolors_core::Srgb8::new(rgb),
        labcolors_core::Srgb8::new(rgb),
    )
    .expect("one input surface and one varying slot");
    let proposal = session.prepare_declared_field(2, field)?;
    assert_eq!(proposal.snapshot().outputs(), current.outputs());
    assert_eq!(proposal.snapshot().material_byte_at(255), Some(255));
    drop(proposal);
    assert_eq!(
        session.update_observed_view(1, matte(&rgb))?.outputs(),
        current.outputs()
    );
    let changed = session.update_observed_view(2, matte(&[32, 32, 34]))?;
    assert_eq!(changed.outputs()[0].source().bytes(), outline("slate"));
    Ok(())
}

#[test]
fn document_admits_remaining_scalars_and_distinguishes_invalid_bindings() -> Result<(), Error> {
    use labcolors_core::program_wire::{ProgramWireCheckErrorV1::Wire, check_program_wire};
    let rgb = [18; 3];
    let mut session = compile_program_wire(&document(ADAPTIVE, &[(13, 2)]))?.instantiate(1)?;
    let mut points = compile_program_wire(ADAPTIVE)?.instantiate(2)?;
    for (revision, alpha) in [(1, 0.3), (2, 0.5), (3, 1.0)] {
        let bound = session
            .prepare_observed_view_with_opacities(revision, matte(&rgb), &[(7, alpha)])?
            .commit();
        let explicit = points
            .prepare_byte_material_field(
                revision,
                matte(&rgb),
                &[
                    (7, Material::Constant(alpha)),
                    (13, Material::Byte(Byte::Complement)),
                ],
                Goal::Quality,
            )?
            .commit();
        assert_eq!(bound.outputs(), explicit.outputs());
    }
    let doc = document(ADAPTIVE, &[(7, 2)]);
    let mut unknown_version = doc.clone();
    unknown_version[4] = 3;
    assert!(matches!(
        compile_program_wire(&unknown_version),
        Err(Error::MaterialFieldVersion)
    ));
    for bindings in [&[][..], &[(7, 0)], &[(7, 1), (7, 1)], &[(13, 1), (7, 2)]] {
        assert!(matches!(
            compile_program_wire(&document(ADAPTIVE, bindings)),
            Err(Error::MaterialFieldBindings)
        ));
    }
    assert_eq!(
        check_program_wire(&document(ADAPTIVE, &[(7, 1), (13, 3)])),
        Err(Wire {
            section: "material-field-bindings",
            offset: 24
        })
    );
    assert_eq!(
        check_program_wire(&document(b"not a V3 graph", &[(7, 1)])),
        Err(Wire {
            section: "header",
            offset: 20
        })
    );
    assert!(matches!(
        compile_program_wire(&document(ADAPTIVE, &[(999, 1)])),
        Err(Error::MaterialFieldPort)
    ));
    assert!(matches!(
        compile_program_wire(&doc[..15]),
        Err(Error::MaterialFieldBindings)
    ));
    assert!(matches!(
        compile_program_wire(&document(VARYING_OUTPUT, &[(13, 1)])),
        Err(Error::UnsupportedMaterialField)
    ));
    Ok(())
}

fn matte(rgb: &[u8; 3]) -> ProgramObservationV1<'_> {
    ProgramObservationV1::from_rgb8(&[1], rgb, 1).expect("one matte sample")
}

#[test]
fn changed_anchors_keep_the_complete_material_document() -> Result<(), Error> {
    use labcolors_core::Srgb8;
    use labcolors_core::program_wire::{compile_color_program, compile_color_program_owned};
    let doc = document(FIXED, &[(7, 2), (13, 1)]);
    let stroke = 16;
    for owner in [
        compile_color_program(&doc)?,
        compile_color_program_owned(doc)?,
    ] {
        let mut original = owner.instantiate(1)?;
        let background = [18; 3];
        let first = original.update_observed_view(1, matte(&background))?;
        assert_eq!(first.state(), State::Unsatisfied);
        let mut changed = original
            .with_anchors(&[(stroke, Srgb8::new([8; 3]))])?
            .expect("the stroke anchor changed");
        let ready = changed.update_observed_view(1, matte(&background))?;
        assert_eq!(ready.state(), State::Ready);
        assert_eq!(ready.outputs()[0].source().bytes(), [8; 3]);
        assert_eq!(
            ready
                .assessment_report()
                .expect("the accepted material has row assessments")
                .cells()
                .len(),
            256
        );
        assert!(
            changed
                .with_anchors(&[(stroke, Srgb8::new([8; 3]))])?
                .is_none()
        );
        let mut rejected = changed
            .with_anchors(&[(stroke, Srgb8::new([141, 187, 206]))])?
            .expect("the stroke anchor changed again");
        assert_eq!(
            rejected
                .update_observed_view(1, matte(&background))?
                .state(),
            State::Unsatisfied
        );
        assert_eq!(
            changed
                .update_observed_view(2, matte(&background))?
                .outputs(),
            ready.outputs()
        );
        assert_eq!(
            original
                .update_observed_view(1, matte(&background))?
                .state(),
            State::Unsatisfied
        );
    }
    Ok(())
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
    assert_eq!(stable.outputs()[0].source().bytes(), outline("dark"));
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
        outline("slate")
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
    let background = [18; 3];
    let field = field_session
        .prepare_byte_material_field(1, matte(&background), FIELD, Goal::Quality)?
        .commit();
    let full = check_scalar_failures(&field, |byte| {
        [
            (7, f64::from(255 - byte) / 255.0),
            (13, f64::from(byte) / 255.0),
        ]
    })?;
    // Exhaustive emission check in authoring-material-field.test.mjs.
    assert_eq!(full, (56..=184).collect::<Vec<_>>());
    let bounded = compile_program_wire(&endpoint_document(
        FIXED,
        &[(7, 0.95, 0.15), (13, 0.05, 0.75)],
    ))?
    .instantiate(1)?
    .update_observed_view(1, matte(&background))?;
    let failures = check_scalar_failures(&bounded, |byte| {
        [
            (
                7,
                match byte {
                    0 => 0.95,
                    255 => 0.15,
                    _ => 0.15 + (0.95 - 0.15) * (f64::from(255 - byte) / 255.0),
                },
            ),
            (
                13,
                match byte {
                    0 => 0.05,
                    255 => 0.75,
                    _ => 0.05 + (0.75 - 0.05) * (f64::from(byte) / 255.0),
                },
            ),
        ]
    })?;
    assert!((1..256).contains(&failures.len()));
    assert_ne!(failures, full);
    Ok(())
}

fn check_scalar_failures(
    field: &labcolors_core::program_wire::ProgramSnapshotV1,
    opacities: impl Fn(u8) -> [(u32, f64); 2],
) -> Result<Vec<u8>, Error> {
    let mut scalar_session = compile_program_wire(FIXED)?.instantiate(2)?;
    let background = [18; 3];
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
        let alphas = opacities(byte);
        let scalar = scalar_session
            .prepare_observed_view_with_opacities(u64::from(byte) + 1, matte(&background), &alphas)?
            .commit();
        assert_eq!(
            failed[usize::from(byte)],
            scalar.state() == State::Unsatisfied,
            "byte {byte}"
        );
    }
    Ok((0..=u8::MAX).filter(|&k| failed[usize::from(k)]).collect())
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
    let doc = endpoint_document(VARYING_OUTPUT, &[(7, 1.0, 0.0), (13, 0.5, 0.5)]);
    let mut bound = compile_program_wire(&doc)?.instantiate(2)?;
    let scalar = session
        .prepare_observed_view_with_opacities(1, matte(&[18; 3]), &[(7, 1.0), (13, 0.5)])?
        .commit();
    let fixed = bound.update_observed_view(1, matte(&[18; 3]))?;
    let scalar_output = scalar
        .outputs()
        .iter()
        .find(|output| output.opacity() == 0.5)
        .expect("the exported material uses port 13");
    assert_eq!(
        fixed
            .outputs()
            .iter()
            .find(|output| output.slot() == scalar_output.slot()),
        Some(scalar_output)
    );
    Ok(())
}
