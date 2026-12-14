//! Transfer local evidence across an edit to authored RGB values.
use super::*;

type PriorPoints =
    std::collections::HashMap<usize, contextual::reference_completion::RetainedPointV1>;
type PriorComponents = std::collections::HashMap<usize, ComponentReuseEntryV1>;

// Private to recompilation of identical authoring bytes except anchor RGB. A direct
// opaque use reads its own paint and external inputs only. Any other hard factor,
// shared material or layered backdrop takes the ordinary fresh-component path.
fn direct_target<E: ProgramConstraintEvaluatorSetV1>(
    epoch: &ProgramEpochV1<E>,
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
) -> Option<usize> {
    let &[index] = component.targets.as_ref() else {
        return None;
    };
    let target = &selection.targets[index];
    let occurrence = target.appearance?;
    (target.opaque && component.material_inputs.is_empty() && component.choices.is_empty()
        && matches!(&target.shared_paint, SharedPaintExposureV1::Observed(pairs) if pairs.is_empty())
        && epoch.graph.occurrence_dependency_depth(occurrence) == Some(0)
        && component.constraints.iter().all(|&i| matches!(epoch.constraints[i].body,
             CompiledProgramConstraintBodyV1::VisibleUnary { slot, invocation, .. }
                 if slot == occurrence && E::reusable_point_verdict(invocation))))
        .then_some(index)
}

pub(in crate::program_session::computed_assignment) fn unchanged_anchors<
    E: ProgramConstraintEvaluatorSetV1,
>(
    old_epoch: &ProgramEpochV1<E>,
    new_epoch: &ProgramEpochV1<E>,
    accepted: Option<&ComputedVerifiedV1<E>>,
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
        if let Some(target) = direct_target(old_epoch, old, component) {
            by_id.insert(old.targets[target].id, (index, target));
        }
    }
    let mut points = PriorPoints::new();
    let mut entries = PriorComponents::new();
    for (index, component) in new.components.iter().enumerate() {
        let Some(target) = direct_target(new_epoch, new, component) else {
            continue;
        };
        let new_target = &new.targets[target];
        let Some(&(old_index, old_target)) = by_id.get(&new_target.id) else {
            continue;
        };
        let prior = &old.components[old_index];
        let old_value = &old.targets[old_target];
        if old_value.declaration != new_target.declaration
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
                                invocation: a_fn, ..
                            },
                            CompiledProgramConstraintBodyV1::VisibleUnary {
                                invocation: b_fn, ..
                            },
                        ) => {
                            a.id == b.id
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
        if !saved.proves_optimum(prior.mode) {
            continue;
        }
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
