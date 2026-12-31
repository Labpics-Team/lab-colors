//! What the chosen paints meet in one observation: its distinct physical
//! cases, the report about the original scene and the final check.
use super::*;
use crate::observation::PhysicalValuesV1;
use crate::color_intent::reference_transport::{ReferenceTransportV1, contrast_ratio, polarity};
use crate::program_wire::{
    ProgramReferenceCaseV1, ProgramReferencePreferenceV1, ProgramReferenceSelectionV1,
};

type Failure<E> = ProgramSessionEvaluationError<ProgramEvaluatorError<E>>;

#[derive(Default)]
struct LocalCasesV1 {
    order: Vec<usize>,
    representatives: Vec<usize>,
}

/// The admitted observation of one component. Cache support, choice and
/// report derive from the same partition of its physical cases.
pub(super) struct LocalObservationV1<'a, 's> {
    component: &'a ComputedComponentV1,
    scenarios: NonEmptyScenarioSetV1<'s>,
    pub(super) shared_paints: &'s [bool],
    support_step: usize,
    cases: LocalCasesV1,
}

impl<'a, 's> LocalObservationV1<'a, 's> {
    pub(super) fn prepare<E: ProgramConstraintEvaluatorSetV1>(
        component: &'a ComputedComponentV1,
        scenarios: NonEmptyScenarioSetV1<'s>,
        material_ports: &[OpacityInputId],
    ) -> Result<Self, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        Self::prepare_for_materials::<E>(
            component,
            scenarios,
            scenarios
                .observation()
                .reads_byte(&component.material_inputs, material_ports),
        )
    }

    pub(super) fn prepare_for_materials<E: ProgramConstraintEvaluatorSetV1>(
        component: &'a ComputedComponentV1,
        scenarios: NonEmptyScenarioSetV1<'s>,
        reads_coordinate: bool,
    ) -> Result<Self, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let layout = scenarios.observation().material_cases();
        let cases = match layout {
            Some(layout) => {
                material_cases::<E>(&component.inputs, scenarios, layout, reads_coordinate)?
            }
            None => local_cases::<E>(&component.inputs, scenarios)?,
        };
        Ok(Self {
            component,
            scenarios,
            shared_paints: &[],
            support_step: if layout.is_some() && reads_coordinate {
                256
            } else {
                1
            },
            cases,
        })
    }

    pub(super) fn support<E: ProgramConstraintEvaluatorSetV1>(
        &self,
    ) -> Result<Vec<ColorSignal>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let inputs = &self.component.inputs;
        // Direction and scalar opacity are retained separately. One level
        // contains the complete ordered spatial support of this component.
        let order = self.cases.order.iter().step_by(self.support_step);
        let count = order
            .len()
            .checked_mul(inputs.len())
            .ok_or(ProgramSessionEvaluationError::ResourceExhausted)?;
        let mut support = Vec::new();
        support
            .try_reserve_exact(count)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        for &case in order {
            let values = self
                .scenarios
                .physical_values(case)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            support.extend(inputs.iter().map(|&input| values[input]));
        }
        Ok(support)
    }
}

fn compare_local_rows(
    inputs: &[usize],
    left: PhysicalValuesV1<'_>,
    right: PhysicalValuesV1<'_>,
) -> Ordering {
    inputs
        .iter()
        .map(|&input| left[input])
        .cmp(inputs.iter().map(|&input| right[input]))
        .then_with(|| {
            left.material
                .and_then(|row| row.phase())
                .cmp(&right.material.and_then(|row| row.phase()))
        })
}

fn case_order_for_inputs<E: ProgramConstraintEvaluatorSetV1>(
    inputs: &[usize],
    scenarios: NonEmptyScenarioSetV1<'_>,
    count: usize,
    mut record_duplicate: impl FnMut(usize, usize),
) -> Result<Vec<usize>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let mut cases = Vec::new();
    cases
        .try_reserve_exact(count)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    for case in 0..count {
        let values = scenarios
            .physical_values(case)
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        if inputs.iter().any(|&input| input >= values.len()) {
            return Err(ProgramSessionEvaluationError::InternalInvariant);
        }
        cases.push((case, values));
    }
    let compare = |left, right| compare_local_rows(inputs, left, right);
    cases.sort_unstable_by(|left, right| compare(left.1, right.1));
    cases.dedup_by(|later, retained| {
        if compare(later.1, retained.1) != Ordering::Equal {
            return false;
        }
        record_duplicate(later.0, retained.0);
        true
    });
    let mut order = Vec::new();
    order
        .try_reserve_exact(cases.len())
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    for (case, _) in cases {
        order.push(case);
    }
    Ok(order)
}

