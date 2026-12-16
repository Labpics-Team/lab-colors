use super::tests::{compile_assignment, program, rgb, target, update};
use super::*;
use crate::observation::{ObservationPayloadInput, Revision, ScenarioId};
use crate::session::SessionUpdateError;

fn independent_program(
    evaluator: crate::constraints::CountingProgramWcag22Srgb8V1,
    shared_input: bool,
) -> Program<crate::constraints::CountingProgramWcag22Srgb8V1> {
    let mut p = program(
        target(10, 150, 0, 255, 0),
        Wcag22CriterionV1::Sc143TextDefault,
        evaluator,
    );
    p.targets.push(target(20, 68, 0, 255, 1));
    p.paints.push(Paint::Solid {
        id: PaintId::new(13),
        target: TargetId::new(20),
    });
    if !shared_input {
        p.observation_group
            .surface_input_ports
            .push(SurfaceInputPortId::new(12));
        p.surfaces.push(Surface::Input {
            id: SurfaceId::new(14),
            input: SurfaceInputPortId::new(12),
        });
    }
    p.occurrences.push(Occurrence::new(
        OccurrenceId::new(15),
        PaintId::new(13),
        SurfaceId::new(if shared_input { 4 } else { 14 }),
        CompositionProfile::EncodedSrgb8SourceOverV1,
        p.occurrences[0].context,
    ));
    p.constraints
        .hard
        .push(ConstraintInvocation::visible_unary_hard(
            ConstraintId::new(16),
            OccurrenceId::new(15),
            Wcag22CriterionV1::Sc143TextDefault,
        ));
    p.outputs
        .push(OutputBinding::new(OutputSlotId::new(17), PaintId::new(13)));
    p
}

fn independent_update(
    revision: u64,
    rows: &[(u8, u8)],
) -> crate::observation::ObservationUpdateInput {
    use crate::observation::{ObservedScenarioSetInput, ScenarioInput, SurfaceInputBinding};
    let mut observed = update(revision, 0);
    observed.payload = ObservationPayloadInput::Scenarios(ObservedScenarioSetInput {
        scenarios: rows
            .iter()
            .enumerate()
            .map(|(index, &(a, b))| ScenarioInput {
                id: ScenarioId::new(index as u32 + 90),
                bindings: [(2, a), (12, b)]
                    .into_iter()
                    .map(|(port, gray)| {
                        SurfaceInputBinding::new(
                            SurfaceInputPortId::new(port),
                            ColorSignal::from_srgb8(Srgb8::new([gray; 3])),
                        )
                    })
                    .collect(),
            })
            .collect(),
    });
    observed
}

