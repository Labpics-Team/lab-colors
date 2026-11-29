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
    let encoded = graph.encode(&[1, 2, 3], false)?;
    let placements: Vec<_> = encoded
        .occurrences
        .iter()
        .map(|&(node, id)| (id, node as u32))
        .collect();
    let mut runtime = compile_color_program(&encoded.bytes)?.instantiate(1)?;
    let occurrence = |node| {
        placements
            .iter()
            .find_map(|&(id, index)| (index == node).then_some(id))
            .unwrap()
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
    assert_eq!(accepted.revision(), 1);
    assert_eq!(
        runtime.update_unknown(3, 1)?.state(),
        ProgramSnapshotStateV1::Stale
    );
    Ok(())
}
