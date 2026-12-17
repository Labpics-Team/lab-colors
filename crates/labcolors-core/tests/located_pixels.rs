use labcolors_core::Srgb8;
use labcolors_core::program_wire::*;
use labcolors_core::wcag22::Wcag22CriterionV1;
use std::sync::Arc;

fn role(name: &str, gray: u8, fixed: bool) -> AuthoredColorRole {
    AuthoredColorRole {
        name: name.to_owned(),
        anchor: Srgb8::new([gray; 3]),
        fixed,
        neutral: true,
    }
}
fn use_on(role: usize, backdrop: usize, opacity: f64) -> AuthoredColorNode {
    AuthoredColorNode::Use {
        role,
        backdrop,
        opacity,
        contrast: None,
        tone: None,
    }
}

#[test]
fn registered_film_reads_the_text_site_and_keeps_its_pigment() -> Result<(), ProgramRuntimeErrorV1>
{
    let graph = AuthoredColorGraph {
        roles: vec![role("film", 255, true), role("ink", 0, true)],
        nodes: vec![
            AuthoredColorNode::Input {
                name: "paper".into(),
                reference: None,
            },
            use_on(0, 0, 1.),
            AuthoredColorNode::Use {
                role: 1,
                backdrop: 1,
                opacity: 1.,
                contrast: Some(Wcag22CriterionV1::Sc143TextDefault),
                tone: None,
            },
        ],
        relations: vec![],
    };
    let mut options = AuthoredColorOptions::default();
    options.opacity_ports.insert(1, 0);
    let encoded = graph.encode_with_options(&[2], false, &options)?;
    let ink = encoded
        .occurrences
        .iter()
        .find(|v| v.0 == 2)
        .expect("encoded ink")
        .1;
    let film = encoded
        .occurrences
        .iter()
        .find(|v| v.0 == 1)
        .expect("encoded film")
        .1;
    let port = encoded.opacity_ports[0].1;
    let mut runtime = compile_color_program(&encoded.composition.bytes)?.instantiate(1)?;
    let grid = Arc::new(ProgramPixelGridV1::new(-2, 9, 3, 1)?);
    let paper = grid.own_rgba8(vec![0, 0, 0, 255, 200, 200, 200, 255, 0, 0, 0, 255])?;
    let coverage = grid.own_alpha8(vec![192, 32, 0])?;
    let label = grid.mask(&[255, 1, 0])?;
    let layer = grid.rectangle(-2, 9, 3, 1)?;
    let moved = grid.rectangle(0, 9, 1, 1)?;
    let bind = |material: &ProgramPixelCoverageV1,
                placed: &[(u32, &ProgramPixelAreaV1)]|
     -> Result<_, ProgramRuntimeErrorV1> {
        let mut bindings = ProgramPixelBindingsV1::new(grid.clone(), &[0; 3])?;
        bindings.bind(0, &paper)?;
        bindings.bind_opacity(port, material)?;
        for &(id, area) in placed {
            bindings.bind_area(id, area)?;
        }
        Ok(bindings)
    };
    let sites = [(film, &layer), (ink, &label)];
    let original = bind(&coverage, &sites)?;
    let frame = original.prepare(&mut runtime, 1)?.commit();
    assert_eq!(frame.state(), ProgramSnapshotStateV1::Ready);
    assert_eq!(frame.located_pixel_region(), Some(grid.region()));
    let crossed = coverage.patch_alpha8(-2, 9, 2, 1, &[32, 192])?;
    let bad = bind(&crossed, &sites)?;
    let update = bad.prepare(&mut runtime, 2)?;
    assert_eq!(
        update.snapshot().state(),
        ProgramSnapshotStateV1::Unsatisfied
    );
    assert_eq!(
        update.snapshot().placed_pixel_witness(0, ink),
        Some(ProgramPixelV1 { x: -2, y: 9 })
    );
    drop(update);
    assert_eq!(
        original.prepare(&mut runtime, 1)?.commit().state(),
        ProgramSnapshotStateV1::Ready
    );
    let outside = coverage.patch_alpha8(0, 9, 1, 1, &[1])?;
    assert_eq!(
        bind(&outside, &sites)?
            .prepare(&mut runtime, 2)?
            .commit()
            .state(),
        ProgramSnapshotStateV1::Ready
    );
    let zero = bind(&coverage, &[(film, &layer), (ink, &moved)])?;
    let frame = zero.prepare(&mut runtime, 3)?.commit();
    assert_eq!(frame.state(), ProgramSnapshotStateV1::Unsatisfied);
    assert_eq!(
        frame.placed_pixel_witness(0, ink),
        Some(ProgramPixelV1 { x: 0, y: 9 })
    );
    let whole = bind(&coverage, &[])?;
    let frame = whole.prepare(&mut runtime, 4)?.commit();
    assert_eq!(frame.state(), ProgramSnapshotStateV1::Unsatisfied);
    assert_eq!(frame.observed_pixel_region(), Some(grid.region()));
    assert_eq!(
        frame.observed_pixel_witness(0),
        Some(ProgramPixelV1 { x: 0, y: 9 })
    );
    // Equal bytes on another registration have distinct device addresses.
    let relocated = Arc::new(ProgramPixelGridV1::new(10, 12, 3, 1)?);
    let mut relocated_inputs = ProgramPixelBindingsV1::new(relocated.clone(), &[0; 3])?;
    relocated_inputs.bind(0, &relocated.own_rgba8(paper.copy_rgba8()?)?)?;
    relocated_inputs.bind_opacity(port, &relocated.own_alpha8(coverage.copy_alpha8()?)?)?;
    assert!(matches!(
        relocated_inputs.prepare(&mut runtime, 4),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    let frame = relocated_inputs.prepare(&mut runtime, 5)?.commit();
    assert_eq!(frame.observed_pixel_region(), Some(relocated.region()));
    assert_eq!(
        frame.observed_pixel_witness(0),
        Some(ProgramPixelV1 { x: 12, y: 12 })
    );
    assert_eq!(coverage.copy_alpha8()?, [192, 32, 0]);
    assert_eq!(crossed.copy_alpha8()?, [32, 192, 0]);
    assert_eq!(crossed.alpha8_at(-1, 9), Some(192));
    assert_eq!(crossed.alpha8_at(-3, 9), None);
    Ok(())
}

#[test]
fn registered_coverage_changes_a_shared_target_through_the_existing_search()
-> Result<(), ProgramRuntimeErrorV1> {
    let graph = AuthoredColorGraph {
        roles: vec![
            role("film", 255, true),
            AuthoredColorRole {
                neutral: false,
                ..role("text", 0, false)
            },
        ],
        nodes: vec![
            AuthoredColorNode::Input {
                name: "paper".into(),
                reference: None,
            },
            use_on(0, 0, 1.),
            AuthoredColorNode::Use {
                role: 1,
                backdrop: 1,
                opacity: 1.,
                contrast: Some(Wcag22CriterionV1::Sc143TextDefault),
                tone: None,
            },
        ],
        relations: Vec::new(),
    };
    let mut options = AuthoredColorOptions::default();
    options.opacity_ports.insert(1, 0);
    options.role_palettes.insert(
        1,
        AuthoredPigmentPalette::new(vec![Srgb8::new([0; 3]), Srgb8::new([255; 3])])?,
    );
    let encoded = graph.encode_with_options(&[2], false, &options)?;
    let compiled = compile_color_program(&encoded.composition.bytes)?;
    let mut runtime = compiled.instantiate(1)?;
    let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 2, 1)?);
    let bright = grid.own_alpha8(vec![255, 192])?;
    let dark = bright.patch_alpha8(0, 0, 2, 1, &[0, 32])?;
    let check = |runtime: &mut ProgramSessionV1,
                 n,
                 coverage: &ProgramPixelCoverageV1|
     -> Result<_, ProgramRuntimeErrorV1> {
        let mut bindings = ProgramPixelBindingsV1::new(grid.clone(), &[0; 3])?;
        bindings.bind_opacity(encoded.opacity_ports[0].1, coverage)?;
        let result = bindings.prepare(runtime, n)?.commit();
        assert_eq!(result.state(), ProgramSnapshotStateV1::Ready);
        Ok(result.outputs()[0].source().bytes())
    };
    assert_eq!(check(&mut runtime, 1, &bright)?, [0; 3]);
    assert_eq!(check(&mut runtime, 2, &dark)?, [255; 3]);
    assert_eq!(check(&mut runtime, 3, &bright)?, [0; 3]);
    let leaking = graph.encode_with_options(&[1, 2], false, &options)?;
    let mut leaking = compile_color_program(&leaking.composition.bytes)?.instantiate(9)?;
    let mut input = ProgramPixelBindingsV1::new(grid.clone(), &[0; 3])?;
    input.bind_opacity(encoded.opacity_ports[0].1, &dark)?;
    assert!(matches!(
        input.prepare(&mut leaking, 1),
        Err(ProgramRuntimeErrorV1::UnsupportedMaterialField)
    ));
    Ok(())
}