#[test]
fn changed_component_only_searches_its_own_inputs() {
    let calls = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let solo_calls = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let owner = compile_assignment(independent_program(calls.clone(), false), 300)
        .expect("independent program");
    let solo = compile_assignment(
        program(
            target(10, 150, 0, 255, 0),
            Wcag22CriterionV1::Sc143TextDefault,
            solo_calls.clone(),
        ),
        300,
    )
    .expect("standalone A");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("session");
    let mut standalone = solo
        .instantiate(ObservationStreamId::new(8))
        .expect("standalone session");
    session
        .prepare_update(independent_update(1, &[(0, 0)]))
        .expect("initial")
        .commit();
    standalone
        .prepare_update(update(1, 0))
        .expect("initial A")
        .commit();
    let old = session
        .state()
        .current_verified()
        .expect("verified")
        .computed_for_test();
    let old_values = old.values.clone();
    let before = calls.calls().len();
    let solo_before = solo_calls.calls().len();
    session
        .prepare_update(independent_update(2, &[(255, 0)]))
        .expect("only A changes")
        .commit();
    standalone
        .prepare_update(update(2, 255))
        .expect("A changes")
        .commit();
    let current = session
        .state()
        .current_verified()
        .expect("verified")
        .computed_for_test();
    assert_ne!(current.values[0], old_values[0]);
    assert_eq!(current.values[0], rgb(&standalone));
    assert_eq!(current.values[1], old_values[1]);
    assert_eq!(
        calls.calls().len() - before,
        solo_calls.calls().len() - solo_before + 1,
        "unchanged B performs only final verification, even while A searches"
    );

    drop(
        session
            .prepare_update(independent_update(3, &[(255, 255)]))
            .expect("discarded B proposal"),
    );
    let before = calls.calls().len();
    let solo_before = solo_calls.calls().len();
    session
        .prepare_update(independent_update(3, &[(0, 0)]))
        .expect("restore committed tuple")
        .commit();
    standalone
        .prepare_update(update(3, 0))
        .expect("A changes again")
        .commit();
    assert_eq!(
        calls.calls().len() - before,
        solo_calls.calls().len() - solo_before + 1,
        "partial reuse must restore B after a discarded proposal, while A searches"
    );
    assert_eq!(
        session
            .state()
            .current_verified()
            .expect("verified")
            .computed_for_test()
            .values[1],
        old_values[1]
    );
    CORRUPT_FINAL_SOURCE.with(|value| value.set(Some(Srgb8::new([255; 3]))));
    assert!(matches!(
        session.prepare_update(independent_update(4, &[(255, 0)])),
        Err(SessionUpdateError::Plan(
            ProgramSessionEvaluationError::FinalRecheckViolation { .. }
        ))
    ));
    let retained = session
        .state()
        .current_verified()
        .expect("failed proposal retains the committed snapshot")
        .computed_for_test();
    assert_eq!(retained.observation.revision(), Revision::new(3));
    assert_eq!(retained.values[0], rgb(&standalone));
    assert_eq!(retained.values[1], old_values[1]);
    let before = calls.calls().len();
    let solo_before = solo_calls.calls().len();
    session
        .prepare_update(independent_update(4, &[(255, 0)]))
        .expect("recover failed partial recheck")
        .commit();
    standalone
        .prepare_update(update(4, 255))
        .expect("standalone A changes")
        .commit();
    assert_eq!(
        calls.calls().len() - before,
        solo_calls.calls().len() - solo_before + 1,
        "failed partial proposal cannot cache A; B only needs final verification"
    );
}

use crate::observation::{ObservedOpacitiesV1, SchemaOrderedScenarioSourceV1};

struct WhiteSurface(ObservedOpacitiesV1);
impl SchemaOrderedScenarioSourceV1 for WhiteSurface {
    fn materials(&self) -> Option<&ObservedOpacitiesV1> {
        Some(&self.0)
    }
    fn scenario_count(&self) -> usize {
        1
    }
    fn scenario_id(&self, _: usize) -> ScenarioId {
        ScenarioId::new(9)
    }
    fn value_count(&self, _: usize) -> usize {
        1
    }
    fn value(&self, _: usize, _: usize) -> Srgb8 {
        Srgb8::new([255; 3])
    }
}

fn resolve_materials<const N: usize>(
    session: &mut Session<ProgramSessionPlan<crate::constraints::CountingProgramWcag22Srgb8V1>>,
    calls: &crate::constraints::CountingProgramWcag22Srgb8V1,
    revision: u64,
    alphas: [f64; N],
) -> (Option<Box<[Srgb8]>>, usize) {
    let surface = WhiteSurface(
        alphas
            .map(|value| AdmittedOpacityV1::new(value).expect("fixture opacity in [0, 1]"))
            .as_slice()
            .into(),
    );
    let before = calls.calls().len();
    session
        .prepare_schema_ordered(Revision::new(revision), &surface, &mut Vec::new())
        .expect("complete material observation")
        .commit();
    let values = session
        .state()
        .current_verified()
        .map(|frame| frame.computed_for_test().values.clone());
    (values, calls.calls().len() - before)
}

