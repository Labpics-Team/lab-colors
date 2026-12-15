//! Transfer local evidence across an edit to authored RGB values.
use super::*;

type PriorPoints =
    std::collections::HashMap<usize, contextual::reference_completion::RetainedPointV1>;
type PriorComponents = std::collections::HashMap<usize, ComponentReuseEntryV1>;

// One independently selected opaque pigment may have several visible uses.
// Materials or other constraint families can introduce additional dependencies.
fn unary_target<E: ProgramConstraintEvaluatorSetV1>(
    epoch: &ProgramEpochV1<E>,
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
) -> Option<usize> {
    let &[index] = component.targets.as_ref() else {
        return None;
    };
    let target = &selection.targets[index];
    target.appearance?;
    (target.opaque && component.material_inputs.is_empty() && component.choices.is_empty()
        && component.constraints.iter().all(|&i| matches!(epoch.constraints[i].body,
             CompiledProgramConstraintBodyV1::VisibleUnary { invocation, .. } if E::reusable_point_verdict(invocation))))
        .then_some(index)
}

pub(in crate::program_session::computed_assignment) fn unchanged_anchors<
    E: ProgramConstraintEvaluatorSetV1,
>(
    old_epoch: &ProgramEpochV1<E>,
    new_epoch: &ProgramEpochV1<E>,
    accepted: Option<&ComputedVerifiedV1<E>>,
    changed: &crate::appearance::ChangedAppearanceInputsV1,
) -> Result<(PriorPoints, PriorComponents), ProgramCompileError> {
    let (CompiledTargetSelectionV1::Computed(old), CompiledTargetSelectionV1::Computed(new)) =
        (&old_epoch.target_selection, &new_epoch.target_selection)
    else {
        return Ok(Default::default());
    };
    let mut by_id = std::collections::HashMap::new();
    let exhausted = |_| ProgramCompileError::ResourceExhausted;
    by_id.try_reserve(old.components.len()).map_err(exhausted)?;
    for (index, component) in old.components.iter().enumerate() {
        if let Some(target) = unary_target(old_epoch, old, component) {
            by_id.insert(old.targets[target].id, (index, target));
        }
    }
    let mut points = PriorPoints::new();
    let mut entries = PriorComponents::new();
    for (index, component) in new.components.iter().enumerate() {
        let Some(target) = unary_target(new_epoch, new, component) else {
            continue;
        };
        let new_target = &new.targets[target];
        let Some(&(old_index, old_target)) = by_id.get(&new_target.id) else {
            continue;
        };
        let prior = &old.components[old_index];
        let old_value = &old.targets[old_target];
        if changed.affects(&component.physical)
            || old_value.declaration != new_target.declaration
            || old_value.shared_paint != new_target.shared_paint
            || old_value.effective_anchor != new_target.effective_anchor
            || old_value.reference_backdrop != new_target.reference_backdrop
        {
            continue;
        }
        if let Some(anchor) = &old.point_anchors {
            points.try_reserve(1).map_err(exhausted)?;
            points.insert(target, anchor.point(old_target));
        }
        if prior.mode != component.mode
            || prior.inputs != component.inputs
            || prior.constraints.len() != component.constraints.len()
            || !prior
                .constraints
                .iter()
                .zip(component.constraints.iter())
                .all(|(&a, &b)| {
                    let a = &old_epoch.constraints[a];
                    let b = &new_epoch.constraints[b];
                    match (&a.body, &b.body) {
                        (
                            CompiledProgramConstraintBodyV1::VisibleUnary {
                                slot: a_slot,
                                invocation: a_fn,
                                ..
                            },
                            CompiledProgramConstraintBodyV1::VisibleUnary {
                                slot: b_slot,
                                invocation: b_fn,
                                ..
                            },
                        ) => {
                            a_slot == b_slot
                                && a.id == b.id
                                && a.mode == b.mode
                                && a.same_pixel_input == b.same_pixel_input
                                && old_epoch.evaluator.constraint_content(*a_fn)
                                    == new_epoch.evaluator.constraint_content(*b_fn)
                        }
                        _ => false,
                    }
                })
        {
            continue;
        }
        let Some(verified) = accepted.filter(|v| {
            v.execution_profile == old.execution_profile
                && old.execution_profile == new.execution_profile
        }) else {
            continue;
        };
        let saved = &verified.components[old_index];
        // As in same-epoch component history, replay the actual Quality search
        // and its completion status. An exhausted budget stays unfinished.
        let reports = if saved.reports.is_empty() {
            None
        } else {
            Some(Arc::from(
                &verified
                    .reference_selections
                    .as_ref()
                    .ok_or(ProgramCompileError::InternalInvariant)?[saved.reports.clone()],
            ))
        };
        entries.try_reserve(1).map_err(exhausted)?;
        entries.insert(
            index,
            ComponentReuseEntryV1 {
                component: index,
                support: saved.support.clone(),
                values: vec![verified.values[old_target]],
                ranks: None,
                search: saved.search,
                reports,
            },
        );
    }
    Ok((points, entries))
}

