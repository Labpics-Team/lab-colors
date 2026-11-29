use labcolors_core::Srgb8;
use labcolors_core::program_wire::{
    AuthoredColorGraph, AuthoredColorNode, AuthoredColorRelation, AuthoredColorRole,
    ProgramPixelGridV1, ProgramPixelInputV1, ProgramPixelV1, ProgramRuntimeErrorV1,
    ProgramSessionV1, ProgramSnapshotStateV1, compile_program_wire,
};

fn checker_program(adaptive: bool) -> Result<ProgramSessionV1, ProgramRuntimeErrorV1> {
    let node = |name: &str| AuthoredColorNode::Input {
        name: name.into(),
        reference: None,
    };
    let tint = |role, backdrop, opacity| AuthoredColorNode::Use {
        role,
        backdrop,
        opacity,
        tone: None,
        contrast: None,
    };
    let role = |name: &str, gray, fixed| AuthoredColorRole {
        name: name.into(),
        anchor: Srgb8::new([gray; 3]),
        fixed,
        neutral: true,
    };
    let graph = AuthoredColorGraph {
        roles: vec![role("ink", 128, !adaptive), role("clear", 44, true)],
        nodes: vec![
            node("left"),
            tint(0, 0, if adaptive { 0.5 } else { 0.0 }),
            node("right"),
            tint(1, 2, 0.0),
        ],
        relations: vec![AuthoredColorRelation::Separate {
            members: [1, 3],
            minimum: if adaptive { 0.7 } else { 0.5 },
            maximum: 2.0,
        }],
    };
    compile_program_wire(&graph.encode(&[1, 3], false)?.bytes)?.instantiate(1)
}

fn rgba(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().flat_map(|&v| [v, v, v, 255]).collect()
}

#[test]
fn coordinate_follows_the_physical_tuple_after_canonical_sort_and_repeated_pixels()
-> Result<(), ProgramRuntimeErrorV1> {
    let mut session = checker_program(false)?;
    let grid = ProgramPixelGridV1::new(-3, 17, 2, 2)?;
    let a = rgba(&[0, 255, 255, 0]);
    let b = rgba(&[255, 0, 0, 255]);
    let left = grid.rgba8(&a)?;
    let right = grid.rgba8(&b)?;
    let first = session
        .prepare_observed_pixels(1, &grid, &[left, right])?
        .commit();
    assert_eq!(first.state(), ProgramSnapshotStateV1::Ready);
    assert_eq!(first.observed_pixel_region(), Some(grid.region()));

    // The fifteen nonempty masks include repeated tuples and changes to the first representative.
    for mask in 1..16 {
        let values: Vec<_> = [255, 0, 0, 255]
            .into_iter()
            .enumerate()
            .map(|(i, v)| if mask & (1 << i) == 0 { v } else { 255 - v })
            .collect();
        let changed = rgba(&values);
        let frame = session.prepare_observed_pixels(2, &grid, &[left, grid.rgba8(&changed)?])?;
        assert_eq!(
            frame.snapshot().state(),
            ProgramSnapshotStateV1::Unsatisfied
        );
        let mut reported = Vec::new();
        for i in 0..frame
            .snapshot()
            .diagnostics()
            .expect("conflict has diagnostics")
            .witness()
            .expect("a fixed rejected tuple has a witness")
            .violations()
            .len()
        {
            let witness = frame
                .snapshot()
                .observed_pixel_witness(i)
                .expect("every failed visible pair has an observed place");
            let ordinal = ((witness.y - 17) * 2 + witness.x + 3) as usize;
            assert_ne!(mask & (1 << ordinal), 0);
            let gray = a[4 * ordinal];
            assert_eq!(gray, values[ordinal]);
            assert_eq!(
                ordinal,
                (0..4)
                    .find(|&at| a[at * 4] == gray && values[at] == gray)
                    .expect("the reported equal pair occurs in the supplied images")
            );
            reported.push(gray);
        }
        if mask == 8 {
            assert_eq!(
                frame.snapshot().observed_pixel_witness(0),
                Some(ProgramPixelV1 { x: -2, y: 18 })
            );
        }
        reported.sort_unstable();
        let mut expected: Vec<_> = (0..4)
            .filter(|&i| mask & (1 << i) != 0)
            .map(|i| a[4 * i])
            .collect();
        expected.sort_unstable();
        expected.dedup();
        assert_eq!(reported, expected);
        // Discarding the transaction makes revision 2 available to the next mask.
    }

    let restored = session
        .prepare_observed_pixels(2, &grid, &[left, right])?
        .commit();
    assert_eq!(restored.state(), ProgramSnapshotStateV1::Ready);
    let stale = session.update_unknown(3, 1)?;
    assert_eq!(stale.observed_pixel_region(), None);
    assert_eq!(first.observed_pixel_region(), Some(grid.region()));
    Ok(())
}

