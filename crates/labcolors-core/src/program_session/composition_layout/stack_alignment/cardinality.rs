//! With the original substrate still visible, every nonzero coat occupies
//! exactly one reference position. A shared material chooses one rank for
//! all its occurrences, including different rounded products of that rank.
use super::{Layer, Opacity, Ranks};
use std::collections::HashMap;

struct Contribution {
    by_rank: Vec<Option<usize>>,
    min: usize,
    max: usize,
}

pub(super) fn restrict(
    path: &[Layer],
    needed: usize,
    ranks: &[Ranks],
    support: &mut HashMap<usize, Vec<usize>>,
    budget: &mut usize,
) -> bool {
    let mut fixed = 0;
    let mut unknown = 0;
    let mut uses = HashMap::<usize, (usize, usize)>::new();
    let mut occurrences = HashMap::<usize, usize>::new();
    for &layer in path {
        match layer.paint.opacity {
            Opacity::Known(alpha) => fixed += usize::from(alpha.value() != 0.0),
            Opacity::Product => unknown += 1,
            Opacity::Port(port) if ranks[layer.subject].allows(0.0) => {
                uses.entry(layer.subject).or_insert((port, 0)).1 += 1;
                *occurrences.entry(port).or_default() += 1;
            }
            Opacity::Port(_) => fixed += 1,
        }
    }
    if occurrences.values().all(|&n| n < 2) {
        return true;
    }

    // Repeated occurrences of a paint share its contribution table. Reserve
    // setup and projection work before expanding any ranks, even when many
    // exported prefixes share the same paint.
    let entries: usize = uses.keys().map(|&subject| ranks[subject].0.len()).sum();
    let Some(left) = budget.checked_sub(entries.saturating_mul(4)) else {
        return true;
    };
    *budget = left;
    let mut profiles = HashMap::<usize, Contribution>::new();
    for (subject, (port, count)) in uses {
        let table = &ranks[subject].0;
        let profile = profiles.entry(port).or_insert_with(|| Contribution {
            by_rank: (0..table.len())
                .map(|rank| {
                    support
                        .get(&port)
                        .is_none_or(|allowed| allowed.binary_search(&rank).is_ok())
                        .then_some(0)
                })
                .collect(),
            min: 0,
            max: 0,
        });
        for &(bits, rank) in table {
            if bits == 1f64.to_bits() {
                profile.by_rank[rank] = None;
            } else if bits != 0 {
                if let Some(n) = &mut profile.by_rank[rank] {
                    *n += count;
                }
            }
        }
    }
    let scan = profiles.values().map(|p| 2 * p.by_rank.len()).sum();
    while let Some(left) = budget.checked_sub(scan) {
        *budget = left;
        let mut min = fixed;
        let mut max = fixed + unknown;
        for profile in profiles.values_mut() {
            let mut values = profile.by_rank.iter().flatten().copied();
            let Some(first) = values.next() else {
                return false;
            };
            (profile.min, profile.max) =
                values.fold((first, first), |(lo, hi), n| (lo.min(n), hi.max(n)));
            min += profile.min;
            max += profile.max;
        }
        if !(min..=max).contains(&needed) {
            return false;
        }
        let mut changed = false;
        for profile in profiles.values_mut() {
            let low = needed.saturating_sub(max - profile.max);
            let high = needed - (min - profile.min);
            for count in &mut profile.by_rank {
                if count.is_some_and(|n| n < low || n > high) {
                    *count = None;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for (port, profile) in profiles {
        if profile.by_rank.iter().all(Option::is_some) {
            continue;
        }
        let allowed: Vec<_> = profile
            .by_rank
            .iter()
            .enumerate()
            .filter_map(|(rank, count)| count.map(|_| rank))
            .collect();
        if allowed.is_empty() {
            return false;
        }
        support.insert(port, allowed);
    }
    true
}
