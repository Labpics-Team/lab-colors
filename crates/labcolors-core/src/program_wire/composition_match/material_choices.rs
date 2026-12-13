//! Independent rendered roots restrict only their own material ports. One
//! projection can test a local tuple for every group at once. The remaining
//! complete assignments are visited in the original mixed-radix order.
use super::{
    MaterialOpacityTrial, ProgramCompositionLayout, RasterOpacityDomains, SourceOverStack,
    same_structure,
};
use crate::cleanliness::raster_reference::MAX_RASTER_OPACITY_TRIALS as LIMIT;
use crate::program_session::composition_layout::MaterialGroups;

struct Port {
    group: usize,
    stride: usize,
    count: usize,
    compatible: Option<Vec<usize>>,
}

impl Port {
    fn original_rank(&self, rank: usize) -> usize {
        self.compatible
            .as_ref()
            .map_or(rank, |choices| choices[rank])
    }
}

#[derive(Clone, Copy, Default)]
struct Prefix {
    before: u32,
    remaining: u32,
}

fn low_bits(count: usize) -> u32 {
    if count >= LIMIT {
        u32::MAX
    } else {
        (1u32 << count) - 1
    }
}

#[derive(Default)]
pub(super) struct MatchingTrials {
    ports: Vec<Port>,
    allowed: Vec<u32>,
    ranks: Vec<usize>,
    prefix: Vec<Prefix>,
    position: Option<usize>,
    yielded: usize,
    pub(super) limited: bool,
}

impl MatchingTrials {
    pub(super) fn new<Surface: Eq, E>(
        layout: &ProgramCompositionLayout,
        routes: MaterialGroups,
        reference: &[SourceOverStack<Surface>],
        structure: &mut impl FnMut(
            MaterialOpacityTrial<'_>,
        ) -> Result<Vec<SourceOverStack<Surface, u32>>, E>,
    ) -> Result<Option<Self>, E> {
        let domains = &layout.domains;
        if reference.len() != routes.roots.len() {
            return Ok(Some(Self::default()));
        }
        let mut supported = super::scalar_support::compatible(
            domains,
            &routes.ports,
            &routes.roots,
            reference,
            structure,
        )?;
        if supported.values().any(Vec::is_empty)
            || !routes.align_stacks(layout, reference, &mut supported)
        {
            return Ok(Some(Self::default()));
        }
        let groups = routes.ports;
        let roots = routes.roots;
        if supported.is_empty() && groups.iter().enumerate().filter(|&(i, &g)| i == g).count() < 2 {
            return Ok(None);
        }
        let mut counts = vec![1usize; groups.len()];
        let ports: Vec<_> = groups
            .into_iter()
            .zip(domains.inputs())
            .enumerate()
            .map(|(index, (group, input))| {
                let compatible = supported.remove(&index);
                let count = compatible
                    .as_ref()
                    .map_or_else(|| RasterOpacityDomains::count(input), Vec::len);
                let stride = counts[group];
                counts[group] = stride.saturating_mul(count).min(LIMIT + 1);
                Port {
                    group,
                    stride,
                    count,
                    compatible,
                }
            })
            .collect();
        let mut allowed: Vec<_> = counts.iter().map(|&n| low_bits(n)).collect();
        let mut ranks = vec![0; ports.len()];
        let mut impossible = false;
        for row in 0..counts.iter().copied().max().unwrap_or(1).min(LIMIT) {
            for (rank, port) in ranks.iter_mut().zip(&ports) {
                *rank = port.original_rank(((row % counts[port.group]) / port.stride) % port.count);
            }
            let passes = structure(domains.trial(&ranks))?;
            if passes.len() != reference.len() {
                impossible = true;
                break;
            }
            for ((old, new), group) in reference.iter().zip(&passes).zip(&roots) {
                if !same_structure(old, new) {
                    if let Some(group) = *group {
                        allowed[group] &= !(1 << (row % counts[group]));
                    } else {
                        impossible = true;
                        break;
                    }
                }
            }
            if impossible {
                break;
            }
        }
        // An exhausted, empty local support disproves any complete match.
        // A truncated group can hide another legal choice.
        impossible |= counts
            .iter()
            .zip(&allowed)
            .any(|(&n, &mask)| n <= LIMIT && mask == 0);
        let tuples = allowed
            .iter()
            .fold(1usize, |n, m| n.saturating_mul(m.count_ones() as usize));
        let limited = !impossible && (counts.iter().any(|&n| n > LIMIT) || tuples > LIMIT);
        let mut result = Self {
            prefix: vec![Prefix::default(); ports.len()],
            ports,
            allowed,
            ranks,
            limited,
            position: None,
            yielded: 0,
        };
        if !impossible && tuples != 0 {
            result.enter(result.ports.len() - 1);
        }
        Ok(Some(result))
    }

    fn enter(&mut self, position: usize) {
        let before = self.allowed[self.ports[position].group];
        self.prefix[position] = Prefix {
            before,
            remaining: before,
        };
        self.position = Some(position);
    }

    pub(super) fn next(&mut self) -> Option<&[usize]> {
        if self.yielded == LIMIT {
            return None;
        }
        while let Some(i) = self.position {
            let p = &self.ports[i];
            let prefix = &mut self.prefix[i];
            if prefix.remaining == 0 {
                self.allowed[p.group] = prefix.before;
                self.position = (i + 1 < self.ports.len()).then_some(i + 1);
                continue;
            }
            // Higher digits of this group are fixed by the prefix. In its
            // local tuple order one contiguous block has the same next digit.
            let first = prefix.remaining.trailing_zeros() as usize;
            let digit = first / p.stride;
            let start = digit * p.stride;
            let block = low_bits(start + p.stride) & !low_bits(start);
            self.allowed[p.group] = prefix.remaining & block;
            prefix.remaining &= !block;
            self.ranks[i] = p.original_rank(digit % p.count);
            if i == 0 {
                self.yielded += 1;
                return Some(&self.ranks);
            }
            self.enter(i - 1);
        }
        None
    }
}
