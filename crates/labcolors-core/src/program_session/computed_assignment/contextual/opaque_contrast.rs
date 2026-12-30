use super::*;
use crate::wcag22::{Wcag22ApplicableDecisionV1, Wcag22AssessmentV1, evaluate_wcag22_srgb8};

impl ContextV1<'_> {
    /// Project an opaque paint against its current backgrounds. A foreground
    /// on top of it can move later, so only a lone variable considers both
    /// orders of the contrast pair. The whole tuple still has to pass.
    pub(super) fn opaque_contrast_source<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        local: usize,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        work: &mut u64,
        rank: impl FnOnce(Srgb8, &mut u64, &mut dyn FnMut(Srgb8) -> bool) -> Option<Srgb8>,
    ) -> Result<Option<Srgb8>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let (&[case], Some(indices)) = (self.local_cases.order.as_slice(), self.constraint_indices)
        else {
            return Ok(None);
        };
        let target = &self.targets[local];
        let port = target_paint_input_id(target.id);
        let charge = epoch
            .graph
            .case_node_bound(self.physical, runtime.workspace)
            .saturating_add(indices.len()) as u64;
        let Some(remaining) = work.checked_sub(charge) else {
            return Ok(None);
        };
        *work = remaining;
        let inputs = scenarios
            .physical_values(case)
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        let mut paints = prepare_candidate_paints(
            &epoch.graph,
            self.physical,
            runtime.bindings,
            epoch.observation_group.schema.as_slice(),
            runtime.workspace,
        )
        .map_err(map_program_execution_binding_error)?;
        let view = paints.evaluate_physical_case(inputs);
        let mut conditions = Vec::new();
        for &index in indices {
            let rule = &epoch.constraints[index];
            if !ProgramEvaluationPhaseV1::Hard.includes(rule.mode) {
                continue;
            }
            let CompiledProgramConstraintBodyV1::VisibleUnary {
                occurrence,
                slot,
                invocation,
                ..
            } = rule.body
            else {
                continue;
            };
            let ProgramConstraintContentV1::Wcag22Srgb8 { criterion, .. } =
                epoch.evaluator.constraint_content(invocation)
            else {
                continue;
            };
            let point = view
                .occurrence_at(slot)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            let certificate = point.certificate();
            if certificate.subject_opacity().value() != 1.0 || !point.emission().exact() {
                continue;
            }
            let foreground = epoch.graph.occurrence_source_input(occurrence) == Some(port);
            if !foreground && self.targets.len() > 1 {
                continue;
            }
            let mut fixed_rgb = foreground.then(|| certificate.backdrop_rgb());
            for (source, alpha) in view.backdrop_paints(slot) {
                let Some(left) = work.checked_sub(1) else {
                    return Ok(None);
                };
                *work = left;
                if alpha.value() == 0.0 {
                    continue;
                }
                if !foreground {
                    // The nearest visible coat must itself supply the opaque background.
                    fixed_rgb =
                        (source == port && alpha.value() == 1.0).then(|| certificate.subject_rgb());
                    break;
                }
                if source == port {
                    // Changing this pigment would also change its own visible backdrop.
                    fixed_rgb = None;
                    break;
                }
            }
            let Some(fixed_rgb) = fixed_rgb else { continue };
            conditions
                .try_reserve(1)
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            conditions.push((fixed_rgb, criterion));
        }
        if conditions.is_empty() {
            return Ok(None);
        }
        let (backdrop, _) =
            context_of(target, &view).ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        let domain = self.domains[local];
        let anchor = target.declaration.anchor;
        let identity = target.effective_intent().map(|intent| intent.identity);
        // Quantizing a gamut-mapped tone can take it outside the authored
        // character. Skip it while the next tone can still meet every use.
        let source_identity = target.opaque || target.declaration.source_identity();
        let source_displacement = target.opaque || target.declaration.measures_source();
        let mut accepts = |source| {
            domain.contains(source)
                && (!source_identity || identity.is_none_or(|identity| identity.contains(source)))
                && (!source_displacement || target.admits_displacement(lab(source)))
                && conditions.iter().all(|&(fixed_rgb, criterion)| {
                    matches!(
                        evaluate_wcag22_srgb8(source.bytes(), fixed_rgb, criterion),
                        Ok(Wcag22AssessmentV1::Evaluated {
                            decision: Wcag22ApplicableDecisionV1::Pass,
                            ..
                        })
                    )
                })
        };
        let charge = conditions.len() as u64 + 1;
        // Leave the ordinary ray its full 256 steps and authored origin.
        let allowance = (*work / charge).saturating_sub(257);
        let mut available = allowance;
        let ranked = rank(Srgb8::new(backdrop), &mut available, &mut accepts);
        *work -= (allowance - available) * charge;
        if self.targets.len() > 1 {
            return Ok(ranked);
        }
        let candidate = ranked.or_else(|| {
            tonal_ray::source_on_tonal_ray(anchor, target.character_source(), domain, |source| {
                *work = work.checked_sub(charge)?;
                Some(accepts(source))
            })
        });
        Ok(candidate.filter(|&source| source != anchor))
    }
}