#[test]
fn the_authored_scrim_remains_the_reference_for_registered_title_pigments()
-> Result<(), ProgramRuntimeErrorV1> {
    let select = |reference_alpha| -> Result<_, ProgramRuntimeErrorV1> {
        let graph = AuthoredColorGraph {
            roles: vec![role("scrim", 0, true), role("lettering", 255, false)],
            nodes: vec![
                AuthoredColorNode::Input {
                    name: "photo".into(),
                    reference: Some(Srgb8::new([255; 3])),
                },
                use_on(0, 0, reference_alpha),
                AuthoredColorNode::Use {
                    role: 1,
                    backdrop: 1,
                    opacity: 1.,
                    contrast: Some(Wcag22CriterionV1::Sc143TextDefault),
                    tone: None,
                },
            ],
            relations: Vec::new(),
        };
        let mut options = AuthoredColorOptions::default();
        options.opacity_ports.insert(1, 0);
        let encoded = graph.encode_with_options(&[2], true, &options)?;
        let mut runtime = compile_color_program(&encoded.composition.bytes)?.instantiate(1)?;
        let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 3, 1)?);
        let mut input = ProgramPixelBindingsV1::new(grid.clone(), &[255; 3])?;
        input.bind_opacity(
            encoded.opacity_ports[0].1,
            &grid.own_alpha8(vec![239, 223, 0])?,
        )?;
        let title = encoded
            .occurrences
            .iter()
            .find(|(node, _)| *node == 2)
            .ok_or(ProgramRuntimeErrorV1::Update)?
            .1;
        input.bind_area(title, &grid.mask(&[255, 255, 0])?)?;
        let frame = input.prepare(&mut runtime, 1)?.commit();
        assert_eq!(frame.state(), ProgramSnapshotStateV1::Ready);
        Ok(frame.outputs()[0].source().bytes())
    };
    // The same two observed pixels and one source pigment, with different authored viewing.
    let faint = select(0.09)?;
    let strong = select(0.87)?;
    assert!(faint[0] < strong[0]);
    Ok(())
}

