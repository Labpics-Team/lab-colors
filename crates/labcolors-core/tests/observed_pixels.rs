use labcolors_core::Srgb8;
use labcolors_core::program_wire::{
    AuthoredColorGraph, AuthoredColorNode, AuthoredColorRelation, AuthoredColorRole,
    ProgramPixelGridV1, ProgramPixelInputV1, ProgramPixelV1, ProgramRuntimeErrorV1,
    ProgramScenarioV1, ProgramSessionV1, ProgramSnapshotStateV1, compile_program_wire,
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

#[test]
fn revision_identifies_all_observed_pixels_and_their_domain() -> Result<(), ProgramRuntimeErrorV1> {
    let mut session = checker_program(false)?;
    let grid = ProgramPixelGridV1::new(-2, 5, 4, 1)?;
    let moved = ProgramPixelGridV1::new(70, 80, 4, 1)?;
    let reshaped = ProgramPixelGridV1::new(-2, 5, 2, 2)?;
    let raw = rgba(&[0, 255, 0, 255]).repeat(2);
    // The first ordinals of both distinct tuples, including their colors, are unchanged.
    let rearranged = rgba(&[0, 255, 255, 0]).repeat(2);
    let raw_update =
        |session: &mut ProgramSessionV1, revision, grid: &ProgramPixelGridV1, bytes: &[u8]| {
            session
                .prepare_packed_observed_pixels(revision, grid, &[0; 6], &[0, 1], bytes)
                .map(|proposal| proposal.commit())
        };
    let first = raw_update(&mut session, 1, &grid, &raw)?;
    assert_eq!(first.state(), ProgramSnapshotStateV1::Unsatisfied);
    assert_eq!(raw_update(&mut session, 1, &grid, &raw)?, first);
    for (domain, bytes) in [(&moved, &raw), (&reshaped, &raw), (&grid, &rearranged)] {
        assert!(matches!(
            raw_update(&mut session, 1, domain, bytes),
            Err(ProgramRuntimeErrorV1::Update)
        ));
    }
    let plain = [
        ProgramScenarioV1::new(1, vec![Srgb8::new([0; 3]); 2]),
        ProgramScenarioV1::new(2, vec![Srgb8::new([255; 3]); 2]),
    ];
    assert!(matches!(
        session.update_observed(1, &plain),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    assert!(matches!(
        session.update_unknown(1, 12),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    let relocated = raw_update(&mut session, 2, &moved, &rearranged)?;
    assert_eq!(
        relocated.observed_pixel_witness(0),
        Some(ProgramPixelV1 { x: 70, y: 80 })
    );
    assert_eq!(
        first.observed_pixel_witness(0),
        Some(ProgramPixelV1 { x: -2, y: 5 })
    );
    assert_eq!(
        session.update_observed(3, &plain)?.observed_pixel_region(),
        None
    );
    assert!(matches!(
        raw_update(&mut session, 3, &grid, &raw),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    assert_eq!(session.update_unknown(4, 12)?.observed_pixel_region(), None);
    assert!(matches!(
        raw_update(&mut session, 4, &grid, &raw),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    Ok(())
}

#[test]
fn immutable_capture_advances_with_shared_measurements_only_on_commit()
-> Result<(), ProgramRuntimeErrorV1> {
    let mut session = checker_program(true)?;
    let grid = std::sync::Arc::new(ProgramPixelGridV1::new(0, 0, 2, 1)?);
    let a = grid.own_rgba8(rgba(&[0, 255]))?;
    let b = grid.own_rgba8(rgba(&[255, 0]))?;
    let inputs = [a.input(), b.input()];
    let first = session
        .prepare_observed_pixels(10, &grid, &inputs)?
        .commit();
    let report = first.assessment_report().expect("valid adaptive pair");
    assert_eq!(report.revision(), 10);
    let also_grid = std::sync::Arc::new(ProgramPixelGridV1::new(0, 0, 2, 1)?);
    let also_a = also_grid.own_rgba8(rgba(&[0, 255]))?;
    let also_b = also_grid.own_rgba8(rgba(&[255, 0]))?;
    assert!(matches!(
        session.prepare_observed_pixels(10, &also_grid, &[also_a.input(), also_b.input()]),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    let provisional = session.prepare_observed_pixels(12, &grid, &inputs)?;
    let next = provisional
        .snapshot()
        .assessment_report()
        .expect("same physical capture");
    assert_eq!(next.revision(), 12);
    assert!(std::ptr::eq(next.cells(), report.cells()));
    assert_eq!(provisional.commit_with(|_| Ok::<_, ()>(false)), Ok(false));
    assert!(matches!(
        session.update_unknown(10, 12),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    for revision in 11..=14 {
        let current = session
            .prepare_observed_pixels(revision, &grid, &inputs)?
            .commit();
        let next = current.assessment_report().expect("same physical capture");
        assert_eq!((current.revision(), next.revision()), (revision, revision));
        assert!(std::ptr::eq(next.cells(), report.cells()));
        assert!(std::ptr::eq(
            next.scenario_provenance(),
            report.scenario_provenance()
        ));
    }
    assert_eq!(report.revision(), 10);
    let stale = session.update_unknown(15, 4)?;
    assert_eq!(stale.state(), ProgramSnapshotStateV1::Stale);
    assert_eq!(stale.observed_pixel_region(), None);
    assert_eq!(
        session
            .prepare_observed_pixels(16, &grid, &inputs)?
            .commit()
            .state(),
        ProgramSnapshotStateV1::Ready
    );
    Ok(())
}

#[test]
fn removing_a_limiting_pixel_reopens_the_adaptive_choice() -> Result<(), ProgramRuntimeErrorV1> {
    let grid = std::sync::Arc::new(ProgramPixelGridV1::new(-3, 18, 2, 1)?);
    let first = grid.own_rgba8(rgba(&[0, 255]))?;
    let peer = grid.own_rgba8(rgba(&[255, 0]))?;
    let mut session = checker_program(true)?;
    let old = session
        .prepare_observed_pixels(1, &grid, &[first.input(), peer.input()])?
        .commit();
    let changed = first.patch_rgba8(-3, 18, 1, 1, &rgba(&[255]))?;
    let changed_peer = peer.patch_rgba8(-3, 18, 1, 1, &rgba(&[0]))?;
    let latest = session
        .prepare_observed_pixels(2, &grid, &[changed.input(), changed_peer.input()])?
        .commit();
    let gray = |snapshot: &labcolors_core::program_wire::ProgramSnapshotV1| {
        snapshot
            .outputs()
            .iter()
            .find(|p| p.opacity() == 0.5)
            .expect("fade")
            .source()
            .bytes()[0]
    };
    assert_eq!(gray(&old), 84);
    assert_ne!(gray(&latest), gray(&old));
    let mut fresh = checker_program(true)?;
    let oracle = fresh
        .prepare_observed_pixels(
            2,
            &grid,
            &[grid.rgba8(&rgba(&[255, 255]))?, grid.rgba8(&rgba(&[0, 0]))?],
        )?
        .commit();
    assert_eq!(latest, oracle);
    assert_eq!(
        session
            .prepare_observed_pixels(3, &grid, &[first.input(), peer.input()])?
            .commit()
            .outputs(),
        old.outputs()
    );
    for (x, y, width, height, bytes) in [
        (-4, 18, 1, 1, rgba(&[0])),
        (-3, 19, 1, 1, rgba(&[0])),
        (-3, 18, 0, 1, vec![]),
        (-2, 18, 2, 1, rgba(&[0, 0])),
        (-3, 18, 1, 1, vec![0; 4]),
        (-3, 18, 1, 1, vec![255; 3]),
    ] {
        assert!(matches!(
            first.patch_rgba8(x, y, width, height, &bytes),
            Err(ProgramRuntimeErrorV1::Update)
        ));
    }
    Ok(())
}

#[test]
fn patched_coincidences_and_first_witnesses_match_full_images() -> Result<(), ProgramRuntimeErrorV1>
{
    // Non-page-aligned rows, repeated tuples across pages, two interleaving edit histories.
    let (w, h) = (263usize, 7usize);
    let grid = std::sync::Arc::new(ProgramPixelGridV1::new(-89, 7, w as u32, h as u32)?);
    let mut left: Vec<_> = (0..w * h)
        .map(|i| [0, 12, 25, 40][(i / 9 + i % 7) % 4])
        .collect();
    let mut right: Vec<_> = (0..w * h)
        .map(|i| [214, 228, 241, 255][(i / 5 + i % 11) % 4])
        .collect();
    let mut a = grid.own_rgba8(rgba(&left))?;
    let mut b = grid.own_rgba8(rgba(&right))?;
    let mut session = checker_program(false)?;
    let mut oracle = checker_program(false)?;
    for iteration in 0usize..60 {
        assert_eq!(a.copy_rgba8()?, rgba(&left));
        assert_eq!(b.copy_rgba8()?, rgba(&right));
        let rev = iteration as u64 + 1;
        let frame = session
            .prepare_observed_pixels(rev, &grid, &[a.input(), b.input()])?
            .commit();
        let fresh = oracle
            .prepare_observed_pixels(
                rev,
                &grid,
                &[grid.rgba8(&rgba(&left))?, grid.rgba8(&rgba(&right))?],
            )?
            .commit();
        assert_eq!(frame, fresh, "patch {iteration}");
        if let Some(witness) = frame.diagnostics().and_then(|d| d.witness()) {
            for i in 0..witness.violations().len() {
                assert_eq!(
                    frame.observed_pixel_witness(i),
                    fresh.observed_pixel_witness(i)
                );
            }
        }
        let width = 1 + iteration * 17 % 201;
        let height = 1 + iteration * 3 % h;
        let x = iteration * 19 % (w - width + 1);
        let y = iteration * 7 % (h - height + 1);
        let mut bytes = Vec::new();
        let source = if iteration % 3 == 0 {
            &mut left
        } else {
            &mut right
        };
        for row in y..y + height {
            for col in x..x + width {
                let pixel = row * w + col;
                let value = ((pixel * 41 + iteration * 67) % 256) as u8;
                source[pixel] = value;
                bytes.extend([value, value, value, 255]);
            }
        }
        let plane = if iteration % 3 == 0 { &mut a } else { &mut b };
        *plane = plane.patch_rgba8(
            x as i32 - 89,
            y as i32 + 7,
            width as u32,
            height as u32,
            &bytes,
        )?;
    }
    Ok(())
}
