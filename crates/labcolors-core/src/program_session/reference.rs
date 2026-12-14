//! Immutable authored composition, evaluated by the same compositor as runtime.

use super::*;
#[cfg(test)]
use crate::appearance::{ContinuousPointPaintValueV1, ContinuousSrgbV1};
use crate::constraints::ProgramVisibleSeparationMeasurementV1;

/// Multipliers of the two bounds of the authored separation. The corridor
/// includes the reference interval; an absolute corridor need not do so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReferenceSeparationFactorsV1([u64; 2]);

impl ReferenceSeparationFactorsV1 {
    pub(crate) fn new(minimum: f64, maximum: f64) -> Option<Self> {
        ((0.0..=1.0).contains(&minimum) && maximum.is_finite() && maximum >= 1.0).then(|| {
            let minimum = if minimum == 0.0 { 0.0 } else { minimum };
            Self([minimum.to_bits(), maximum.to_bits()])
        })
    }

    pub(crate) fn values(self) -> [f64; 2] {
        self.0.map(f64::from_bits)
    }

    fn bounds_for(self, point: ProgramPointTargetV1) -> Option<VisibleSeparationBoundsV1> {
        let [minimum, maximum] = self.values();
        let unbounded = VisibleSeparationBoundsV1::new(0.0, 2.0).expect("valid distance domain");
        let [lower, upper] =
            ProgramVisibleSeparationMeasurementV1::against_backdrop(point, unbounded)
                .distance_bounds();
        let floor = lower * minimum;
        if minimum > 0.0 && floor == 0.0 {
            // Coincidence or overlapping emission intervals cannot establish a positive floor.
            return None;
        }
        VisibleSeparationBoundsV1::new(floor, (upper * maximum).min(2.0))
    }
}

pub(super) struct ReferenceCompositionV1<C = Srgb8> {
    occurrences: Vec<(OccurrenceId, C, C)>,
    separations: Vec<(ConstraintId, VisibleSeparationBoundsV1)>,
}

impl<C: Copy> ReferenceCompositionV1<C> {
    pub(super) fn occurrence(&self, id: OccurrenceId) -> Option<(C, C)> {
        self.occurrences
            .binary_search_by_key(&id, |entry| entry.0)
            .ok()
            .map(|index| (self.occurrences[index].1, self.occurrences[index].2))
    }
}

fn validate_inputs<'inputs>(
    reference_inputs: &'inputs mut Option<Vec<(SurfaceInputPortId, Srgb8)>>,
    targets: &[Target],
    graph: &CompiledAppearanceGraph,
) -> Result<Option<&'inputs [(SurfaceInputPortId, Srgb8)]>, ProgramCompileError> {
    let Some(inputs) = reference_inputs else {
        return Ok(None);
    };
    let invalid = || {
        ProgramCompileError::InvalidComputedAssignment(
            computed_assignment::ComputedAdmissionErrorV1::InvalidReferenceComposition,
        )
    };
    inputs.sort_unstable_by_key(|entry| entry.0);
    if !inputs
        .iter()
        .map(|entry| entry.0)
        .eq(graph.surface_input_ports())
    {
        return Err(invalid());
    }
    // Finite declarations have no authored source anchor. Arbitrarily choosing
    // one finite member would silently invent the reference composition.
    if targets
        .iter()
        .any(|target| matches!(target.intent, TargetIntentV1::Finite(_)))
    {
        return Err(invalid());
    }
    Ok(Some(inputs))
}

