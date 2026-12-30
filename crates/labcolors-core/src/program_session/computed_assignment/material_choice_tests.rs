use super::tests::{compile_assignment, program, target, update};
use super::*;

fn material_program(alternatives: OpacityAlternativesV1) -> Program<Wcag22Srgb8V1> {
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

fn literal(values: &[f64]) -> OpacityAlternativesV1 {
    OpacityAlternativesV1::Values(
        values
            .iter()
            .copied()
            .map(|alpha| {
                AdmittedOpacityV1::new(alpha).expect("test opacity is inside the unit interval")
            })
            .collect(),
    )
}

#[test]
fn declared_order_selects_and_restores_one_complete_material() {
    // Both alternatives pass on white. The designer prefers the higher alpha.
    let owner = compile_assignment(material_program(literal(&[1.0, 0.9])), 300)
        .expect("compile the declared alternatives");
    assert!(owner.material_ports().is_empty());
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("start the material session");
    for (i, (bg, expected)) in [(255, 1.0), (0, 0.0), (255, 1.0)].into_iter().enumerate() {
        session
            .prepare_update(update(i as u64 + 1, bg))
            .expect("observe the backdrop")
            .commit();
        let current = session.state().current_verified();
        if bg == 0 {
            assert!(current.is_none());
        } else {
            let value = current
                .expect("white admits a verified paint")
                .computed_for_test();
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
fn unfinished_rgb_search_leaves_room_for_the_next_material() {
    let mut p = material_program(literal(&[0.51, 0.9, 1.0]));
    p.targets[0] = target(10, 0, 0, 255, 0);
    let owner = compile_assignment(p, 3).expect("compile selectable paint");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("start session");
    session
        .prepare_update(update(1, 255))
        .expect("observe white")
        .commit();
    let current = session
        .state()
        .current_verified()
        .expect("black at 90% passes on white")
        .computed_for_test();
    assert_eq!(
        current.arena.storage.outputs[0].paint.opacity().value(),
        0.9
    );
    assert_eq!(current.search.completion, CompletionV1::BudgetExhausted);
    assert!(current.search.visited <= 3);
}

#[test]
fn equivalent_finite_material_orders_have_one_identity() {
    let steps = OpacityAlternativesV1::Unorm8 {
        from: 128,
        through: 126,
    };
    let reference = compile_assignment(material_program(steps), 300)
        .expect("compile the stepped byte domain")
        .content_identity();
    let explicit = |values: &[f64]| {
        compile_assignment(material_program(literal(values)), 300)
            .expect("compile the literal opacity domain")
            .content_identity()
    };
    assert_eq!(reference, explicit(&[127.0 / 255.0, 126.0 / 255.0]));
    assert_ne!(reference, explicit(&[126.0 / 255.0, 127.0 / 255.0]));
}

#[test]
fn two_opacity_multipliers_can_both_change_for_one_rgb() {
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
    let owner = compile_assignment(p, 300).expect("compile the two multiplier graph");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("start the two multiplier session");
    session
        .prepare_update(update(1, 255))
        .expect("observe the white backdrop")
        .commit();
    let current = session
        .state()
        .current_verified()
        .expect("the composed multipliers admit a paint")
        .computed_for_test();
    assert_eq!(
        current.arena.storage.outputs[0].paint.opacity().value(),
        1.0
    );
    assert_eq!(current.values[0], Srgb8::new([0; 3]));
}

#[test]
fn fixed_rgb_materials_are_still_adjustable_and_budgeted() {
    let mut p = material_program(literal(&[1.0]));
    p.sources.push(Source::new(
        SourceId::new(20),
        ColorSignal::from_srgb8(Srgb8::new([0; 3])),
    ));
    p.targets[0] = Target::fixed(TargetId::new(10), SourceId::new(20));
    let owner = compile_assignment(p, 300).expect("compile the fixed RGB graph");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("start the fixed paint session");
    session
        .prepare_update(update(1, 255))
        .expect("observe the white backdrop")
        .commit();
    let current = session
        .state()
        .current_verified()
        .expect("the adjustable opacity admits a paint")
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
    let owner = compile_assignment(p, 300).expect("compile the shared port");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("start the shared port session");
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
        session
            .prepare_update(obs)
            .expect("observe both surfaces")
            .commit();
        let current = session
            .state()
            .current_verified()
            .expect("both constraints admit the shared alpha")
            .computed_for_test();
        assert_eq!(current.components.len(), 1);
        for output in &current.arena.storage.outputs {
            assert_eq!(output.paint.opacity().value(), expected);
        }
    }
}

fn two_paints(flipped: bool) -> Program<Wcag22Srgb8V1> {
    let mut p = program(
        Target::fixed(TargetId::new(10), SourceId::new(1)),
        Wcag22CriterionV1::Sc143TextDefault,
        Wcag22Srgb8V1,
    );
    p.sources.push(Source::new(
        SourceId::new(1),
        ColorSignal::from_srgb8(Srgb8::new([0; 3])),
    ));
    let ports = if flipped { [81, 22] } else { [8, 20] };
    let mut underlying = None;
    for (i, id) in ports.into_iter().enumerate() {
        let port = OpacityInputId::new(id);
        let paint = PaintId::new(30 + i as u32);
        p.opacities
            .push(OpacityInput::selected(port, 0.5, literal(&[1.0])));
        p.paints.push(Paint::Opacity {
            id: paint,
            source: PaintId::new(3),
            opacity: port,
        });
        if let Some(surface) = underlying {
            p.occurrences[0].subject = paint;
            p.occurrences[0].against = surface;
            p.outputs[0] = OutputBinding::new(OutputSlotId::new(7), paint);
        } else {
            let occurrence = OccurrenceId::new(43);
            let surface = SurfaceId::new(44);
            p.occurrences.push(Occurrence::new(
                occurrence,
                paint,
                SurfaceId::new(4),
                CompositionProfile::EncodedSrgb8SourceOverV1,
                p.occurrences[0].context,
            ));
            p.surfaces.push(Surface::FromOccurrence {
                id: surface,
                occurrence,
            });
            p.outputs
                .push(OutputBinding::new(OutputSlotId::new(8), paint));
            underlying = Some(surface);
        }
    }
    if flipped {
        p.opacities.reverse();
        p.paints.reverse();
        p.outputs.reverse();
    }
    p
}

#[test]
fn unique_mixed_opacities_survive_relabeling_and_history() {
    for flipped in [false, true] {
        let owner =
            compile_assignment(two_paints(flipped), 4).expect("compile the two material choices");
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .expect("start the mixed material session");
        for (i, bg) in [255, 0, 255].into_iter().enumerate() {
            session
                .prepare_update(update(i as u64 + 1, bg))
                .expect("observe the next backdrop")
                .commit();
            if bg == 0 {
                assert!(matches!(
                    session.state(),
                    crate::session::SessionState::Failed { .. }
                ));
            } else {
                let current = session
                    .state()
                    .current_verified()
                    .expect("white admits the mixed tuple")
                    .computed_for_test();
                assert_eq!(
                    current.arena.storage.outputs[0].paint.opacity().value(),
                    1.0
                );
                assert_eq!(
                    current.arena.storage.outputs[1].paint.opacity().value(),
                    0.5
                );
                assert_eq!(current.optimality(), ComputedOptimalityV1::Exact);
                assert!(current.search.visited <= 4);
            }
        }
        let limited =
            compile_assignment(two_paints(flipped), 1).expect("compile the one-visit budget");
        let mut session = limited
            .instantiate(ObservationStreamId::new(8))
            .expect("start the limited session");
        session
            .prepare_update(update(1, 255))
            .expect("assess the limited search")
            .commit();
        assert!(matches!(
            session.state(),
            crate::session::SessionState::Incomplete { .. }
        ));
    }
}

fn separated_paints(flipped: bool) -> Program<Wcag22Srgb8V1> {
    let mut p = two_paints(flipped);
    p.occurrences[0].against = SurfaceId::new(4);
    p.surfaces.retain(|s| matches!(s, Surface::Input { .. }));
    p.constraints.hard = vec![ConstraintInvocation::pair_separation(
        ConstraintId::new(6),
        DirectedRelationV1::try_new(OccurrenceId::new(5), vec![OccurrenceId::new(43)])
            .expect("two distinct occurrence IDs"),
        VisibleSeparationBoundsV1::new(0.05, 2.0).expect("ordered separation bounds"),
    )];
    p
}

#[test]
fn projected_origin_and_coincident_sample_have_distinct_identity_edges() {
    let mut graph = separated_paints(false);
    let roles = |graph: &_| {
        crate::program_session::program_identity_graph_schema_for_test(graph)
            .expect("admitted two-paint graph")
            .1
    };
    let ordinary = roles(&graph);
    graph
        .projected_origins
        .push((OccurrenceId::new(43), OccurrenceId::new(5)));
    let projected = roles(&graph);
    graph.placed_coincidences.push((ConstraintId::new(6), 0));
    let coincident = roles(&graph);
    let additions = |previous: &[u8], current: &[u8]| {
        current
            .iter()
            .copied()
            .filter(|tag| !previous.contains(tag))
            .collect::<Vec<_>>()
    };
    assert_eq!(additions(&ordinary, &projected), [42]);
    assert_eq!(additions(&projected, &coincident), [43]);
}

#[test]
fn two_indistinguishable_paints_report_an_ambiguous_preference_after_exhaustion() {
    for (flipped, projection) in [false, true]
        .into_iter()
        .flat_map(|flip| (0..4).map(move |projection| (flip, projection)))
    {
        let mut p = separated_paints(flipped);
        match projection {
            1 | 2 => p
                .outputs
                .retain(|output| output.output() == OutputSlotId::new(6 + projection)),
            3 => {
                p.targets
                    .push(Target::fixed(TargetId::new(70), SourceId::new(71)));
                p.sources.push(Source::new(
                    SourceId::new(71),
                    ColorSignal::from_srgb8(Srgb8::new([80; 3])),
                ));
                p.paints.push(Paint::Solid {
                    id: PaintId::new(72),
                    target: TargetId::new(70),
                });
                p.outputs
                    .push(OutputBinding::new(OutputSlotId::new(73), PaintId::new(72)));
                p.constraints
                    .report_only
                    .push(ConstraintInvocation::visible_unary_report_only(
                        ConstraintId::new(74),
                        OccurrenceId::new(5),
                        Wcag22CriterionV1::Sc143TextDefault,
                    ));
            }
            _ => {}
        }
        let owner = compile_assignment(p, 4).expect("compile the selected output projection");
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .expect("start the projected session");
        session
            .prepare_update(update(1, 255))
            .expect("observe the white backdrop")
            .commit();
        let crate::session::SessionState::Incomplete { cause, .. } = session.state() else {
            panic!("ambiguous material");
        };
        assert!(cause.diagnostics().ambiguous_preference);
        assert_eq!(cause.diagnostics().search_visited(), 4);
        assert!(cause.diagnostics().witness().is_none());
    }
}

#[test]
fn a_proved_impossible_component_decides_the_scene_after_an_ambiguity_or_work_limit() {
    for impossible_first in [false, true] {
        for (wide, short_proof) in [false, true]
            .into_iter()
            .flat_map(|wide| [false, true].map(|short| (wide, short)))
        {
            let mut p = separated_paints(false);
            if wide {
                for port in &mut p.opacities {
                    *port = OpacityInput::selected(port.id, 0.5, literal(&[0.501, 0.502, 0.503]));
                }
            }
            let port = OpacityInputId::new(if impossible_first { 1 } else { 90 });
            let alternatives = if short_proof {
                literal(&[1.0])
            } else {
                literal(&[0.6, 0.7, 1.0])
            };
            p.opacities
                .push(OpacityInput::selected(port, 0.5, alternatives));
            p.sources.push(Source::new(
                SourceId::new(94),
                ColorSignal::from_srgb8(Srgb8::new([255; 3])),
            ));
            p.targets
                .push(Target::fixed(TargetId::new(90), SourceId::new(94)));
            p.paints.push(Paint::Solid {
                id: PaintId::new(91),
                target: TargetId::new(90),
            });
            p.paints.push(Paint::Opacity {
                id: PaintId::new(92),
                source: PaintId::new(91),
                opacity: port,
            });
            p.occurrences.push(Occurrence::new(
                OccurrenceId::new(93),
                PaintId::new(92),
                SurfaceId::new(4),
                CompositionProfile::EncodedSrgb8SourceOverV1,
                p.occurrences[0].context,
            ));
            p.constraints
                .hard
                .push(ConstraintInvocation::visible_unary_hard(
                    ConstraintId::new(95),
                    OccurrenceId::new(93),
                    Wcag22CriterionV1::Sc143TextDefault,
                ));
            let owner = compile_assignment(p, 4).expect("compile the two independent components");
            let mut session = owner
                .instantiate(ObservationStreamId::new(8))
                .expect("start the component session");
            session
                .prepare_update(update(1, 255))
                .expect("observe both components")
                .commit();
            let crate::session::SessionState::Failed {
                cause: ProgramViolationOutcomeV1::Computed(cause),
                ..
            } = session.state()
            else {
                panic!("independent impossibility")
            };
            let diagnostics = cause.diagnostics();
            let visits = if short_proof {
                2
            } else if impossible_first {
                4
            } else {
                8
            };
            assert_eq!(diagnostics.search_visited(), visits);
            assert!(diagnostics.search_visited() <= diagnostics.search_budget());
            assert!(!diagnostics.ambiguous_preference);
            assert!(
                diagnostics
                    .witness()
                    .expect("the impossible component reports a witness")
                    .violations()
                    .iter()
                    .any(|v| matches!(
                        v,
                        crate::program_diagnostics::ProgramDiagnosticV1::HardConstraint {
                            constraint_id: 95,
                            ..
                        }
                    ))
            );
        }
    }
}
