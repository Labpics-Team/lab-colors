//! A reduced source-over pass is an ordered subsequence of the physical
//! layers. Intersect the material domains with all alignments that can still
//! produce the reference. Shared values and pigment constraints remain joint
//! V3 decisions; independent choices per occurrence here are a relaxation.
use super::material_dependencies::{MaterialGroups, Opacity, PaintPattern};
use super::{Alpha, Base, ProgramCompositionLayout, Subject};
use crate::cleanliness::raster_reference::MAX_RASTER_OPACITY_TRIALS as LIMIT;
use crate::program_wire::{CompositionCoat, RasterOpacityDomains, SourceOverStack};
use std::collections::HashMap;
mod cardinality;

#[derive(Default)]
struct Ranks(Vec<(u64, usize)>);

impl Ranks {
    fn allows(&self, alpha: f64) -> bool {
        self.0
            .binary_search_by_key(&alpha.to_bits(), |item| item.0)
            .is_ok()
    }

    fn original(&self, bits: u64) -> impl Iterator<Item = usize> + '_ {
        let start = self.0.partition_point(|entry| entry.0 < bits);
        self.0[start..]
            .iter()
            .take_while(move |entry| entry.0 == bits)
            .map(|entry| entry.1)
    }
}

#[derive(Clone, Copy)]
struct Layer {
    subject: usize,
    paint: PaintPattern,
}

impl Layer {
    fn admits(self, alpha: f64, ranks: &[Ranks]) -> bool {
        match self.paint.opacity {
            Opacity::Known(value) => value.value() == alpha,
            Opacity::Port(_) => ranks[self.subject].allows(alpha),
            Opacity::Product => true,
        }
    }

    fn matches(self, coat: CompositionCoat, ranks: &[Ranks]) -> bool {
        self.paint.fixed.is_none_or(|rgb| rgb == coat.paint()) && self.admits(coat.opacity(), ranks)
    }
}

// A state j means that the first j reference coats have been matched from
// the substrate outward. Only store the band that can still reach the end.
#[derive(Clone, Copy)]
struct Row {
    first: usize,
    end: usize,
    offset: usize,
}

impl Row {
    fn index(self, j: usize) -> Option<usize> {
        (self.first..self.end)
            .contains(&j)
            .then(|| self.offset + (j - self.first))
    }
}

fn align(
    layers: &[Layer],
    reference: &[CompositionCoat],
    hidden_prefix: bool,
    ranks: &[Ranks],
    by_subject: &mut HashMap<usize, Vec<u64>>,
    budget: &mut usize,
) -> bool {
    let mandatory = |layer: &Layer| usize::from(!hidden_prefix && !layer.admits(0., ranks));
    let required = layers.iter().map(mandatory).sum::<usize>();
    let count = reference.len();
    if count < required || count > layers.len() {
        return false;
    }
    let mut rows = Vec::with_capacity(layers.len() + 1);
    let mut used = 0;
    let mut prefix = 0;
    for i in 0..=layers.len() {
        let first = prefix.max(count.saturating_sub(layers.len() - i));
        let end = i.min(count - (required - prefix)) + 1;
        if end <= first {
            return false;
        }
        rows.push(Row {
            first,
            end,
            offset: used,
        });
        used += end - first;
        // Leave an oversized band to the bounded joint search.
        if used > *budget {
            return true;
        }
        if let Some(layer) = layers.get(i) {
            prefix += mandatory(layer);
        }
    }
    *budget -= used;
    let mut states = vec![0u8; used];
    states[0] = 1;
    for (i, &layer) in layers.iter().enumerate() {
        let row = rows[i];
        let next = rows[i + 1];
        let can_skip = layer.admits(0., ranks);
        for j in row.first..row.end {
            if states[row.offset + j - row.first] == 0 {
                continue;
            }
            if can_skip || (hidden_prefix && j == 0) {
                if let Some(k) = next.index(j) {
                    states[k] = 1;
                }
            }
            if let (Some(k), Some(&coat)) = (next.index(j + 1), reference.get(j)) {
                if layer.matches(coat, ranks) {
                    states[k] = 1;
                }
            }
        }
    }
    let final_state = rows[layers.len()].offset;
    if states[final_state] == 0 {
        return false;
    }
    states[final_state] = 2;
    // Walk back through reachable prefixes. Every retained edge participates
    // in a complete alignment. An occurrence behind the opaque start of a
    // successful pass can take any value, including a nonzero one.
    let mut allowed = Vec::new();
    for (i, &layer) in layers.iter().enumerate().rev() {
        let row = rows[i];
        let next = rows[i + 1];
        let can_skip = layer.admits(0., ranks);
        let mut hidden = false;
        allowed.clear();
        for j in row.first..row.end {
            let at = row.offset + j - row.first;
            if states[at] == 0 {
                continue;
            }
            let suffix = |j| next.index(j).is_some_and(|k| states[k] == 2);
            let free = hidden_prefix && j == 0 && suffix(j);
            let skip = can_skip && suffix(j);
            let matched = reference
                .get(j)
                .filter(|&&coat| suffix(j + 1) && layer.matches(coat, ranks));
            if free || skip || matched.is_some() {
                states[at] = 2;
            }
            hidden |= free;
            if matches!(layer.paint.opacity, Opacity::Port(_)) {
                if skip {
                    allowed.push(0);
                }
                if let Some(coat) = matched {
                    allowed.push(coat.opacity().to_bits());
                }
            }
        }
        if matches!(layer.paint.opacity, Opacity::Port(_)) {
            if hidden {
                continue;
            }
            allowed.sort_unstable();
            allowed.dedup();
            let shared = by_subject
                .entry(layer.subject)
                .and_modify(|prior| {
                    prior.retain(|bits| allowed.binary_search(bits).is_ok());
                })
                .or_insert_with(|| allowed.clone());
            if shared.is_empty() {
                return false;
            }
        }
    }
    true
}