#[test]
fn material_history_reuses_independent_nested_paints_and_rechecks_the_frame() {
    let calls = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let mut p = independent_program(calls.clone(), true);
    p.targets[1] = target(20, 150, 0, 255, 1);
    // A's changing input is inside another opacity constructor. B shares
    // the same backdrop but has a distinct observed material.
    for (source, paint, port) in [(3, 30, 2), (30, 31, 3), (13, 32, 1)] {
        p.paints.push(Paint::Opacity {
            id: PaintId::new(paint),
            source: PaintId::new(source),
            opacity: OpacityInputId::new(port),
        });
        p.opacities
            .push(OpacityInput::observed(OpacityInputId::new(port), 1.0));
    }
    p.occurrences[0].subject = PaintId::new(31);
    p.occurrences[1].subject = PaintId::new(32);
    let owner = compile_assignment(p, 300).expect("independent materials");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("session with independent materials");
    let mut resolve = |revision, alphas| resolve_materials(&mut session, &calls, revision, alphas);
    let (first, _) = resolve(1, [1.0, 1.0, 1.0]);
    let first = first.expect("both initial paints verified");
    let (a, work_a) = resolve(2, [1.0, 0.8, 1.0]);
    let a = a.expect("verified after changing the first material");
    assert_ne!(a[0], first[0]);
    assert_eq!(a[1], first[1]);
    let (b, work_b) = resolve(3, [0.8, 0.8, 1.0]);
    let b = b.expect("verified after changing the second material");
    assert_eq!(b[0], a[0]);
    assert_ne!(b[1], a[1]);
    assert_eq!(
        work_a, work_b,
        "one equal physical search and one final check per paint"
    );
    assert!(work_b > 2);
    // This complete combination has never occurred. A's original solution
    // is historical, while B is reused from the preceding committed frame.
    let (mixed, work) = resolve(4, [0.8, 1.0, 1.0]);
    assert_eq!(
        mixed.expect("verified combination").as_ref(),
        &[first[0], b[1]]
    );
    assert_eq!(work, 2, "only the two final physical checks");
    assert!(resolve(5, [0.8, 1.0, 0.0]).0.is_none());
    let (recovered, work) = resolve(6, [1.0, 0.8, 1.0]);
    assert_eq!(recovered.expect("verified after refusal"), a);
    assert_eq!(
        work, 2,
        "reuse after refusal still certifies the recovered frame"
    );
}

#[test]
fn shared_observed_input_invalidates_each_dependent_component() {
    let calls = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let owner = compile_assignment(independent_program(calls.clone(), true), 300)
        .expect("shared input program");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("session");
    session
        .prepare_update(update(1, 255))
        .expect("initial")
        .commit();
    let before = session
        .state()
        .current_verified()
        .expect("verified")
        .computed_for_test()
        .values
        .clone();
    let call_count = calls.calls().len();
    session
        .prepare_update(update(2, 0))
        .expect("shared change")
        .commit();
    let current = session
        .state()
        .current_verified()
        .expect("verified")
        .computed_for_test();
    assert!(
        current
            .values
            .iter()
            .zip(before.iter())
            .all(|(new, old)| new != old)
    );
    assert!(
        calls.calls().len() > call_count + 2,
        "both dependent components must search"
    );
}

