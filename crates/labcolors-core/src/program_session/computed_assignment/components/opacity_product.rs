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
    let next = values.iter().rposition(|&r| values[pivot] < r).unwrap();
    values.swap(pivot, next);
    values[pivot + 1..].reverse();
    true
}

struct Product<'a> {
    ends: &'a [usize],
    ports: &'a [OpacityInput],
    ranks: Vec<usize>,
}

impl Product<'_> {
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
    fn next_shape(&mut self, end: usize) -> bool {
        for i in (0..end).rev() {
            let OpacitySourceV1::Selected(domain) = &self.ports[i].source else {
                unreachable!("compiled opacity domain");
            };
            if self.ranks[i] < domain.len() {
                let rank = self.ranks[i] + 1;
                let group_end = self.ends[self.ends.partition_point(|&end| end <= i)];
                self.ranks[i..group_end].fill(rank);
                self.ranks[group_end..].fill(0);
                return true;
            }
        }
        false
    }

    // When every permutation is dominated, skip the entire remaining suffix
    // with that property, including an arbitrarily large Cartesian sub-box.
    fn dominated_suffix(&self, chosen: &[usize]) -> Option<usize> {
        let mut start = 0;
        let mut cut = 0;
        for &end in self.ends {
            let max = chosen[start..end].iter().copied().max().unwrap();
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

pub(super) fn search_product<Error>(
    ports: &[OpacityInput],
    ends: &[usize],
    budget: u64,
    goal: ProgramResolutionGoalV1,
    result: &mut SearchResultV1,
    mut search: impl FnMut(
        &[usize],
        u64,
    ) -> Result<SearchResultV1, ProgramSessionEvaluationError<Error>>,
) -> Result<Option<Arc<[usize]>>, ProgramSessionEvaluationError<Error>> {
    let resource = |_| ProgramSessionEvaluationError::ResourceExhausted;
    let n = ports.len();
    let mut product = Product {
        ends,
        ports,
        ranks: buffer(n, 0).map_err(resource)?,
    };
    let mut minimum: Vec<usize> = Vec::new();
    let mut chosen: Option<Arc<[usize]>> = None;
    let mut chosen_proof = CompletionV1::Complete;
    let mut unfinished = result.evidence.completion == CompletionV1::BudgetExhausted;
    let mut ambiguous = false;
    let mut advance = n;
    'product: while product.next_shape(advance) {
        advance = n;
        if let Some(cut) = chosen.as_ref().and_then(|r| product.dominated_suffix(r)) {
            advance = cut;
            continue;
        }
        let mut witness = None;
        let mut orbit_unfinished = false;
        let mut many = false;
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
            unfinished |= incomplete;
            orbit_unfinished |= incomplete && next.values.is_none();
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
                            next.evidence.completion,
                        ));
                    }
                }
            }
            if !product.next_permutation() {
                break;
            }
        }
        ambiguous |= many;
        if !many && !orbit_unfinished {
            if let Some((ranks, values, reports, proof)) = witness {
                result.values = Some(values);
                result.reference_selections = reports;
                chosen_proof = proof;
                chosen = Some(ranks);
                if goal == ProgramResolutionGoalV1::FirstFrame && n > 1 {
                    unfinished = true;
                    break;
                }
            }
        }
    }
    result.evidence.completion = match chosen.as_deref() {
        _ if unfinished => CompletionV1::BudgetExhausted,
        Some(ranks) if ranks == minimum => chosen_proof,
        Some(_) => {
            result.evidence.numerical_order_unresolved = true;
            CompletionV1::Complete
        }
        None if ambiguous => CompletionV1::AmbiguousPreference,
        None => CompletionV1::Complete,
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
                        &mut result,
                        |ranks, _| {
                            Ok::<_, ProgramSessionEvaluationError<()>>(point(
                                feasible.iter().any(|a| a == ranks),
                            ))
                        },
                    )
                    .unwrap();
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
                            assert!(result.evidence.completion != CompletionV1::BudgetExhausted);
                            assert!(
                                winner.is_some()
                                    || result.evidence.completion
                                        == CompletionV1::AmbiguousPreference
                            );
                        }
                    }
                }
            }
        }
    }
}
