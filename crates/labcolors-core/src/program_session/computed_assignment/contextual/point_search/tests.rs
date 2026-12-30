use super::*;
use crate::color_intent::IdentityOptionsV1;
use crate::observation::{ObservationPayloadInput, ScenarioId, ScenarioInput, SurfaceInputBinding};
use crate::program_session::computed_assignment::tests::{program, rgb, target, update};
use crate::session_tests::CommitSessionUpdateForTest as _;
use crate::wcag22::{Wcag22ApplicableDecisionV1, Wcag22AssessmentV1, evaluate_wcag22_srgb8};

std::thread_local! { static REFRESHES: std::cell::RefCell<Vec<TargetId>> = const { std::cell::RefCell::new(Vec::new()) }; }
std::thread_local! { static SEED_REFRESHES: std::cell::RefCell<Vec<TargetId>> = const { std::cell::RefCell::new(Vec::new()) }; }
std::thread_local! { static FORCE_REFINED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
std::thread_local! { static PROFILE_MEASUREMENTS: std::cell::Cell<[u64;5]> = const { std::cell::Cell::new([0;5]) }; }

pub(super) fn force_refined() -> bool {
    FORCE_REFINED.get()
}

pub(super) fn measured_profile(region: bool, precision: PointMeasurementPrecisionV1) {
    PROFILE_MEASUREMENTS.with(|counts| {
        let mut value = counts.get();
        value[usize::from(region) * 2
            + usize::from(precision == PointMeasurementPrecisionV1::Refined)] += 1;
        counts.set(value);
    });
}

pub(super) fn refined_incumbent() {
    PROFILE_MEASUREMENTS.with(|counts| {
        let mut value = counts.get();
        value[4] += 1;
        counts.set(value);
    });
}

fn take_profile_measurements() -> [u64; 5] {
    PROFILE_MEASUREMENTS.replace([0; 5])
}

fn with_refined<T>(value: bool, operation: impl FnOnce() -> T) -> T {
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            FORCE_REFINED.set(self.0);
        }
    }
    let _guard = Guard(FORCE_REFINED.replace(value));
    operation()
}
pub(in crate::program_session::computed_assignment::contextual) fn refreshed_point_case(
    target: TargetId,
) {
    REFRESHES.with(|values| values.borrow_mut().push(target));
}

fn take_refreshes() -> Vec<TargetId> {
    REFRESHES.with(|values| std::mem::take(&mut *values.borrow_mut()))
}

pub(in crate::program_session::computed_assignment::contextual) fn refreshed_point_seed(
    target: TargetId,
) {
    SEED_REFRESHES.with(|values| values.borrow_mut().push(target));
}

fn take_seed_refreshes() -> Vec<TargetId> {
    SEED_REFRESHES.with(|values| std::mem::take(&mut *values.borrow_mut()))
}

fn fixture_error(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}

fn compile(
    mut p: Program<Wcag22Srgb8V1>,
    budget: u64,
    reverse: bool,
) -> CompiledProgram<Wcag22Srgb8V1> {
    let mut ids: Vec<_> = p
        .targets
        .iter()
        .filter(|target| matches!(target.intent, TargetIntentV1::Computed(_)))
        .map(|target| target.id)
        .collect();
    if reverse {
        ids.reverse();
    }
    p.assignment = Some(ComputedSelectionPolicyV1::AuthoredComposition {
        legacy_reference_order: ids,
    });
    p.computed_budget = Some(budget);
    p.compile()
        .expect("joint fixture declares every computed target in the composition")
}

fn joint_gray() -> Program<Wcag22Srgb8V1> {
    let mut p = program(
        target(10, 240, 240, 248, 0),
        Wcag22CriterionV1::Sc143TextDefault,
        Wcag22Srgb8V1,
    );
    p.targets.push(target(20, 118, 108, 118, 1));
    p.paints.push(Paint::Solid {
        id: PaintId::new(13),
        target: TargetId::new(20),
    });
    p.surfaces.push(Surface::FromOccurrence {
        id: SurfaceId::new(14),
        occurrence: OccurrenceId::new(5),
    });
    p.occurrences.push(Occurrence::new(
        OccurrenceId::new(15),
        PaintId::new(13),
        SurfaceId::new(14),
        CompositionProfile::EncodedSrgb8SourceOverV1,
        p.occurrences[0].context,
    ));
    p.constraints = ConstraintSet::new(
        vec![ConstraintInvocation::visible_unary_hard(
            ConstraintId::new(16),
            OccurrenceId::new(15),
            Wcag22CriterionV1::Sc143TextDefault,
        )],
        vec![],
    );
    p.outputs
        .push(OutputBinding::new(OutputSlotId::new(17), PaintId::new(13)));
    p
}

#[test]
fn unavailable_subnormal_witness_leaves_the_refined_region_comparable() -> Result<(), String> {
    use crate::certified_numeric::{CertifiedRgbV1, source_distance_squared};

    let tiny = CertifiedRgbV1::from_encoded([f64::from_bits(1); 3]).map_err(fixture_error)?;
    let preferred = CertifiedRgbV1::from_encoded([128.0; 3])
        .and_then(CertifiedRgbV1::oklab)
        .map_err(fixture_error)?;
    let witness = crate::certified_numeric::PointTransformCache::new()
        .map_err(fixture_error)?
        .region_loss_witness(tiny, preferred);
    assert!(witness.is_err());
    assert!(
        !measured::<Wcag22Srgb8V1>(witness.map(|_| ()).map_err(Into::into))
            .map_err(fixture_error)?
    );
    let mut transforms =
        crate::certified_numeric::PointTransformCache::new().map_err(fixture_error)?;
    let refined = transforms
        .evaluate(tiny)
        .and_then(|lab| source_distance_squared(lab, preferred));
    assert!(
        measured::<Wcag22Srgb8V1>(refined.map(|_| ()).map_err(Into::into))
            .map_err(fixture_error)?
    );
    Ok(())
}

