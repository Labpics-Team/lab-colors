use super::tests::{compile_assignment, program, target, update};
use super::*;

fn material_program(alternatives: MaterialAlternativesV1) -> Program<Wcag22Srgb8V1> {
    let mut p = program(
        target(10, 0, 0, 0, 0),
        Wcag22CriterionV1::Sc143TextDefault,
        Wcag22Srgb8V1,
    );
    let port = OpacityInputId::new(8);
    p.opacities
        .push(OpacityInput::selected(port, 128.0 / 255.0, alternatives));
    p.paints.push(Paint::Opacity {
        id: PaintId::new(9),
        source: PaintId::new(3),
        opacity: port,
    });
    p.occurrences[0].subject = PaintId::new(9);
    p.outputs[0] = OutputBinding::new(OutputSlotId::new(7), PaintId::new(9));
    p
}

fn literal(values: &[f64]) -> MaterialAlternativesV1 {
    MaterialAlternativesV1::Values(
        values
            .iter()
            .copied()
            .map(|alpha| AdmittedOpacityV1::new(alpha).unwrap())
            .collect(),
    )
}

#[test]
fn declared_order_selects_and_restores_one_complete_material() {
    // Both alternatives pass on white. The designer prefers the higher alpha.
    let owner = compile_assignment(material_program(literal(&[1.0, 0.9])), 300).unwrap();
    assert!(owner.material_ports().is_empty());
    let mut session = owner.instantiate(ObservationStreamId::new(8)).unwrap();
    for (i, (bg, expected)) in [(255, 1.0), (0, 0.0), (255, 1.0)].into_iter().enumerate() {
        session
            .prepare_update(update(i as u64 + 1, bg))
            .unwrap()
            .commit();
        let current = session.state().current_verified();
        if bg == 0 {
            assert!(current.is_none());
        } else {
            let value = current.unwrap().computed_for_test();
            assert_eq!(
                value.arena.storage.outputs[0].paint.opacity().value(),
                expected
            );
            assert_eq!(value.values[0], Srgb8::new([0; 3]));
            assert!(value.search.visited <= 300);
        }
    }
}

#[test]
fn equivalent_finite_material_orders_have_one_identity() {
    let steps = MaterialAlternativesV1::Unorm8 {
        from: 128,
        through: 126,
    };
    let reference = compile_assignment(material_program(steps), 300)
        .unwrap()
        .content_identity();
    let explicit = |values: &[f64]| {
        compile_assignment(material_program(literal(values)), 300)
            .unwrap()
            .content_identity()
    };
    assert_eq!(reference, explicit(&[127.0 / 255.0, 126.0 / 255.0]));
    assert_ne!(reference, explicit(&[126.0 / 255.0, 127.0 / 255.0]));
}

#[test]
fn multi_material_refusal_is_incomplete_until_the_alternatives_are_exhausted() {
    let mut p = material_program(literal(&[1.0]));
    p.opacities.push(OpacityInput::selected(
        OpacityInputId::new(20),
        0.5,
        literal(&[1.0]),
    ));
    p.paints.push(Paint::Opacity {
        id: PaintId::new(21),
        source: PaintId::new(9),
        opacity: OpacityInputId::new(20),
    });
    p.occurrences[0].subject = PaintId::new(21);
    let owner = compile_assignment(p, 300).unwrap();
    let mut session = owner.instantiate(ObservationStreamId::new(8)).unwrap();
    session.prepare_update(update(1, 255)).unwrap().commit();
    assert!(matches!(
        session.state(),
        crate::session::SessionState::Incomplete { .. }
    ));
}

#[test]
fn fixed_rgb_materials_are_still_adjustable_and_budgeted() {
    let mut p = material_program(literal(&[1.0]));
    p.sources.push(Source::new(
        SourceId::new(20),
        ColorSignal::from_srgb8(Srgb8::new([0; 3])),
    ));
    p.targets[0] = Target::fixed(TargetId::new(10), SourceId::new(20));
    let owner = compile_assignment(p, 300).unwrap();
    let mut session = owner.instantiate(ObservationStreamId::new(8)).unwrap();
    session.prepare_update(update(1, 255)).unwrap().commit();
    let current = session
        .state()
        .current_verified()
        .unwrap()
        .computed_for_test();
    assert!(current.values.is_empty());
    assert_eq!(
        current.arena.storage.outputs[0].paint.opacity().value(),
        1.0
    );
    assert_eq!(current.search.visited, 2);
}

#[test]
fn one_material_port_connects_independent_rgb_conditions() {
    let mut p = material_program(literal(&[0.7, 1.0]));
    p.targets.push(target(20, 0, 0, 0, 1));
    p.paints.push(Paint::Solid {
        id: PaintId::new(23),
        target: TargetId::new(20),
    });
    p.paints.push(Paint::Opacity {
        id: PaintId::new(24),
        source: PaintId::new(23),
        opacity: OpacityInputId::new(8),
    });
    let port = SurfaceInputPortId::new(42);
    p.observation_group.surface_input_ports.push(port);
    p.surfaces.push(Surface::Input {
        id: SurfaceId::new(34),
        input: port,
    });
    p.occurrences.push(Occurrence::new(
        OccurrenceId::new(25),
        PaintId::new(24),
        SurfaceId::new(34),
        CompositionProfile::EncodedSrgb8SourceOverV1,
        p.occurrences[0].context,
    ));
    p.constraints
        .hard
        .push(ConstraintInvocation::visible_unary_hard(
            ConstraintId::new(26),
            OccurrenceId::new(25),
            Wcag22CriterionV1::Sc143TextDefault,
        ));
    p.outputs
        .push(OutputBinding::new(OutputSlotId::new(27), PaintId::new(24)));
    let owner = compile_assignment(p, 300).unwrap();
    let mut session = owner.instantiate(ObservationStreamId::new(8)).unwrap();
    for (i, (card, expected)) in [(255, 0.7), (128, 1.0), (255, 0.7), (128, 1.0)]
        .into_iter()
        .enumerate()
    {
        let mut obs = update(i as u64 + 1, 255);
        let crate::observation::ObservationPayloadInput::Scenarios(rows) = &mut obs.payload else {
            unreachable!()
        };
        rows.scenarios[0]
            .bindings
            .push(crate::observation::SurfaceInputBinding::new(
                port,
                ColorSignal::from_srgb8(Srgb8::new([card; 3])),
            ));
        session.prepare_update(obs).unwrap().commit();
        let current = session
            .state()
            .current_verified()
            .unwrap()
            .computed_for_test();
        assert_eq!(current.components.len(), 1);
        for output in &current.arena.storage.outputs {
            assert_eq!(output.paint.opacity().value(), expected);
        }
    }
}