impl MaterialGroups {
    /// Compute effective alpha at each original rank in exactly the source
    /// graph's order. Equal products (including underflow to zero) keep all
    /// their distinct ranks until the whole assignment is checked.
    fn index_subject(
        &self,
        layout: &ProgramCompositionLayout,
        mut subject: usize,
        port: usize,
        budget: &mut usize,
    ) -> Option<Ranks> {
        let input = &layout.domains.inputs()[port];
        let count = RasterOpacityDomains::count(input);
        let mut factors = Vec::new();
        let base = loop {
            *budget = budget.checked_sub(count)?;
            if let Opacity::Known(alpha) = self.paints[subject].opacity {
                break alpha;
            }
            factors.push(self.paints[subject].local);
            let Subject::Coated { parent, .. } = layout.subjects[subject] else {
                return None;
            };
            subject = parent;
        };
        let mut values: Vec<_> = (0..count)
            .map(|rank| {
                let source = input.choice_at(rank);
                let effective = factors
                    .iter()
                    .rev()
                    .fold(base, |a, local| a.multiply(local.unwrap_or(source)));
                (effective.value().to_bits(), rank)
            })
            .collect();
        values.sort_unstable();
        Some(Ranks(values))
    }

    pub(crate) fn align_stacks<S>(
        &self,
        layout: &ProgramCompositionLayout,
        reference: &[SourceOverStack<S>],
        support: &mut HashMap<usize, Vec<usize>>,
    ) -> bool {
        let domains = layout.domains.inputs();
        let mut sizes = vec![(0usize, 1usize); domains.len()];
        for (&group, input) in self.ports.iter().zip(domains) {
            sizes[group].0 += 1;
            sizes[group].1 = sizes[group]
                .1
                .saturating_mul(RasterOpacityDomains::count(input));
        }
        if sizes
            .iter()
            .all(|&(members, choices)| members < 2 || choices <= LIMIT)
        {
            return true;
        }
        let mut ranks: Vec<_> = (0..self.paints.len()).map(|_| Ranks::default()).collect();
        // Bound both the temporary storage and the number of state visits per
        // comparison, even for many overlapping roots of the longest wire.
        let mut budget = crate::program::wire::MAX_SECTION_ENTRIES_V1 as usize * LIMIT;
        let mut path = Vec::new();
        let mut by_subject = HashMap::new();
        'roots: for ((&root, group), pass) in layout.roots.iter().zip(&self.roots).zip(reference) {
            let Some(group) = *group else { continue };
            if sizes[group].0 < 2 || sizes[group].1 <= LIMIT {
                continue;
            }
            path.clear();
            let mut at = root;
            loop {
                let Some(left) = budget.checked_sub(1) else {
                    break 'roots;
                };
                budget = left;
                let layer = &layout.layers[at];
                let paint = self.paints[layer.paint];
                if let Opacity::Port(i) = paint.opacity {
                    if ranks[layer.paint].0.is_empty() {
                        let Some(options) = self.index_subject(layout, layer.paint, i, &mut budget)
                        else {
                            break 'roots;
                        };
                        ranks[layer.paint] = options;
                    }
                }
                if !matches!(paint.opacity, Opacity::Known(Alpha::TRANSPARENT)) {
                    path.push(Layer {
                        subject: layer.paint,
                        paint,
                    });
                }
                if matches!(paint.opacity, Opacity::Known(Alpha::OPAQUE)) {
                    break;
                }
                match layer.backdrop {
                    Base::Input(_) => break,
                    Base::Layer(parent) => at = parent,
                }
            }
            path.reverse();
            if !align(
                &path,
                pass.coats(),
                pass.surface().is_none(),
                &ranks,
                &mut by_subject,
                &mut budget,
            ) {
                return false;
            }
            if pass.surface().is_some()
                && !cardinality::restrict(&path, pass.coats().len(), &ranks, support, &mut budget)
            {
                return false;
            }
        }
        // A heavily rounded paint can have thousands of ranks for one alpha.
        // Intersect effective alphas across all its occurrences first, then
        // expand its (budgeted) index once, irrespective of the number of roots.
        let mut choices = Vec::new();
        for (subject, alphas) in by_subject {
            let Opacity::Port(port) = self.paints[subject].opacity else {
                unreachable!("only selectable paint contributes a rank restriction")
            };
            let domain = &ranks[subject];
            choices.clear();
            for bits in alphas {
                choices.extend(domain.original(bits));
            }
            if choices.len() == domain.0.len() {
                continue;
            }
            choices.sort_unstable();
            let shared = support
                .entry(port)
                .and_modify(|prior| {
                    prior.retain(|rank| choices.binary_search(rank).is_ok());
                })
                .or_insert_with(|| choices.clone());
            if shared.is_empty() {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Factor, Layer as SourceLayer};
    use super::*;
    use crate::Srgb8;
    use crate::appearance::OpacityInputId;
    use crate::program_session::{OpacityAlternativesV1, OpacityInput};

    #[test]
    fn aligned_domains_retain_every_assignment_that_replays_the_physical_stack() {
        let half = Alpha::new(0.5).expect("unit interval");
        let tiny = Alpha::new(f64::from_bits(1)).expect("subnormal opacity");
        for reuse in [false, true] {
            let ports = if reuse { 4 } else { 6 };
            let domains = RasterOpacityDomains::new(
                (0..ports)
                    .map(|i| {
                        OpacityInput::selected(
                            OpacityInputId::new(i as u32),
                            0.5,
                            OpacityAlternativesV1::Values(
                                [Alpha::OPAQUE, Alpha::TRANSPARENT].into(),
                            ),
                        )
                    })
                    .collect(),
            );
            let mut subjects = Vec::new();
            let mut layers = Vec::new();
            let color = |i: u32| Srgb8::new([if i % 3 == 0 { 50 } else { 90 }; 3]);
            for i in 0..6usize {
                let port = (i % ports) as u32;
                let pigment = subjects.len();
                subjects.push(Subject::Pigment(i as u32, Some(color(i as u32))));
                subjects.push(Subject::Coated {
                    parent: pigment,
                    local: Factor::Port(port),
                });
                if i == 2 || i == 3 {
                    let scale = if i == 2 { tiny } else { half };
                    subjects.push(Subject::Coated {
                        parent: subjects.len() - 1,
                        local: Factor::Fixed(scale),
                    });
                    subjects.push(Subject::Coated {
                        parent: subjects.len() - 1,
                        local: Factor::Port(port),
                    });
                }
                layers.push(SourceLayer {
                    id: i as u32,
                    paint: subjects.len() - 1,
                    backdrop: i.checked_sub(1).map_or(Base::Input(19), Base::Layer),
                });
            }
            let layout = ProgramCompositionLayout {
                domains,
                roots: vec![5],
                surface_ports: vec![19],
                layers,
                subjects,
            };
            let groups = layout
                .material_groups(&[])
                .expect("complete material inputs");
            let mut renders = Vec::new();
            for mut ordinal in 0..3usize.pow(ports as u32) {
                let ranks: Vec<_> = (0..ports)
                    .map(|_| {
                        let rank = ordinal % 3;
                        ordinal /= 3;
                        rank
                    })
                    .collect();
                let bindings = layout.domains.trial(&ranks).ports().collect::<Vec<_>>();
                let passes = layout
                    .structure(Some, &bindings)
                    .expect("complete bindings");
                let mut stack = SourceOverStack::new(19);
                for coat in passes[0].coats() {
                    stack.push(
                        CompositionCoat::new(color(coat.paint()), coat.opacity())
                            .expect("physical opacity"),
                    );
                }
                renders.push((ranks, stack));
            }
            for (ranks, reference) in &renders {
                let mut supported = HashMap::new();
                assert!(groups.align_stacks(
                    &layout,
                    std::slice::from_ref(reference),
                    &mut supported
                ));
                let exact: Vec<_> = renders
                    .iter()
                    .filter(|(_, pass)| pass == reference)
                    .collect();
                for port in 0..ports {
                    for rank in 0..3 {
                        let permitted = supported
                            .get(&port)
                            .is_none_or(|values| values.contains(&rank));
                        let witnessed = exact.iter().any(|(choices, _)| choices[port] == rank);
                        assert!(
                            !witnessed || permitted,
                            "lost replay: {ranks:?}, {port}, {rank}"
                        );
                        if !reuse {
                            assert_eq!(permitted, witnessed, "one control per layer");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn impossible_coat_count_still_requires_valid_observations() {
        use crate::program_wire::{
            CompositionFrame, CompositionMatch, ProgramRuntimeErrorV1 as Error, RasterPreparation,
        };
        let domains = RasterOpacityDomains::new(
            (0..6)
                .map(|i| {
                    OpacityInput::selected(
                        OpacityInputId::new(i),
                        0.0,
                        OpacityAlternativesV1::Values([Alpha::OPAQUE].into()),
                    )
                })
                .collect(),
        );
        let mut subjects = vec![Subject::Pigment(1, None)];
        let mut layers = Vec::new();
        for i in 0..7 {
            subjects.push(Subject::Coated {
                parent: 0,
                local: Factor::Port(i as u32),
            });
            layers.push(SourceLayer {
                id: i as u32,
                paint: i + 1,
                backdrop: i.checked_sub(1).map_or(Base::Input(15), Base::Layer),
            });
        }
        let layout = ProgramCompositionLayout {
            domains,
            roots: vec![6],
            surface_ports: vec![15],
            layers,
            subjects,
        };
        let mut reference = SourceOverStack::new(15);
        for _ in 0..8 {
            reference.push(CompositionCoat::new(Srgb8::new([20; 3]), 0.5).expect("valid alpha"));
        }
        let check = |observed: &[(u32, f64)]| {
            layout
                .match_source_over(
                    Some(std::slice::from_ref(&reference)),
                    None,
                    observed,
                    Some,
                    |e| e,
                    |_, _| -> Result<RasterPreparation<CompositionFrame<(), u32>>, Error> {
                        panic!("eight visible coats cannot be drawn with seven layers")
                    },
                )
                .map(|(action, _)| action)
        };
        for observed in [
            &[(6, 0.5), (6, 0.0)][..],
            &[(6, f64::NAN)],
            &[],
            &[(0, 0.25), (6, 0.)],
        ] {
            assert_eq!(check(observed), Err(Error::Update));
        }
        assert_eq!(check(&[(6, 0.)]), Ok(CompositionMatch::Unconfirmed));
    }
}
