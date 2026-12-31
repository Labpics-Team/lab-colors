use super::tests::{compile_assignment, program, update};
use super::*;
use crate::color_intent::{AuthoredChroma, IdentityOptionsV1};

fn color(id: u32, occurrence: u32, gray: u8, preference: u64) -> Target {
    let anchor = Srgb8::new([gray; 3]);
    let mut value = ComputedTargetV1::color(
        anchor,
        2.0,
        ColorUseIntentV1 {
            identity: ColorIdentityDomainV1::new(anchor, false, IdentityOptionsV1::default())
                .expect("gray fixture anchor should define a valid source identity"),
            appearance: Some(OccurrenceId::new(occurrence)),
            tone: None,
        },
    );
    value.preference = preference;
    value.appearance = Some(ColorAppearanceV1::Reference);
    Target::new(TargetId::new(id), TargetIntentV1::Computed(value))
}

fn hierarchy() -> Program<Wcag22Srgb8V1> {
    let mut p = program(
        color(10, 5, 68, 0),
        Wcag22CriterionV1::Sc143TextDefault,
        Wcag22Srgb8V1,
    );
    p.reference_inputs = Some(vec![(SurfaceInputPortId::new(2), Srgb8::new([255; 3]))]);
    p.targets.push(color(20, 15, 102, 1));
    p.paints.push(Paint::Solid {
        id: PaintId::new(13),
        target: TargetId::new(20),
    });
    p.occurrences.push(Occurrence::new(
        OccurrenceId::new(15),
        PaintId::new(13),
        SurfaceId::new(4),
        CompositionProfile::EncodedSrgb8SourceOverV1,
        p.occurrences[0].context,
    ));
    p.outputs
        .push(OutputBinding::new(OutputSlotId::new(17), PaintId::new(13)));
    p.constraints
        .hard
        .push(ConstraintInvocation::visible_unary_hard(
            ConstraintId::new(16),
            OccurrenceId::new(15),
            Wcag22CriterionV1::Sc143TextDefault,
        ));
    p.constraints
        .hard
        .push(ConstraintInvocation::preserve_tonal_hierarchy(
            ConstraintId::new(30),
            vec![OccurrenceId::new(5), OccurrenceId::new(15)],
        ));
    p
}

#[test]
fn gray_reference_hierarchy_adapts_and_recovers_authored_composition() {
    let owner = compile_assignment(hierarchy(), EXECUTION_NODE_LIMIT_V1)
        .expect("authored gray reference hierarchy should compile");
    let CompiledTargetSelectionV1::Computed(selection) = &owner.owner_generation.target_selection
    else {
        panic!()
    };
    assert_eq!(selection.components.len(), 1);
    assert_eq!(selection.total_budget, EXECUTION_NODE_LIMIT_V1);
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("compiled reference fixture should instantiate observation stream 8");
    for (revision, backdrop) in [(1, 255), (2, 0), (3, 255)] {
        session
            .prepare_update(update(revision, backdrop))
            .expect("well-formed fixture observation should be admitted")
            .commit();
        let verified = session
            .state()
            .current_verified()
            .expect("useful hierarchy solution")
            .computed_for_test();
        let values = verified
            .arena
            .storage
            .outputs
            .iter()
            .map(|output| output.paint.source().bytes()[0])
            .collect::<Vec<_>>();
        if backdrop == 255 {
            assert_eq!(values, [68, 102]);
        } else {
            let contrast = crate::color_intent::reference_transport::contrast_ratio;
            assert!(contrast(Srgb8::new([values[0]; 3]), Srgb8::new([0; 3])) > 9.0);
            assert_eq!(verified.optimality(), ComputedOptimalityV1::Exact);
            assert!(
                verified.search.visited < 4096,
                "gray hierarchy should prune: {:?}",
                verified.search
            );
        }
        let evidence = verified
            .arena
            .storage
            .relation_members
            .iter()
            .find_map(|member| match member {
                ProgramRelationMemberEvidenceV1::TonalHierarchy {
                    measurement: CoreRelationMeasurementV1::TonalHierarchy(value),
                    ..
                } => Some(*value),
                _ => None,
            })
            .expect("verified hierarchy fixture should include tonal-hierarchy evidence");
        assert!(evidence.satisfied());
        let contrast = crate::color_intent::reference_transport::contrast_ratio;
        assert_eq!(
            evidence.required_ratio(),
            contrast(Srgb8::new([68; 3]), Srgb8::new([255; 3]))
                / contrast(Srgb8::new([102; 3]), Srgb8::new([255; 3]))
        );
    }
}