#[cfg(test)]
mod anchor_update_tests {
    use super::*;
    use crate::program_wire::*;
    use crate::wcag22::Wcag22CriterionV1;

    fn definition(n: usize, first: Srgb8) -> Result<EncodedColorGraph, ProgramRuntimeErrorV1> {
        let white = Srgb8::new([255; 3]);
        let mut graph = AuthoredColorGraph::default();
        let mut options = AuthoredColorOptions::default();
        let mut outputs = Vec::new();
        for i in 0..n {
            graph.roles.push(AuthoredColorRole {
                name: format!("r{i}"),
                anchor: if i == 0 {
                    first
                } else {
                    Srgb8::new([67 + i as u8, 93, 107])
                },
                fixed: false,
                neutral: false,
            });
            options
                .role_preferences
                .insert(i, ColorRolePreference::HueAndChroma);
            let backdrop = graph.nodes.len();
            graph.nodes.push(AuthoredColorNode::Input {
                name: format!("base{i}"),
                reference: Some(white),
            });
            outputs.push(graph.nodes.len());
            graph.nodes.push(AuthoredColorNode::Use {
                role: i,
                backdrop,
                opacity: 1.0,
                contrast: Some(Wcag22CriterionV1::Sc143TextDefault),
                tone: None,
            });
        }
        graph.encode_with_options(&outputs, true, &options)
    }