#[test]
fn reference_reuse_projects_current_cases_and_preserves_unfinished_capacity() {
    use crate::color_intent::IdentityOptionsV1;
    let calls = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let mut p = independent_program(calls.clone(), false);
    for (index, target) in p.targets.iter_mut().enumerate() {
        let anchor = Srgb8::new([if index == 0 { 100 } else { 68 }; 3]);
        let mut declaration = ComputedTargetV1::color(
            anchor,
            2.0,
            ColorUseIntentV1 {
                identity: ColorIdentityDomainV1::new(anchor, false, IdentityOptionsV1::default())
                    .expect("identity"),
                appearance: Some(OccurrenceId::new(if index == 0 { 5 } else { 15 })),
                tone: None,
            },
        );
        declaration.appearance = Some(ColorAppearanceV1::Reference);
        declaration.preference = index as u64;
        target.intent = TargetIntentV1::Computed(declaration);
    }
    // A's unchanged authored paint remains feasible on these very dark inputs.
    p.constraints = ConstraintSet::new(
        vec![
            ConstraintInvocation::visible_unary_hard(
                ConstraintId::new(6),
                OccurrenceId::new(5),
                Wcag22CriterionV1::Sc1411UiComponentOrState,
            ),
            ConstraintInvocation::visible_unary_hard(
                ConstraintId::new(16),
                OccurrenceId::new(15),
                Wcag22CriterionV1::Sc1411UiComponentOrState,
            ),
        ],
        vec![],
    );
    p.reference_inputs = Some(vec![
        (SurfaceInputPortId::new(2), Srgb8::new([255; 3])),
        (SurfaceInputPortId::new(12), Srgb8::new([255; 3])),
    ]);
    let owner = compile_assignment(p, 1).expect("bounded reference program");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("session");
    session
        .prepare_update(independent_update(1, &[(0, 255), (2, 220)]))
        .expect("initial")
        .commit();
    let initial = session
        .state()
        .current_verified()
        .expect("verified")
        .computed_for_test();
    assert_eq!(initial.optimality(), ComputedOptimalityV1::Unfinished);
    let old_reports = initial
        .reference_selections()
        .expect("reference reports")
        .clone();
    let old_cases = old_reports[1].cases().to_vec();
    let capacity = old_reports[1].capacity().expect("capacity");
    assert!(!capacity.complete());
    for (index, rows) in [
        vec![(2, 255), (0, 220)],
        vec![(2, 255), (0, 220), (1, 255)],
        vec![(1, 255), (0, 220), (2, 255), (1, 255)],
    ]
    .iter()
    .enumerate()
    {
        let before = calls.calls().len();
        session
            .prepare_update(independent_update(index as u64 + 2, rows))
            .expect("foreign cases change")
            .commit();
        let current = session
            .state()
            .current_verified()
            .expect("verified")
            .computed_for_test();
        let reports = current.reference_selections().expect("reports");
        let physical_cases = current.observation.physical_case_count();
        assert_eq!(
            calls.calls()[before..]
                .iter()
                .filter(|&&value| value == Srgb8::new([68; 3]))
                .count(),
            physical_cases,
            "B has no search or capacity evaluations beyond fresh final certification"
        );
        assert_eq!(reports[1].capacity(), Some(capacity));
        assert_eq!(current.optimality(), ComputedOptimalityV1::Unfinished);
        assert_eq!(reports[1].cases().len(), physical_cases);
        for case in reports[1].cases() {
            assert_eq!(
                case.actual_backdrop(),
                current
                    .observation
                    .physical_values(case.case_index())
                    .expect("current case")[1]
                    .srgb8()
            );
            assert_eq!(case.actual_visible(), Srgb8::new([68; 3]));
        }
        assert_eq!(
            old_reports[1].cases(),
            old_cases,
            "historical report remains immutable"
        );
    }
}

#[test]
fn repeated_physical_context_keeps_search_quality_and_refreshes_provenance() -> Result<(), String> {
    for (upper, budget, completion) in [
        (3, 3, CompletionV1::BudgetExhausted),
        (255, 300, CompletionV1::Complete),
    ] {
        let evaluator = crate::constraints::CountingProgramWcag22Srgb8V1::default();
        let owner = compile_assignment(
            program(
                target(10, 150, 0, upper, 0),
                Wcag22CriterionV1::Sc143TextDefault,
                evaluator.clone(),
            ),
            budget,
        )
        .map_err(|error| format!("compile: {error:?}"))?;
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .map_err(|error| format!("instantiate: {error:?}"))?;
        session
            .prepare_update(update(1, 255))
            .map_err(|error| format!("initial update: {error:?}"))?
            .commit();
        let first = session
            .state()
            .current_verified()
            .ok_or("initial search must find a usable color")?
            .computed_for_test();
        let selected = rgb(&session);
        let search = first.search;
        assert_eq!(search.completion, completion);
        let calls = evaluator.calls().len();

        let mut observed = update(2, 255);
        let ObservationPayloadInput::Scenarios(scenarios) = &mut observed.payload else {
            return Err("the fixture must contain scenarios".into());
        };
        scenarios.scenarios[0].id = ScenarioId::new(55);
        session
            .prepare_update(observed)
            .map_err(|error| format!("repeated update: {error:?}"))?
            .commit();
        let repeated = session
            .state()
            .current_verified()
            .ok_or("repeated physical context must remain ready")?
            .computed_for_test();
        assert_eq!(rgb(&session), selected);
        assert_eq!(repeated.search, search);
        assert_eq!(repeated.observation.revision(), Revision::new(2));
        assert_eq!(
            repeated.observation.provenance(0),
            Some([ScenarioId::new(55)].as_slice())
        );
        assert_eq!(
            evaluator.calls().len(),
            calls + 1,
            "only fresh physical verification remains"
        );
    }
    Ok(())
}