fn compile_reference_composition(
    mut p: Program<Wcag22Srgb8V1>,
    reverse: bool,
) -> CompiledProgram<Wcag22Srgb8V1> {
    if reverse {
        p.targets.reverse();
        p.paints.reverse();
        p.surfaces.reverse();
        p.occurrences.reverse();
        p.constraints.hard.reverse();
    }
    p.assignment = Some(p.targets.iter().map(|target| target.id).collect());
    p.computed_budget = Some(EXECUTION_NODE_LIMIT_V1);
    p.compile().expect("reference composition compiles")
}

#[test]
fn explicit_point_tone_priority_survives_a_redundant_reference_constraint() {
    let gray = |value| Srgb8::new([value; 3]);
    let separation = |id, a, b, minimum| {
        ConstraintInvocation::pair_separation(
            ConstraintId::new(id),
            DirectedRelationV1::try_new(OccurrenceId::new(a), vec![OccurrenceId::new(b)])
                .expect("distinct uses"),
            VisibleSeparationBoundsV1::new(minimum, 2.0).expect("valid separation"),
        )
    };
    let expected = (0..=255_u8)
        .filter(|&b| squared_distance(lab(gray(124)), lab(gray(b))).sqrt() >= 0.20)
        .min_by(|&a, &b| {
            squared_distance(lab(gray(a)), lab(gray(132)))
                .total_cmp(&squared_distance(lab(gray(b)), lab(gray(132))))
        })
        .expect("feasible second use at the requested first tone");
    for reverse in [false, true] {
        for connected in [false, true] {
            let mut p = hierarchy();
            p.targets = vec![color(10, 5, 124, 0), color(20, 15, 132, 1)];
            for target in &mut p.targets {
                let TargetIntentV1::Computed(value) = &mut target.intent else {
                    unreachable!()
                };
                value.appearance = Some(ColorAppearanceV1::Authored);
            }
            let TargetIntentV1::Computed(first) = &mut p.targets[0].intent else {
                unreachable!()
            };
            let tone = lab(gray(124))[0];
            first.intent.as_mut().expect("color use").tone = Some(ToneIntentV1::Curve(
                ToneCurveV1::new(2, vec![[0.0, tone], [1.0, tone]]).expect("constant tone"),
            ));
            p.constraints.hard = vec![separation(30, 5, 15, 0.20)];
            let mut extra = color(40, 45, 0, 2);
            let TargetIntentV1::Computed(value) = &mut extra.intent else {
                unreachable!()
            };
            value.domain = SourceDomainV1::Gray { lower: 0, upper: 5 };
            p.targets.push(extra);
            p.paints.push(Paint::Solid {
                id: PaintId::new(43),
                target: TargetId::new(40),
            });
            p.occurrences.push(Occurrence::new(
                OccurrenceId::new(45),
                PaintId::new(43),
                SurfaceId::new(4),
                CompositionProfile::EncodedSrgb8SourceOverV1,
                p.occurrences[0].context,
            ));
            p.outputs
                .push(OutputBinding::new(OutputSlotId::new(47), PaintId::new(43)));
            if connected {
                p.constraints.hard.push(separation(50, 5, 45, 0.05));
            }
            let owner = compile_reference_composition(p, reverse);
            let mut session = owner
                .instantiate(ObservationStreamId::new(8))
                .expect("session");
            session
                .prepare_update(update(1, 255))
                .expect("observation")
                .commit();
            let frame = session
                .state()
                .current_verified()
                .expect("feasible composition")
                .computed_for_test();
            let outputs = &frame.arena.storage.outputs;
            assert_eq!(
                [
                    outputs[0].paint.source(),
                    outputs[1].paint.source(),
                    outputs[2].paint.source()
                ],
                [gray(124), gray(expected), gray(0)],
                "reverse={reverse}, connected={connected}"
            );
        }
    }
}