#[test]
fn public_joint_point_matches_tiny_symmetric_oracle_and_bootstraps_feasibility()
-> Result<(), String> {
    let mut oracle = Vec::new();
    for parent in 240..=248 {
        for child in 108..=118 {
            if matches!(
                evaluate_wcag22_srgb8([child; 3], [parent; 3], Wcag22CriterionV1::Sc143TextDefault)
                    .map_err(fixture_error)?,
                Wcag22AssessmentV1::Evaluated {
                    decision: Wcag22ApplicableDecisionV1::Pass,
                    ..
                }
            ) {
                let mut losses = [
                    squared_distance(lab(Srgb8::new([parent; 3])), lab(Srgb8::new([240; 3]))),
                    squared_distance(lab(Srgb8::new([child; 3])), lab(Srgb8::new([118; 3]))),
                ];
                losses.sort_by(|a, b| b.total_cmp(a));
                oracle.push((losses, [parent, child]));
            }
        }
    }
    oracle.sort_by(|a, b| {
        a.0[0]
            .total_cmp(&b.0[0])
            .then_with(|| a.0[1].total_cmp(&b.0[1]))
    });
    let expected = oracle[0].1;
    assert!(
        expected[0] > 240,
        "symmetric minimax must move the parent too, unlike ordered selection"
    );
    let mut identity = None;
    for reverse in [false, true] {
        let owner = compile(joint_gray(), 1024, reverse);
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .map_err(fixture_error)?;
        session.commit(update(1, 255)).map_err(fixture_error)?;
        let current = session
            .state()
            .current_verified()
            .expect("the feasible update produced a verified assignment")
            .computed_for_test();
        let actual: Vec<_> = current
            .arena
            .storage
            .outputs
            .iter()
            .map(|out| out.paint.source().bytes()[0])
            .collect();
        assert_eq!(actual, expected);
        assert_eq!(current.optimality(), ComputedOptimalityV1::Unfinished);
        assert_eq!(current.selection_components().len(), 1);
        assert_eq!(
            current.selection_components()[0].mode(),
            ProgramSelectionModeV1::JointPointV1
        );
        assert!(current.search.visited <= 1024);
        if let Some(identity) = identity {
            assert_eq!(current.identity, identity);
        }
        identity = Some(current.identity);
    }
    Ok(())
}

#[test]
fn public_point_starts_from_invalid_authored_source_and_reuses_compiled_anchors()
-> Result<(), String> {
    let owner = compile(
        program(
            target(10, 150, 0, 255, 0),
            Wcag22CriterionV1::Sc143TextDefault,
            Wcag22Srgb8V1,
        ),
        1024,
        false,
    );
    let CompiledTargetSelectionV1::Computed(selection) = &owner.owner_generation.target_selection
    else {
        panic!()
    };
    let anchors = selection
        .point_anchors
        .as_ref()
        .expect("compiled point selection retains its source anchors")
        .as_ref() as *const _;
    for _ in 0..2 {
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .map_err(fixture_error)?;
        session.commit(update(1, 255)).map_err(fixture_error)?;
        assert_eq!(rgb(&session), Srgb8::new([118; 3]));
        assert_eq!(
            selection
                .point_anchors
                .as_ref()
                .expect("compiled point selection retains its source anchors")
                .as_ref() as *const _,
            anchors
        );
        session.commit(update(2, 0)).map_err(fixture_error)?;
        assert_eq!(rgb(&session), Srgb8::new([150; 3]));
        session.commit(update(3, 255)).map_err(fixture_error)?;
        assert_eq!(rgb(&session), Srgb8::new([118; 3]));
    }
    Ok(())
}

#[test]
fn public_point_profile_keeps_every_unique_local_case() -> Result<(), String> {
    let mut p = program(
        target(10, 110, 90, 110, 0),
        Wcag22CriterionV1::Sc143TextDefault,
        Wcag22Srgb8V1,
    );
    p.constraints = ConstraintSet::new(vec![], vec![]);
    let curve = ToneCurveV1::new(2, vec![[0.0, 0.8], [1.0, 0.2]]).map_err(fixture_error)?;
    if let TargetIntentV1::Computed(target) = &mut p.targets[0].intent {
        target.intent = Some(ColorUseIntentV1 {
            identity: ColorIdentityDomainV1::new(
                Srgb8::new([110; 3]),
                true,
                IdentityOptionsV1::default(),
            )
            .map_err(fixture_error)?,
            appearance: Some(OccurrenceId::new(5)),
            tone: Some(ToneIntentV1::Curve(curve.clone())),
        });
    }
    let owner = compile(p, 256, false);
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .map_err(fixture_error)?;
    let mut input = update(1, 255);
    let ObservationPayloadInput::Scenarios(set) = &mut input.payload else {
        panic!()
    };
    set.scenarios.push(ScenarioInput {
        id: ScenarioId::new(10),
        bindings: vec![SurfaceInputBinding::new(
            SurfaceInputPortId::new(2),
            ColorSignal::from_srgb8(Srgb8::new([0; 3])),
        )],
    });
    session.commit(input).map_err(fixture_error)?;
    let loss = |gray| {
        let value = lab(Srgb8::new([gray; 3]));
        let source = lab(Srgb8::new([110; 3]));
        let mut rows = [0, 255].map(|backdrop| {
            squared_distance(
                value,
                [
                    curve.preferred_lightness(Srgb8::new([backdrop; 3])),
                    source[1],
                    source[2],
                ],
            )
        });
        rows.sort_by(|a, b| b.total_cmp(a));
        rows
    };
    let expected = (90..=110)
        .min_by(|&a, &b| {
            let a = loss(a);
            let b = loss(b);
            a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1]))
        })
        .expect("the inclusive gray domain contains a minimizer");
    assert_eq!(rgb(&session), Srgb8::new([expected; 3]));
    Ok(())
}

