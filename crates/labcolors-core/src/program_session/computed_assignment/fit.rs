//! Choose the paints of one connected group.
//!
//! A ground keeps its own color and its content adapts to it. Content with a
//! preferred paint reverses that: its grounds give way first, inside their own
//! domains, and only when they cannot does it return to its ordinary color.
//!
//! Every paint has a finite list, nearest to its color first. Paints are placed
//! from the ground up. A dead end returns to the latest paint which took part in
//! it, so neighbours on one card do not multiply each other's work.

use super::*;

type Failure<E> = ProgramSessionEvaluationError<ProgramEvaluatorError<E>>;

pub(super) fn applies(selection: &ComputedSelectionV1, component: &ComputedComponentV1) -> bool {
    component.mode == ProgramSelectionModeV1::JointPointV1
        && component.choices.is_empty()
        && component.targets.iter().all(|&index| {
            let target = &selection.targets[index];
            matches!(target.declaration.domain, SourceDomainV1::Palette(_))
                && target.depth.is_some()
                && (target.opaque || target.declaration.measures_source())
                && target.declaration.clean_radius.is_none()
                && !target.has_explicit_tone()
                && !target.declaration.reference_appearance()
        })
}

struct Paint {
    /// Position inside the component.
    local: usize,
    own: Vec<Srgb8>,
    preferred: Option<[Srgb8; 1]>,
    favored: bool,
    /// Conditions which can be asked once this paint is placed.
    checks: Vec<usize>,
}

impl Paint {
    fn candidates(&self) -> &[Srgb8] {
        match &self.preferred {
            Some(preferred) if self.favored => preferred,
            _ => &self.own,
        }
    }
}

struct Condition {
    constraint: usize,
    /// Earlier paints it reads, as places in the order.
    grounds: Vec<usize>,
}

enum Outcome {
    Found(Vec<Srgb8>),
    Impossible,
    OutOfBudget,
}

struct Group<'a> {
    targets: ComputedTargetsV1<'a>,
    physical: &'a CompiledAppearanceConeV1,
    paints: Vec<Paint>,
    conditions: Vec<Condition>,
}

impl<'a> Group<'a> {
    fn new(selection: &'a ComputedSelectionV1, component: &'a ComputedComponentV1) -> Self {
        let targets = ComputedTargetsV1::new(selection, Some(component));
        let mut order: Vec<usize> = (0..targets.len()).collect();
        order.sort_by_key(|&local| targets[local].depth);
        let mut paints: Vec<Paint> = order
            .iter()
            .map(|&local| {
                let target = &targets[local];
                let mut own: Vec<Srgb8> = match &target.declaration.domain {
                    SourceDomainV1::Palette(colors) => colors.to_vec(),
                    _ => Vec::new(),
                };
                own.retain(|&rgb| {
                    target.admits_displacement(lab(rgb))
                        && target
                            .effective_intent()
                            .is_none_or(|intent| intent.identity.contains(rgb))
                });
                let distance = |rgb| squared_distance(lab(rgb), target.source_anchor_lab);
                own.sort_by(|&a, &b| distance(a).total_cmp(&distance(b)).then(a.cmp(&b)));
                Paint {
                    local,
                    own,
                    preferred: target.declaration.preferred.map(|rgb| [rgb]),
                    favored: false,
                    checks: Vec::new(),
                }
            })
            .collect();
        let mut conditions = Vec::new();
        for factor in &selection.factors {
            let Some(constraint) = factor.constraint() else {
                continue;
            };
            if !component.constraints.contains(&constraint) {
                continue;
            }
            let mut places: Vec<usize> = factor
                .targets
                .iter()
                .filter_map(|target| component.targets.binary_search(target).ok())
                .filter_map(|local| order.iter().position(|&placed| placed == local))
                .collect();
            places.sort_unstable();
            if let Some(last) = places.pop() {
                paints[last].checks.push(conditions.len());
                conditions.push(Condition {
                    constraint,
                    grounds: places,
                });
            }
        }
        Self {
            targets,
            physical: &component.physical,
            paints,
            conditions,
        }
    }

    fn place<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        visited: &mut u64,
        budget: u64,
    ) -> Result<Outcome, Failure<E>> {
        let count = self.paints.len();
        let mut values: Vec<Srgb8> = self
            .targets
            .iter()
            .map(|target| target.declaration.anchor)
            .collect();
        let mut next = vec![0; count];
        // Which earlier places took part in the failures of each place.
        let mut blame = vec![vec![false; count]; count];
        let mut place = 0;
        while place < count {
            let paint = &self.paints[place];
            let mut placed = false;
            while let Some(&candidate) = paint.candidates().get(next[place]) {
                if *visited >= budget {
                    return Ok(Outcome::OutOfBudget);
                }
                *visited += 1;
                next[place] += 1;
                values[paint.local] = candidate;
                apply_targets::<E>(self.targets, runtime, &values)?;
                let mut failed = None;
                for &check in &paint.checks {
                    if scan_program_candidate_scoped(
                        runtime,
                        epoch,
                        scenarios,
                        0,
                        ProgramEvaluationPhaseV1::Hard,
                        ProgramCandidateCollectionV1::none(),
                        ProgramCandidateScanV1::Constraints {
                            indices: &[self.conditions[check].constraint],
                            physical: Some(self.physical),
                        },
                    )? {
                        failed = Some(check);
                        break;
                    }
                }
                match failed {
                    None => {
                        placed = true;
                        break;
                    }
                    Some(check) => {
                        for &ground in &self.conditions[check].grounds {
                            blame[place][ground] = true;
                        }
                    }
                }
            }
            if placed {
                place += 1;
                if place < count {
                    next[place] = 0;
                    blame[place].fill(false);
                }
                continue;
            }
            let Some(culprit) = (0..place).rev().find(|&earlier| blame[place][earlier]) else {
                return Ok(Outcome::Impossible);
            };
            for earlier in 0..culprit {
                blame[culprit][earlier] |= blame[place][earlier];
            }
            place = culprit;
        }
        Ok(Outcome::Found(values))
    }
}

pub(super) fn select<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    budget: u64,
) -> Result<SearchResultV1, Failure<E>> {
    let mut group = Group::new(selection, component);
    let mut visited = 0;
    let first = group.place(runtime, epoch, scenarios, &mut visited, budget)?;
    let completion = match &first {
        Outcome::OutOfBudget => CompletionV1::BudgetExhausted,
        _ => CompletionV1::Complete,
    };
    let mut values = match first {
        Outcome::Found(values) => Some(values),
        _ => None,
    };
    if values.is_some() {
        for place in 0..group.paints.len() {
            if group.paints[place].preferred.is_none() {
                continue;
            }
            group.paints[place].favored = true;
            match group.place(runtime, epoch, scenarios, &mut visited, budget)? {
                Outcome::Found(better) => values = Some(better),
                _ => group.paints[place].favored = false,
            }
        }
    }
    if let Some(values) = &values {
        apply_targets::<E>(group.targets, runtime, values)?;
    }
    Ok(SearchResultV1 {
        values,
        reference_selections: None,
        evidence: SearchEvidenceV1 {
            completion,
            numerical_order_unresolved: false,
            visited,
            regions: 0,
            points: visited,
            endpoint_evaluations: 0,
            examined: visited,
            open_regions: 0,
        },
    })
}