#[test]
fn reference_peers_tone_selects_the_nearest_feasible_surface_across_polarities() {
    // Enumerate the physical neutral feasibility envelope independently of the
    // search. A surface in the middle cannot host both levels of text at the
    // required ratio and minimum contrast, even though each may fit alone.
    let luma = |gray: u8| {
        let s = f64::from(gray) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let cr = |a: u8, b: u8| (luma(a.max(b)) + 0.05) / (luma(a.min(b)) + 0.05);
    let ratio = cr(23, 255) / cr(96, 255);
    let feasible = |background: u8| {
        [false, true].into_iter().any(|lighter| {
            let mut candidates = (0..=255_u8)
                .filter(|&gray| {
                    (if lighter {
                        gray > background
                    } else {
                        gray < background
                    }) && cr(gray, background) >= 4.5
                })
                .map(|gray| cr(gray, background));
            let Some(first) = candidates.next() else {
                return false;
            };
            let (low, high) = candidates.fold((first, first), |(low, high), contrast| {
                (low.min(contrast), high.max(contrast))
            });
            high / low >= ratio
        })
    };
    let nearest = |tone: f64| {
        (0..=255_u8)
            .filter(|&gray| feasible(gray))
            .min_by(|&a, &b| {
                (luma(a).cbrt() - tone)
                    .abs()
                    .total_cmp(&(luma(b).cbrt() - tone).abs())
            })
            .expect("nonempty feasibility envelope")
    };
    for reverse in [false, true] {
        let mut p = hierarchy();
        p.targets = vec![color(10, 5, 23, 0), color(20, 15, 96, 1)];
        for (index, (id, paint, occurrence, surface, anchor, dark, light, parent)) in [
            (40, 43, 45, 44, 242, 0.23, 0.96, 4),
            (50, 53, 55, 54, 255, 0.31, 1.0, 44),
        ]
        .into_iter()
        .enumerate()
        {
            let mut target = color(id, occurrence, anchor, 2 + index as u64);
            let TargetIntentV1::Computed(value) = &mut target.intent else {
                unreachable!()
            };
            value.intent.as_mut().expect("computed color intent").tone = Some(ToneIntentV1::Curve(
                ToneCurveV1::new(2, vec![[0.0, dark], [1.0, light]])
                    .expect("finite authored tone curve"),
            ));
            p.targets.push(target);
            p.paints.push(Paint::Solid {
                id: PaintId::new(paint),
                target: TargetId::new(id),
            });
            p.occurrences.push(Occurrence::new(
                OccurrenceId::new(occurrence),
                PaintId::new(paint),
                SurfaceId::new(parent),
                CompositionProfile::EncodedSrgb8SourceOverV1,
                p.occurrences[0].context,
            ));
            p.surfaces.push(Surface::FromOccurrence {
                id: SurfaceId::new(surface),
                occurrence: OccurrenceId::new(occurrence),
            });
            p.outputs.push(OutputBinding::new(
                OutputSlotId::new(id + 7),
                PaintId::new(paint),
            ));
            let members = [60 + 20 * index as u32, 70 + 20 * index as u32];
            for (member, gray) in members.into_iter().zip([23, 96]) {
                let occurrence = OccurrenceId::new(member + 5);
                let paint = PaintId::new(member + 3);
                p.targets
                    .push(color(member, member + 5, gray, u64::from(member)));
                p.paints.push(Paint::Solid {
                    id: paint,
                    target: TargetId::new(member),
                });
                p.occurrences.push(Occurrence::new(
                    occurrence,
                    paint,
                    SurfaceId::new(surface),
                    CompositionProfile::EncodedSrgb8SourceOverV1,
                    p.occurrences[0].context,
                ));
                p.outputs
                    .push(OutputBinding::new(OutputSlotId::new(member + 7), paint));
                p.constraints
                    .hard
                    .push(ConstraintInvocation::visible_unary_hard(
                        ConstraintId::new(member + 6),
                        occurrence,
                        Wcag22CriterionV1::Sc143TextDefault,
                    ));
            }
            p.constraints
                .hard
                .push(ConstraintInvocation::preserve_tonal_hierarchy(
                    ConstraintId::new(100 + index as u32),
                    members.map(|id| OccurrenceId::new(id + 5)).to_vec(),
                ));
        }
        for target in &mut p.targets {
            let TargetIntentV1::Computed(value) = &mut target.intent else {
                unreachable!()
            };
            value.domain = SourceDomainV1::Gray {
                lower: 0,
                upper: 255,
            };
        }
        let owner = compile_reference_composition(p, reverse);
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .expect("session");
        for (revision, canvas) in [(1, 0), (2, 22), (3, 217), (4, 255), (5, 22)] {
            session
                .prepare_update(update(revision, canvas))
                .expect("observation")
                .commit();
            let frame = session
                .state()
                .current_verified()
                .expect("readable composition")
                .computed_for_test();
            let values = &frame.arena.storage.outputs;
            let surfaces = [
                values[2].paint.source().bytes()[0],
                values[3].paint.source().bytes()[0],
            ];
            let tone = luma(canvas).cbrt();
            let expected = [
                nearest(0.23 + tone * (0.96 - 0.23)),
                nearest(0.31 + tone * (1.0 - 0.31)),
            ];
            assert_eq!(surfaces, expected, "canvas={canvas}, {:?}", frame.search);
        }
    }
}

#[test]
fn orange_source_identity_survives_a_neutral_reference_appearance() {
    use crate::observation::{ObservationPayloadInput, SurfaceInputBinding};
    let anchor = Srgb8::new([255, 128, 0]);
    let identity = ColorIdentityDomainV1::new(anchor, false, IdentityOptionsV1::default())
        .expect("orange fixture anchor should define a valid identity domain");
    let mut value = ComputedTargetV1::color(
        anchor,
        2.0,
        ColorUseIntentV1 {
            identity,
            appearance: Some(OccurrenceId::new(5)),
            tone: None,
        },
    );
    value.appearance = Some(ColorAppearanceV1::Reference);
    let mut p = program(
        Target::new(TargetId::new(10), TargetIntentV1::Computed(value)),
        Wcag22CriterionV1::Sc143TextDefault,
        Wcag22Srgb8V1,
    );
    p.constraints = ConstraintSet::new(vec![], vec![]);
    p.reference_inputs = Some(vec![(
        SurfaceInputPortId::new(2),
        Srgb8::new([0, 127, 255]),
    )]);
    p.opacities
        .push(OpacityInput::new(OpacityInputId::new(50), 0.5));
    p.paints.push(Paint::Opacity {
        id: PaintId::new(51),
        source: PaintId::new(3),
        opacity: OpacityInputId::new(50),
    });
    p.occurrences[0].subject = PaintId::new(51);
    p.outputs[0] = OutputBinding::new(OutputSlotId::new(7), PaintId::new(51));
    let owner = compile_assignment(p, 4096)
        .expect("orange source on a complementary reference backdrop should compile");
    let CompiledTargetSelectionV1::Computed(selection) = &owner.owner_generation.target_selection
    else {
        panic!()
    };
    assert_eq!(
        selection.targets[0].effective_anchor(),
        Srgb8::new([128; 3])
    );
    assert_eq!(
        selection.targets[0]
            .effective_intent()
            .expect("compiled color fixture should retain source-identity intent")
            .identity,
        identity
    );
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("compiled reference fixture should instantiate observation stream 8");
    for (revision, backdrop) in [(1, [0, 127, 255]), (2, [255; 3]), (3, [0, 127, 255])] {
        let mut observed = update(revision, 255);
        let ObservationPayloadInput::Scenarios(scenarios) = &mut observed.payload else {
            panic!()
        };
        scenarios.scenarios[0].bindings[0] = SurfaceInputBinding::new(
            SurfaceInputPortId::new(2),
            ColorSignal::from_srgb8(Srgb8::new(backdrop)),
        );
        session
            .prepare_update(observed)
            .expect("well-formed fixture observation should be admitted")
            .commit();
        let verified = session
            .state()
            .current_verified()
            .expect("orange material fixture should yield a verified color on each tested backdrop")
            .computed_for_test();
        let source = verified.arena.storage.outputs[0].paint.source();
        assert!(
            identity.contains(source),
            "source material must remain orange: {source:?}"
        );
        if backdrop == [0, 127, 255] {
            assert_eq!(source, anchor);
            assert_eq!(verified.optimality(), ComputedOptimalityV1::Exact);
        } else {
            assert!(
                !source.is_achromatic(),
                "neutral appearance is not a neutral source"
            );
        }
    }
}

#[test]
fn invalid_reference_and_order_are_compile_errors() {
    for kind in 0..5 {
        let mut p = hierarchy();
        match kind {
            0 => p.reference_inputs = None,
            1 => p.reference_inputs = Some(vec![]),
            2 => p
                .reference_inputs
                .as_mut()
                .expect("hierarchy fixture should contain authored reference bindings")
                .push((SurfaceInputPortId::new(2), Srgb8::new([255; 3]))),
            3 => {
                p.constraints
                    .hard
                    .last_mut()
                    .expect("hierarchy fixture should end with a tonal-hierarchy constraint")
                    .body = ProgramConstraintBodyV1::ComputedVisibleRelation {
                    occurrences: vec![OccurrenceId::new(15), OccurrenceId::new(5)],
                    invocation: CoreComputedVisibleRelationInvocationV1::PreserveTonalHierarchy,
                }
            }
            _ => {
                p.constraints
                    .hard
                    .last_mut()
                    .expect("hierarchy fixture should end with a tonal-hierarchy constraint")
                    .body = ProgramConstraintBodyV1::ComputedVisibleRelation {
                    occurrences: vec![OccurrenceId::new(5), OccurrenceId::new(5)],
                    invocation: CoreComputedVisibleRelationInvocationV1::PreserveTonalHierarchy,
                }
            }
        }
        assert!(matches!(
            compile_assignment(p, 1024),
            Err(ProgramCompileError::InvalidComputedAssignment(_))
        ));
    }
}

#[test]
fn reference_map_and_relation_order_are_semantic_but_declaration_order_is_not() {
    let owner = compile_assignment(hierarchy(), 1024)
        .expect("authored gray reference hierarchy should compile");
    let mut p = hierarchy();
    p.targets.reverse();
    p.paints.reverse();
    p.occurrences.reverse();
    p.outputs.reverse();
    p.constraints.hard.reverse();
    let permuted =
        compile_assignment(p, 1024).expect("permuted hierarchy declarations should compile");
    assert_eq!(owner.content_identity(), permuted.content_identity());
    let mut p = hierarchy();
    p.reference_inputs
        .as_mut()
        .expect("hierarchy fixture should contain authored reference bindings")[0]
        .1 = Srgb8::new([240; 3]);
    let changed = compile_assignment(p, 1024)
        .expect("hierarchy with an altered authored reference should compile");
    assert_ne!(owner.content_identity(), changed.content_identity());
}

#[test]
fn opaque_endpoints_keep_the_computed_backdrop_in_the_relation_component() {
    let mut p = hierarchy();
    p.targets.push(color(40, 45, 255, 2));
    p.paints.push(Paint::Solid {
        id: PaintId::new(43),
        target: TargetId::new(40),
    });
    p.occurrences.push(Occurrence::new(
        OccurrenceId::new(45),
        PaintId::new(43),
        SurfaceId::new(4),
        CompositionProfile::EncodedSrgb8SourceOverV1,
        p.occurrences[0].context,
    ));
    p.surfaces.push(Surface::FromOccurrence {
        id: SurfaceId::new(44),
        occurrence: OccurrenceId::new(45),
    });
    p.occurrences[0].against = SurfaceId::new(44);
    p.occurrences[1].against = SurfaceId::new(44);
    p.outputs
        .push(OutputBinding::new(OutputSlotId::new(47), PaintId::new(43)));
    let owner = compile_assignment(p, 1024)
        .expect("hierarchy with a computed shared backdrop should compile");
    let CompiledTargetSelectionV1::Computed(selection) = &owner.owner_generation.target_selection
    else {
        panic!()
    };
    assert_eq!(selection.components.len(), 1);
    assert_eq!(selection.components[0].targets.len(), 3);
}

fn singleton(anchor: Srgb8, reference: u8, alpha: f64) -> Program<Wcag22Srgb8V1> {
    let mut target = color(10, 5, anchor.bytes()[0], 0);
    let TargetIntentV1::Computed(value) = &mut target.intent else {
        unreachable!()
    };
    value.anchor = anchor;
    value
        .intent
        .as_mut()
        .expect("color fixture should carry source-identity intent")
        .identity = ColorIdentityDomainV1::new(anchor, false, IdentityOptionsV1::default())
        .expect("singleton anchor should define a valid source identity");
    let mut p = program(target, Wcag22CriterionV1::Sc143TextDefault, Wcag22Srgb8V1);
    p.constraints = ConstraintSet::new(vec![], vec![]);
    p.reference_inputs = Some(vec![(
        SurfaceInputPortId::new(2),
        Srgb8::new([reference; 3]),
    )]);
    if alpha != 1.0 {
        p.opacities
            .push(OpacityInput::new(OpacityInputId::new(50), alpha));
        p.paints.push(Paint::Opacity {
            id: PaintId::new(51),
            source: PaintId::new(3),
            opacity: OpacityInputId::new(50),
        });
        p.occurrences[0].subject = PaintId::new(51);
        p.outputs[0] = OutputBinding::new(OutputSlotId::new(7), PaintId::new(51));
    }
    p
}

#[test]
fn redundant_reference_relation_preserves_continuous_translucent_tone() {
    let gray = |value| Srgb8::new([value; 3]);
    let tone = 0.6012_f64;
    let expected = (0..=255_u8)
        .min_by(|&a, &b| {
            let loss = |source: u8| {
                let encoded = (f64::from(source) + 255.0) / 510.0;
                (((encoded + 0.055) / 1.055).powf(2.4).cbrt() - tone).abs()
            };
            loss(a).total_cmp(&loss(b))
        })
        .expect("nonempty neutral domain");
    assert_eq!(expected, 2);

    for reverse in [false, true] {
        for connected in [false, true] {
            let mut p = singleton(gray(64), 255, 0.5);
            let TargetIntentV1::Computed(first) = &mut p.targets[0].intent else {
                unreachable!()
            };
            first.intent.as_mut().expect("color use").tone = Some(ToneIntentV1::Curve(
                ToneCurveV1::new(2, vec![[0.0, tone], [1.0, tone]]).expect("constant tone"),
            ));
            p.targets.push(color(20, 15, 64, 1));
            p.paints.push(Paint::Solid {
                id: PaintId::new(13),
                target: TargetId::new(20),
            });
            p.occurrences.push(Occurrence::new(
                OccurrenceId::new(15),
                PaintId::new(13),
                SurfaceId::new(4),
                CompositionProfile::EncodedSrgb8SourceOverV1,
                p.occurrences[0].context,
            ));
            p.outputs
                .push(OutputBinding::new(OutputSlotId::new(17), PaintId::new(13)));
            if connected {
                p.constraints
                    .hard
                    .push(ConstraintInvocation::pair_separation(
                        ConstraintId::new(30),
                        DirectedRelationV1::try_new(
                            OccurrenceId::new(5),
                            vec![OccurrenceId::new(15)],
                        )
                        .expect("distinct uses"),
                        VisibleSeparationBoundsV1::new(0.0, 2.0).expect("redundant separation"),
                    ));
            }
            let owner = compile_reference_composition(p, reverse);
            let mut session = owner
                .instantiate(ObservationStreamId::new(8))
                .expect("session");
            session
                .prepare_update(update(1, 255))
                .expect("observation")
                .commit();
            let frame = session
                .state()
                .current_verified()
                .expect("feasible composition")
                .computed_for_test();
            let outputs = &frame.arena.storage.outputs;
            assert_eq!(
                [outputs[0].paint.source(), outputs[1].paint.source()],
                [gray(expected), gray(64)],
                "reverse={reverse}, connected={connected}"
            );
        }
    }
}

#[test]
fn reference_real_neutral_tints_keep_strength_without_a_readability_floor() {
    use crate::color_intent::reference_transport::contrast_ratio;
    for (anchor, reference, backdrop) in [
        ([16, 16, 18], 255, 0),
        ([246, 248, 250], 0, 255),
        ([254, 254, 255], 0, 255),
        ([32, 32, 33], 255, 0),
    ] {
        let owner = compile_assignment(
            singleton(Srgb8::new(anchor), reference, 1.0),
            EXECUTION_NODE_LIMIT_V1,
        )
        .expect("real near-neutral reference fixture should compile");
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .expect("compiled reference fixture should instantiate observation stream 8");
        session
            .prepare_update(update(1, backdrop))
            .expect("well-formed fixture observation should be admitted")
            .commit();
        let verified = session
            .state()
            .current_verified()
            .expect("near-neutral reference fixture should yield a verified color")
            .computed_for_test();
        let value = verified.values[0];
        let reference_cr = contrast_ratio(Srgb8::new(anchor), Srgb8::new([reference; 3]));
        let actual_cr = contrast_ratio(value, Srgb8::new([backdrop; 3]));
        assert!(
            actual_cr / reference_cr > 0.95,
            "{anchor:?} -> {value:?}, CR={actual_cr}/{reference_cr}, {:?}",
            verified.search
        );
        assert!(verified.search.visited <= EXECUTION_NODE_LIMIT_V1);
    }
}

#[test]
fn explicit_tone_reports_override_without_implicit_capacity() {
    let mut p = singleton(Srgb8::new([16; 3]), 255, 1.0);
    let TargetIntentV1::Computed(target) = &mut p.targets[0].intent else {
        unreachable!()
    };
    target
        .intent
        .as_mut()
        .expect("color fixture should carry source-identity intent")
        .tone = Some(ToneIntentV1::Curve(
        ToneCurveV1::new(2, vec![[0.0, 0.5], [1.0, 0.5]])
            .expect("constant midpoint tone fixture should form a valid curve"),
    ));
    let owner = compile_assignment(p, 4096).expect("explicit midpoint tone fixture should compile");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("compiled reference fixture should instantiate observation stream 8");
    session
        .prepare_update(update(1, 0))
        .expect("well-formed fixture observation should be admitted")
        .commit();
    let verified = session
        .state()
        .current_verified()
        .expect("explicit midpoint tone fixture should yield a verified color")
        .computed_for_test();
    assert!((lab(verified.values[0])[0] - 0.5).abs() < 0.003);
    let report = &verified
        .reference_selections()
        .expect("verified reference-color fixture should expose selection evidence")[0];
    assert_eq!(
        report.preference(),
        crate::program_wire::ProgramReferencePreferenceV1::ExplicitTone
    );
    assert_eq!(report.capacity(), None);
    assert_eq!(verified.optimality(), ComputedOptimalityV1::Exact);
}

#[test]
fn explicit_reference_tone_retains_lightness_below_rgb8_resolution() {
    let lightness = 0.001_f64;
    let mut p = singleton(Srgb8::new([0; 3]), 255, 1.0);
    let TargetIntentV1::Computed(target) = &mut p.targets[0].intent else {
        unreachable!("singleton fixture declares a computed target")
    };
    target.max_delta_bits = 0.0_f64.to_bits();
    target
        .intent
        .as_mut()
        .expect("color fixture has intent")
        .tone = Some(ToneIntentV1::Curve(
        ToneCurveV1::new(2, vec![[0.0, lightness], [1.0, lightness]])
            .expect("constant finite tone is valid"),
    ));
    let owner = compile_assignment(p, 4096).expect("black reference fixture compiles");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("reference fixture instantiates");
    session
        .prepare_update(update(1, 255))
        .expect("well-formed authored observation is admitted")
        .commit();
    let verified = session
        .state()
        .current_verified()
        .expect("zero maxChange preserves authored black")
        .computed_for_test();
    assert_eq!(&*verified.values, &[Srgb8::new([0; 3])]);
    let reports = verified
        .reference_selections()
        .expect("reference evidence exists");
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].capacity(), None);
    assert_eq!(
        reports[0].cases()[0].virtual_distance_squared(),
        lightness * lightness
    );
    assert_eq!(verified.optimality(), ComputedOptimalityV1::Exact);
}