#[test]
fn independent_covered_paints_compare_actual_sites_through_one_program()
-> Result<(), ProgramRuntimeErrorV1> {
    let graph = AuthoredColorGraph {
        roles: vec![
            role("first", 255, true),
            role("second", 255, true),
            role("carrier", 0, true),
        ],
        nodes: vec![
            AuthoredColorNode::Input {
                name: "ground".into(),
                reference: None,
            },
            use_on(0, 0, 1.),
            use_on(1, 0, 1.),
            use_on(2, 1, 1.),
        ],
        relations: vec![AuthoredColorRelation::Separate {
            members: [1, 2],
            minimum: 0.5,
            maximum: 2.,
        }],
    };
    let mut options = AuthoredColorOptions::default();
    options.opacity_ports.insert(1, 10);
    options.opacity_ports.insert(2, 11);
    let encoded = graph.encode_with_options(&[3], false, &options)?;
    let a = encoded
        .occurrences
        .iter()
        .find(|v| v.0 == 1)
        .expect("first occurrence")
        .1;
    let b = encoded
        .occurrences
        .iter()
        .find(|v| v.0 == 2)
        .expect("second occurrence")
        .1;
    let first = encoded
        .opacity_ports
        .iter()
        .find(|v| v.0 == 10)
        .expect("first opacity")
        .1;
    let second = encoded
        .opacity_ports
        .iter()
        .find(|v| v.0 == 11)
        .expect("second opacity")
        .1;
    let mut runtime = compile_color_program(&encoded.composition.bytes)?.instantiate(1)?;
    let grid = Arc::new(ProgramPixelGridV1::new(-1, 0, 2, 1)?);
    let left = grid.rectangle(-1, 0, 1, 1)?;
    let right = grid.rectangle(0, 0, 1, 1)?;
    let alpha = grid.own_alpha8(vec![0, 255])?;
    let mut both = ProgramPixelBindingsV1::new(grid.clone(), &[0; 3])?;
    both.bind_opacity(first, &alpha)?;
    both.bind_opacity(second, &alpha)?;
    both.bind_area(a, &left)?;
    both.bind_area(b, &right)?;
    assert_eq!(
        both.prepare(&mut runtime, 1)?.commit().state(),
        ProgramSnapshotStateV1::Ready
    );
    let mut equal = ProgramPixelBindingsV1::new(grid.clone(), &[0; 3])?;
    equal.bind_opacity(first, &alpha)?;
    equal.bind_opacity(second, &alpha)?;
    equal.bind_area(a, &right)?;
    equal.bind_area(b, &right)?;
    let frame = equal.prepare(&mut runtime, 2)?.commit();
    assert_eq!(frame.state(), ProgramSnapshotStateV1::Unsatisfied);
    assert_eq!(
        frame.placed_pixel_witness(0, a),
        Some(ProgramPixelV1 { x: 0, y: 0 })
    );
    assert_eq!(
        frame.placed_pixel_witness(0, b),
        Some(ProgramPixelV1 { x: 0, y: 0 })
    );
    let external = Arc::new(ProgramPixelGridV1::new(-1, 0, 2, 1)?);
    let foreign = external.own_alpha8(vec![0, 255])?;
    assert!(matches!(
        both.bind_opacity(99, &foreign),
        Err(ProgramRuntimeErrorV1::FieldCorrelationRequired)
    ));
    assert!(matches!(
        both.bind_opacity(first, &alpha),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    assert!(matches!(
        both.prepare_with_opacities(&mut runtime, 3, &[(first, 0.0)]),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    Ok(())
}

#[test]
fn renderer_coverage_keeps_one_material_and_reports_both_device_sites()
-> Result<(), ProgramRuntimeErrorV1> {
    let mut ink = use_on(0, 0, 1.0);
    if let AuthoredColorNode::Use { contrast, .. } = &mut ink {
        *contrast = Some(Wcag22CriterionV1::Sc143TextDefault);
    }
    let graph = AuthoredColorGraph {
        roles: vec![
            role("ink", 0, true),
            role("material", 255, true),
            role("mark", 0, true),
        ],
        nodes: vec![
            AuthoredColorNode::Input {
                name: "paper".to_owned(),
                reference: None,
            },
            ink,
            use_on(1, 0, 0.50),
            use_on(2, 2, 0.0),
        ],
        relations: vec![AuthoredColorRelation::Separate {
            members: [2, 3],
            minimum: 0.14,
            maximum: 2.0,
        }],
    };
    let encoded = graph.encode_with_occurrences(&[1, 2, 3], false)?;
    let placements: Vec<_> = encoded
        .occurrences
        .iter()
        .map(|&(node, id)| (id, node as u32))
        .collect();
    let mut runtime = compile_color_program(&encoded.composition.bytes)?.instantiate(1)?;
    let occurrence = |node| {
        placements
            .iter()
            .find_map(|&(id, index)| (index == node).then_some(id))
            .expect("the authored example exports this use")
    };
    let grid = Arc::new(ProgramPixelGridV1::new(-1, 9, 4, 1)?);
    let title = grid.mask(&[1, 0, 0, 0])?;
    let material = grid.rectangle(0, 9, 1, 1)?;
    let mark = grid.rectangle(1, 9, 1, 1)?;
    let sites = [
        (occurrence(1), &title),
        (occurrence(2), &material),
        (occurrence(3), &mark),
    ];
    let capture =
        |grays: &[u8]| grid.own_rgba8(grays.iter().flat_map(|&g| [g, g, g, 255]).collect());
    let normal = capture(&[255, 0, 255, 0])?;
    let accepted = runtime
        .prepare_placed_pixels(1, &grid, &[normal.input()], &sites)?
        .commit();
    assert_eq!(accepted.state(), ProgramSnapshotStateV1::Ready);
    let repeated = runtime
        .prepare_placed_pixels(1, &grid, &[normal.input()], &sites)?
        .commit();
    assert_eq!(repeated.state(), ProgramSnapshotStateV1::Ready);
    let outside = capture(&[255, 0, 255, 255])?;
    assert!(matches!(
        runtime.prepare_placed_pixels(1, &grid, &[outside.input()], &sites),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    let moved_title = grid.rectangle(2, 9, 1, 1)?;
    let moved_sites = [
        (occurrence(1), &moved_title),
        (occurrence(2), &material),
        (occurrence(3), &mark),
    ];
    assert!(matches!(
        runtime.prepare_placed_pixels(1, &grid, &[normal.input()], &moved_sites),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    let other_grid = Arc::new(ProgramPixelGridV1::new(-1, 9, 4, 1)?);
    assert!(matches!(
        runtime.prepare_placed_pixels(2, &other_grid, &[normal.input()], &sites),
        Err(ProgramRuntimeErrorV1::FieldCorrelationRequired)
    ));
    let under = capture(&[0, 0, 255, 255])?;
    let update = runtime.prepare_placed_pixels(2, &grid, &[under.input()], &sites)?;
    assert_eq!(
        update.snapshot().state(),
        ProgramSnapshotStateV1::Unsatisfied
    );
    assert_eq!(
        update.snapshot().placed_pixel_witness(0, occurrence(1)),
        Some(ProgramPixelV1 { x: -1, y: 9 })
    );
    drop(update);
    let moved = [
        (occurrence(1), &title),
        (occurrence(2), &material),
        (occurrence(3), &material),
    ];
    let update = runtime.prepare_placed_pixels(2, &grid, &[normal.input()], &moved)?;
    assert_eq!(
        update.snapshot().state(),
        ProgramSnapshotStateV1::Unsatisfied
    );
    assert_eq!(
        update.snapshot().placed_pixel_witness(0, occurrence(2)),
        Some(ProgramPixelV1 { x: 0, y: 9 })
    );
    assert_eq!(
        update.snapshot().placed_pixel_witness(0, occurrence(3)),
        Some(ProgramPixelV1 { x: 0, y: 9 })
    );
    drop(update);
    let same = capture(&[255, 0, 0, 255])?;
    let update = runtime.prepare_placed_pixels(2, &grid, &[same.input()], &sites)?;
    assert_eq!(
        update.snapshot().state(),
        ProgramSnapshotStateV1::Unsatisfied
    );
    assert_eq!(
        update.snapshot().placed_pixel_witness(0, occurrence(2)),
        Some(ProgramPixelV1 { x: 0, y: 9 })
    );
    assert_eq!(
        update.snapshot().placed_pixel_witness(0, occurrence(3)),
        Some(ProgramPixelV1 { x: 1, y: 9 })
    );
    drop(update);
    assert_eq!(
        runtime
            .prepare_placed_pixels(2, &grid, &[normal.input()], &sites)?
            .commit()
            .state(),
        ProgramSnapshotStateV1::Ready
    );
    // The last pixel shares a storage page with the material and glyph, but
    // belongs to neither. The local decision carries forward; the new physical
    // frame is authoritative for a replay of revision 3.
    let patch = normal.patch_rgba8(2, 9, 1, 1, &[255; 4])?;
    let refreshed = runtime
        .prepare_placed_pixels(3, &grid, &[patch.input()], &sites)?
        .commit();
    assert_eq!(refreshed.state(), ProgramSnapshotStateV1::Ready);
    assert_eq!(refreshed.revision(), 3);
    assert!(matches!(
        runtime.prepare_placed_pixels(3, &grid, &[normal.input()], &sites),
        Err(ProgramRuntimeErrorV1::Update)
    ));
    assert_eq!(
        runtime
            .prepare_placed_pixels(3, &grid, &[patch.input()], &sites)?
            .commit()
            .revision(),
        3
    );
    // A later edit on the same page changes a *different*, covered pixel.
    let under_mark = patch.patch_rgba8(1, 9, 1, 1, &[0, 0, 0, 255])?;
    let changed = runtime.prepare_placed_pixels(4, &grid, &[under_mark.input()], &sites)?;
    assert_eq!(
        changed.snapshot().state(),
        ProgramSnapshotStateV1::Unsatisfied
    );
    assert_eq!(
        changed.snapshot().placed_pixel_witness(0, occurrence(3)),
        Some(ProgramPixelV1 { x: 1, y: 9 })
    );
    drop(changed);
    assert_eq!(accepted.revision(), 1);
    assert_eq!(refreshed.state(), ProgramSnapshotStateV1::Ready);
    assert_eq!(
        runtime.update_unknown(4, 1)?.state(),
        ProgramSnapshotStateV1::Stale
    );
    Ok(())
}
#[test]
fn disjoint_correspondences_keep_order_and_never_infer_a_pair_from_equal_area_sizes()
-> Result<(), ProgramRuntimeErrorV1> {
    let graph = AuthoredColorGraph {
        roles: vec![role("left", 0, true), role("right", 0, true)],
        nodes: vec![
            AuthoredColorNode::Input {
                name: "paper".into(),
                reference: None,
            },
            use_on(0, 0, 0.),
            use_on(1, 0, 0.),
        ],
        relations: vec![AuthoredColorRelation::Separate {
            members: [1, 2],
            minimum: 0.5,
            maximum: 2.,
        }],
    };
    let encoded = graph.encode_with_occurrences(&[1, 2], false)?;
    let mut runtime = compile_color_program(&encoded.composition.bytes)?.instantiate(1)?;
    let [(_, left), (_, right)] = encoded.occurrences[..] else {
        panic!("two uses expected")
    };
    let grid = Arc::new(ProgramPixelGridV1::new(3, -2, 4, 1)?);
    let plane = grid.own_rgba8(
        [0, 255, 0, 255]
            .into_iter()
            .flat_map(|v| [v, v, v, 255])
            .collect(),
    )?;
    let a = grid.rectangle(3, -2, 2, 1)?;
    let b = grid.points(&[6, -2, 5, -2])?;
    let independent = runtime
        .prepare_placed_pixels(1, &grid, &[plane.input()], &[(left, &a), (right, &b)])?
        .commit();
    assert_eq!(independent.state(), ProgramSnapshotStateV1::Unsatisfied);
    let axis = a.correspondence();
    let (a, b) = (a.on_axis(&axis)?, b.on_axis(&axis)?);
    let paired = runtime
        .prepare_placed_pixels(2, &grid, &[plane.input()], &[(left, &a), (right, &b)])?
        .commit();
    assert_eq!(paired.state(), ProgramSnapshotStateV1::Ready);
    let b = grid.rectangle(5, -2, 2, 1)?.on_axis(&axis)?;
    let changed = runtime
        .prepare_placed_pixels(3, &grid, &[plane.input()], &[(left, &a), (right, &b)])?
        .commit();
    assert_eq!(changed.state(), ProgramSnapshotStateV1::Unsatisfied);
    let first = changed.placed_pixel_witness(0, left).expect("left pixel");
    let second = changed.placed_pixel_witness(0, right).expect("right pixel");
    assert_eq!(second.x, first.x + 2);
    assert_eq!((first.y, second.y), (-2, -2));
    assert!(grid.rectangle(3, -2, 1, 1)?.on_axis(&axis).is_err());
    Ok(())
}

#[test]
fn hierarchy_compares_each_occurrence_to_its_actual_part_of_the_authored_surface()
-> Result<(), ProgramRuntimeErrorV1> {
    let graph = AuthoredColorGraph {
        roles: vec![role("strong", 0, true), role("weak", 128, true)],
        nodes: vec![
            AuthoredColorNode::Input {
                name: "paper".into(),
                reference: Some(Srgb8::new([255; 3])),
            },
            use_on(0, 0, 1.),
            use_on(1, 0, 1.),
        ],
        relations: vec![AuthoredColorRelation::Hierarchy(vec![1, 2])],
    };
    let encoded = graph.encode_with_occurrences(&[1, 2], true)?;
    let [(_, strong), (_, weak)] = encoded.occurrences[..] else {
        panic!("two uses")
    };
    let mut session = compile_color_program(&encoded.composition.bytes)?.instantiate(1)?;
    let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 2, 1)?);
    let a = grid.rectangle(0, 0, 1, 1)?;
    let b = grid.rectangle(1, 0, 1, 1)?;
    let places = [(strong, &a), (weak, &b)];
    let frame = |backgrounds: [u8; 2]| {
        grid.own_rgba8(
            backgrounds
                .into_iter()
                .flat_map(|v| [v, v, v, 255])
                .collect(),
        )
    };
    assert_eq!(
        session
            .prepare_placed_pixels(1, &grid, &[frame([255, 255])?.input()], &places)?
            .commit()
            .state(),
        ProgramSnapshotStateV1::Ready
    );
    // A model using the strong endpoint's white backdrop for both would pass.
    let mixed = session
        .prepare_placed_pixels(2, &grid, &[frame([255, 0])?.input()], &places)?
        .commit();
    assert_eq!(mixed.state(), ProgramSnapshotStateV1::Unsatisfied);
    // Same polarity: a reduction in strong contrast can erase the reference multiplier.
    let reduced = session
        .prepare_placed_pixels(3, &grid, &[frame([190, 255])?.input()], &places)?
        .commit();
    assert_eq!(reduced.state(), ProgramSnapshotStateV1::Unsatisfied);
    Ok(())
}

#[test]
fn a_transparent_child_shares_raster_uncertainty_only_where_it_repeats_the_same_material_pixel()
-> Result<(), ProgramRuntimeErrorV1> {
    let graph = AuthoredColorGraph {
        roles: vec![role("layer", 0, true), role("child", 0, true)],
        nodes: vec![
            AuthoredColorNode::Input {
                name: "paper".into(),
                reference: None,
            },
            use_on(0, 0, 0.5),
            use_on(1, 1, 0.),
        ],
        relations: vec![AuthoredColorRelation::Separate {
            members: [1, 2],
            minimum: 0.,
            maximum: 0.15,
        }],
    };
    let encoded = graph.encode_with_occurrences(&[1, 2], false)?;
    let [(_, layer), (_, child)] = encoded.occurrences[..] else {
        panic!("two uses")
    };
    let mut session = compile_color_program(&encoded.composition.bytes)?.instantiate(1)?;
    let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 3, 1)?);
    let plane = grid.own_rgba8(
        [0, 255, 255]
            .into_iter()
            .flat_map(|g| [g, g, g, 255])
            .collect(),
    )?;
    let a = grid.points(&[0, 0, 1, 0])?;
    let b = grid.points(&[0, 0, 2, 0])?;
    let axis = a.correspondence();
    let paired = [a.on_axis(&axis)?, b.on_axis(&axis)?];
    let update = session
        .prepare_placed_pixels(
            1,
            &grid,
            &[plane.input()],
            &[(layer, &paired[0]), (child, &paired[1])],
        )?
        .commit();
    assert_eq!(update.state(), ProgramSnapshotStateV1::Ready);
    let unpaired = session
        .prepare_placed_pixels(2, &grid, &[plane.input()], &[(layer, &a), (child, &b)])?
        .commit();
    assert_eq!(unpaired.state(), ProgramSnapshotStateV1::Unsatisfied);
    Ok(())
}

#[test]
fn contrast_order_compares_only_corresponding_sites_when_the_host_declares_an_axis()
-> Result<(), ProgramRuntimeErrorV1> {
    let graph = AuthoredColorGraph {
        roles: vec![role("ink", 0, true), role("mark", 0, true)],
        nodes: vec![
            AuthoredColorNode::Input {
                name: "paper".into(),
                reference: None,
            },
            use_on(0, 0, 1.),
            use_on(1, 0, 1.),
        ],
        relations: vec![AuthoredColorRelation::ContrastOrder {
            members: vec![1, 2],
            allow_ties: false,
        }],
    };
    let encoded = graph.encode_with_occurrences(&[1, 2], false)?;
    let mut runtime = compile_color_program(&encoded.composition.bytes)?.instantiate(1)?;
    let [(_, stronger), (_, weaker)] = encoded.occurrences[..] else {
        panic!("two visible inks")
    };
    let grid = Arc::new(ProgramPixelGridV1::new(3, -2, 4, 1)?);
    let back = grid.own_rgba8(
        [180, 250, 170, 230]
            .into_iter()
            .flat_map(|x| [x, x, x, 255])
            .collect(),
    )?;
    let left = grid.rectangle(3, -2, 2, 1)?;
    let right = grid.rectangle(5, -2, 2, 1)?;
    let prepare = |rev,
                   rt: &mut ProgramSessionV1,
                   a,
                   b|
     -> Result<ProgramSnapshotV1, ProgramRuntimeErrorV1> {
        Ok(rt
            .prepare_placed_pixels(rev, &grid, &[back.input()], &[(stronger, a), (weaker, b)])?
            .commit())
    };
    let independent = prepare(1, &mut runtime, &left, &right)?;
    assert_eq!(independent.state(), ProgramSnapshotStateV1::Unsatisfied);
    assert_eq!(
        independent.placed_pixel_witness(0, stronger),
        Some(ProgramPixelV1 { x: 3, y: -2 })
    );
    assert_eq!(
        independent.placed_pixel_witness(0, weaker),
        Some(ProgramPixelV1 { x: 6, y: -2 })
    );
    let axis = left.correspondence();
    let left = left.on_axis(&axis)?;
    let right = right.on_axis(&axis)?;
    let paired = prepare(2, &mut runtime, &left, &right)?;
    assert_eq!(paired.state(), ProgramSnapshotStateV1::Ready);
    let report = paired
        .assessment_report()
        .expect("ready exposes both actual ratios");
    for cell in report.cells() {
        let ProgramConstraintAssessmentV1::VisibleContrastOrder { measurement, .. } =
            cell.assessment()
        else {
            panic!("contrast order evidence")
        };
        let [strong, weak] = measurement.ratios();
        assert!(strong > weak && weak > 1.0);
    }
    let reversed = grid.points(&[6, -2, 5, -2])?.on_axis(&axis)?;
    let broken = prepare(3, &mut runtime, &left, &reversed)?;
    assert_eq!(broken.state(), ProgramSnapshotStateV1::Unsatisfied);
    assert_eq!(
        broken.placed_pixel_witness(0, stronger),
        Some(ProgramPixelV1 { x: 3, y: -2 })
    );
    assert_eq!(
        broken.placed_pixel_witness(0, weaker),
        Some(ProgramPixelV1 { x: 6, y: -2 })
    );
    Ok(())
}

#[test]
fn coincident_ink_uses_share_only_their_own_physical_backdrop() -> Result<(), ProgramRuntimeErrorV1>
{
    let grid = Arc::new(ProgramPixelGridV1::new(3, 7, 2, 1)?);
    let paper = grid.own_rgba8(vec![55, 55, 55, 255, 55, 55, 55, 255])?;
    let left = grid.rectangle(3, 7, 1, 1)?;
    let same = grid.mask(&[255, 0])?;
    let right = grid.mask(&[0, 255])?;
    for (shared, allow_ties) in [(true, true), (true, false), (false, true)] {
        let graph = AuthoredColorGraph {
            roles: vec![role("coat", 255, true), role("ink", 23, true)],
            nodes: vec![
                AuthoredColorNode::Input {
                    name: "paper".into(),
                    reference: None,
                },
                use_on(0, 0, 0.5),
                use_on(0, 0, 0.5),
                use_on(1, 1, 1.0),
                use_on(1, if shared { 1 } else { 2 }, 1.0),
            ],
            relations: vec![AuthoredColorRelation::ContrastOrder {
                members: vec![3, 4],
                allow_ties,
            }],
        };
        let encoded = graph.encode_with_occurrences(&[3, 4], false)?;
        let find = |node: usize| {
            encoded
                .occurrences
                .iter()
                .find(|(id, _)| *id == node)
                .expect("placed use")
                .1
        };
        let a = find(3);
        let b = find(4);
        let mut session = compile_color_program(&encoded.composition.bytes)?.instantiate(1)?;
        let axis = left.correspondence();
        let paired_left = left.on_axis(&axis)?;
        let paired_same = same.on_axis(&axis)?;
        let paired_right = right.on_axis(&axis)?;
        for (rev, &(u, v, coincident)) in [
            (&left, &same, true),
            (&left, &right, false),
            (&paired_left, &paired_same, true),
            (&paired_left, &paired_right, false),
            (&left, &left, true),
        ]
        .iter()
        .enumerate()
        {
            let frame = session
                .prepare_placed_pixels(rev as u64 + 1, &grid, &[paper.input()], &[(a, u), (b, v)])?
                .commit();
            let expected = if shared && allow_ties && coincident {
                ProgramSnapshotStateV1::Ready
            } else {
                ProgramSnapshotStateV1::Unsatisfied
            };
            assert_eq!(
                frame.state(),
                expected,
                "shared {shared}, ties {allow_ties}, sample {rev}"
            );
            if expected == ProgramSnapshotStateV1::Unsatisfied {
                assert_eq!(
                    frame.placed_pixel_witness(0, a),
                    Some(ProgramPixelV1 { x: 3, y: 7 })
                );
                assert_eq!(
                    frame.placed_pixel_witness(0, b),
                    Some(ProgramPixelV1 {
                        x: if coincident { 3 } else { 4 },
                        y: 7
                    })
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_patch_across_page_blocks_preserves_independent_coverage_captures()
-> Result<(), ProgramRuntimeErrorV1> {
    // Последние три пикселя охватывают границу блоков и короткую последнюю страницу.
    let width = 32_770;
    let grid = Arc::new(ProgramPixelGridV1::new(0, 0, width, 1)?);
    let initial = vec![17; width as usize];
    let base = grid.own_alpha8(initial.clone())?;
    let sparse = base.patch_alpha8(32_769, 0, 1, 1, &[252])?;
    let a = base.patch_alpha8(32_767, 0, 3, 1, &[49, 87, 111])?;
    let b = a.patch_alpha8(32_769, 0, 1, 1, &[252])?;
    let sibling = a.patch_alpha8(32_767, 0, 1, 1, &[213])?;
    for (capture, tail) in [
        (&base, [17, 17, 17]),
        (&sparse, [17, 17, 252]),
        (&a, [49, 87, 111]),
        (&b, [49, 87, 252]),
        (&sibling, [213, 87, 111]),
    ] {
        let mut expected = initial.clone();
        expected[32_767..].copy_from_slice(&tail);
        assert_eq!(capture.copy_alpha8()?, expected);
        for (index, value) in tail.into_iter().enumerate() {
            assert_eq!(capture.alpha8_at(32_767 + index as i32, 0), Some(value));
        }
    }
    Ok(())
}