#[test]
fn registration_alpha_shape_and_bounds_are_admitted_before_the_session_changes()
-> Result<(), ProgramRuntimeErrorV1> {
    let mut session = checker_program(false)?;
    let grid = ProgramPixelGridV1::new(0, 0, 2, 2)?;
    let other = ProgramPixelGridV1::new(0, 0, 2, 2)?;
    let pixels = rgba(&[0; 4]);
    let plane = grid.rgba8(&pixels)?;
    assert!(matches!(
        session.prepare_observed_pixels(1, &grid, &[plane, other.rgba8(&pixels)?]),
        Err(ProgramRuntimeErrorV1::FieldCorrelationRequired)
    ));
    assert!(matches!(
        session.prepare_observed_pixels(1, &grid, &[plane]),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    assert!(grid.rgba8(&[0; 16]).is_err());
    assert!(grid.rgba8(&[255; 15]).is_err());
    assert!(ProgramPixelGridV1::new(0, 0, 65536, 65536).is_err());
    assert!(ProgramPixelGridV1::new(i32::MAX, 0, 2, 1).is_err());
    assert!(ProgramPixelGridV1::new(0, 0, 0, 1).is_err());
    let solid = ProgramPixelInputV1::solid(Srgb8::new([255; 3]));
    let frame = session
        .prepare_observed_pixels(1, &grid, &[plane, solid])?
        .commit();
    assert_eq!(frame.state(), ProgramSnapshotStateV1::Ready);
    Ok(())
}

#[test]
fn actual_coincidences_admit_an_adapted_paint_impossible_across_all_marginal_pairs()
-> Result<(), ProgramRuntimeErrorV1> {
    let mut session = checker_program(true)?;
    let grid = ProgramPixelGridV1::new(0, 0, 2, 2)?;
    let left = rgba(&[0, 255, 255, 0]);
    let right = rgba(&[255, 0, 0, 255]);
    let frame = session
        .prepare_observed_pixels(1, &grid, &[grid.rgba8(&left)?, grid.rgba8(&right)?])?
        .commit();
    assert_eq!(frame.state(), ProgramSnapshotStateV1::Ready);
    let paint = frame
        .outputs()
        .iter()
        .find(|p| p.opacity() == 0.5)
        .expect("declared semi-transparent paint");
    let [gray, green, blue] = paint.source().bytes();
    assert_eq!([gray; 2], [green, blue]);
    assert_ne!(gray, 128);
    // On the gray axis ΔEOK is the cube root of linear relative luminance.
    let lightness = |v: u8| {
        let s = f64::from(v) / 255.0;
        (if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        })
        .cbrt()
    };
    for (back, peer) in [(0_u8, 255_u8), (255, 0)] {
        let visible = ((f64::from(gray) + f64::from(back)) / 2.0).round() as u8;
        assert!((lightness(visible) - lightness(peer)).abs() >= 0.7);
    }
    let marginal_left = rgba(&[0, 0, 255, 255]);
    let marginal_right = rgba(&[0, 255, 0, 255]);
    let crossed = session
        .prepare_observed_pixels(
            2,
            &grid,
            &[grid.rgba8(&marginal_left)?, grid.rgba8(&marginal_right)?],
        )?
        .commit();
    assert_eq!(crossed.state(), ProgramSnapshotStateV1::Unsatisfied);
    Ok(())
}