#[test]
fn reference_chain_prunes_unavoidable_strength_loss() {
    for count in [1, 2, 4, 8] {
        let mut p = singleton(Srgb8::new([17; 3]), 255, 1.0);
        for index in 1..count {
            let offset = index as u32 * 10;
            p.targets.push(color(
                10 + offset,
                5 + offset,
                if index % 2 == 0 { 17 } else { 221 },
                index as u64,
            ));
            p.paints.push(Paint::Solid {
                id: PaintId::new(3 + offset),
                target: TargetId::new(10 + offset),
            });
            p.surfaces.push(Surface::FromOccurrence {
                id: SurfaceId::new(4 + offset),
                occurrence: OccurrenceId::new(5 + offset - 10),
            });
            p.occurrences.push(Occurrence::new(
                OccurrenceId::new(5 + offset),
                PaintId::new(3 + offset),
                SurfaceId::new(4 + offset),
                CompositionProfile::EncodedSrgb8SourceOverV1,
                p.occurrences[0].context,
            ));
            p.outputs.push(OutputBinding::new(
                OutputSlotId::new(7 + offset),
                PaintId::new(3 + offset),
            ));
        }
        let owner = compile_assignment(p, EXECUTION_NODE_LIMIT_V1)
            .expect("authored reference chain should compile");
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .expect("compiled reference fixture should instantiate observation stream 8");
        session
            .prepare_update(update(1, 136))
            .expect("well-formed fixture observation should be admitted")
            .commit();
        let verified = session
            .state()
            .current_verified()
            .expect("reference chain should yield a verified assignment under the test budget")
            .computed_for_test();
        assert_eq!(
            verified.optimality(),
            ComputedOptimalityV1::Exact,
            "chain n={count}: {:?}",
            verified.search
        );
        assert!(
            verified.search.visited < 4096 * count as u64,
            "chain n={count}: {:?}",
            verified.search
        );
    }
}