fn collect<C>(
    declarations: &[Occurrence],
    point_at: impl Fn(OccurrenceId) -> Option<(C, C)>,
) -> Result<ReferenceCompositionV1<C>, ProgramCompileError> {
    let mut occurrences = Vec::new();
    occurrences
        .try_reserve_exact(declarations.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for declaration in declarations {
        let (visible, backdrop) =
            point_at(declaration.id).ok_or(ProgramCompileError::InternalInvariant)?;
        occurrences.push((declaration.id, visible, backdrop));
    }
    occurrences.sort_unstable_by_key(|entry| entry.0);
    Ok(ReferenceCompositionV1 {
        occurrences,
        separations: Vec::new(),
    })
}

pub(super) fn compile<E: ProgramConstraintEvaluatorSetV1>(
    program: &mut Program<E>,
    graph: &CompiledAppearanceGraph,
    bindings: &AdmittedAppearanceBindings,
    derive_relations: bool,
) -> Result<Option<ReferenceCompositionV1>, ProgramCompileError> {
    let Some(inputs) = validate_inputs(&mut program.reference_inputs, &program.targets, graph)?
    else {
        return Ok(None);
    };
    let mut workspace = graph.new_workspace().map_err(map_binding_compile_error)?;
    let mut paints = graph
        .prepare_paints_for_surface_cases(
            bindings,
            inputs.iter().map(|entry| entry.0),
            &mut workspace,
        )
        .map_err(map_binding_compile_error)?;
    let evaluation = paints.evaluate_surface_inputs_canonical(|index| inputs[index].1);
    let mut reference = collect(&program.occurrences, |id| {
        let point = evaluation.occurrence(id)?;
        Some((
            Srgb8::new(point.visible()),
            Srgb8::new(point.certificate().backdrop_rgb()),
        ))
    })?;
    if !derive_relations {
        return Ok(Some(reference));
    }
    // Resolve declared bounds before discarding pixel provenance and precision.
    let stable = program.relation_reference_paints.is_some();
    let invalid = || {
        ProgramCompileError::InvalidComputedAssignment(
            computed_assignment::ComputedAdmissionErrorV1::InvalidReferenceComposition,
        )
    };
    for condition in &program.constraints.hard {
        let bounds = match condition.body() {
            ProgramConstraintBodyV1::ReferenceBackdropSeparation {
                occurrence,
                factors,
            } => {
                let point = evaluation.occurrence(*occurrence).ok_or(
                    ProgramCompileError::MissingConstraintOccurrence {
                        constraint: condition.id,
                        occurrence: *occurrence,
                    },
                )?;
                let point =
                    ProgramPointTargetV1::new(point.modeled_srgb8_point(), point.emission());
                factors.bounds_for(point).ok_or_else(invalid)?
            }
            ProgramConstraintBodyV1::VisibleRelation {
                relation,
                invocation: CoreRelationInvocationV1::ReferencePairSeparation,
            } => {
                let &[right] = relation.candidates() else {
                    return Err(ProgramCompileError::InternalInvariant);
                };
                let left = relation.reference();
                let first = evaluation.occurrence(left).ok_or(
                    ProgramCompileError::MissingVisibleRelationReference {
                        constraint: condition.id,
                        reference: left,
                    },
                )?;
                let second = evaluation.occurrence(right).ok_or(
                    ProgramCompileError::MissingVisibleRelationCandidate {
                        constraint: condition.id,
                        candidate: right,
                    },
                )?;
                let bounds = VisibleSeparationBoundsV1::at_least_reference(
                    Srgb8::new(first.visible()),
                    Srgb8::new(second.visible()),
                    first.comparison_radii(second),
                );
                // `distinct` in the stable declaration requires a positive original difference.
                if stable && bounds.minimum() == 0.0 {
                    return Err(invalid());
                }
                bounds
            }
            _ => continue,
        };
        reference
            .separations
            .try_reserve(1)
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        reference.separations.push((condition.id, bounds));
    }
    reference.separations.sort_unstable_by_key(|entry| entry.0);
    Ok(Some(reference))
}

/// Validate the declared relational reference. Only a rebrand that changes
/// its physical paints needs a second evaluation of the compositor.
pub(super) fn distinct_relation_bindings<E: ProgramConstraintEvaluatorSetV1>(
    program: &mut Program<E>,
    graph: &CompiledAppearanceGraph,
    current: &AdmittedAppearanceBindings,
) -> Result<Option<AdmittedAppearanceBindings>, ProgramCompileError> {
    let Some(paints) = &mut program.relation_reference_paints else {
        return Ok(None);
    };
    let invalid = || {
        ProgramCompileError::InvalidComputedAssignment(
            computed_assignment::ComputedAdmissionErrorV1::InvalidReferenceComposition,
        )
    };
    if program.reference_inputs.is_none() {
        return Err(invalid());
    }
    paints.sort_unstable_by_key(|entry| entry.0);
    if !paints
        .iter()
        .map(|entry| entry.0)
        .eq(program.targets.iter().map(|t| t.id))
    {
        return Err(invalid());
    }
    let mut fixed = std::collections::BTreeMap::new();
    for (target, (_, color)) in program.targets.iter().zip(paints.iter()) {
        match target.intent {
            TargetIntentV1::FixedSource(id) => {
                if fixed
                    .insert(id, *color)
                    .is_some_and(|prior| prior != *color)
                {
                    return Err(invalid());
                }
            }
            TargetIntentV1::Computed(_) => {}
            TargetIntentV1::Finite(_) => return Err(invalid()),
        }
    }
    let same_paints = paints
        .iter()
        .map(|(target, rgb)| {
            (
                target_paint_input_id(*target),
                EncodedPointPaintValueV1::opaque(*rgb),
            )
        })
        .eq(current.paint_inputs_canonical().iter().copied());
    if same_paints {
        return Ok(None);
    }
    graph
        .admit_bindings(&lower_bindings(
            program,
            program.relation_reference_paints.as_deref(),
        )?)
        .map(Some)
        .map_err(map_binding_compile_error)
}

impl ReferenceCompositionV1 {
    pub(super) fn separation(&self, id: ConstraintId) -> Option<VisibleSeparationBoundsV1> {
        let index = self
            .separations
            .binary_search_by_key(&id, |entry| entry.0)
            .ok()?;
        Some(self.separations[index].1)
    }
}

/// Authored appearance before RGB8 realization. Current and reference use the
/// same continuous interpreter, including every nested SurfaceFrom edge.
/// Ordered byte selection continues to call `compile` alone.
#[cfg(test)]
fn compile_continuous<E: ProgramConstraintEvaluatorSetV1>(
    program: &mut Program<E>,
    graph: &CompiledAppearanceGraph,
    bindings: &AdmittedAppearanceBindings,
) -> Result<Option<ReferenceCompositionV1<ContinuousSrgbV1>>, ProgramCompileError> {
    let Some(inputs) = validate_inputs(&mut program.reference_inputs, &program.targets, graph)?
    else {
        return Ok(None);
    };
    let sources = bindings.paint_inputs_canonical();
    let mut workspace = graph
        .new_continuous_workspace()
        .map_err(map_binding_compile_error)?;
    let mut paints = graph
        .prepare_continuous_surface_cases(
            None,
            bindings,
            |index| {
                let source = sources[index].1;
                ContinuousPointPaintValueV1::from_admitted(
                    ContinuousSrgbV1::from_srgb8(source.source()),
                    source.opacity(),
                )
            },
            &mut workspace,
        )
        .map_err(map_binding_compile_error)?;
    let evaluation = paints
        .evaluate_surface_inputs_canonical(|index| ContinuousSrgbV1::from_srgb8(inputs[index].1));
    collect(&program.occurrences, |id| {
        let point = evaluation.occurrence_at(graph.bind_occurrence(id)?)?;
        Some((point.visible(), point.backdrop()))
    })
    .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lcs_occurrence::{
        AdaptingLuminanceCdM2, AppearanceContextSchemaReleaseId, BackgroundLuminanceRatio,
        IEC_SRGB_D65_XYZ_FRAME_V1, SurroundProfileId,
    };

    fn nested_program() -> Program<Wcag22Srgb8V1> {
        let context = AppearanceContextId::from_inputs(
            AppearanceContextSchemaReleaseId::Ciecam16ViewingInputsV1,
            IEC_SRGB_D65_XYZ_FRAME_V1,
            AdaptingLuminanceCdM2::try_new(64.0).expect("64 cd/m² is a valid adapting luminance"),
            BackgroundLuminanceRatio::try_new(0.2).expect("0.2 is a valid background ratio"),
            SurroundProfileId::AverageV1,
        );
        let mut program = Program::new(
            [244, 1]
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    Source::new(
                        SourceId::new(index as u32),
                        ColorSignal::from_srgb8(Srgb8::new([value; 3])),
                    )
                })
                .collect(),
            (0..2)
                .map(|id| Target::fixed(TargetId::new(id), SourceId::new(id)))
                .collect(),
            ObservationGroup::new(ObservationGroupId::new(0), vec![SurfaceInputPortId::new(0)]),
            vec![
                OpacityInput::new(OpacityInputId::new(0), 0.85),
                OpacityInput::new(OpacityInputId::new(1), 0.5),
            ],
            (0..2)
                .flat_map(|id| {
                    [
                        Paint::Solid {
                            id: PaintId::new(2 * id),
                            target: TargetId::new(id),
                        },
                        Paint::Opacity {
                            id: PaintId::new(2 * id + 1),
                            source: PaintId::new(2 * id),
                            opacity: OpacityInputId::new(id),
                        },
                    ]
                })
                .collect(),
            vec![
                Surface::Input {
                    id: SurfaceId::new(0),
                    input: SurfaceInputPortId::new(0),
                },
                Surface::FromOccurrence {
                    id: SurfaceId::new(1),
                    occurrence: OccurrenceId::new(0),
                },
            ],
            (0..2)
                .map(|id| {
                    Occurrence::new(
                        OccurrenceId::new(id),
                        PaintId::new(2 * id + 1),
                        SurfaceId::new(id),
                        CompositionProfile::EncodedSrgb8SourceOverV1,
                        context,
                    )
                })
                .collect(),
            ConstraintSet::new(vec![], vec![]),
            vec![OutputBinding::new(OutputSlotId::new(0), PaintId::new(3))],
            Wcag22Srgb8V1,
        );
        program.reference_inputs = Some(vec![(SurfaceInputPortId::new(0), Srgb8::new([255; 3]))]);
        program
    }

    fn physical(
        program: &mut Program<Wcag22Srgb8V1>,
    ) -> Result<(CompiledAppearanceGraph, AdmittedAppearanceBindings), ProgramCompileError> {
        canonicalize_sources_and_targets(program)?;
        let graph = lower_graph(program)?.compile().map_err(map_compile_error)?;
        let bindings = graph
            .admit_bindings(&lower_bindings(program, None)?)
            .map_err(map_binding_compile_error)?;
        Ok((graph, bindings))
    }

    #[test]
    fn reference_pair_uses_the_certified_lower_bound_of_the_authored_nested_pixels()
    -> Result<(), ProgramCompileError> {
        let mut program = nested_program();
        let left = OccurrenceId::new(0);
        let right = OccurrenceId::new(1);
        for (id, first, second) in [(4, left, right), (3, right, left)] {
            let pair =
                DirectedRelationV1::try_new(first, vec![second]).expect("two distinct occurrences");
            program
                .constraints
                .hard
                .push(ConstraintInvocation::pair_separation(
                    ConstraintId::new(id),
                    pair,
                    None,
                ));
        }
        let (mut graph, bindings) = physical(&mut program)?;
        assert!(graph.set_raster_precision(left));
        assert!(graph.set_raster_precision(right));
        let reference =
            compile(&mut program, &graph, &bindings, true)?.expect("authored nested composition");
        let mut workspace = graph.new_workspace().map_err(map_binding_compile_error)?;
        let mut prepared = graph
            .prepare_paints_for_surface_cases(
                &bindings,
                [SurfaceInputPortId::new(0)],
                &mut workspace,
            )
            .map_err(map_binding_compile_error)?;
        let current = prepared.evaluate_surface_inputs_canonical(|_| Srgb8::new([255; 3]));
        let first = current.occurrence(left).expect("visible parent");
        let second = current.occurrence(right).expect("visible nested layer");
        let actual = crate::constraints::ProgramVisibleSeparationMeasurementV1::between(
            Srgb8::new(first.visible()),
            Srgb8::new(second.visible()),
            first.comparison_radii(second),
            VisibleSeparationBoundsV1::new(0.0, 2.0).expect("full interval"),
        );
        let forward = reference
            .separation(ConstraintId::new(4))
            .expect("first pair");
        assert_eq!(Some(forward), reference.separation(ConstraintId::new(3)));
        assert!(forward.minimum() > 0.0 && forward.minimum() < actual.distance());
        assert_eq!(forward.minimum(), actual.distance_bounds()[0]);
        assert_eq!(forward.maximum(), 2.0);
        Ok(())
    }

    #[test]
    fn nested_reference_matches_continuous_current_and_preserves_ordered_byte_reference()
    -> Result<(), ProgramCompileError> {
        let mut program = nested_program();
        let (graph, bindings) = physical(&mut program)?;
        let occurrence = OccurrenceId::new(1);
        crate::appearance::reset_paint_node_evaluation_count();
        let byte = compile(&mut program, &graph, &bindings, true)?
            .expect("fixture declares reference inputs");
        assert_eq!(
            crate::appearance::paint_node_evaluation_count(),
            4,
            "ordered compilation must not eagerly evaluate a second reference"
        );
        assert_eq!(
            byte.occurrence(occurrence),
            Some((Srgb8::new([124; 3]), Srgb8::new([246; 3])))
        );
        let reference = compile_continuous(&mut program, &graph, &bindings)?
            .expect("fixture declares reference inputs");
        let expected = reference
            .occurrence(occurrence)
            .expect("nested reference contains the child occurrence");
        assert_eq!(expected.0.channels(), [123.325; 3]);
        assert_eq!(expected.1.channels(), [245.65; 3]);

        let mut workspace = graph
            .new_continuous_workspace()
            .map_err(map_binding_compile_error)?;
        let mut paints = graph
            .prepare_continuous_surface_cases(
                None,
                &bindings,
                |index| {
                    let input = bindings.paint_inputs_canonical()[index].1;
                    ContinuousPointPaintValueV1::from_admitted(
                        ContinuousSrgbV1::from_srgb8(input.source()),
                        input.opacity(),
                    )
                },
                &mut workspace,
            )
            .map_err(map_binding_compile_error)?;
        let view = paints.evaluate_surface_inputs_canonical(|_| {
            ContinuousSrgbV1::from_srgb8(Srgb8::new([255; 3]))
        });
        let current = view
            .occurrence_at(
                graph
                    .bind_occurrence(occurrence)
                    .expect("fixture binds the child occurrence"),
            )
            .expect("evaluated view contains the child occurrence");
        assert_eq!((current.visible(), current.backdrop()), expected);
        Ok(())
    }

    #[test]
    fn both_reference_interpretations_share_authored_input_and_finite_admission()
    -> Result<(), ProgramCompileError> {
        let invalid = |result| {
            matches!(
                result,
                Err(ProgramCompileError::InvalidComputedAssignment(
                    computed_assignment::ComputedAdmissionErrorV1::InvalidReferenceComposition
                ))
            )
        };
        let mut program = nested_program();
        let (graph, bindings) = physical(&mut program)?;
        for inputs in [
            vec![],
            vec![(SurfaceInputPortId::new(99), Srgb8::new([255; 3]))],
            vec![(SurfaceInputPortId::new(0), Srgb8::new([255; 3])); 2],
        ] {
            program.reference_inputs = Some(inputs);
            crate::appearance::reset_paint_node_evaluation_count();
            assert!(invalid(
                compile(&mut program, &graph, &bindings, true).map(|_| ())
            ));
            assert!(invalid(
                compile_continuous(&mut program, &graph, &bindings).map(|_| ())
            ));
            assert_eq!(crate::appearance::paint_node_evaluation_count(), 0);
        }
        program.reference_inputs = Some(vec![(SurfaceInputPortId::new(0), Srgb8::new([255; 3]))]);
        program.targets[0] = Target::finite(
            TargetId::new(0),
            FinitePaintDomainV1::try_new(vec![TargetCandidateV1::new(
                TargetCandidateId::new(0),
                EncodedPointPaintValueV1::opaque(Srgb8::new([244; 3])),
            )])
            .expect("fixture declares one finite paint"),
        );
        assert!(invalid(
            compile(&mut program, &graph, &bindings, true).map(|_| ())
        ));
        assert!(invalid(
            compile_continuous(&mut program, &graph, &bindings).map(|_| ())
        ));
        assert_eq!(crate::appearance::paint_node_evaluation_count(), 0);
        program.reference_inputs = None;
        assert!(compile(&mut program, &graph, &bindings, true)?.is_none());
        assert!(compile_continuous(&mut program, &graph, &bindings)?.is_none());
        assert_eq!(crate::appearance::paint_node_evaluation_count(), 0);
        Ok(())
    }
}
