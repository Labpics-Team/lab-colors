//! Finite opacity products. A structural class has no schedule order between
//! its ports. A witness within one permutation orbit is usable only after its
//! other assignments have been ruled out. Different classes are distinguishable.
use super::*;

/// Lexicographic successor of a sorted multiset, resetting after its last permutation.
fn permute(values: &mut [usize]) -> bool {
    let Some(pivot) = values.windows(2).rposition(|pair| pair[0] < pair[1]) else {
        values.reverse();
        return false;
    };
    // The suffix is descending and its first rank is larger than the pivot.
    let next = pivot + values[pivot + 1..].partition_point(|&rank| rank > values[pivot]);
    values.swap(pivot, next);
    values[pivot + 1..].reverse();
    true
}

struct Product<'a> {
    ends: &'a [usize],
    ports: &'a [OpacityInput],
    ranks: Vec<usize>,
    radius: usize,
    last_at_radius: usize,
}

fn last_rank(port: &OpacityInput) -> usize {
    match &port.source {
        OpacitySourceV1::Selected(domain) => domain.len(),
        _ => unreachable!("compiled opacity domain"),
    }
}

impl Product<'_> {
    // Sample the near and far ends of every authored list, one port at a
    // time and together. Equal-class single changes are completed as one orbit.
    fn next_initial(&mut self, step: &mut usize) -> bool {
        let phase_size = self.ends.len() + 1;
        while *step < 2 * phase_size {
            let far = *step >= phase_size;
            let offset = *step % phase_size;
            *step += 1;
            if offset == self.ends.len() {
                if far && self.ports.iter().all(|p| last_rank(p) == 1) {
                    continue;
                }
                for (rank, port) in self.ranks.iter_mut().zip(self.ports) {
                    *rank = if far { last_rank(port) } else { 1 };
                }
            } else {
                let last = self.ends[self.ends.len() - 1 - offset] - 1;
                let rank = last_rank(&self.ports[last]);
                if far && rank == 1 {
                    continue;
                }
                self.ranks.fill(0);
                self.ranks[last] = if far { rank } else { 1 };
            }
            return true;
        }
        false
    }

    fn initial_covers_domain(&self) -> bool {
        let far = self.ports.iter().filter(|p| last_rank(p) > 1).count();
        let count = 2 + self.ports.len() + far + usize::from(far != 0);
        let domain = self
            .ports
            .iter()
            .fold(1usize, |size, p| size.saturating_mul(last_rank(p) + 1));
        domain == count
    }

    fn next_permutation(&mut self) -> bool {
        let mut end = self.ranks.len();
        for start in self.ends.iter().rev().skip(1).copied().chain([0]) {
            if permute(&mut self.ranks[start..end]) {
                return true;
            }
            end = start;
        }
        false
    }

    // The sorted multiset in each class describes an orbit. Incrementing one
    // coordinate resets its class suffix to the smallest allowed rank.
    fn next_shape(&mut self, end: usize, last_radius: usize) -> bool {
        if self.radius > last_radius {
            return false;
        }
        for i in (0..end).rev() {
            if self.ranks[i] < self.radius.min(last_rank(&self.ports[i])) {
                let rank = self.ranks[i] + 1;
                let group_end = self.ends[self.ends.partition_point(|&end| end <= i)];
                self.ranks[i..group_end].fill(rank);
                self.ranks[group_end..].fill(0);
                if !self.ranks.contains(&self.radius) {
                    // Directly enter the shell. Replaying its inner box would
                    // consume unbounded work between two measured probes.
                    self.ranks[self.last_at_radius] = self.radius;
                }
                return true;
            }
        }
        if self.radius == last_radius {
            return false;
        }
        self.radius += 1;
        let Some(last) = self
            .ports
            .iter()
            .rposition(|port| last_rank(port) >= self.radius)
        else {
            return false;
        };
        self.last_at_radius = last;
        self.ranks.fill(0);
        self.ranks[last] = self.radius;
        true
    }

    // If only one port left its reference, beating the witness anywhere
    // requires lowering that particular rank. This bounds every future shell.
    fn last_competing_radius(&self, chosen: &[usize]) -> usize {
        let mut changed = chosen.iter().enumerate().filter(|(_, rank)| **rank != 0);
        let (only, &rank) = changed.next().expect("fallback differs from the reference");
        if changed.next().is_some() {
            return usize::MAX;
        }
        self.ports
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != only)
            .map(|(_, port)| last_rank(port))
            .max()
            .unwrap_or(0)
            .max(rank - 1)
    }

    // When every permutation is dominated, skip the entire remaining suffix
    // with that property, including an arbitrarily large Cartesian sub-box.
    fn dominated_suffix(&self, chosen: &[usize]) -> Option<usize> {
        let mut start = 0;
        let mut cut = 0;
        for &end in self.ends {
            let max = chosen[start..end].iter().copied().max()?;
            if self.ranks[start] < max {
                return None;
            }
            if max != 0 {
                cut = start;
            }
            start = end;
        }
        Some(cut)
    }
}