#[test]
fn independent_support_reuses_other_component_and_refreshes_only_unique_local_cases()
-> Result<(), String> {
    let mut p = program(
        target(10, 150, 0, 255, 0),
        Wcag22CriterionV1::Sc143TextDefault,
        Wcag22Srgb8V1,
    );
    p.targets.push(target(20, 150, 0, 255, 1));
    p.observation_group
        .surface_input_ports
        .push(SurfaceInputPortId::new(12));
    p.surfaces.push(Surface::Input {
        id: SurfaceId::new(14),
        input: SurfaceInputPortId::new(12),
    });
    p.paints.push(Paint::Solid {
        id: PaintId::new(13),
        target: TargetId::new(20),
    });
    p.occurrences.push(Occurrence::new(
        OccurrenceId::new(15),
        PaintId::new(13),
        SurfaceId::new(14),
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
    let owner = compile(p, 1024, false);
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .map_err(fixture_error)?;
    let observed = |revision, first| {
        let mut input = update(revision, first);
        let ObservationPayloadInput::Scenarios(set) = &mut input.payload else {
            panic!()
        };
        set.scenarios = [0, 10]
            .into_iter()
            .enumerate()
            .map(|(index, second)| ScenarioInput {
                id: ScenarioId::new(index as u32),
                bindings: vec![
                    SurfaceInputBinding::new(
                        SurfaceInputPortId::new(2),
                        ColorSignal::from_srgb8(Srgb8::new([first; 3])),
                    ),
                    SurfaceInputBinding::new(
                        SurfaceInputPortId::new(12),
                        ColorSignal::from_srgb8(Srgb8::new([second; 3])),
                    ),
                ],
            })
            .collect();
        input
    };
    take_refreshes();
    take_seed_refreshes();
    session.commit(observed(1, 255)).map_err(fixture_error)?;
    let refreshed = take_refreshes();
    assert_eq!(
        refreshed
            .iter()
            .filter(|&&id| id == TargetId::new(10))
            .count(),
        1
    );
    assert_eq!(
        refreshed
            .iter()
            .filter(|&&id| id == TargetId::new(20))
            .count(),
        2
    );
    assert_eq!(take_seed_refreshes(), refreshed);
    assert_eq!(rgb(&session), Srgb8::new([118; 3]));
    session.commit(observed(2, 250)).map_err(fixture_error)?;
    assert_eq!(take_refreshes(), vec![TargetId::new(10)]);
    assert_eq!(take_seed_refreshes(), vec![TargetId::new(10)]);
    session.commit(observed(3, 250)).map_err(fixture_error)?;
    assert!(take_refreshes().is_empty());
    assert!(take_seed_refreshes().is_empty());
    let current = session
        .state()
        .current_verified()
        .expect("the feasible update produced a verified assignment")
        .computed_for_test();
    assert_eq!(current.selection_components().len(), 2);
    assert!(current.search.visited <= 2048);
    Ok(())
}

#[test]
fn explicit_reference_point_preserves_ordinary_reference_reports() -> Result<(), String> {
    let mut p = program(
        target(10, 100, 90, 110, 0),
        Wcag22CriterionV1::Sc143TextDefault,
        Wcag22Srgb8V1,
    );
    if let TargetIntentV1::Computed(target) = &mut p.targets[0].intent {
        target.appearance = Some(ColorAppearanceV1::Reference);
        target.intent = Some(ColorUseIntentV1 {
            identity: ColorIdentityDomainV1::new(
                Srgb8::new([100; 3]),
                true,
                IdentityOptionsV1::default(),
            )
            .map_err(fixture_error)?,
            appearance: Some(OccurrenceId::new(5)),
            tone: Some(ToneIntentV1::Curve(
                ToneCurveV1::new(2, vec![[0.0, 0.45], [1.0, 0.45]]).map_err(fixture_error)?,
            )),
        });
    }
    p.reference_inputs = Some(vec![(SurfaceInputPortId::new(2), Srgb8::new([255; 3]))]);
    let owner = compile(p, 256, false);
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .map_err(fixture_error)?;
    session.commit(update(1, 255)).map_err(fixture_error)?;
    let current = session
        .state()
        .current_verified()
        .expect("the feasible update produced a verified assignment")
        .computed_for_test();
    let report = &current
        .reference_selections()
        .expect("the reference selection exposes its transfer evidence")[0];
    assert_eq!(
        report.preference,
        crate::program_wire::ProgramReferencePreferenceV1::ExplicitTone
    );
    assert!(report.capacity.is_none());
    assert_eq!(report.cases.len(), 1);
    assert_eq!(report.cases[0].actual_visible, rgb(&session));
    assert_eq!(report.cases[0].reference_visible, Srgb8::new([100; 3]));
    assert_eq!(report.cases[0].actual_backdrop, Srgb8::new([255; 3]));
    Ok(())
}

#[test]
fn unresolved_profile_never_falls_through_to_source_tie()
-> Result<(), crate::certified_numeric::NumericUncertaintyV1> {
    let a = crate::certified_numeric::CertifiedRgbV1::from_encoded([52.0; 3])?.oklab()?;
    let distance = crate::certified_numeric::source_distance_squared(
        a,
        [CertifiedScalarV1::exact(0.9)?, a[1], a[2]],
    )?;
    assert_ne!(distance.bounds()[0], distance.bounds()[1]);
    assert_eq!(profile_order(&[distance], &[distance]), None);
    let lo = CertifiedScalarV1::exact(1.0)?;
    let hi = CertifiedScalarV1::exact(2.0)?;
    assert_eq!(profile_order(&[hi, lo], &[hi, hi]), Some(Ordering::Less));
    Ok(())
}

#[test]
fn feasible_incumbent_recovers_after_unavailable_measurement() {
    use Ordering::{Equal, Greater, Less};
    use PointMeasurementPrecisionV1::{Refined, Screened};

    let mut incumbent = FeasibleIncumbentV1::default();
    assert!(!incumbent.has_value());
    assert!(incumbent.consider(false, Refined, None, Equal));
    assert!(incumbent.has_value());
    assert!(incumbent.unresolved());
    assert_eq!(incumbent.precision(), None);

    // A later certified tuple must become usable even if the first
    // feasible tuple could not be measured at either precision.
    assert!(incumbent.consider(true, Screened, None, Greater));
    assert_eq!(incumbent.precision(), Some(Screened));
    assert!(incumbent.unresolved());
    incumbent.refined();
    assert_eq!(incumbent.precision(), Some(Refined));

    assert!(!incumbent.consider(false, Refined, None, Less));
    assert!(!incumbent.consider(true, Refined, None, Less));
    assert!(incumbent.consider(true, Refined, Some(Less), Greater));
    assert!(incumbent.unresolved());
}

#[test]
fn repeated_tuple_can_recover_its_own_measurement_without_a_distinct_unknown_order() {
    use Ordering::{Equal, Less};
    use PointMeasurementPrecisionV1::Refined;

    let mut incumbent = FeasibleIncumbentV1::default();
    assert!(incumbent.consider(false, Refined, None, Equal));
    assert!(incumbent.consider(true, Refined, None, Equal));
    assert!(!incumbent.unresolved());
    assert!(incumbent.consider(true, Refined, Some(Equal), Less));
    assert!(!incumbent.unresolved());
    assert!(!incumbent.consider(true, Refined, None, Equal));
    assert!(!incumbent.unresolved());
    assert!(!incumbent.consider(true, Refined, None, Less));
    assert!(incumbent.unresolved());
}

fn repeated_children(opacity: f64, duplicate: bool) -> Program<Wcag22Srgb8V1> {
    let mut p = joint_gray();
    if opacity != 1.0 {
        p.opacities
            .push(OpacityInput::new(OpacityInputId::new(1), opacity));
        p.paints.push(Paint::Opacity {
            id: PaintId::new(11),
            source: PaintId::new(3),
            opacity: OpacityInputId::new(1),
        });
        p.occurrences[0].subject = PaintId::new(11);
    }
    for (index, (anchor, appearance)) in [([244, 234, 219], 5), ([0, 103, 244], 15)]
        .into_iter()
        .enumerate()
    {
        p.targets[index].intent = TargetIntentV1::Computed(ComputedTargetV1::color(
            Srgb8::new(anchor),
            1.0,
            ColorUseIntentV1 {
                identity: ColorIdentityDomainV1::new(
                    Srgb8::new(anchor),
                    false,
                    IdentityOptionsV1::default(),
                )
                .expect("the chromatic fixture uses the default source identity"),
                appearance: Some(OccurrenceId::new(appearance)),
                tone: None,
            },
        ));
    }
    if duplicate {
        let mut declaration = match &p.targets[1].intent {
            TargetIntentV1::Computed(target) => target.clone(),
            _ => unreachable!(),
        };
        declaration
            .intent
            .as_mut()
            .expect("the duplicated child has a declared color intent")
            .appearance = Some(OccurrenceId::new(25));
        p.targets.push(Target::new(
            TargetId::new(30),
            TargetIntentV1::Computed(declaration),
        ));
        p.paints.push(Paint::Solid {
            id: PaintId::new(23),
            target: TargetId::new(30),
        });
        p.occurrences.push(Occurrence::new(
            OccurrenceId::new(25),
            PaintId::new(23),
            SurfaceId::new(14),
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
            .push(OutputBinding::new(OutputSlotId::new(27), PaintId::new(23)));
    }
    p
}

#[test]
fn repeated_local_requirements_have_one_profile_and_one_search_dimension() -> Result<(), String> {
    // Public regression previously emitted two unequal siblings, including
    // [6,96,236] and [6,97,237]. Copying the latter strictly improved P.
    for opacity in [1.0, 0.5] {
        let owners = [
            compile(repeated_children(opacity, false), 256, false),
            compile(repeated_children(opacity, true), 256, false),
        ];
        let mut sessions = owners
            .iter()
            .map(|owner| owner.instantiate(ObservationStreamId::new(8)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(fixture_error)?;
        let CompiledTargetSelectionV1::Computed(selection) =
            &owners[1].owner_generation.target_selection
        else {
            panic!()
        };
        assert_eq!(selection.components[0].point_variable_count(), 2);
        for (revision, backdrop) in [[244, 234, 219], [255, 255, 255]].into_iter().enumerate() {
            let mut results = Vec::new();
            for session in &mut sessions {
                let mut input = update(revision as u64 + 1, 0);
                let ObservationPayloadInput::Scenarios(set) = &mut input.payload else {
                    panic!()
                };
                set.scenarios[0].bindings[0] = SurfaceInputBinding::new(
                    SurfaceInputPortId::new(2),
                    ColorSignal::from_srgb8(Srgb8::new(backdrop)),
                );
                session.commit(input).map_err(fixture_error)?;
                let current = session
                    .state()
                    .current_verified()
                    .expect("bootstrap must find a hard-feasible tuple")
                    .computed_for_test();
                results.push(
                    current
                        .arena
                        .storage
                        .outputs
                        .iter()
                        .map(|output| output.paint.source())
                        .collect::<Vec<_>>(),
                );
            }
            assert_eq!(
                &results[1][..2],
                &results[0],
                "opacity={opacity}, backdrop={backdrop:?}"
            );
            assert_eq!(results[1][2], results[0][1]);
        }
    }
    Ok(())
}

#[test]
fn different_requirement_or_downstream_effect_prevents_source_quotient() -> Result<(), String> {
    let mut different = repeated_children(1.0, true);
    different.constraints.hard[1] = ConstraintInvocation::visible_unary_hard(
        ConstraintId::new(26),
        OccurrenceId::new(25),
        Wcag22CriterionV1::Sc143TextLargeScale,
    );
    let mut downstream = repeated_children(1.0, true);
    downstream.targets.push(target(40, 30, 0, 255, 0));
    downstream.paints.push(Paint::Solid {
        id: PaintId::new(33),
        target: TargetId::new(40),
    });
    downstream.surfaces.push(Surface::FromOccurrence {
        id: SurfaceId::new(34),
        occurrence: OccurrenceId::new(15),
    });
    downstream.occurrences.push(Occurrence::new(
        OccurrenceId::new(35),
        PaintId::new(33),
        SurfaceId::new(34),
        CompositionProfile::EncodedSrgb8SourceOverV1,
        downstream.occurrences[0].context,
    ));
    downstream
        .constraints
        .hard
        .push(ConstraintInvocation::visible_unary_hard(
            ConstraintId::new(36),
            OccurrenceId::new(35),
            Wcag22CriterionV1::Sc143TextDefault,
        ));
    let mut related = repeated_children(1.0, true);
    related
        .constraints
        .hard
        .push(ConstraintInvocation::exact_intrinsic_distinction_hard(
            ConstraintId::new(37),
            DirectedRelationV1::try_new(TargetId::new(20), vec![TargetId::new(30)])
                .map_err(fixture_error)?,
        ));
    related.assignment = Some(ComputedSelectionPolicyV1::AuthoredComposition {
        legacy_reference_order: vec![TargetId::new(10), TargetId::new(20), TargetId::new(30)],
    });
    // This production relation family requires an immutable reference. Source
    // quotienting must not bypass that earlier admission boundary either.
    assert!(matches!(
        related.compile(),
        Err(ProgramCompileError::SolverDependentIntrinsicRelationReference { .. })
    ));
    let mut transparent_different = repeated_children(1.0, true);
    transparent_different.constraints.hard[1] = ConstraintInvocation::visible_unary_hard(
        ConstraintId::new(26),
        OccurrenceId::new(25),
        Wcag22CriterionV1::Sc143TextLargeScale,
    );
    transparent_different
        .opacities
        .push(OpacityInput::new(OpacityInputId::new(1), 0.0));
    for (occurrence, source, paint) in [(1, 13, 101), (2, 23, 102)] {
        transparent_different.paints.push(Paint::Opacity {
            id: PaintId::new(paint),
            source: PaintId::new(source),
            opacity: OpacityInputId::new(1),
        });
        transparent_different.occurrences[occurrence].subject = PaintId::new(paint);
    }
    for p in [different, downstream, transparent_different] {
        let owner = compile(p, 256, false);
        let CompiledTargetSelectionV1::Computed(selection) =
            &owner.owner_generation.target_selection
        else {
            panic!()
        };
        assert!(
            selection
                .components
                .iter()
                .all(|component| component.point_equivalence.is_none())
        );
    }
    Ok(())
}

#[test]
fn authored_constant_or_exact_appearance_stops_after_one_hard_check() -> Result<(), String> {
    for (opacity, backdrop, exact_stop) in [(0.0, 255, true), (0.5, 100, true), (0.5, 255, false)] {
        let mut p = program(
            target(10, 100, 90, 110, 0),
            Wcag22CriterionV1::Sc143TextDefault,
            Wcag22Srgb8V1,
        );
        p.constraints = ConstraintSet::new(vec![], vec![]);
        p.opacities
            .push(OpacityInput::new(OpacityInputId::new(1), opacity));
        p.paints.push(Paint::Opacity {
            id: PaintId::new(11),
            source: PaintId::new(3),
            opacity: OpacityInputId::new(1),
        });
        p.occurrences[0].subject = PaintId::new(11);
        if let TargetIntentV1::Computed(target) = &mut p.targets[0].intent {
            target.intent = Some(ColorUseIntentV1 {
                identity: ColorIdentityDomainV1::new(
                    Srgb8::new([100; 3]),
                    true,
                    IdentityOptionsV1::default(),
                )
                .map_err(fixture_error)?,
                appearance: Some(OccurrenceId::new(5)),
                tone: None,
            });
        }
        let owner = compile(p, 64, false);
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .map_err(fixture_error)?;
        session.commit(update(1, backdrop)).map_err(fixture_error)?;
        let current = session
            .state()
            .current_verified()
            .expect("the feasible update produced a verified assignment")
            .computed_for_test();
        assert_eq!(
            current.search.visited == 1,
            exact_stop,
            "opacity={opacity}, backdrop={backdrop}"
        );
    }
    Ok(())
}

fn small_alpha_program() -> Program<Wcag22Srgb8V1> {
    let mut p = program(
        // More than one leaf keeps the ambiguous comparison outside the incumbent box.
        target(10, 100, 80, 120, 0),
        Wcag22CriterionV1::Sc143TextDefault,
        Wcag22Srgb8V1,
    );
    p.constraints = ConstraintSet::new(vec![], vec![]);
    p.opacities
        .push(OpacityInput::new(OpacityInputId::new(1), 1e-15));
    p.paints.push(Paint::Opacity {
        id: PaintId::new(11),
        source: PaintId::new(3),
        opacity: OpacityInputId::new(1),
    });
    p.occurrences[0].subject = PaintId::new(11);
    if let TargetIntentV1::Computed(target) = &mut p.targets[0].intent {
        target.intent = Some(ColorUseIntentV1 {
            identity: ColorIdentityDomainV1::new(
                Srgb8::new([100; 3]),
                true,
                IdentityOptionsV1::default(),
            )
            .expect("the chromatic fixture uses the default source identity"),
            appearance: Some(OccurrenceId::new(5)),
            tone: None,
        });
    }
    p
}

#[test]
fn zero_change_pins_only_a_physical_pigment_in_its_authored_domain() {
    let anchor = Srgb8::new([100; 3]);
    let other = Srgb8::new([101; 3]);
    for (appearance, colors, expected) in [
        (
            ColorAppearanceV1::PhysicalHueChroma,
            vec![anchor, other],
            vec![anchor],
        ),
        (
            ColorAppearanceV1::AuthoredHueChroma,
            vec![anchor, other],
            vec![anchor, other],
        ),
        (
            ColorAppearanceV1::PhysicalHueChroma,
            vec![other],
            vec![other],
        ),
    ] {
        let mut program = small_alpha_program();
        let TargetIntentV1::Computed(target) = &mut program.targets[0].intent else {
            unreachable!()
        };
        target.domain = SourceDomainV1::Palette(colors.into());
        target.appearance = Some(appearance);
        target.max_delta_bits = 0.0f64.to_bits();
        let owner = compile(program, 256, false);
        let CompiledTargetSelectionV1::Computed(selection) =
            &owner.owner_generation.target_selection
        else {
            unreachable!()
        };
        let domain = selection.targets[0].search_domain();
        assert_eq!(domain.cardinality(), Some(expected.len() as u64));
        assert!(expected.into_iter().all(|rgb| domain.contains(rgb)));
    }
}

#[test]
fn physical_pigment_tone_follows_backdrop_even_at_zero_coverage() -> Result<(), String> {
    let mut program = small_alpha_program();
    program.opacities[0] = OpacityInput::new(OpacityInputId::new(1), 0.0);
    let TargetIntentV1::Computed(target) = &mut program.targets[0].intent else {
        unreachable!()
    };
    target.appearance = Some(ColorAppearanceV1::PhysicalHueChroma);
    target.max_delta_bits = 0.1f64.to_bits();
    target
        .intent
        .as_mut()
        .ok_or("fixture needs a color intent")?
        .tone = Some(ToneIntentV1::Curve(
        ToneCurveV1::with_source(
            ToneSourceV1::Backdrop,
            vec![
                [0.0, lab(Srgb8::new([120; 3]))[0]],
                [1.0, lab(Srgb8::new([80; 3]))[0]],
            ],
        )
        .map_err(fixture_error)?,
    ));
    let owner = compile(program, 256, false);
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .map_err(fixture_error)?;
    for (revision, backdrop, expected) in [(1, 0, 120), (2, 255, 80)] {
        session
            .commit(update(revision, backdrop))
            .map_err(fixture_error)?;
        assert_eq!(rgb(&session), Srgb8::new([expected; 3]));
    }
    Ok(())
}

#[test]
fn shared_paint_preserves_a_feasible_neutral_and_allows_compensation() -> Result<(), String> {
    let cube = |lo, hi| AssignmentDomainV1::Cube {
        lower: lo,
        upper: hi,
    };
    // On either polarity the closest permissible neutral is the first byte
    // crossing WCAG's 4.5:1 threshold, including when the primary is hidden.
    let neutral_boundary = |bg: u8| -> u8 {
        let channel = |byte| {
            let c = f64::from(byte) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        (0..=255_u8)
            .filter(|&v| {
                let (v, b) = (channel(v), channel(bg));
                (v.max(b) + 0.05) / (v.min(b) + 0.05) >= 4.5
            })
            .min_by_key(|&v| v.abs_diff(bg))
            .expect("pure black and white each have a readable neutral counterpart")
    };
    let neutral = cube([115; 3], [120; 3]);
    let mut cases = Vec::new();
    for alpha in [0.0, 0.004, 0.04, 0.5] {
        for background in [0, 255] {
            cases.push((
                background,
                [255 - background; 3],
                alpha,
                background,
                neutral,
                [neutral_boundary(background); 3],
                None,
            ));
        }
    }
    // (64,160,160) at one half over (192,96,96) is exactly (128,128,128).
    // Neighbouring compensations are feasible, but the visible anchor is primary
    // when all feasible pigments lie outside the declared chromatic family.
    cases.push((
        128,
        [192, 96, 96],
        0.5,
        0,
        cube([63, 159, 159], [65, 161, 161]),
        [64, 160, 160],
        None,
    ));
    // One unit of red offsets the reddish-channel deficit of the primary
    // backdrop. The primary spans one byte over every backdrop. A repeat
    // that still spans one preserves that compensation; one spanning two
    // codes distinguishes more of the pigment even just below full opacity.
    let below_opaque = f64::from_bits(1.0_f64.to_bits() - 1);
    for repeat in [0.0, 0.5, below_opaque, 1.0] {
        cases.push((
            64,
            [128, 129, 129],
            0.5,
            0,
            cube([0; 3], [2; 3]),
            if repeat >= below_opaque {
                [1; 3]
            } else {
                [1, 0, 0]
            },
            Some(repeat),
        ));
    }
    for (anchor, primary_bg, alpha, other_bg, domain, expected, repeat) in cases {
        let mut p = program(
            target(10, anchor, 0, 255, 0),
            Wcag22CriterionV1::Sc143TextDefault,
            Wcag22Srgb8V1,
        );
        let primary = OccurrenceId::new(15);
        let TargetIntentV1::Computed(target) = &mut p.targets[0].intent else {
            unreachable!()
        };
        target.domain = domain.into_owned();
        target.max_delta_bits = 2.0f64.to_bits();
        target.intent = Some(ColorUseIntentV1 {
            identity: ColorIdentityDomainV1::new(target.anchor, false, Default::default())
                .map_err(fixture_error)?,
            appearance: Some(primary),
            tone: None,
        });
        let opacity = OpacityInputId::new(1);
        p.opacities.push(OpacityInput::new(opacity, alpha));
        let paint = PaintId::new(13);
        p.paints.push(Paint::Opacity {
            id: paint,
            source: PaintId::new(3),
            opacity,
        });
        let port = SurfaceInputPortId::new(12);
        let surface = SurfaceId::new(14);
        p.observation_group.surface_input_ports.push(port);
        p.surfaces.push(Surface::Input {
            id: surface,
            input: port,
        });
        p.occurrences.push(Occurrence::new(
            primary,
            paint,
            surface,
            CompositionProfile::EncodedSrgb8SourceOverV1,
            p.occurrences[0].context,
        ));
        if let Some(alpha) = repeat {
            let input = OpacityInputId::new(2);
            let material = PaintId::new(23);
            p.opacities.push(OpacityInput::new(input, alpha));
            p.paints.push(Paint::Opacity {
                id: material,
                source: PaintId::new(3),
                opacity: input,
            });
            p.occurrences[0].subject = material;
            p.constraints = ConstraintSet::new(vec![], vec![]);
        }
        let compiled = compile(p, 4096, false);
        let mut session = compiled
            .instantiate(ObservationStreamId::new(8))
            .map_err(fixture_error)?;
        let mut observation = update(1, other_bg);
        let ObservationPayloadInput::Scenarios(set) = &mut observation.payload else {
            unreachable!()
        };
        set.scenarios[0].bindings.push(SurfaceInputBinding::new(
            port,
            ColorSignal::from_srgb8(Srgb8::new(primary_bg)),
        ));
        session.commit(observation).map_err(fixture_error)?;
        assert_eq!(
            rgb(&session).bytes(),
            expected,
            "alpha={alpha}, primary={primary_bg:?}"
        );
    }
    Ok(())
}

fn nested_tone_curves() -> Program<Wcag22Srgb8V1> {
    let mut p = translucent_child_over_variable_parent();
    for target in &mut p.targets {
        let TargetIntentV1::Computed(value) = &mut target.intent else {
            continue;
        };
        let usage = value
            .intent
            .as_mut()
            .expect("both nested targets have a visible occurrence");
        usage.tone = Some(ToneIntentV1::Curve(
            ToneCurveV1::with_source(
                ToneSourceV1::Backdrop,
                vec![[0.0, 0.89], [0.5, 0.15], [1.0, 0.80]],
            )
            .expect("normalized non-monotone curve"),
        ));
    }
    p
}

#[test]
fn affordable_leaf_count_does_not_prove_the_byte_tree_complete() -> Result<(), String> {
    let mut p = nested_tone_curves();
    p.opacities[0] = OpacityInput::new(OpacityInputId::new(1), 1.0);
    for target in &mut p.targets {
        let TargetIntentV1::Computed(value) = &mut target.intent else {
            unreachable!()
        };
        let anchor = value.anchor.bytes()[0];
        value.domain = SourceDomainV1::Gray {
            lower: anchor,
            upper: anchor + 2,
        };
    }
    let budget = 3 * 3;
    let owner = compile(p, budget, false);
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .map_err(fixture_error)?;
    session.commit(update(1, 151)).map_err(fixture_error)?;
    let current = session
        .state()
        .current_verified()
        .expect("the authored tuple is feasible")
        .computed_for_test();
    assert_eq!(current.search.completion, CompletionV1::BudgetExhausted);
    assert!(current.search.visited <= budget && current.search.open_regions > 0);
    assert_eq!(current.optimality(), ComputedOptimalityV1::Unfinished);
    Ok(())
}

#[test]
fn nested_backdrop_tones_reach_the_byte_minimum_within_one_axis_scan() -> Result<(), String> {
    let knots = [
        [0.0, 0.18],
        [0.45, 0.89],
        [0.51, 0.25],
        [0.63, 0.88],
        [1.0, 0.38],
    ];
    // On the gray axis Oklab L is the cube root of linear sRGB intensity.
    let axis: [f64; 256] = std::array::from_fn(|i| {
        let x = i as f64 / 255.0;
        if x <= 0.04045 {
            (x / 12.92).cbrt()
        } else {
            ((x + 0.055) / 1.055).powf(0.8)
        }
    });
    let preferred = |l: f64| -> Result<f64, &'static str> {
        let pair = knots
            .windows(2)
            .find(|pair| l <= pair[1][0])
            .ok_or("gray lightness falls outside the authored curve")?;
        let [[x, y], [u, v]] = [pair[0], pair[1]];
        Ok(y + (v - y) * (l - x) / (u - x))
    };
    for reverse in [false, true] {
        let mut p = joint_gray();
        p.constraints = ConstraintSet::new(vec![], vec![]);
        for (index, (id, anchor, occurrence)) in
            [(10, 119, 5), (20, 153, 15)].into_iter().enumerate()
        {
            p.targets[index] = target(id, anchor, 0, 255, index as u64);
            let TargetIntentV1::Computed(value) = &mut p.targets[index].intent else {
                unreachable!()
            };
            value.intent = Some(ColorUseIntentV1 {
                identity: ColorIdentityDomainV1::new(
                    value.anchor,
                    true,
                    IdentityOptionsV1::default(),
                )
                .map_err(fixture_error)?,
                appearance: Some(OccurrenceId::new(occurrence)),
                tone: Some(ToneIntentV1::Curve(
                    ToneCurveV1::with_source(ToneSourceV1::Backdrop, knots.to_vec())
                        .map_err(fixture_error)?,
                )),
            });
        }

        if reverse {
            // Rename the two source IDs without changing the paint wired to
            // each occurrence. Their registration and output order are arbitrary.
            p.targets.swap(0, 1);
            let first = p.targets[0].id;
            p.targets[0].id = p.targets[1].id;
            p.targets[1].id = first;
            for paint in &mut p.paints {
                if let Paint::Solid { target, .. } = paint {
                    *target = if *target == first {
                        p.targets[0].id
                    } else {
                        first
                    };
                }
            }
            p.outputs.reverse();
        }
        // The two gray axes have 65,536 combinations; the physically ordered
        // traversal must reach the same minimum without budgeting that product.
        let owner = compile(p, 4_096, reverse);
        let mut session = owner
            .instantiate(ObservationStreamId::new(8))
            .map_err(fixture_error)?;
        for (revision, ground) in [95_u8, 120, 95].into_iter().enumerate() {
            let mut best = [f64::INFINITY; 2];
            let mut expected = [0; 2];
            let parent_target = preferred(axis[usize::from(ground)])?;
            for parent in 0..=255_u8 {
                let parent_l = axis[usize::from(parent)];
                let parent_loss = (parent_l - parent_target).abs();
                let child_target = preferred(parent_l)?;
                for child in 0..=255_u8 {
                    let child_loss = (axis[usize::from(child)] - child_target).abs();
                    let profile = [parent_loss.max(child_loss), parent_loss.min(child_loss)];
                    if profile < best {
                        best = profile;
                        expected = [parent, child];
                    }
                }
            }
            session
                .commit(update(revision as u64 + 1, ground))
                .map_err(fixture_error)?;
            let current = session
                .state()
                .current_verified()
                .ok_or("nested tones must produce a verified frame")?
                .computed_for_test();
            let paints: Vec<_> = current
                .arena
                .storage
                .outputs
                .iter()
                .map(|o| o.paint.source().bytes()[0])
                .collect();
            assert_eq!(paints, expected);
            assert!(
                current.search.visited < axis.len() as u64,
                "{} visits",
                current.search.visited
            );
            assert_eq!(current.search.completion, CompletionV1::Complete);
            assert_eq!(current.optimality(), ComputedOptimalityV1::Unfinished);
        }
    }
    Ok(())
}

#[test]
fn screened_search_preserves_refined_tuple_and_every_budget_counter() -> Result<(), String> {
    let mut totals = [0_u64; 5];
    for (p, budget, backdrops) in [
        (
            nested_tone_curves(),
            83,
            vec![[0; 3], [128; 3], [255; 3], [0; 3]],
        ),
        (joint_gray(), 128, vec![[255; 3]]),
        (small_alpha_program(), 64, vec![[128; 3]]),
        (translucent_child_over_variable_parent(), 1, vec![[192; 3]]),
        (translucent_child_over_variable_parent(), 17, vec![[192; 3]]),
        (
            translucent_child_over_variable_parent(),
            255,
            vec![[192; 3]],
        ),
        (
            translucent_child_over_variable_parent(),
            4096,
            vec![[192; 3]],
        ),
        (
            repeated_children(1.0, true),
            256,
            vec![[255; 3], [244, 234, 219]],
        ),
        (
            repeated_children(0.5, true),
            256,
            vec![[255; 3], [244, 234, 219]],
        ),
    ] {
        let owner = compile(p, budget, false);
        let run = |refined| {
            with_refined(refined, || {
                take_profile_measurements();
                let mut session = owner
                    .instantiate(ObservationStreamId::new(8))
                    .map_err(fixture_error)?;
                let mut history = Vec::new();
                for (revision, backdrop) in backdrops.iter().enumerate() {
                    let mut input = update(revision as u64 + 1, 0);
                    let ObservationPayloadInput::Scenarios(set) = &mut input.payload else {
                        panic!()
                    };
                    set.scenarios[0].bindings[0] = SurfaceInputBinding::new(
                        SurfaceInputPortId::new(2),
                        ColorSignal::from_srgb8(Srgb8::new(*backdrop)),
                    );
                    session.commit(input).map_err(fixture_error)?;
                    let current = session
                        .state()
                        .current_verified()
                        .expect("the feasible update produced a verified assignment")
                        .computed_for_test();
                    assert!(current.search.visited <= budget);
                    history.push((
                        current
                            .arena
                            .storage
                            .outputs
                            .iter()
                            .map(|output| output.paint.source())
                            .collect::<Vec<_>>(),
                        current.search,
                    ));
                }
                Ok::<_, String>((history, take_profile_measurements()))
            })
        };
        let (screened, counts) = run(false)?;
        let (refined, full_counts) = run(true)?;
        assert_eq!(
            screened, refined,
            "screening must preserve both decisions and traversal"
        );
        assert_eq!(full_counts[0] + full_counts[2], 0);
        for (total, count) in totals.iter_mut().zip(counts) {
            *total += count;
        }
    }
    assert!(
        totals[0] > 0 && totals[2] > 0,
        "exercise screening of points and regions"
    );
    assert!(
        totals[1] > 0 && totals[3] > 0 && totals[4] > 0,
        "ambiguous challenger, region, and incumbent all require refinement: {totals:?}"
    );
    eprintln!(
        "screened search measurements [point screen, point full, region screen, region full, incumbent full]={totals:?}"
    );
    Ok(())
}

fn translucent_child_over_variable_parent() -> Program<Wcag22Srgb8V1> {
    let mut p = joint_gray();
    p.targets[0] = target(10, 32, 0, 255, 0);
    p.targets[1] = target(20, 224, 220, 228, 1);
    p.constraints = ConstraintSet::new(vec![], vec![]);
    p.opacities
        .push(OpacityInput::new(OpacityInputId::new(1), 0.875));
    p.paints.push(Paint::Opacity {
        id: PaintId::new(33),
        source: PaintId::new(13),
        opacity: OpacityInputId::new(1),
    });
    p.occurrences[1].subject = PaintId::new(33);
    for (target, occurrence) in p.targets.iter_mut().zip([5, 15]) {
        let TargetIntentV1::Computed(t) = &mut target.intent else {
            unreachable!()
        };
        t.intent = Some(ColorUseIntentV1 {
            identity: ColorIdentityDomainV1::new(t.anchor, true, IdentityOptionsV1::default())
                .expect("the fixture declares neutral sources"),
            appearance: Some(OccurrenceId::new(occurrence)),
            tone: None,
        });
    }
    p
}

#[test]
fn transparent_child_on_variable_parent_keeps_its_visible_loss() -> Result<(), String> {
    let mut program = translucent_child_over_variable_parent();
    program.opacities[0] = OpacityInput::new(OpacityInputId::new(1), 0.0);
    let compiled = compile(program, 8192, false);
    let mut session = compiled
        .instantiate(ObservationStreamId::new(8))
        .map_err(fixture_error)?;
    session.commit(update(1, 255)).map_err(fixture_error)?;

    // The transparent child sees exactly the parent. Both visible preferences
    // therefore respond to the same parent color, irrespective of the child source.
    let loss = |gray| {
        let visible = lab(Srgb8::new([gray; 3]));
        [32, 224]
            .map(|anchor| squared_distance(visible, lab(Srgb8::new([anchor; 3]))))
            .into_iter()
            .fold(0.0, f64::max)
    };
    let expected = (0..=255)
        .min_by(|&a, &b| loss(a).total_cmp(&loss(b)))
        .ok_or("the gray byte domain must contain a minimum")?;
    assert_eq!(rgb(&session), Srgb8::new([expected; 3]));
    Ok(())
}