#[test]
fn repeated_context_restores_discarded_bindings_and_cannot_skip_final_recheck() -> Result<(), String>
{
    let evaluator = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let owner = compile_assignment(
        program(
            target(10, 150, 0, 255, 0),
            Wcag22CriterionV1::Sc143TextDefault,
            evaluator.clone(),
        ),
        300,
    )
    .map_err(|error| format!("compile: {error:?}"))?;
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .map_err(|error| format!("instantiate: {error:?}"))?;
    session
        .prepare_update(update(1, 255))
        .map_err(|error| format!("initial update: {error:?}"))?
        .commit();
    let selected = rgb(&session);
    drop(
        session
            .prepare_update(update(2, 0))
            .map_err(|error| format!("discarded update: {error:?}"))?,
    );
    let calls = evaluator.calls().len();
    session
        .prepare_update(update(2, 255))
        .map_err(|error| format!("restored context: {error:?}"))?
        .commit();
    assert_eq!(rgb(&session), selected);
    assert_eq!(evaluator.calls().len(), calls + 1);

    CORRUPT_FINAL_SOURCE.with(|value| value.set(Some(Srgb8::new([255; 3]))));
    assert!(matches!(
        session.prepare_update(update(3, 255)),
        Err(SessionUpdateError::Plan(
            ProgramSessionEvaluationError::FinalRecheckViolation { .. }
        ))
    ));
    assert_eq!(
        session
            .state()
            .current_verified()
            .ok_or("rejected update must retain revision")?
            .computed_for_test()
            .observation
            .revision(),
        Revision::new(2)
    );
    session
        .prepare_update(update(3, 255))
        .map_err(|error| format!("recovery: {error:?}"))?
        .commit();
    assert_eq!(rgb(&session), selected);

    let calls = evaluator.calls().len();
    session
        .prepare_update(update(4, 0))
        .map_err(|error| format!("new physical context: {error:?}"))?
        .commit();
    assert_ne!(rgb(&session), selected);
    assert!(
        evaluator.calls().len() > calls + 1,
        "changed input must run selection"
    );
    Ok(())
}

#[test]
fn returning_to_a_previous_field_reuses_its_component_and_keeps_the_result() -> Result<(), String> {
    let evaluator = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let owner = compile_assignment(
        program(
            target(10, 150, 0, 255, 0),
            Wcag22CriterionV1::Sc143TextDefault,
            evaluator.clone(),
        ),
        300,
    )
    .map_err(|error| format!("compile: {error:?}"))?;
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .map_err(|error| format!("instantiate: {error:?}"))?;
    session
        .prepare_update(update(1, 255))
        .map_err(|error| format!("first field: {error:?}"))?
        .commit();
    let first = session
        .state()
        .current_verified()
        .ok_or("first field must be verified")?
        .computed_for_test();
    let first_values = first.values.clone();
    let first_search = first.search;
    let calls_after_first = evaluator.calls().len();

    session
        .prepare_update(update(2, 0))
        .map_err(|error| format!("second field: {error:?}"))?
        .commit();
    let second_values = session
        .state()
        .current_verified()
        .ok_or("second field must be verified")?
        .computed_for_test()
        .values
        .clone();
    assert_ne!(second_values, first_values);
    let calls_after_second = evaluator.calls().len();
    assert!(
        calls_after_second > calls_after_first + 1,
        "a changed field must perform a component search"
    );

    session
        .prepare_update(update(3, 255))
        .map_err(|error| format!("returned field: {error:?}"))?
        .commit();
    let returned = session
        .state()
        .current_verified()
        .ok_or("returned field must be verified")?
        .computed_for_test();
    assert_eq!(returned.values, first_values);
    assert_eq!(returned.search, first_search);
    assert_eq!(
        evaluator.calls().len(),
        calls_after_second + 1,
        "returning to the exact physical support only performs final certification"
    );
    Ok(())
}