// An ordered list needs no reserve when every fallback fails even with
// unrestricted source colors. Charge one region visit per tested material,
// leaving at least one physical trial per rank for small budgets.
pub(super) fn reject_fallbacks<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
) -> Result<(bool, u64, u64), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let [port] = component.choices.as_ref() else {
        return Ok((false, 0, 0));
    };
    let targets = ComputedTargetsV1::new(selection, Some(component));
    let last = last_rank(port);
    if targets.len() == 0
        || runtime.goal == ProgramResolutionGoalV1::FirstFrame
        || selection.budget <= 2 * last as u64
    {
        return Ok((false, 0, 0));
    }
    let mut bounds = RegionPruningV1::new(epoch, component)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    if bounds.constraints.is_empty() {
        return Ok((false, 0, 0));
    }
    let mut visited = 0;
    let mut rejected = true;
    for rank in 1..=last {
        component
            .bind_choice(runtime.bindings, &[rank])
            .map_err(map_program_execution_binding_error)?;
        visited += 1;
        if bounds.may_pass(targets, runtime, epoch, scenarios, None)? {
            rejected = false;
            break;
        }
    }
    component
        .bind_choice(runtime.bindings, &[])
        .map_err(map_program_execution_binding_error)?;
    for target in targets.iter() {
        runtime
            .bindings
            .overwrite_paint_input_at(
                target.binding,
                EncodedPointPaintValueV1::opaque(target.declaration.anchor),
            )
            .map_err(map_program_execution_binding_error)?;
    }
    Ok((rejected, visited, bounds.endpoint_evaluations))
}

// Give earlier materials priority without letting one unresolved RGB search
// consume every visit or every physical starting proposal. Unspent work rolls
// forward. A single ordered list has a known last choice; use the rest there.
pub(super) fn allowance(ports: &[OpacityInput], ranks: &[usize], remaining: u64) -> u64 {
    match ports {
        [] => remaining,
        [port] if ranks == [last_rank(port)] => remaining,
        _ if remaining > 1 => remaining / 2,
        _ => remaining,
    }
}