#[test]
fn visible_lightness_order_keeps_translucent_adaptive_palette_stops_in_order() {
    let anchors = [[128, 0, 38], [227, 26, 28]].map(Srgb8::new);
    let mut p = hierarchy();
    p.opacities
        .push(OpacityInput::new(OpacityInputId::new(50), 0.7));
    for (index, anchor) in anchors.into_iter().enumerate() {
        let TargetIntentV1::Computed(target) = &mut p.targets[index].intent else {
            unreachable!()
        };
        target.anchor = anchor;
        target.intent.as_mut().expect("color").identity =
            ColorIdentityDomainV1::new(anchor, false, IdentityOptionsV1::default())
                .expect("the sRGB palette stop defines a valid identity");
        let offset = index as u32 * 10;
        let paint = PaintId::new(51 + offset);
        p.paints.push(Paint::Opacity {
            id: paint,
            source: PaintId::new(3 + offset),
            opacity: OpacityInputId::new(50),
        });
        p.occurrences[index].subject = paint;
        p.occurrences[index].composition = CompositionProfile::RasterSrgb8SourceOverV1;
        p.outputs[index] = OutputBinding::new(OutputSlotId::new(7 + offset), paint);
    }
    p.constraints.hard = vec![
        ConstraintInvocation::visible_lightness_order(
            ConstraintId::new(30),
            OccurrenceId::new(5),
            OccurrenceId::new(15),
            false,
        )
        .expect("the order connects the two palette stops"),
    ];
    let owner = compile_reference_composition(p, false);
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("session");
    let mut actual = vec![];
    for (i, gray) in [255, 114, 112, 114, 255].into_iter().enumerate() {
        session
            .prepare_update(update(i as u64 + 1, gray))
            .expect("the gray update supplies the declared surface")
            .commit();
        let verified = session
            .state()
            .current_verified()
            .expect("ordered pair feasible");
        let values = &verified.computed_for_test().values;
        let visible = values
            .iter()
            .map(|rgb| {
                Srgb8::new(
                    crate::composition::source_over_srgb8(rgb.bytes(), 0.7, [gray; 3])
                        .expect("the palette material has valid opacity"),
                )
            })
            .collect::<Vec<_>>();
        let m = crate::constraints::ProgramVisibleLightnessOrderMeasurementV1::between(
            visible[0],
            visible[1],
            [3, 3],
            false,
        );
        assert!(m.delta_bounds()[0] > 0.0, "{gray} {values:?} {m:?}");
        actual.push(values.to_vec());
    }
    assert_eq!(actual[0], anchors);
    assert_eq!(actual[0], actual[4]);
    assert_eq!(actual[1], actual[3]);
    assert!(
        actual[1] != actual[0] || actual[2] != actual[0],
        "both stops are adaptive"
    );
}