#[test]
fn failed_final_recheck_does_not_publish_pending_history() -> Result<(), String> {
    let evaluator = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let owner = compile_assignment(
        program(
            target(10, 150, 0, 255, 0),
            Wcag22CriterionV1::Sc143TextDefault,
            evaluator.clone(),
        ),
        300,
    )
    .map_err(|error| format!("compile: {error:?}"))?;
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .map_err(|error| format!("instantiate: {error:?}"))?;
    session
        .prepare_update(update(1, 255))
        .map_err(|error| format!("initial field: {error:?}"))?
        .commit();

    CORRUPT_FINAL_SOURCE.with(|value| value.set(Some(Srgb8::new([255; 3]))));
    assert!(matches!(
        session.prepare_update(update(2, 150)),
        Err(SessionUpdateError::Plan(
            ProgramSessionEvaluationError::FinalRecheckViolation { .. }
        ))
    ));
    let calls_after_failure = evaluator.calls().len();

    session
        .prepare_update(update(2, 150))
        .map_err(|error| format!("retry: {error:?}"))?
        .commit();
    assert!(
        evaluator.calls().len() > calls_after_failure + 1,
        "a failed final recheck must not publish its pending component"
    );
    Ok(())
}

fn covered_text(
    calls: crate::constraints::CountingProgramWcag22Srgb8V1,
    reuse_lower_on_text: bool,
) -> Program<crate::constraints::CountingProgramWcag22Srgb8V1> {
    let mut p = program(
        target(10, 150, 0, 255, 0),
        Wcag22CriterionV1::Sc143TextDefault,
        calls,
    );
    let mut parent = SurfaceId::new(4);
    for (base, gray, alpha_port) in [(30, 0, 1), (40, 255, 2)] {
        p.sources.push(Source::new(
            SourceId::new(base),
            ColorSignal::from_srgb8(Srgb8::new([gray; 3])),
        ));
        p.targets
            .push(Target::fixed(TargetId::new(base), SourceId::new(base)));
        p.paints.push(Paint::Solid {
            id: PaintId::new(base),
            target: TargetId::new(base),
        });
        p.opacities
            .push(OpacityInput::observed(OpacityInputId::new(alpha_port), 1.0));
        p.paints.push(Paint::Opacity {
            id: PaintId::new(base + 1),
            source: PaintId::new(base),
            opacity: OpacityInputId::new(alpha_port),
        });
        p.occurrences.push(Occurrence::new(
            OccurrenceId::new(base),
            PaintId::new(base + 1),
            parent,
            CompositionProfile::EncodedSrgb8SourceOverV1,
            p.occurrences[0].context,
        ));
        parent = SurfaceId::new(base);
        p.surfaces.push(Surface::FromOccurrence {
            id: parent,
            occurrence: OccurrenceId::new(base),
        });
    }
    p.occurrences[0].against = parent;
    // A second observed multiplier belongs to the cover paint itself.
    p.opacities
        .push(OpacityInput::observed(OpacityInputId::new(3), 1.0));
    p.paints.push(Paint::Opacity {
        id: PaintId::new(42),
        source: PaintId::new(41),
        opacity: OpacityInputId::new(3),
    });
    p.occurrences[2].subject = PaintId::new(42);
    if reuse_lower_on_text {
        p.paints.push(Paint::Opacity {
            id: PaintId::new(61),
            source: PaintId::new(3),
            opacity: OpacityInputId::new(1),
        });
        p.occurrences[0].subject = PaintId::new(61);
    }
    p
}

#[test]
fn an_observed_opaque_cover_hides_a_material_until_it_opens() {
    let calls = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let owner = compile_assignment(covered_text(calls.clone(), false), 300)
        .expect("valid covered material graph");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("material session");
    let mut resolve = |revision, alphas| resolve_materials(&mut session, &calls, revision, alphas);
    let (white, first_work) = resolve(1, [0.25, 1.0, 1.0]);
    assert!(white.is_some() && first_work > 1);
    let (still_white, work) = resolve(2, [0.75, 1.0, 1.0]);
    assert_eq!(still_white, white);
    assert_eq!(work, 1, "only final WCAG certification on the opaque card");
    let almost = AdmittedOpacityV1::OPAQUE
        .predecessor()
        .expect("unit opacity has a predecessor")
        .value();
    assert!(
        resolve(3, [0.75, 1.0, almost]).1 > 1,
        "the exact opacity product decides"
    );
    let (on_dark, work) = resolve(4, [0.75, 0.0, 1.0]);
    assert!(work > 1 && on_dark.is_some());
    assert_ne!(on_dark, white);
    let (on_light, work) = resolve(5, [0.25, 0.0, 1.0]);
    assert!(work > 1 && on_light.is_some());
    assert_ne!(on_light, on_dark);
    let (restored, work) = resolve(6, [0.5, 1.0, 1.0]);
    assert_eq!(restored, white);
    assert_eq!(work, 1, "reuse historical evidence from the opaque card");
}