pub(super) fn search_product<Error>(
    ports: &[OpacityInput],
    ends: &[usize],
    budget: u64,
    goal: ProgramResolutionGoalV1,
    retained: Option<&[usize]>,
    result: &mut SearchResultV1,
    mut search: impl FnMut(
        &[usize],
        u64,
    ) -> Result<SearchResultV1, ProgramSessionEvaluationError<Error>>,
) -> Result<Option<Arc<[usize]>>, ProgramSessionEvaluationError<Error>> {
    let resource = |_| ProgramSessionEvaluationError::ResourceExhausted;
    let n = ports.len();
    if result.evidence.visited >= budget {
        result.evidence.completion = CompletionV1::BudgetExhausted;
        return Ok(None);
    }
    let mut product = Product {
        ends: if n == 1 {
            std::slice::from_ref(&n)
        } else {
            ends
        },
        ports,
        ranks: buffer(n, 0).map_err(resource)?,
        radius: 0,
        last_at_radius: 0,
    };
    let mut minimum: Vec<usize> = Vec::new();
    let mut chosen: Option<Arc<[usize]>> = None;
    let mut chosen_proof = (CompletionV1::Complete, false);
    let mut unfinished = result.evidence.completion == CompletionV1::BudgetExhausted;
    let mut advance = n;
    let mut last_radius = usize::MAX;
    let initial = goal == ProgramResolutionGoalV1::FirstFrame && n > 1;
    let mut step = 0;
    let mut pending = retained
        .filter(|r| goal == ProgramResolutionGoalV1::FirstFrame && r.iter().any(|&rank| rank != 0));
    let mut tried_shape = Vec::new();
    'product: loop {
        let prior = pending.take();
        if let Some(ranks) = prior {
            product.ranks.copy_from_slice(ranks);
        } else {
            let available = if initial {
                product.next_initial(&mut step)
            } else {
                product.next_shape(advance, last_radius)
            };
            if !available {
                break;
            }
            if product.ranks == tried_shape {
                continue;
            }
        }
        advance = n;
        if let Some(cut) = chosen.as_ref().and_then(|r| product.dominated_suffix(r)) {
            advance = cut;
            continue;
        }
        if chosen.is_some() && goal == ProgramResolutionGoalV1::FirstFrame {
            unfinished = true;
            break;
        }
        let mut witness = None;
        let mut orbit_unfinished = false;
        let mut many = false;
        let mut permutations = 0;
        loop {
            let remaining = budget.saturating_sub(result.evidence.visited);
            if remaining == 0 {
                unfinished = true;
                break 'product;
            }
            let mut next = search(&product.ranks, remaining)?;
            // Even an algebraic rejection consumes one product visit.
            next.evidence.visited = next.evidence.visited.max(1);
            debug_assert!(next.evidence.visited <= remaining);
            let incomplete = next.evidence.completion == CompletionV1::BudgetExhausted;
            // A feasible RGB whose optimization is unfinished still proves
            // existence at these exact opacity ranks.
            let unknown = incomplete && next.values.is_none();
            unfinished |= unknown;
            orbit_unfinished |= unknown;
            merge_evidence(&mut result.evidence, next.evidence).map_err(resource)?;
            if let Some(values) = next.values {
                if minimum.is_empty() {
                    minimum
                        .try_reserve_exact(n)
                        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                    minimum.extend_from_slice(&product.ranks);
                } else {
                    for (least, &rank) in minimum.iter_mut().zip(&product.ranks) {
                        *least = (*least).min(rank);
                    }
                }
                if chosen.is_none() {
                    if witness.is_some() {
                        many = true;
                    } else if !many {
                        witness = Some((
                            Arc::<[usize]>::from(product.ranks.as_slice()),
                            values,
                            next.reference_selections,
                            (
                                next.evidence.completion,
                                next.evidence.numerical_order_unresolved,
                            ),
                        ));
                    }
                }
            }
            if let Some(ranks) = prior {
                // Start with the accepted physical assignment. A previous
                // witness cannot break a tie between equivalent ports. Visit
                // at most as many permutations as a single-port sweep.
                permutations += 1;
                product.next_permutation();
                if product.ranks == ranks {
                    tried_shape
                        .try_reserve_exact(n)
                        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
                    tried_shape.extend_from_slice(ranks);
                    let mut start = 0;
                    for &end in product.ends {
                        tried_shape[start..end].sort_unstable();
                        start = end;
                    }
                    break;
                }
                if permutations == n {
                    unfinished = true;
                    orbit_unfinished = true;
                    break;
                }
            } else if !product.next_permutation() {
                break;
            }
        }
        if prior.is_some() {
            product.ranks.fill(0);
        }
        if !many && !orbit_unfinished {
            if let Some((ranks, values, reports, proof)) = witness {
                result.values = Some(values);
                result.reference_selections = reports;
                chosen_proof = proof;
                last_radius = product.last_competing_radius(&ranks);
                chosen = Some(ranks);
                if prior.is_some() {
                    // Other admissible ranks may be preferable on this field.
                    unfinished = true;
                    break;
                }
            }
        }
    }
    unfinished |= initial && !product.initial_covers_domain();
    let least = chosen.as_deref().is_some_and(|ranks| ranks == minimum);
    if !minimum.is_empty() && !least && (!unfinished || goal == ProgramResolutionGoalV1::Quality) {
        // No authored ordering between the observed tradeoffs. When all
        // competing tuples were decided this is a preference ambiguity; an
        // untested tuple might still satisfy all coordinate minima together.
        result.values = None;
        result.reference_selections = None;
        chosen = None;
    }
    result.evidence.numerical_order_unresolved = chosen_proof.1;
    result.evidence.completion = if unfinished {
        CompletionV1::BudgetExhausted
    } else if least {
        chosen_proof.0
    } else if minimum.is_empty() {
        CompletionV1::Complete
    } else {
        CompletionV1::AmbiguousPreference
    };
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn point(feasible: bool) -> SearchResultV1 {
        SearchResultV1 {
            values: feasible.then(Vec::new),
            reference_selections: None,
            evidence: SearchEvidenceV1 {
                completion: if feasible {
                    CompletionV1::AuthoredExact
                } else {
                    CompletionV1::Complete
                },
                visited: 1,
                points: 1,
                examined: 1,
                regions: 0,
                open_regions: 0,
                endpoint_evaluations: 0,
                numerical_order_unresolved: false,
            },
        }
    }

    #[test]
    fn all_boolean_feasible_sets_and_budgets_match_the_cartesian_oracle() {
        let ports: Vec<_> = (1..=3)
            .map(|i| {
                OpacityInput::selected(
                    OpacityInputId::new(i),
                    0.5,
                    OpacityAlternativesV1::Values([AdmittedOpacityV1::OPAQUE].into()),
                )
            })
            .collect();
        for ends in [&[3][..], &[1, 3], &[1, 2, 3]] {
            for mask in (0..256_u32).step_by(2) {
                // preferred tuple is already rejected
                let feasible: Vec<_> = (0..8)
                    .filter(|i| mask & (1 << i) != 0)
                    .map(|i| [i >> 2, (i >> 1) & 1, i & 1])
                    .collect();
                let least = feasible.iter().find(|a| {
                    feasible
                        .iter()
                        .all(|b| a.iter().zip(b).all(|(x, y)| x <= y))
                });
                for budget in 1..=8 {
                    let mut result = point(false);
                    let winner = search_product(
                        &ports,
                        ends,
                        budget,
                        ProgramResolutionGoalV1::Quality,
                        None,
                        &mut result,
                        |ranks, _| {
                            Ok::<_, ProgramSessionEvaluationError<()>>(point(
                                feasible.iter().any(|a| a == ranks),
                            ))
                        },
                    )
                    .expect("evaluate this finite feasible set");
                    assert!(result.evidence.visited <= budget);
                    if let Some(ranks) = winner.as_deref() {
                        assert!(feasible.iter().any(|r| r == ranks));
                    }
                    if result.evidence.completion == CompletionV1::AuthoredExact {
                        assert_eq!(winner.as_deref(), least.map(|r| r.as_slice()));
                    }
                    if budget == 8 {
                        if let Some(least) = least {
                            assert_eq!(winner.as_deref(), Some(least.as_slice()));
                            assert_eq!(result.evidence.completion, CompletionV1::AuthoredExact);
                        } else if feasible.is_empty() {
                            assert!(winner.is_none());
                            assert_eq!(result.evidence.completion, CompletionV1::Complete);
                        } else {
                            assert!(winner.is_none());
                            assert_eq!(
                                result.evidence.completion,
                                CompletionV1::AmbiguousPreference
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn long_domains_reach_both_first_alternatives_before_distant_ranks() {
        let ports: Vec<_> = (1..=2)
            .map(|id| {
                OpacityInput::selected(
                    OpacityInputId::new(id),
                    0.0,
                    OpacityAlternativesV1::Unorm8 {
                        from: 0,
                        through: 255,
                    },
                )
            })
            .collect();
        for feasible in [[0, 1], [1, 0]] {
            let mut result = point(false);
            let ranks = search_product(
                &ports,
                &[1, 2],
                3,
                ProgramResolutionGoalV1::FirstFrame,
                None,
                &mut result,
                |ranks, _| Ok::<_, ProgramSessionEvaluationError<()>>(point(ranks == feasible)),
            )
            .expect("evaluate the first alternatives")
            .expect("one of the first alternatives is feasible");
            assert_eq!(&*ranks, feasible);
            assert!(result.evidence.visited <= 3);
        }
    }

    #[test]
    fn mixed_rank_lengths_cover_each_triple_once_in_increasing_radius() {
        for ends in [&[1, 2, 3][..], &[1, 3]] {
            let ports: Vec<_> = [4, 2, 2]
                .into_iter()
                .enumerate()
                .map(|(i, through)| {
                    OpacityInput::selected(
                        OpacityInputId::new(i as u32),
                        0.0,
                        OpacityAlternativesV1::Unorm8 { from: 0, through },
                    )
                })
                .collect();
            let mut seen = std::collections::BTreeSet::from([[0; 3]]);
            let mut radius = 0;
            let mut result = point(false);
            let winner = search_product(
                &ports,
                ends,
                45,
                ProgramResolutionGoalV1::Quality,
                None,
                &mut result,
                |ranks, _| {
                    let current: [usize; 3] = ranks.try_into().expect("one rank per declared port");
                    assert!(seen.insert(current));
                    let next = *current.iter().max().expect("three declared ranks");
                    assert!(radius <= next);
                    radius = next;
                    Ok::<_, ProgramSessionEvaluationError<()>>(point(false))
                },
            )
            .expect("visit the complete rank product");
            assert!(winner.is_none());
            let oracle = (0..5)
                .flat_map(|a| (0..3).flat_map(move |b| (0..3).map(move |c| [a, b, c])))
                .collect();
            assert_eq!(seen, oracle);
            assert_eq!(result.evidence.completion, CompletionV1::Complete);
            assert_eq!(result.evidence.visited, 45);
        }
    }

    #[test]
    fn retained_ranks_need_a_unique_current_assignment_in_their_structural_class() {
        let ports: Vec<_> = (1..=4)
            .map(|id| {
                OpacityInput::selected(
                    OpacityInputId::new(id),
                    0.0,
                    OpacityAlternativesV1::Unorm8 {
                        from: 0,
                        through: 4,
                    },
                )
            })
            .collect();
        for (retained, allow_permutations, expect_value) in [
            (&[2, 1][..], false, true),
            (&[2, 1][..], true, false),
            // Six equivalent permutations exceed the linear extra sweep.
            (&[2, 2, 1, 1][..], false, false),
        ] {
            let n = retained.len();
            let mut attempts = Vec::new();
            let mut result = point(false);
            let chosen = search_product(
                &ports[..n],
                &[n],
                65_536,
                ProgramResolutionGoalV1::FirstFrame,
                Some(retained),
                &mut result,
                |ranks, _| {
                    attempts.push(ranks.to_vec());
                    let swapped =
                        allow_permutations && n == 2 && ranks == [retained[1], retained[0]];
                    Ok::<_, ProgramSessionEvaluationError<()>>(point(ranks == retained || swapped))
                },
            )
            .expect("recheck the accepted tuple within the product budget");
            assert_eq!(attempts.first().map(Vec::as_slice), Some(retained));
            assert_eq!(chosen.as_deref(), expect_value.then_some(retained));
            assert_eq!(result.values.is_some(), expect_value);
            assert_eq!(result.evidence.completion, CompletionV1::BudgetExhausted);
            assert!(attempts.len() <= 3 * n + 2);
        }
    }

    #[test]
    fn first_frame_checks_linear_initial_proposals_for_a_large_product() {
        let ports: Vec<_> = (1..=20)
            .map(|i| {
                OpacityInput::selected(
                    OpacityInputId::new(i),
                    0.0,
                    OpacityAlternativesV1::Unorm8 {
                        from: 0,
                        through: 255,
                    },
                )
            })
            .collect();
        let mut result = point(false);
        let winner = search_product(
            &ports,
            &[20],
            65_536,
            ProgramResolutionGoalV1::FirstFrame,
            None,
            &mut result,
            |_, _| Ok::<_, ProgramSessionEvaluationError<()>>(point(false)),
        )
        .expect("evaluate the linear initial proposals");
        assert!(winner.is_none());
        assert_eq!(result.evidence.visited, 43);
        assert_eq!(result.evidence.completion, CompletionV1::BudgetExhausted);
    }
}