fn local_cases<E: ProgramConstraintEvaluatorSetV1>(
    inputs: &[usize],
    scenarios: NonEmptyScenarioSetV1<'_>,
) -> Result<LocalCasesV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let mut representatives = buffer(scenarios.len().get(), 0)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    let order = case_order_for_inputs::<E>(
        inputs,
        scenarios,
        scenarios.len().get(),
        |case, representative| {
            representatives[case] = representative;
        },
    )?;
    for &case in &order {
        representatives[case] = case;
    }
    Ok(LocalCasesV1 {
        order,
        representatives,
    })
}

/// Sort spatial tuples once. Each distinct byte is relevant only for
/// components reading this coordinate; all others search their spatial support.
fn material_cases<E: ProgramConstraintEvaluatorSetV1>(
    inputs: &[usize],
    scenarios: NonEmptyScenarioSetV1<'_>,
    layout: crate::observation::OpacityByteCases,
    reads_byte: bool,
) -> Result<LocalCasesV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let stride = layout.spatial.get();
    let exhausted = |_| ProgramSessionEvaluationError::ResourceExhausted;
    let mut representatives = buffer(scenarios.len().get(), 0).map_err(exhausted)?;
    let spatial = case_order_for_inputs::<E>(inputs, scenarios, stride, |case, first| {
        representatives[case] = first;
    })?;
    for &case in &spatial {
        representatives[case] = case;
    }
    if layout.separate {
        let first = representatives[0];
        if reads_byte && spatial.len() != 1 {
            return Err(ProgramSessionEvaluationError::InternalInvariant);
        }
        let mut order = spatial;
        if reads_byte {
            order
                .try_reserve_exact(255)
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        }
        for (case, rep) in representatives.iter_mut().enumerate().skip(stride) {
            *rep = if reads_byte {
                order.push(case);
                case
            } else {
                first
            };
        }
        return Ok(LocalCasesV1 {
            order,
            representatives,
        });
    }
    for k in 1..256 {
        let start = k * stride;
        for x in 0..stride {
            representatives[start + x] = representatives[x] + if reads_byte { start } else { 0 };
        }
    }
    if !reads_byte {
        return Ok(LocalCasesV1 {
            order: spatial,
            representatives,
        });
    }
    let mut order = Vec::new();
    order
        .try_reserve_exact(spatial.len() * 256)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    for x in spatial {
        order.extend((0..256).map(|k| k * stride + x));
    }
    Ok(LocalCasesV1 {
        order,
        representatives,
    })
}

/// What the chosen paints do on the observed backgrounds next to what they did
/// in the original scene.
pub(super) fn reports<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    observation: &LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    values: &[Srgb8],
) -> Result<Option<Arc<[ProgramReferenceSelectionV1]>>, Failure<E>> {
    let broken = || ProgramSessionEvaluationError::InternalInvariant;
    let component = observation.component;
    let targets = ComputedTargetsV1::new(selection, Some(component));
    let mut reports = Vec::new();
    for target in targets.iter() {
        if target.reference_backdrop.is_none() {
            continue;
        }
        reports.push(ProgramReferenceSelectionV1 {
            target_id: target.id.value(),
            occurrence_id: target
                .effective_intent()
                .and_then(|intent| intent.appearance)
                .ok_or_else(broken)?
                .value(),
            preference: if target.has_explicit_tone() {
                ProgramReferencePreferenceV1::ExplicitTone
            } else {
                ProgramReferencePreferenceV1::ReferenceStrength
            },
            prefer_hue_chroma: target.declaration.prefer_hue_chroma(),
            capacity: None,
            cases: Arc::from([]),
        });
    }
    if reports.is_empty() {
        return Ok(None);
    }
    apply_targets::<E>(targets, runtime, values)?;
    let mut rows = vec![Vec::new(); reports.len()];
    let scenarios = observation.scenarios;
    let mut paints = prepare_candidate_paints(
        &epoch.graph,
        Some(&component.physical),
        runtime.bindings,
        epoch.observation_group.schema.as_slice(),
        runtime.workspace,
    )
    .map_err(map_program_execution_binding_error)?;
    for case in 0..scenarios.len().get() {
        // Repeated physical cases answer with their first occurrence.
        let inputs = scenarios
            .physical_values(observation.cases.representatives[case])
            .ok_or_else(broken)?;
        let view = paints.evaluate_physical_case(inputs);
        let referenced = targets
            .iter()
            .filter_map(|target| Some((target, target.reference_backdrop?)));
        for (row, (target, reference_backdrop)) in rows.iter_mut().zip(referenced) {
            let sample = target
                .appearance
                .and_then(|slot| view.occurrence_at(slot))
                .ok_or_else(broken)?;
            let visible = Srgb8::new(sample.visible());
            let backdrop = Srgb8::new(sample.certificate().backdrop_rgb());
            let model = ReferenceTransportV1::new(target.effective_anchor(), reference_backdrop);
            let direction = polarity(visible, backdrop);
            let contrast = contrast_ratio(visible, backdrop);
            let mut preferred = model.lab_for(backdrop, direction);
            let curve = target.effective_intent().and_then(|intent| intent.tone);
            if let Some(curve) = curve {
                let ground = match target.tone_input {
                    Some(ToneSourceV1::Input(input)) => inputs[input].srgb8(),
                    _ => backdrop,
                };
                preferred[0] = curve.preferred_lightness(ground);
            } else if target.has_explicit_tone() {
                preferred[0] = target.anchor_lab[0];
            }
            row.push(ProgramReferenceCaseV1 {
                case_index: case,
                reference_visible: target.effective_anchor(),
                reference_backdrop,
                actual_visible: visible,
                actual_backdrop: backdrop,
                reference_contrast_bits: model.reference_contrast().to_bits(),
                actual_contrast_bits: contrast.to_bits(),
                polarity: direction,
                strength_loss_bits: (model.reference_log_contrast() - contrast.ln())
                    .max(0.0)
                    .to_bits(),
                virtual_distance_squared_bits: squared_distance(lab(visible), preferred).to_bits(),
            });
        }
    }
    for (report, row) in reports.iter_mut().zip(rows) {
        report.cases = row.into();
    }
    Ok(Some(reports.into()))
}