#[test]
fn a_material_read_on_the_text_survives_an_opaque_backdrop_cover() {
    let calls = crate::constraints::CountingProgramWcag22Srgb8V1::default();
    let owner = compile_assignment(covered_text(calls.clone(), true), 300)
        .expect("valid covered material graph");
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("material session");
    let mut resolve = |revision, alphas| resolve_materials(&mut session, &calls, revision, alphas);
    let (solid, _) = resolve(1, [1.0, 1.0, 1.0]);
    let (faded, work) = resolve(2, [0.8, 1.0, 1.0]);
    assert!(work > 1 && faded.is_some());
    assert_ne!(solid, faded);
    assert!(resolve(3, [0.0, 1.0, 1.0]).0.is_none());
    let (restored, work) = resolve(4, [0.8, 1.0, 1.0]);
    assert_eq!(restored, faded);
    assert_eq!(work, 1);
}

#[test]
fn nested_and_separate_opaque_cards_cover_each_path_to_a_shared_material() {
    for nested in [true, false] {
        let calls = crate::constraints::CountingProgramWcag22Srgb8V1::default();
        let mut p = covered_text(calls.clone(), false);
        // The additional white card either covers the existing card, or reads
        // the same lower layer on a separate path to a second text occurrence.
        p.opacities
            .push(OpacityInput::observed(OpacityInputId::new(4), 1.0));
        p.paints.push(Paint::Opacity {
            id: PaintId::new(50),
            source: PaintId::new(40),
            opacity: OpacityInputId::new(4),
        });
        let card = OccurrenceId::new(50);
        let on_card = SurfaceId::new(50);
        p.occurrences.push(Occurrence::new(
            card,
            PaintId::new(50),
            SurfaceId::new(if nested { 40 } else { 30 }),
            CompositionProfile::RasterSrgb8SourceOverV1,
            p.occurrences[0].context,
        ));
        p.surfaces.push(Surface::FromOccurrence {
            id: on_card,
            occurrence: card,
        });
        if nested {
            p.occurrences[0].against = on_card;
        } else {
            let second = OccurrenceId::new(51);
            p.occurrences.push(Occurrence::new(
                second,
                PaintId::new(3),
                on_card,
                CompositionProfile::RasterSrgb8SourceOverV1,
                p.occurrences[0].context,
            ));
            p.constraints
                .hard
                .push(ConstraintInvocation::visible_unary_hard(
                    ConstraintId::new(51),
                    second,
                    Wcag22CriterionV1::Sc143TextDefault,
                ));
        }
        let final_checks = if nested { 1 } else { 2 };
        let owner = compile_assignment(p, 300).expect("valid covered material graph");
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .expect("material session");
        let first_alpha = if nested { 0.25 } else { 1.0 };
        let (first, _) = resolve_materials(&mut session, &calls, 1, [0.25, first_alpha, 1.0, 1.0]);
        assert!(first.is_some());
        let (covered, work) =
            resolve_materials(&mut session, &calls, 2, [0.75, first_alpha, 1.0, 1.0]);
        assert_eq!(covered, first);
        assert_eq!(work, final_checks);
        let revealed = [0.75, first_alpha, 1.0, 0.5];
        let (actual, work) = resolve_materials(&mut session, &calls, 3, revealed);
        assert!(work > final_checks);
        let mut cold = owner
            .instantiate(ObservationStreamId::new(8))
            .expect("material session");
        let (expected, _) = resolve_materials(&mut cold, &calls, 1, revealed);
        assert_eq!(actual, expected, "one open path must expose its material");
    }
}