    #[test]
    fn background_and_rebrand_preserve_joint_identity_and_reference_distances()
    -> Result<(), ProgramRuntimeErrorV1> {
        let originals = [
            [0, 110, 219],
            [48, 161, 71],
            [235, 103, 15],
            [206, 44, 133],
            [184, 135, 0],
            [223, 12, 36],
        ];
        let mut graph = AuthoredColorGraph::default();
        let mut options = AuthoredColorOptions {
            stable_relations: true,
            ..Default::default()
        };
        graph.nodes.push(AuthoredColorNode::Input {
            name: "paper".into(),
            reference: Some(Srgb8::new([255; 3])),
        });
        let mut outputs = Vec::new();
        for (i, pigment) in originals.into_iter().enumerate() {
            graph.roles.push(AuthoredColorRole {
                name: format!("series{i}"),
                anchor: Srgb8::new(pigment),
                fixed: false,
                neutral: false,
            });
            options
                .role_preferences
                .insert(i, ColorRolePreference::HueAndChroma);
            let node = graph.nodes.len();
            graph.nodes.push(AuthoredColorNode::Use {
                role: i,
                backdrop: 0,
                opacity: 1.0,
                contrast: Some(Wcag22CriterionV1::Sc1411GraphicalObject),
                tone: None,
            });
            for &other in &outputs {
                graph
                    .relations
                    .push(AuthoredColorRelation::SeparateFromReference {
                        members: [other, node],
                    });
            }
            outputs.push(node);
        }
        let encoded = graph.encode_with_options(&outputs, true, &options)?;
        let target = encoded
            .anchor_targets
            .iter()
            .find(|(role, _)| *role == 0)
            .expect("the first series has an editable anchor")
            .1;
        let bytes = encoded.composition.bytes;
        for goal in [
            ProgramResolutionGoalV1::FirstFrame,
            ProgramResolutionGoalV1::Quality,
        ] {
            let fresh = compile_color_program_owned(bytes.clone())?.instantiate(1)?;
            let mut edited = fresh
                .with_anchors(&[(target, Srgb8::new([189, 54, 128]))])?
                .expect("the new pigment differs from the original blue");
            let mut dimmed = compile_color_program_owned(bytes.clone())?.instantiate(1)?;
            for (revision, physical, changed) in [
                (1, [13, 17, 23], true),
                (1, [38, 44, 54], false),
                (2, [38, 44, 54], true),
            ] {
                let session = if changed { &mut edited } else { &mut dimmed };
                let background = ProgramObservationV1::from_rgb8(&[1], &physical, 1)
                    .expect("the single background input has one RGB triplet");
                let snapshot = session
                    .prepare_observed_view_with_goal(revision, background, &[], goal)?
                    .commit();
                assert_eq!(
                    snapshot.state(),
                    ProgramSnapshotStateV1::Ready,
                    "{goal:?} {physical:?} {changed} {:?} {:?}",
                    snapshot.reason(),
                    snapshot.diagnostics()
                );
                let paints: Vec<_> = snapshot
                    .outputs()
                    .iter()
                    .map(|paint| paint.source())
                    .collect();
                assert_eq!(paints.len(), originals.len());
                for (i, &paint) in paints.iter().enumerate() {
                    let anchor = if changed && i == 0 {
                        [189, 54, 128]
                    } else {
                        originals[i]
                    };
                    let identity = crate::color_intent::ColorIdentityDomainV1::new(
                        Srgb8::new(anchor),
                        false,
                        Default::default(),
                    )
                    .expect("each series has a valid default identity domain");
                    assert!(identity.contains(paint));
                    for j in 0..i {
                        let distance = |a: Srgb8, b: Srgb8| squared_distance(lab(a), lab(b)).sqrt();
                        assert!(
                            distance(paint, paints[j])
                                >= distance(Srgb8::new(originals[i]), Srgb8::new(originals[j]))
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn shared_ink_retains_only_work_whose_visible_grounds_stayed_the_same()
    -> Result<(), ProgramRuntimeErrorV1> {
        let white = Srgb8::new([255; 3]);
        let blue = Srgb8::new([30, 90, 132]);
        let mut graph = AuthoredColorGraph::default();
        let mut options = AuthoredColorOptions::default();
        let mut outputs = vec![];
        graph.nodes.push(AuthoredColorNode::Input {
            name: "canvas".into(),
            reference: Some(white),
        });
        let paint = |role, backdrop, opacity, contrast| AuthoredColorNode::Use {
            role,
            backdrop,
            opacity,
            contrast,
            tone: None,
        };
        for i in 0..3 {
            let tint = graph.roles.len();
            graph.roles.push(AuthoredColorRole {
                name: format!("wash{i}"),
                anchor: blue,
                fixed: true,
                neutral: false,
            });
            let ink = graph.roles.len();
            graph.roles.push(AuthoredColorRole {
                name: format!("ink{i}"),
                anchor: blue,
                fixed: false,
                neutral: false,
            });
            options
                .role_preferences
                .insert(ink, ColorRolePreference::HueAndChroma);
            let nested = graph.nodes.len();
            graph.nodes.push(paint(tint, 0, 0.25, None));
            let first = graph.nodes.len();
            let read = Some(Wcag22CriterionV1::Sc143TextDefault);
            graph.nodes.push(paint(ink, 0, 1.0, read));
            graph.nodes.push(paint(ink, nested, 1.0, read));
            options.shared_paints.insert(first + 1, first);
            outputs.push(first + 1);
        }
        let encoded = graph.encode_with_options(&outputs, true, &options)?;
        let fresh = || compile_color_program(&encoded.composition.bytes)?.instantiate(1);
        let mut session = fresh()?;
        let observe = |session: &mut ProgramSessionV1| {
            let input = ProgramObservationV1::from_rgb8(&[1], &[255; 3], 1).expect("one canvas");
            session.update_observed_view(1, input)
        };
        let mut overrides = std::collections::BTreeMap::new();
        assert_eq!(
            observe(&mut session)?.state(),
            ProgramSnapshotStateV1::Ready
        );
        for (role, rgb) in [
            (1, [24, 100, 110]),
            (3, [140, 60, 110]),
            (0, [241, 25, 35]),
            (1, blue.bytes()),
            (0, blue.bytes()),
        ] {
            let target = encoded
                .anchor_targets
                .iter()
                .find(|(r, _)| *r == role)
                .expect("declared pigment")
                .1;
            let color = Srgb8::new(rgb);
            overrides.insert(target, color);
            let mut cold = fresh()?;
            let all: Vec<_> = overrides.iter().map(|(&k, &v)| (k, v)).collect();
            if let Some(changed) = cold.with_anchors(&all)? {
                cold = changed;
            }
            let expected = observe(&mut cold)?;
            COMPONENT_SEARCHES.set(0);
            COMPONENT_HITS.set(0);
            session = session
                .with_anchors(&[(target, color)])?
                .expect("new palette value");
            let actual = observe(&mut session)?;
            assert_eq!(
                (COMPONENT_SEARCHES.get(), COMPONENT_HITS.get()),
                (1, 2),
                "role {role}"
            );
            assert_eq!(actual.outputs(), expected.outputs());
            assert_eq!(actual.assessment_report(), expected.assessment_report());
            assert_eq!(actual.optimality(), expected.optimality());
        }
        Ok(())
    }

    #[test]
    fn shared_text_reads_the_visible_card_and_its_actual_ground()
    -> Result<(), ProgramRuntimeErrorV1> {
        let gray = |value| Srgb8::new([value; 3]);
        let paint = |role, backdrop, opacity, contrast| AuthoredColorNode::Use {
            role,
            backdrop,
            opacity,
            contrast,
            tone: None,
        };
        // Each ink serves both the nested card and the paper directly.
        for (card_opacity, edited_role, observed_card, expected_searches) in [
            (1.0, 0, None, 0),
            (1.0, 1, None, 12),
            (0.5, 0, None, 12),
            (0.0, 1, None, 0),
            (1.0, 0, Some(0.5), 12),
        ] {
            let mut graph = AuthoredColorGraph::default();
            graph.nodes.push(AuthoredColorNode::Input {
                name: "paper".into(),
                reference: Some(gray(250)),
            });
            for (name, value) in [("undercoat", 160), ("card", 252)] {
                graph.roles.push(AuthoredColorRole {
                    name: name.into(),
                    anchor: gray(value),
                    fixed: true,
                    neutral: false,
                });
            }
            graph.nodes.push(paint(0, 0, 1.0, None));
            graph.nodes.push(paint(1, 1, card_opacity, None));
            let mut options = AuthoredColorOptions::default();
            if observed_card.is_some() {
                options.opacity_ports.insert(2, 0);
            }
            let mut outputs = Vec::new();
            for i in 0..12 {
                let role = graph.roles.len();
                graph.roles.push(AuthoredColorRole {
                    name: format!("ink{i}"),
                    anchor: gray(152 + i),
                    fixed: false,
                    neutral: false,
                });
                options
                    .role_preferences
                    .insert(role, ColorRolePreference::HueAndChroma);
                let first = graph.nodes.len();
                let read = Some(Wcag22CriterionV1::Sc143TextDefault);
                graph.nodes.push(paint(role, 2, 1.0, read));
                graph.nodes.push(paint(role, 0, 1.0, read));
                options.shared_paints.insert(first + 1, first);
                outputs.push(first + 1);
            }
            let encoded = graph.encode_with_options(&outputs, true, &options)?;
            let target = encoded
                .anchor_targets
                .iter()
                .find(|(role, _)| *role == edited_role)
                .expect("each editable role exports its target")
                .1;
            let fresh = || compile_color_program(&encoded.composition.bytes)?.instantiate(1);
            let observe = |session: &mut ProgramSessionV1, opacity| {
                let input = ProgramObservationV1::from_rgb8(&[1], &[244; 3], 1).expect("one paper");
                let material: Vec<_> = encoded
                    .opacity_ports
                    .iter()
                    .map(|&(_, port)| (port, opacity))
                    .collect();
                Ok::<_, ProgramRuntimeErrorV1>(
                    session
                        .prepare_observed_view_with_goal(
                            1,
                            input,
                            &material,
                            ProgramResolutionGoalV1::Quality,
                        )?
                        .commit(),
                )
            };
            let mut original = fresh()?;
            let before = observe(&mut original, card_opacity)?;
            let edits = [(target, gray(224))];
            COMPONENT_SEARCHES.set(0);
            COMPONENT_HITS.set(0);
            let mut edited = original.with_anchors(&edits)?.expect("different pigment");
            let alpha = observed_card.unwrap_or(card_opacity);
            let actual = observe(&mut edited, alpha)?;
            assert_eq!(
                (COMPONENT_SEARCHES.get(), COMPONENT_HITS.get()),
                (expected_searches, 12 - expected_searches),
                "card {card_opacity}, edited role {edited_role}, observed {observed_card:?}"
            );
            let mut cold = fresh()?.with_anchors(&edits)?.expect("different pigment");
            let expected = observe(&mut cold, alpha)?;
            assert_eq!(before.state(), ProgramSnapshotStateV1::Ready);
            assert_eq!(actual.state(), ProgramSnapshotStateV1::Ready);
            assert_eq!(actual.outputs(), expected.outputs());
            assert_eq!(actual.assessment_report(), expected.assessment_report());
            assert_eq!(actual.optimality(), expected.optimality());
            if expected_searches == 0 {
                assert_eq!(before.outputs(), actual.outputs());
            }
        }
        Ok(())
    }

    #[test]
    fn changing_one_independent_anchor_only_searches_its_component()
    -> Result<(), ProgramRuntimeErrorV1> {
        for n in [2, 16, 64] {
            let next = Srgb8::new([89, 91, 111]);
            let original = definition(n, Srgb8::new([56, 91, 111]))?;
            let changed = original
                .anchor_targets
                .iter()
                .find(|(role, _)| *role == 0)
                .expect("role zero has an exported target")
                .1;
            let create = |graph: EncodedColorGraph| {
                compile_color_program_owned(graph.composition.bytes)?.instantiate(1)
            };
            let white = vec![255; n * 3];
            let observe = |session: &mut ProgramSessionV1| {
                let backgrounds = ProgramObservationV1::from_rgb8(&[1], &white, n)
                    .expect("one white RGB triplet for every input");
                session.update_observed_view(1, backgrounds)
            };
            let fresh = observe(&mut create(definition(n, next)?)?)?;
            let mut session = create(original)?;
            assert_eq!(
                observe(&mut session)?.state(),
                ProgramSnapshotStateV1::Ready
            );
            COMPONENT_SEARCHES.set(0);
            COMPONENT_HITS.set(0);
            let mut changed_session = session
                .with_anchors(&[(changed, next)])?
                .expect("role zero changed");
            let actual = observe(&mut changed_session)?;
            assert_eq!(actual.outputs(), fresh.outputs());
            assert_eq!(actual.assessment_report(), fresh.assessment_report());
            assert_eq!(actual.optimality(), fresh.optimality());
            assert_eq!(
                (COMPONENT_SEARCHES.get(), COMPONENT_HITS.get()),
                (1, n - 1),
                "{n} independent components"
            );
        }
        Ok(())
    }
}