/// Strength of every paint in the original scene, before rounding to codes.
pub(super) fn compile_transports<E: ProgramConstraintEvaluatorSetV1>(
    epoch: &mut ProgramEpochV1<E>,
) -> Result<(), ProgramCompileError> {
    use crate::appearance::PointPaintValueV1;
    use crate::certified_numeric::{CertifiedRgbV1, PointTransformCache};
    let CompiledTargetSelectionV1::Computed(selection) = &epoch.target_selection else {
        return Ok(());
    };
    let Some(inputs) = epoch.reference_inputs.as_ref() else {
        return Ok(());
    };
    let rgb = |rgb: Srgb8| CertifiedRgbV1::from_encoded(rgb.bytes().map(f64::from));
    let mut workspace = epoch
        .graph
        .new_certified_workspace()
        .map_err(map_binding_compile_error)?;
    let mut transforms =
        PointTransformCache::new().map_err(|_| ProgramCompileError::ResourceExhausted)?;
    let sources = epoch.binding_template.paint_inputs_canonical();
    let mut scene = epoch
        .graph
        .prepare_certified_surface_cases(
            None,
            &epoch.binding_template,
            |index| {
                PointPaintValueV1::from_admitted(
                    rgb(sources[index].1.source()),
                    sources[index].1.opacity(),
                )
            },
            &mut workspace,
        )
        .map_err(map_binding_compile_error)?;
    let view = scene.evaluate_surface_inputs_canonical(|index| rgb(inputs[index].1));
    let mut transports = Vec::new();
    for target in &selection.targets {
        let Some(ground) = target.reference_backdrop else {
            transports.push(None);
            continue;
        };
        let point = target
            .appearance
            .and_then(|slot| view.occurrence_at(slot))
            .ok_or(ProgramCompileError::InternalInvariant)?;
        let mut exact = || {
            let (visible, backdrop) = (point.visible?, point.backdrop?);
            let [l, a, b] = transforms.evaluate(visible)?;
            let visible_y = transforms.luminance(visible)?.midpoint_f64()?;
            let backdrop_y = transforms.luminance(backdrop)?.midpoint_f64()?;
            Ok::<_, crate::certified_numeric::NumericUncertaintyV1>(
                ReferenceTransportV1::from_continuous(
                    [l.midpoint_f64()?, a.midpoint_f64()?, b.midpoint_f64()?],
                    backdrop_y,
                    transforms.contrast(visible, backdrop)?.midpoint_f64()?,
                    crate::color_intent::reference_transport::luminance_polarity(
                        visible_y, backdrop_y,
                    ),
                ),
            )
        };
        transports.push(Some(exact().unwrap_or_else(|_| {
            ReferenceTransportV1::new(target.effective_anchor(), ground)
        })));
    }
    if let CompiledTargetSelectionV1::Computed(selection) = &mut epoch.target_selection {
        for (target, transport) in selection.targets.iter_mut().zip(transports) {
            target.transport = transport;
        }
    }
    Ok(())
}
