//! Reference selection and conditional capacity share one bounded work runtime.
//! Every capacity witness is a complete, hard-checked physical tuple. Memo keys
//! contain actual backdrop values and prior paints from the compared tuple,
//! never the incidental state of the DFS cursor.

use super::reference_completion::PreparedPointSelectionV1;
use super::*;

mod peers;
mod separation;
mod source_domain;
mod source_repair;
use crate::color_intent::reference_transport::{
    ReferenceTransportV1, contrast_ratio, luminance, polarity,
};
use crate::constraints::TonalPolarityV1;
use crate::program_wire::{
    ProgramReferenceCapacityV1, ProgramReferenceCaseV1, ProgramReferencePreferenceV1,
    ProgramReferenceSelectionV1,
};
use peers::PeerProfiles;
pub(in crate::program_session::computed_assignment) use separation::is_peer as has_separation_start;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, Copy, Default)]
struct TargetKeyV1 {
    capacity_shortfall: f64,
    continuous_displacement: f64,
    reference_polarity_mismatch: u8,
    final_distance: f64,
}

impl TargetKeyV1 {
    fn cmp(self, other: Self) -> Ordering {
        self.capacity_shortfall
            .total_cmp(&other.capacity_shortfall)
            .then_with(|| {
                self.continuous_displacement
                    .total_cmp(&other.continuous_displacement)
            })
            .then_with(|| {
                self.reference_polarity_mismatch
                    .cmp(&other.reference_polarity_mismatch)
            })
            .then_with(|| self.final_distance.total_cmp(&other.final_distance))
    }
    fn is_zero(self) -> bool {
        self.cmp(Self::default()) == Ordering::Equal
    }
}

#[derive(Clone, Copy)]
struct WorkRegionV1<'a> {
    node: RegionNodeV1<'a>,
    capacity_upper: f64,
}

struct TraversalV1<'a> {
    values: Vec<Srgb8>,
    stack: Vec<WorkRegionV1<'a>>,
}

struct CapacityV1 {
    target: usize,
    prior_paints: Vec<Srgb8>,
    backdrops: Vec<Srgb8>,
    signs: Vec<i8>,
    ratio_lower: f64,
    ratio_upper: f64,
    complete: bool,
    job: Option<usize>,
    witness: Vec<Srgb8>,
    dependents: Vec<usize>,
}

struct PendingPointV1 {
    values: Vec<Srgb8>,
    capacities: Vec<Option<usize>>,
    keys: Vec<TargetKeyV1>,
    revision: u64,
}

// A min-priority snapshot. Capacity upper bounds only decrease, so a queued
// lower key can become optimistically stale only in the safe direction: it
// is refreshed when it reaches the top. Better replacement tuples are queued
// immediately with a new revision, invalidating their previous snapshots.
struct CapacityPriorityV1 {
    point: usize,
    revision: u64,
    keys: Vec<TargetKeyV1>,
    source_changes: Vec<bool>,
    values: Vec<Srgb8>,
}

impl Ord for CapacityPriorityV1 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.keys
            .iter()
            .zip(&other.keys)
            .map(|(&left, &right)| left.cmp(right))
            .find(|order| *order != Ordering::Equal)
            .unwrap_or_else(|| {
                self.source_changes
                    .cmp(&other.source_changes)
                    .then_with(|| self.values.cmp(&other.values))
            })
            .then_with(|| self.point.cmp(&other.point))
            .then_with(|| self.revision.cmp(&other.revision))
            .reverse()
    }
}
impl PartialOrd for CapacityPriorityV1 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for CapacityPriorityV1 {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for CapacityPriorityV1 {}

fn dependency_batches(
    order: &[(usize, usize)],
    mode: ProgramSelectionModeV1,
) -> impl Iterator<Item = &[(usize, usize)]> {
    order.chunk_by(move |left, right| {
        mode == ProgramSelectionModeV1::JointReferencePeersV1
            && left.0 != usize::MAX
            && left.0 == right.0
    })
}

struct ReferenceRuntimeV1<'a, 'p, 'program, 'scratch, E: ProgramConstraintEvaluatorSetV1> {
    mode: ProgramSelectionModeV1,
    peers: Option<PeerProfiles<'a, 'p, 'program, 'scratch, E>>,
    context: ContextV1<'a>,
    models: Vec<Option<ReferenceTransportV1>>,
    evidence: SearchEvidenceV1,
    budget: u64,
    appearance: Vec<AppearancePointV1>,
    legacy_scores: Vec<f64>,
    capacities: Vec<CapacityV1>,
    capacity_lookup: HashMap<u64, Vec<usize>>,
    pending: Vec<PendingPointV1>,
    pending_lookup: HashMap<u64, Vec<usize>>,
    capacity_queue: BinaryHeap<CapacityPriorityV1>,
    scratch_capacities: Vec<Option<usize>>,
    scratch_keys: Vec<TargetKeyV1>,
    math_cache: HashMap<(usize, Srgb8, i8), [f64; 3]>,
    jobs: Vec<Option<TraversalV1<'a>>>,
    best: Option<usize>,
    point_closed: bool,
}

fn cloned<T: Copy>(source: &[T]) -> Result<Vec<T>, ()> {
    let mut result = Vec::new();
    result.try_reserve_exact(source.len()).map_err(|_| ())?;
    result.extend_from_slice(source);
    Ok(result)
}

fn pushed<T>(values: &mut Vec<T>, value: T) -> Result<(), ()> {
    values.try_reserve(1).map_err(|_| ())?;
    values.push(value);
    Ok(())
}

// Every repair direction and physical case walks the same authored source
// tones. Generate the prefix actually reached under the shared search budget.
fn source_tone_step(tones: &mut Vec<Srgb8>, anchor: Srgb8, step: u8) -> Result<Srgb8, ()> {
    let index = usize::from(step);
    for next in tones.len()..=index {
        let source = color_at_lightness(anchor, next as f64 / 255.0);
        pushed(tones, source)?;
    }
    Ok(tones[index])
}

/// The bounding box of an exact finite source slice. Splitting its longest
/// nonconstant axis partitions the represented sources; both children retain
/// their own extrema. A singleton contains an actual source, not a relaxed
/// point. Grey domains retain their original diagonal restriction.
fn exact_source_box<'a>(
    domain: AssignmentDomainV1<'a>,
    sources: &[Srgb8],
) -> Option<AssignmentDomainV1<'a>> {
    if let AssignmentDomainV1::Palette(colors) = domain {
        // Palette subdivision splits the ordered slice. Keep exact members at
        // both ends so that each nonempty child still has an exact witness.
        let mut indices = (0..colors.len()).filter(|&i| sources.binary_search(&colors[i]).is_ok());
        let first = indices.next()?;
        let last = indices.next_back().unwrap_or(first);
        return Some(AssignmentDomainV1::Palette(&colors[first..=last]));
    }
    let (lo, hi) = domain.bounds();
    let first = sources.partition_point(|value| value.bytes()[0] < lo[0]);
    let end = sources.partition_point(|value| value.bytes()[0] <= hi[0]);
    let mut lower = [255; 3];
    let mut upper = [0; 3];
    let mut found = false;
    for &source in &sources[first..end] {
        if !domain.contains(source) {
            continue;
        }
        found = true;
        let rgb = source.bytes();
        for axis in 0..3 {
            lower[axis] = lower[axis].min(rgb[axis]);
            upper[axis] = upper[axis].max(rgb[axis]);
        }
    }
    found.then(|| match domain {
        AssignmentDomainV1::Palette(_) => unreachable!("palette sliced above"),
        AssignmentDomainV1::Gray { .. } => AssignmentDomainV1::Gray {
            lower: lower[0],
            upper: upper[0],
        },
        AssignmentDomainV1::Cube { .. } => AssignmentDomainV1::Cube { lower, upper },
    })
}

#[test]
fn exact_source_boxes_partition_sparse_and_gray_domains_without_phantom_points() {
    fn check(domain: AssignmentDomainV1, sources: &[Srgb8], leaves: &mut Vec<Srgb8>) {
        let Some(tight) = exact_source_box(domain, sources) else {
            return;
        };
        let expected = sources
            .iter()
            .copied()
            .filter(|&rgb| domain.contains(rgb))
            .collect::<Vec<_>>();
        assert_eq!(
            expected,
            sources
                .iter()
                .copied()
                .filter(|&rgb| tight.contains(rgb))
                .collect::<Vec<_>>()
        );
        if tight.split_depth() == 0 {
            assert_eq!(expected, vec![Srgb8::new(tight.bounds().0)]);
            leaves.push(expected[0]);
            return;
        }
        let (left, right) = tight.split();
        assert!(exact_source_box(left, sources).is_some());
        assert!(exact_source_box(right, sources).is_some());
        check(left, sources, leaves);
        check(right, sources, leaves);
    }
    let mut sources = vec![];
    for red in 0..=15 {
        for green in 0..=15 {
            for blue in 0..=15 {
                if (red * 3_u16 + green * 5 + blue * 7) % 17 == 0 {
                    sources.push(Srgb8::new([red as u8, green as u8, blue as u8]));
                }
            }
        }
    }
    sources.sort_unstable();
    // Nonmembers surround the exact colors and can separate them inside the slice.
    let palette: Vec<_> = (1..=5)
        .flat_map(|r| (0..=31).map(move |b| Srgb8::new([r, 4, b])))
        .collect();
    for domain in [
        AssignmentDomainV1::Palette(&palette),
        AssignmentDomainV1::Cube {
            lower: [2, 3, 4],
            upper: [12, 13, 14],
        },
        AssignmentDomainV1::Gray {
            lower: 0,
            upper: 15,
        },
        AssignmentDomainV1::Cube {
            lower: [250; 3],
            upper: [255; 3],
        },
    ] {
        let mut leaves = vec![];
        check(domain, &sources, &mut leaves);
        leaves.sort_unstable();
        assert_eq!(
            leaves,
            sources
                .iter()
                .copied()
                .filter(|&rgb| domain.contains(rgb))
                .collect::<Vec<_>>()
        );
    }
}

fn sign(value: TonalPolarityV1) -> i8 {
    match value {
        TonalPolarityV1::Darker => -1,
        TonalPolarityV1::Equal => 0,
        TonalPolarityV1::Lighter => 1,
    }
}

fn from_sign(value: i8) -> TonalPolarityV1 {
    match value {
        -1 => TonalPolarityV1::Darker,
        1 => TonalPolarityV1::Lighter,
        _ => TonalPolarityV1::Equal,
    }
}

fn fingerprint(value: impl Hash) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn insert_index(lookup: &mut HashMap<u64, Vec<usize>>, key: u64, index: usize) -> Result<(), ()> {
    lookup.try_reserve(1).map_err(|_| ())?;
    pushed(lookup.entry(key).or_default(), index)
}

fn tonal_proposals(anchor: Srgb8, domain: AssignmentDomainV1) -> impl Iterator<Item = Srgb8> {
    let mut previous = None;
    (0..=255_u32).filter_map(move |step| {
        #[cfg(test)]
        case_refinement_tests::tonal_conversion();
        let source = color_at_lightness(anchor, f64::from(step) / 255.0);
        let repeated = previous == Some(source);
        previous = Some(source);
        (!repeated && domain.contains(source)).then_some(source)
    })
}

fn polish_plan<'a>(
    targets: impl IntoIterator<Item = (usize, Srgb8, AssignmentDomainV1<'a>)>,
    maximum: usize,
) -> Result<Vec<(usize, Srgb8)>, ()> {
    let mut proposals = Vec::new();
    if maximum == 0 {
        return Ok(proposals);
    }
    for (target, anchor, domain) in targets {
        for source in tonal_proposals(anchor, domain) {
            if proposals.is_empty() {
                proposals.try_reserve_exact(maximum).map_err(|_| ())?;
            }
            proposals.push((target, source));
            if proposals.len() == maximum {
                return Ok(proposals);
            }
        }
    }
    Ok(proposals)
}

#[test]
fn terminal_proposals_count_only_distinct_admitted_sources() {
    let anchor = Srgb8::new([128; 3]);
    assert_eq!(
        tonal_proposals(anchor, AssignmentDomainV1::Gray { lower: 0, upper: 3 })
            .collect::<Vec<_>>(),
        (0..=3)
            .map(|value| Srgb8::new([value; 3]))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        tonal_proposals(
            anchor,
            AssignmentDomainV1::Cube {
                lower: [0, 0, 1],
                upper: [0, 0, 2]
            }
        )
        .count(),
        0,
        "an off-path source domain reserves no tonal visits"
    );
}

#[test]
fn terminal_plan_stops_at_its_reserve_and_empty_domains_do_not_allocate() {
    let anchor = Srgb8::new([128; 3]);
    let targets = std::iter::once((0, anchor, AssignmentDomainV1::Gray { lower: 0, upper: 3 }))
        .chain(std::iter::once_with(|| {
            panic!("the reserve needs no later target")
        }));
    assert_eq!(
        polish_plan(targets, 3).expect("bounded proposal storage"),
        (0..=2)
            .map(|value| (0, Srgb8::new([value; 3])))
            .collect::<Vec<_>>()
    );
    let (empty, allocations) = crate::test_support::measured_allocator_events(|| {
        polish_plan(
            [(
                0,
                anchor,
                AssignmentDomainV1::Cube {
                    lower: [0, 0, 1],
                    upper: [0, 0, 2],
                },
            )],
            256,
        )
    });
    assert!(empty.expect("empty proposal plan").is_empty());
    assert_eq!(allocations, crate::test_support::AllocatorEvents::default());
    assert!(
        polish_plan(
            std::iter::once_with(|| panic!("zero work never reads a target")),
            0
        )
        .expect("zero proposal budget")
        .is_empty()
    );
}

impl<'a, 'p, 'program, 'scratch, E: ProgramConstraintEvaluatorSetV1>
    ReferenceRuntimeV1<'a, 'p, 'program, 'scratch, E>
{
    fn new(
        selection: &'a ComputedSelectionV1,
        observation: LocalObservationV1<'a, '_>,
        order: Option<&'a identity::ObservedComponentOrder>,
        prepared: Option<&'p mut PreparedPointSelectionV1<'program, 'scratch, E>>,
    ) -> Result<Self, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let budget = selection.budget.min(observation.work_limit);
        let component = observation.component;
        let scenarios = observation.scenarios;
        let context = ContextV1::for_observation::<E>(selection, observation, order)?;
        let count = context.targets.len();
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let cells = count
            .checked_mul(scenarios.len().get())
            .ok_or(ProgramSessionEvaluationError::ResourceExhausted)?;
        let mut models = Vec::new();
        models
            .try_reserve_exact(count)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        for target in context.targets.iter() {
            models.push(
                target
                    .reference_backdrop
                    .map(|backdrop| ReferenceTransportV1::new(target.effective_anchor(), backdrop)),
            );
        }
        let peers = match (component.mode, prepared) {
            (
                ProgramSelectionModeV1::JointReferencePeersV1
                | ProgramSelectionModeV1::JointPointV1,
                Some(prepared),
            ) => Some(PeerProfiles::new(&context, component, prepared)?),
            (ProgramSelectionModeV1::JointReferencePeersV1, None) | (_, Some(_)) => {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            }
            _ => None,
        };
        Ok(Self {
            mode: component.mode,
            peers,
            context,
            models,
            evidence: SearchEvidenceV1 {
                completion: CompletionV1::BudgetExhausted,
                numerical_order_unresolved: false,
                visited: 0,
                regions: 0,
                points: 0,
                endpoint_evaluations: 0,
                examined: 0,
                open_regions: 0,
            },
            budget,
            appearance: buffer(cells, AppearancePointV1::default()).map_err(allocation)?,
            legacy_scores: buffer(count, 0.0).map_err(allocation)?,
            scratch_capacities: buffer(count, None).map_err(allocation)?,
            scratch_keys: buffer(count, TargetKeyV1::default()).map_err(allocation)?,
            capacities: Vec::new(),
            capacity_lookup: HashMap::new(),
            pending: Vec::new(),
            pending_lookup: HashMap::new(),
            capacity_queue: BinaryHeap::new(),
            math_cache: HashMap::new(),
            jobs: Vec::new(),
            best: None,
            point_closed: false,
        })
    }

    fn capacity_enabled(&self, target: usize) -> bool {
        self.models[target].is_some() && !self.context.targets[target].has_explicit_tone()
    }

    fn virtual_lab(
        &mut self,
        target: usize,
        case: usize,
        backdrop: Srgb8,
        direction: i8,
    ) -> Result<[f64; 3], ()> {
        let model = self.models[target].ok_or(())?;
        if !self.capacity_enabled(target) {
            let mut result = model.reference_lab();
            result[0] = self.context.targets[target].backdrop_curve().map_or_else(
                || self.context.preferred[case * self.context.targets.len() + target][0],
                |curve| curve.preferred_lightness(backdrop),
            );
            return Ok(result);
        }
        let key = (target, backdrop, direction);
        if let Some(value) = self.math_cache.get(&key) {
            return Ok(*value);
        }
        let result = model.lab_for(backdrop, from_sign(direction));
        self.math_cache.try_reserve(1).map_err(|_| ())?;
        self.math_cache.insert(key, result);
        Ok(result)
    }

    fn capacity_sign(&self, target: usize, point: AppearancePointV1) -> i8 {
        if self.models[target].is_some_and(|model| model.reference_contrast() == 1.0) {
            0
        } else {
            sign(polarity(point.visible, point.backdrop))
        }
    }

    // An out-of-gamut continuous target must not collapse a chromatic source
    // to white/black outside its identity. Project a bounded source tonal walk
    // in the actual visible space instead; this is only a proposal, not a
    // capacity witness or a restriction of the searched RGB domain.
    fn source_hint(
        &self,
        target: usize,
        point: AppearancePointV1,
        preferred: [f64; 3],
        tones: &mut Vec<Srgb8>,
    ) -> Result<Srgb8, ()> {
        let compiled = &self.context.targets[target];
        let anchor = compiled.declaration.anchor;
        let Some(intent) = compiled.effective_intent() else {
            return Ok(anchor);
        };
        let character = compiled
            .character
            .as_ref()
            .map(|character| character.reference);
        let distance_to = |source: Srgb8| {
            let visible = Srgb8::new(std::array::from_fn(|channel| {
                crate::composition::source_over_channel_srgb8(
                    source.bytes()[channel],
                    point.alpha,
                    point.backdrop.bytes()[channel],
                )
            }));
            if !self.context.domains[target].contains(source)
                || !intent
                    .identity
                    .contains(compiled.identity_point(source, visible))
            {
                return (f64::INFINITY, f64::INFINITY);
            }
            let visible_lab = lab(visible);
            let hue_chroma = character.map_or(0.0, |reference| {
                reference.loss(
                    source,
                    if source == visible {
                        visible_lab
                    } else {
                        lab(source)
                    },
                )
            });
            (
                hue_chroma,
                squared_distance(
                    lab(compiled.declaration.operand(source, visible)),
                    preferred,
                ),
            )
        };
        let mut best = anchor;
        let mut distance = distance_to(anchor);
        for step in 0..=u8::MAX {
            let source = source_tone_step(tones, compiled.character_source(), step)?;
            let next = distance_to(source);
            if next < distance {
                distance = next;
                best = source;
            }
        }
        Ok(best)
    }

    fn capacity_hash(&self, target: usize, values: &[Srgb8], points: &[AppearancePointV1]) -> u64 {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        target.hash(&mut hash);
        values[..target].hash(&mut hash);
        let count = self.context.targets.len();
        for &case in &self.context.local_cases.order {
            let point = points[case * count + target];
            point.backdrop.hash(&mut hash);
            self.capacity_sign(target, point).hash(&mut hash);
        }
        hash.finish()
    }

    fn capacity_matches(
        &self,
        capacity: &CapacityV1,
        values: &[Srgb8],
        points: &[AppearancePointV1],
    ) -> bool {
        if values[..capacity.target] != capacity.prior_paints {
            return false;
        }
        let count = self.context.targets.len();
        self.context
            .local_cases
            .order
            .iter()
            .enumerate()
            .all(|(index, &case)| {
                let point = points[case * count + capacity.target];
                point.backdrop == capacity.backdrops[index]
                    && self.capacity_sign(capacity.target, point) == capacity.signs[index]
            })
    }

    fn ratio(&self, target: usize, points: &[AppearancePointV1]) -> f64 {
        let reference = self.models[target]
            .expect("compiled reference")
            .reference_contrast();
        let count = self.context.targets.len();
        let mut minimum = 1.0_f64;
        let mut witness = None;
        for &case in &self.context.local_cases.order {
            let point = points[case * count + target];
            let ratio = (contrast_ratio(point.visible, point.backdrop) / reference).min(1.0);
            if ratio < minimum {
                minimum = ratio;
                witness = Some(case);
            }
        }
        if let Some(case) = witness {
            self.context.case_refinement.borrow_mut().add(case);
        }
        minimum
    }

    fn record_capacity(
        &mut self,
        target: usize,
        values: &[Srgb8],
        points: &[AppearancePointV1],
    ) -> Result<usize, ()> {
        let hash = self.capacity_hash(target, values, points);
        let existing = self.capacity_lookup.get(&hash).and_then(|indices| {
            indices.iter().copied().find(|&index| {
                self.capacities[index].target == target
                    && self.capacity_matches(&self.capacities[index], values, points)
            })
        });
        let ratio = self.ratio(target, points);
        if let Some(index) = existing {
            let improved = ratio > self.capacities[index].ratio_lower;
            if improved {
                self.capacities[index].witness.copy_from_slice(values);
            }
            self.capacities[index].ratio_lower = self.capacities[index].ratio_lower.max(ratio);
            if self.capacities[index].ratio_lower >= self.capacities[index].ratio_upper {
                self.capacities[index].ratio_upper = self.capacities[index].ratio_lower;
                self.capacities[index].complete = true;
            }
            if improved {
                for position in 0..self.capacities[index].dependents.len() {
                    self.consider_point(self.capacities[index].dependents[position]);
                }
            }
            return Ok(index);
        }
        let cases = self.context.local_cases.order.len();
        let mut backdrops = Vec::new();
        let mut signs = Vec::new();
        backdrops.try_reserve_exact(cases).map_err(|_| ())?;
        signs.try_reserve_exact(cases).map_err(|_| ())?;
        for &case in &self.context.local_cases.order {
            let point = points[case * self.context.targets.len() + target];
            backdrops.push(point.backdrop);
            signs.push(self.capacity_sign(target, point));
        }
        let upper = if signs.contains(&0) {
            (1.0 / self.models[target].ok_or(())?.reference_contrast()).min(1.0)
        } else {
            1.0
        };
        let index = self.capacities.len();
        pushed(
            &mut self.capacities,
            CapacityV1 {
                target,
                prior_paints: cloned(&values[..target])?,
                backdrops,
                signs,
                ratio_lower: ratio,
                ratio_upper: upper.max(ratio),
                complete: ratio >= upper,
                job: None,
                witness: cloned(values)?,
                dependents: Vec::new(),
            },
        )?;
        insert_index(&mut self.capacity_lookup, hash, index)?;
        Ok(index)
    }

    fn effective_key(&self, point: &PendingPointV1, target: usize, upper: bool) -> TargetKeyV1 {
        let mut key = point.keys[target];
        if let Some(index) = point.capacities[target] {
            let capacity = &self.capacities[index];
            key.capacity_shortfall = 1.0
                - if upper {
                    capacity.ratio_lower
                } else {
                    capacity.ratio_upper
                };
        }
        key
    }

    fn compare_points(
        &self,
        left: usize,
        left_upper: bool,
        right: usize,
        right_upper: bool,
    ) -> Ordering {
        let left = &self.pending[left];
        let right = &self.pending[right];
        for target in 0..self.context.targets.len() {
            let order = self
                .effective_key(left, target, left_upper)
                .cmp(self.effective_key(right, target, right_upper));
            if order != Ordering::Equal {
                return order;
            }
        }
        self.compare_sources(&left.values, &right.values)
    }

    fn compare_sources(&self, left: &[Srgb8], right: &[Srgb8]) -> Ordering {
        self.context
            .targets
            .iter()
            .zip(left)
            .map(|(target, value)| *value != target.declaration.anchor)
            .cmp(
                self.context
                    .targets
                    .iter()
                    .zip(right)
                    .map(|(target, value)| *value != target.declaration.anchor),
            )
            .then_with(|| left.cmp(right))
    }

    fn consider_point(&mut self, point: usize) {
        if self
            .best
            .is_none_or(|best| self.compare_points(point, true, best, true) == Ordering::Less)
        {
            self.best = Some(point);
        }
    }

    fn queue_point(&mut self, point: usize) -> Result<(), ()> {
        let value = &self.pending[point];
        if value
            .capacities
            .iter()
            .flatten()
            .all(|&index| self.capacities[index].complete)
        {
            return Ok(());
        }
        let mut keys = Vec::new();
        let mut source_changes = Vec::new();
        keys.try_reserve_exact(value.keys.len()).map_err(|_| ())?;
        source_changes
            .try_reserve_exact(value.keys.len())
            .map_err(|_| ())?;
        for (target, compiled) in self.context.targets.iter().enumerate() {
            keys.push(self.effective_key(value, target, false));
            source_changes.push(value.values[target] != compiled.declaration.anchor);
        }
        self.capacity_queue.try_reserve(1).map_err(|_| ())?;
        self.capacity_queue.push(CapacityPriorityV1 {
            point,
            revision: value.revision,
            keys,
            source_changes,
            values: cloned(&value.values)?,
        });
        Ok(())
    }

    fn retain_peer_tuple(
        &mut self,
        values: &[Srgb8],
        points: &[AppearancePointV1],
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        if let Some(peers) = &mut self.peers {
            let improved = peers.consider(&self.context, points, values)?;
            if improved {
                if let Some(best) = self.best {
                    self.pending[best].values.copy_from_slice(values);
                } else {
                    pushed(
                        &mut self.pending,
                        PendingPointV1 {
                            values: cloned(values).map_err(allocation)?,
                            capacities: cloned(&self.scratch_capacities).map_err(allocation)?,
                            keys: Vec::new(),
                            revision: 0,
                        },
                    )
                    .map_err(allocation)?;
                    self.best = Some(0);
                }
            }
            return Ok(());
        }
        Err(ProgramSessionEvaluationError::InternalInvariant)
    }

    fn retain_tuple(&mut self, values: &[Srgb8], points: &[AppearancePointV1]) -> Result<(), ()> {
        self.scratch_capacities.fill(None);
        self.scratch_keys.fill(TargetKeyV1::default());
        let count = self.context.targets.len();
        for target in 0..count {
            let Some(model) = self.models[target] else {
                self.scratch_keys[target].final_distance = self.legacy_scores[target];
                continue;
            };
            if self.capacity_enabled(target) {
                self.scratch_capacities[target] =
                    Some(self.record_capacity(target, values, points)?);
            }
            // Canonical physical case order eliminates multiplicity and ID effects.
            let mut extrema = [None; 3];
            for position in 0..self.context.local_cases.order.len() {
                let case = self.context.local_cases.order[position];
                let point = points[case * count + target];
                let direction = self.capacity_sign(target, point);
                let preferred = self.virtual_lab(target, case, point.backdrop, direction)?;
                let enabled = self.capacity_enabled(target);
                let key = &mut self.scratch_keys[target];
                if enabled {
                    let displacement = squared_distance(preferred, model.reference_lab());
                    if displacement > key.continuous_displacement {
                        extrema[0] = Some(case);
                    }
                    key.continuous_displacement = key.continuous_displacement.max(displacement);
                    if model.reference_contrast() != 1.0
                        && direction != sign(model.reference_polarity())
                        && key.reference_polarity_mismatch == 0
                    {
                        extrema[1] = Some(case);
                    }
                    key.reference_polarity_mismatch =
                        key.reference_polarity_mismatch.max(u8::from(
                            model.reference_contrast() != 1.0
                                && direction != sign(model.reference_polarity()),
                        ));
                }
                let distance = squared_distance(point.lab, preferred);
                if distance > key.final_distance {
                    extrema[2] = Some(case);
                }
                key.final_distance = key.final_distance.max(distance);
            }
            for case in extrema.into_iter().flatten() {
                self.context.case_refinement.borrow_mut().add(case);
            }
        }
        let hash = fingerprint(&self.scratch_capacities);
        let existing = self.pending_lookup.get(&hash).and_then(|indices| {
            indices
                .iter()
                .copied()
                .find(|&index| self.pending[index].capacities == self.scratch_capacities)
        });
        if let Some(index) = existing {
            let previous = &self.pending[index];
            let mut order = Ordering::Equal;
            for (&new, &old) in self.scratch_keys.iter().zip(&previous.keys) {
                order = new.cmp(old);
                if order != Ordering::Equal {
                    break;
                }
            }
            if order.then_with(|| self.compare_sources(values, &previous.values)) == Ordering::Less
            {
                let previous = &mut self.pending[index];
                previous.values.copy_from_slice(values);
                previous.keys.copy_from_slice(&self.scratch_keys);
                previous.revision += 1;
                self.consider_point(index);
                self.queue_point(index)?;
            }
        } else {
            let index = self.pending.len();
            pushed(
                &mut self.pending,
                PendingPointV1 {
                    values: cloned(values)?,
                    capacities: cloned(&self.scratch_capacities)?,
                    keys: cloned(&self.scratch_keys)?,
                    revision: 0,
                },
            )?;
            insert_index(&mut self.pending_lookup, hash, index)?;
            for &capacity in self.scratch_capacities.iter().flatten() {
                pushed(&mut self.capacities[capacity].dependents, index)?;
            }
            self.consider_point(index);
            self.queue_point(index)?;
        }
        Ok(())
    }

    fn exact_character_minimum(
        &mut self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let remaining =
            self.budget.saturating_sub(self.evidence.visited) / COORDINATE_BUDGET_DIVISOR;
        if remaining <= 1
            || self.context.targets.len() != 1
            || self.authored_exact()
            || self.context.targets[0].declaration.clean_radius.is_some()
        {
            return Ok(false);
        }
        let target = &self.context.targets[0];
        let Some(character) = target
            .character
            .as_ref()
            .filter(|_| !target.has_explicit_tone())
        else {
            return Ok(false);
        };
        let character = Arc::clone(character);
        let colors = character
            .exact_sources()
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        if colors.len() as u64 >= remaining {
            return Ok(false);
        }
        let authored = target.declaration.anchor;
        let domain = self.context.domains[0];
        let mut feasible = false;
        for &source in colors {
            if domain.contains(source) {
                feasible |=
                    self.assess_tuple(runtime, epoch, scenarios, &mut [source], arena)? == Some(0);
            }
        }
        if feasible && !self.peers.as_ref().is_some_and(PeerProfiles::unresolved) {
            return Ok(true);
        }
        // The ordinary search starts from the actual authored physical context.
        self.assess_tuple(runtime, epoch, scenarios, &mut [authored], arena)?;
        Ok(false)
    }

    fn admit_independent_minimum(
        &mut self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        initial: &[Srgb8],
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let Some(peers) = &self.peers else {
            return Ok(false);
        };
        if self.authored_exact()
            || self.evidence.visited >= self.budget
            || self
                .context
                .targets
                .iter()
                .any(|t| t.declaration.clean_radius.is_some())
        {
            return Ok(false);
        }
        let remaining = (self.budget - self.evidence.visited) / COORDINATE_BUDGET_DIVISOR;
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let Some(mut values) = peers
            .independent_minimum(&self.context, initial, remaining)
            .map_err(allocation)?
        else {
            return Ok(false);
        };
        // Rejection must leave the incumbent, seeds, refinement and full-tuple
        // budget of the ordinary coupled search exactly as they were.
        let indices = self
            .context
            .constraint_indices
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        apply_targets::<E>(self.context.targets, runtime, &values)?;
        let mut scores = buffer(values.len(), 0.0).map_err(allocation)?;
        let mut collector = IntentScoreCollectorV1::new(&self.context, &values, &mut scores);
        let failed = scan_program_candidate_scoped(
            runtime,
            epoch,
            scenarios,
            0,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1 {
                evidence: ProgramConstraintEvidenceCaptureV1::None,
                outputs: None,
                point_causal: None,
                physical_case: Some(&mut collector),
            },
            ProgramCandidateScanV1::Constraints {
                indices,
                physical: self.context.physical,
            },
        )? || collector.violations() != 0;
        drop(collector);
        if failed {
            apply_targets::<E>(self.context.targets, runtime, initial)?;
            return Ok(false);
        }
        self.assess_tuple(runtime, epoch, scenarios, &mut values, arena)?;
        Ok(self
            .best
            .is_some_and(|index| self.pending[index].values == values))
    }

    fn repair_order(
        &self,
        epoch: &ProgramEpochV1<E>,
    ) -> Result<Vec<(usize, usize)>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let mut order = Vec::new();
        order
            .try_reserve_exact(self.context.targets.len())
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        for (target, compiled) in self.context.targets.iter().enumerate() {
            if !self.context.represents_target(target) {
                continue;
            }
            let depth = if self.mode == ProgramSelectionModeV1::JointReferencePeersV1 {
                compiled.backdrop_level
            } else {
                compiled
                    .appearance
                    .map(|slot| {
                        epoch
                            .graph
                            .occurrence_dependency_depth(slot)
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)
                    })
                    .transpose()?
            };
            order.push((depth.unwrap_or(usize::MAX), target));
        }
        order.sort_unstable();
        Ok(order)
    }

    fn guided_source(&self, target: usize, case: usize, backdrop: Srgb8, alpha: f64) -> Srgb8 {
        let compiled = &self.context.targets[target];
        if alpha == 0.0 && !compiled.declaration.measures_source() {
            return compiled.declaration.anchor;
        }
        // The context selects a tone; the characterization of the paint is
        // independent of gamut compression on the authored tone swatch.
        let anchor = compiled
            .character
            .as_ref()
            .map_or(compiled.effective_anchor(), |_| compiled.character_source());
        let desired = if let Some(curve) = compiled.backdrop_curve() {
            curve.preferred_color(anchor, backdrop)
        } else if let Some(model) = self.models[target].filter(|_| !compiled.has_explicit_tone()) {
            let side = model.reference_polarity();
            // Compare the obtainable strength on the two sides of this
            // actual backdrop, including the source paint's opacity.
            let ceilings =
                peers::physical_ceilings(self.context.domains[target], alpha, [backdrop; 2]);
            let strength =
                |side| ceilings[(sign(side) + 1) as usize].min(model.reference_contrast());
            let other = from_sign(-sign(side));
            let direction = if strength(other) > strength(side) {
                other
            } else {
                side
            };
            let aim = model.target_for(backdrop, direction);
            color_at_lightness(anchor, aim.lab[0].clamp(0.0, 1.0))
        } else {
            self.context.preferred_rgb[case * self.context.targets.len() + target]
        };
        source_for_preference(compiled, desired, backdrop.bytes(), alpha)
    }

    fn reserve_projection(
        &self,
        work: &mut u64,
        runtime: &ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        cases: usize,
        uses_per_case: usize,
    ) -> bool {
        let nodes = epoch
            .graph
            .case_node_bound(self.context.physical, runtime.workspace);
        let charge = self
            .context
            .targets
            .len()
            .saturating_add(cases.saturating_mul(nodes.saturating_add(uses_per_case)))
            as u64;
        let Some(remaining) = work.checked_sub(charge) else {
            return false;
        };
        *work = remaining;
        true
    }

    // Siblings at one known dependency level cannot change each other's
    // preferred source. Compute their local backdrops in one physical pass.
    // Only a jointly assessed invalid projection returns a failure count for repair.
    #[allow(clippy::too_many_arguments)]
    fn project_start(
        &mut self,
        proposal: &mut [Srgb8],
        order: &[(usize, usize)],
        work: &mut u64,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<Option<usize>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let case = self.context.local_cases.order[0];
        let inputs = scenarios
            .physical_values(case)
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        for batch in dependency_batches(order, self.mode) {
            if !self.reserve_projection(work, runtime, epoch, 1, batch.len()) {
                return Ok(None);
            }
            self.context.expand_sources(proposal);
            apply_targets::<E>(self.context.targets, runtime, proposal)?;
            let mut paints = prepare_candidate_paints(
                &epoch.graph,
                self.context.physical,
                runtime.bindings,
                epoch.observation_group.schema.as_slice(),
                runtime.workspace,
            )
            .map_err(map_program_execution_binding_error)?;
            let view = paints.evaluate_physical_case(inputs);
            for &(_, target) in batch {
                let (backdrop, alpha) = context_of(&self.context.targets[target], &view)
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                proposal[target] = self.guided_source(target, case, Srgb8::new(backdrop), alpha);
            }
        }
        Ok(self
            .assess_tuple(runtime, epoch, scenarios, proposal, arena)?
            .filter(|&failures| failures != 0))
    }

    fn assess_tuple(
        &mut self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        values: &mut [Srgb8],
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<Option<usize>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        self.assess_tuple_inner(runtime, epoch, scenarios, values, arena, false)
    }

    fn assess_tuple_inner(
        &mut self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        values: &mut [Srgb8],
        arena: &mut ProgramEvaluationArenaV1<E>,
        probe: bool,
    ) -> Result<Option<usize>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        if self.evidence.visited >= self.budget {
            return Ok(None);
        }
        self.context.expand_sources(values);
        self.evidence.visited += 1;
        self.evidence.points += 1;
        self.evidence.examined += 1;
        if probe {
            if let Some(failures) = probe_cases(
                &self.context,
                runtime,
                epoch,
                scenarios,
                values,
                &mut self.legacy_scores,
                arena,
            )? {
                return Ok(Some(failures));
            }
        }
        let mut collector =
            IntentScoreCollectorV1::new(&self.context, values, &mut self.legacy_scores);
        collector.appearance = Some(&mut self.appearance);
        let failures = assess_observed(
            &self.context,
            runtime,
            epoch,
            scenarios,
            values,
            &mut collector,
            arena,
        )? + collector.violations();
        collector.refine_cases();
        drop(collector);
        if probe && failures != 0 {
            if let Some(failures) = probe_cases(
                &self.context,
                runtime,
                epoch,
                scenarios,
                values,
                &mut self.legacy_scores,
                arena,
            )? {
                return Ok(Some(failures));
            }
        }
        if failures == 0 {
            let points = std::mem::take(&mut self.appearance);
            let result = if self.peers.is_some() {
                self.retain_peer_tuple(values, &points)
            } else {
                self.retain_tuple(values, &points)
                    .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)
            };
            self.appearance = points;
            result?;
        }
        Ok(Some(failures))
    }

    fn traversal(
        &mut self,
        start: usize,
        initial: &[Srgb8],
    ) -> Result<Option<TraversalV1<'a>>, ()> {
        let mut stack = Vec::new();
        let limit = self.context.domains[start..]
            .iter()
            .try_fold(1_usize, |size, domain| {
                size.checked_add(domain.split_depth() + 1)
            })
            .ok_or(())?;
        stack.try_reserve_exact(limit).map_err(|_| ())?;
        let case = self.context.local_cases.order[0];
        let Some(node) = region_node(
            start,
            self.context.domains[start],
            self.budget,
            self.context.preferred[case * self.context.targets.len() + start],
            &mut self.evidence,
        ) else {
            return Ok(None);
        };
        stack.push(WorkRegionV1 {
            node,
            capacity_upper: 1.0,
        });
        Ok(Some(TraversalV1 {
            values: cloned(initial)?,
            stack,
        }))
    }

    fn cancel_traversal(&mut self, traversal: TraversalV1) -> Result<(), ()> {
        for _ in traversal.stack {
            self.evidence.close_region()?;
        }
        Ok(())
    }

    fn needed_capacity(&mut self) -> Result<Option<usize>, ()> {
        let Some(best) = self.best else {
            return Ok(None);
        };
        while let Some(priority) = self.capacity_queue.peek() {
            let point = priority.point;
            let value = &self.pending[point];
            let next = value
                .capacities
                .iter()
                .flatten()
                .copied()
                .find(|&index| !self.capacities[index].complete);
            if priority.revision != value.revision || next.is_none() {
                self.capacity_queue.pop();
                continue;
            }
            if priority.keys.iter().enumerate().any(|(target, &key)| {
                key.cmp(self.effective_key(value, target, false)) != Ordering::Equal
            }) {
                self.capacity_queue.pop();
                self.queue_point(point)?;
                continue;
            }
            if self.compare_points(point, false, best, true) == Ordering::Greater {
                // All other queued lower keys are no better; leave them ready
                // for a possible improved replacement tuple in this context.
                return Ok(None);
            }
            return Ok(next);
        }
        Ok(None)
    }

    fn prepare_capacity_job(&mut self, capacity: usize) -> Result<Option<usize>, ()> {
        if let Some(job) = self.capacities[capacity].job {
            return Ok(Some(job));
        }
        let initial = cloned(&self.capacities[capacity].witness)?;
        let Some(traversal) = self.traversal(self.capacities[capacity].target, &initial)? else {
            return Ok(None);
        };
        let job = self.jobs.len();
        pushed(&mut self.jobs, Some(traversal))?;
        self.capacities[capacity].job = Some(job);
        Ok(Some(job))
    }

    fn capacity_upper(&self, capacity: usize, bounds: &BoundsV1) -> Option<f64> {
        let capacity = &self.capacities[capacity];
        let points = bounds.appearance.as_ref()?;
        let reference = self.models[capacity.target]?.reference_contrast();
        let count = self.context.targets.len();
        let mut upper = 1.0_f64;
        // The memo signature is complete; the endpoint buffer contains W.
        // A minimum over W can only overestimate the full-support minimum.
        let refinement = self.context.case_refinement.borrow();
        for &case in &refinement.cases {
            let position = refinement.ranks[case];
            let [lower, higher] = points[case * count + capacity.target];
            let backdrop = capacity.backdrops[position];
            if backdrop.bytes().iter().enumerate().any(|(channel, value)| {
                *value < lower.backdrop[channel] || *value > higher.backdrop[channel]
            }) {
                return None;
            }
            let by = luminance(backdrop);
            let lo = luminance(Srgb8::new(lower.visible));
            let hi = luminance(Srgb8::new(higher.visible));
            let contrast = match capacity.signs[position] {
                -1 if lo < by => (by + 0.05) / (lo + 0.05),
                1 if hi > by => (hi + 0.05) / (by + 0.05),
                0 if lo <= by && by <= hi => 1.0,
                _ => return None,
            };
            upper = upper.min((contrast / reference).min(1.0));
        }
        Some(upper)
    }

    fn lower_key(&self, target: usize, bounds: &BoundsV1) -> TargetKeyV1 {
        // Capacity ranges over the full conditional source domain, not just
        // this point-search box. Maxima over W give weaker lower bounds; old
        // prunes remain valid when subsequent full points enlarge W.
        let count = self.context.targets.len();
        let mut key = TargetKeyV1::default();
        let points = bounds
            .appearance
            .as_ref()
            .expect("reference bounds capture");
        let Some(model) = self.models[target] else {
            key.final_distance = bounds.scores[target];
            return key;
        };
        let refinement = self.context.case_refinement.borrow();
        for &case in &refinement.cases {
            let [lower, upper] = points[case * count + target];
            let (lab_lo, lab_hi) =
                crate::spaces::oklab::srgb8_box_oklab_bounds(lower.visible, upper.visible);
            if !self.capacity_enabled(target) {
                let mut preferred = model.reference_lab();
                preferred[0] = self.context.preferred[case * count + target][0];
                key.final_distance = key
                    .final_distance
                    .max(point_box_distance(preferred, lab_lo, lab_hi));
                continue;
            }
            let background = [
                luminance(Srgb8::new(lower.backdrop)),
                luminance(Srgb8::new(upper.backdrop)),
            ];
            let visible = [
                luminance(Srgb8::new(lower.visible)),
                luminance(Srgb8::new(upper.visible)),
            ];
            let mut displacement = f64::INFINITY;
            let mut final_distance = f64::INFINITY;
            let mut mismatch = 1_u8;
            let mut shortfall = 1.0_f64;
            let mut single_case_key: Option<TargetKeyV1> = None;
            for direction in [-1, 0, 1] {
                let possible = match direction {
                    -1 => visible[0] < background[1],
                    1 => visible[1] > background[0],
                    _ => visible[0] <= background[1] && background[0] <= visible[1],
                };
                if !possible {
                    continue;
                }
                // A constant ground has an exact operational virtual
                // point. Outward-widening this constant would make every
                // region artificially better in an earlier lexicographic
                // dimension, preventing all later distance pruning.
                let fixed = (lower.backdrop == upper.backdrop).then(|| {
                    let backdrop = Srgb8::new(lower.backdrop);
                    self.math_cache
                        .get(&(target, backdrop, direction))
                        .copied()
                        .unwrap_or_else(|| model.lab_for(backdrop, from_sign(direction)))
                });
                let target_l = fixed.map_or_else(
                    || model.virtual_lightness_bounds(background, from_sign(direction)),
                    |preferred| [preferred[0]; 2],
                );
                let reference = model.reference_lab();
                let move_l = interval_distance(target_l, [reference[0]; 2]);
                let branch_displacement = fixed.map_or(move_l * move_l, |preferred| {
                    squared_distance(preferred, reference)
                });
                displacement = displacement.min(branch_displacement);
                let dl = interval_distance([lab_lo[0], lab_hi[0]], target_l);
                let da = interval_distance([lab_lo[1], lab_hi[1]], [reference[1]; 2]);
                let db = interval_distance([lab_lo[2], lab_hi[2]], [reference[2]; 2]);
                let branch_distance = (dl * dl + da * da) + db * db;
                final_distance = final_distance.min(branch_distance);
                let branch_mismatch = u8::from(
                    model.reference_contrast() != 1.0
                        && direction != sign(model.reference_polarity()),
                );
                mismatch = mismatch.min(branch_mismatch);
                // Every conditional witness still lives in physical RGB8.
                // This upper bound concerns the full source domain, not this
                // point-search box. It is exact for unconstrained opaque gray
                // on a fixed ground, including unavoidable contrast clipping.
                let physical_capacity = match direction {
                    -1 => (background[1] + 0.05) / 0.05,
                    1 => 1.05 / (background[0] + 0.05),
                    _ => 1.0,
                };
                let branch_shortfall =
                    1.0 - (physical_capacity / model.reference_contrast()).min(1.0);
                shortfall = shortfall.min(branch_shortfall);
                let branch_key = TargetKeyV1 {
                    capacity_shortfall: branch_shortfall,
                    continuous_displacement: branch_displacement,
                    reference_polarity_mismatch: branch_mismatch,
                    final_distance: branch_distance,
                };
                if single_case_key.is_none_or(|value| branch_key.cmp(value) == Ordering::Less) {
                    single_case_key = Some(branch_key);
                }
            }
            if self.context.local_cases.order.len() == 1 {
                return single_case_key.unwrap_or(TargetKeyV1 {
                    capacity_shortfall: 1.0,
                    continuous_displacement: f64::INFINITY,
                    reference_polarity_mismatch: 1,
                    final_distance: f64::INFINITY,
                });
            }
            key.capacity_shortfall = key.capacity_shortfall.max(shortfall);
            key.continuous_displacement = key.continuous_displacement.max(displacement);
            key.reference_polarity_mismatch = key.reference_polarity_mismatch.max(mismatch);
            key.final_distance = key.final_distance.max(final_distance);
        }
        key
    }

    fn region_cannot_improve(&mut self, bounds: &BoundsV1) -> bool {
        debug_assert!(self.peers.is_none(), "joint peers use product regions");
        let Some(best) = self.best else {
            return false;
        };
        let best = &self.pending[best];
        for target in 0..self.context.targets.len() {
            let lower = self.lower_key(target, bounds);
            match lower.cmp(self.effective_key(best, target, true)) {
                Ordering::Greater => return true,
                Ordering::Less => return false,
                Ordering::Equal => {}
            }
        }
        bounds
            .changes_min
            .iter()
            .copied()
            .cmp(
                self.context
                    .targets
                    .iter()
                    .zip(&best.values)
                    .map(|(target, value)| *value != target.declaration.anchor),
            )
            .then_with(|| bounds.tuple_min.cmp(&best.values))
            != Ordering::Less
    }

    fn joint_region(
        &mut self,
        bounds: &mut BoundsV1,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        domains: &[AssignmentDomainV1],
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let domain_at = |index| domains[self.context.target_representative(index)];
        let possible =
            bounds.may_pass_domains(&self.context, runtime, epoch, scenarios, false, domain_at)?;
        self.evidence.endpoint_evaluations = bounds.evaluations;
        if !possible {
            return Ok(false);
        }
        let peers = self.peers.as_mut().expect("joint reference component");
        Ok(!peers.lower_profile(
            &self.context,
            bounds
                .appearance
                .as_deref()
                .expect("reference bounds capture"),
            domain_at,
        )?)
    }

    // Subdivide the product of source domains, keeping all other domains
    // as intervals. A surface and its dependents can therefore be narrowed
    // together before any one paint is fixed. Both children are disjoint and
    // cover their parent. Branch ranking is the same conservative sorted
    // objective used to reject a region, independent of the incumbent.
    #[allow(clippy::too_many_arguments)]
    fn joint_search(
        &mut self,
        bounds: &mut BoundsV1,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
        work: &mut u64,
        factors: &[ComputedFactorV1],
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let mut domains = cloned(&self.context.domains).map_err(allocation)?;
        let count = domains.len();
        // Restrict only after a fully checked incumbent attains the exact
        // earlier objective tier. This is branch-and-bound, not a hue ray
        // heuristic. A failed preparation leaves the full RGB domain open.
        let mut exact = buffer(count, None::<Arc<SourceCharacterV1>>).map_err(allocation)?;
        if self
            .peers
            .as_ref()
            .is_some_and(|peers| peers.zero_character_prefix(&self.context))
        {
            let mut available = (*work).min(self.budget.saturating_sub(self.evidence.visited));
            let original = available;
            // The compiled character cache is shared by every application
            // of the same authored source. Charge a logical enumeration once
            // per distinct source, regardless of cache warmth and role count.
            let mut admitted = HashMap::<Srgb8, bool>::new();
            for local in 0..count {
                if !self.context.represents_target(local) {
                    continue;
                }
                let Some(character) = self.context.targets[local].character.as_ref() else {
                    continue;
                };
                let anchor = self.context.targets[local].character_source();
                let admitted = if let Some(&known) = admitted.get(&anchor) {
                    known
                } else {
                    let complete = character
                        .exact_sources_within(&mut available)
                        .map_err(allocation)?
                        .is_some();
                    admitted.try_reserve(1).map_err(|_| allocation(()))?;
                    admitted.insert(anchor, complete);
                    complete
                };
                if !admitted {
                    continue;
                }
                let sources = &character
                    .exact
                    .get()
                    .expect("complete shared source set")
                    .colors;
                domains[local] = exact_source_box(domains[local], sources)
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                exact[local] = Some(Arc::clone(character));
            }
            *work -= original - available;
        }
        let mut limit = self.budget;
        // A product small enough to enumerate keeps its complete search.
        let enumerable = domains
            .iter()
            .enumerate()
            .filter(|(index, _)| self.context.represents_target(*index))
            .try_fold(1_u64, |size, (_, domain)| {
                size.checked_mul(domain.cardinality()?)
            })
            .is_some_and(|size| size <= self.budget);
        // With all earlier preferences at their floor, moving a whole
        // composition just to fit a single local tone is rarely helpful.
        // Keep the product open and spend the refinement on the tone itself.
        if !enumerable {
            if let Some(target) = self
                .peers
                .as_ref()
                .and_then(|p| p.remaining_tone(&self.context))
            {
                return self.descend(
                    runtime,
                    epoch,
                    scenarios,
                    arena,
                    domains[target],
                    target,
                    self.evidence.visited + self.budget / PAINT_BUDGET_DIVISOR,
                );
            }
        }
        let mut terminal = true;
        if !enumerable && self.best.is_some() {
            let order = self.repair_order(epoch)?;
            if order.len() > 1 {
                // In wide groups polish within each paint's allowance instead
                // of spending the entire joint pass on single-paint moves.
                terminal = order.len() <= CONDITIONAL_PAINTS;
                self.refine_conditionally(
                    bounds, runtime, epoch, scenarios, arena, &domains, &exact, factors, &order,
                )?;
                limit = limit.min(self.evidence.visited + self.budget / JOINT_BUDGET_DIVISOR);
            }
        }
        let mut polish = None;
        if self.traverse_product(
            bounds,
            runtime,
            epoch,
            scenarios,
            arena,
            &mut domains,
            &exact,
            limit,
            terminal.then_some(&mut polish),
        )? {
            self.evidence.completion = CompletionV1::Complete;
        } else if let Some(proposals) = polish.as_deref() {
            // Unvisited regions remain open. Local improvement never changes
            // the evidence for completeness or skips the full acceptance check.
            self.polish(runtime, epoch, scenarios, arena, proposals)?;
        }
        Ok(())
    }

    /// Improve a feasible composition one paint at a time, holding the others.
    /// Once a surface is fixed, uses on it that share no relation are independent.
    /// Searching their product instead spends visits on pairing unrelated choices,
    /// and a neighbour could change a paint it has nothing to do with.
    /// Visit surfaces first so dependents see the chosen backdrop.
    #[allow(clippy::too_many_arguments)]
    fn refine_conditionally(
        &mut self,
        bounds: &mut BoundsV1,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
        whole: &[AssignmentDomainV1<'a>],
        exact: &[Option<Arc<SourceCharacterV1>>],
        factors: &[ComputedFactorV1],
        order: &[(usize, usize)],
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let reserve = self.budget / COORDINATE_BUDGET_DIVISOR;
        let mut tones = Vec::new();
        let wide = order.len() > CONDITIONAL_PAINTS;
        // Losses of the other paints stay equal on both sides of a comparison.
        // Only a paint sharing a condition or a preference can change the answer.
        let count = whole.len();
        let indices = self
            .context
            .targets
            .indices
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        let mut related = buffer(
            count
                .checked_mul(count)
                .ok_or(ProgramSessionEvaluationError::ResourceExhausted)?,
            false,
        )
        .map_err(allocation)?;
        let mut members = buffer(count, false).map_err(allocation)?;
        for factor in factors {
            members.fill(false);
            for (local, global) in indices.iter().enumerate() {
                if factor.targets.contains(global) {
                    members[self.context.target_representative(local)] = true;
                }
            }
            for left in (0..count).filter(|&left| members[left]) {
                for right in (0..count).filter(|&right| members[right]) {
                    related[left * count + right] = true;
                }
            }
        }
        let mut pending = buffer(count, false).map_err(allocation)?;
        for &(_, target) in order {
            pending[target] = true;
        }
        for &(level, target) in order.iter().cycle() {
            if !pending.contains(&true) {
                return Ok(());
            }
            if !std::mem::take(&mut pending[target]) {
                continue;
            }
            let remaining = self.budget.saturating_sub(self.evidence.visited);
            if remaining <= reserve {
                return Ok(());
            }
            let best = self.best.expect("refinement keeps a feasible composition");
            let before = self.pending[best].values[target];
            // On a fixed backdrop, refine a characterized RGB paint along its
            // tonal path after local descent. Subdivision can reject whole runs
            // of tones. Keep unrestricted slices for dependent appearances,
            // sparse domains and small groups. The joint pass still gets every
            // original domain, including off-path moves of several paints.
            tones.clear();
            let paint = &self.context.targets[target];
            if wide
                && level == 0
                && paint.character.is_some()
                && exact[target].is_none()
                && matches!(whole[target], AssignmentDomainV1::Cube { .. })
                && whole[target]
                    .cardinality()
                    .is_some_and(|size| size > self.budget)
            {
                tones.try_reserve_exact(256).map_err(|_| allocation(()))?;
                tones.extend(tonal_proposals(paint.character_source(), whole[target]));
                tones.sort_unstable();
                tones.dedup();
            }
            let mut domains = cloned(whole).map_err(allocation)?;
            for (index, domain) in domains.iter_mut().enumerate() {
                if index != target {
                    *domain = domain.only(self.pending[best].values[index]);
                } else if !tones.is_empty() {
                    *domain = AssignmentDomainV1::Palette(&tones);
                }
            }
            let open = self.evidence.open_regions;
            let limit = self.evidence.visited
                + (remaining - reserve).min(self.budget / PAINT_BUDGET_DIVISOR);
            // Exact sources are scattered: adjacent colors are not among them.
            if exact[target].is_none() {
                self.descend(
                    runtime,
                    epoch,
                    scenarios,
                    arena,
                    whole[target],
                    target,
                    limit,
                )?;
            }
            self.traverse_product(
                bounds,
                runtime,
                epoch,
                scenarios,
                arena,
                &mut domains,
                exact,
                limit,
                None,
            )?;
            // The search of all paints covers this slice again. An unfinished
            // slice is not an open region of that search.
            self.evidence.open_regions = open;
            let best = self.best.expect("refinement keeps a feasible composition");
            if self.pending[best].values[target] != before {
                for &(_, other) in order {
                    pending[other] |= other != target && related[target * count + other];
                }
            }
        }
        Ok(())
    }

    /// Move one paint of the best composition to its best adjacent RGB8 color
    /// until none is better. Subdividing a color cube reaches the last few codes
    /// late, and a close incumbent lets it reject more regions.
    #[allow(clippy::too_many_arguments)]
    fn descend(
        &mut self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
        domain: AssignmentDomainV1<'a>,
        target: usize,
        limit: u64,
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let Some(best) = self.best else {
            return Ok(());
        };
        let mut start = cloned(&self.pending[best].values).map_err(allocation)?;
        let mut values = cloned(&start).map_err(allocation)?;
        loop {
            for next in neighbors(start[target], 1) {
                if !domain.contains(next) {
                    continue;
                }
                if self.evidence.visited >= limit {
                    return Ok(());
                }
                values.copy_from_slice(&start);
                values[target] = next;
                self.assess_tuple_inner(runtime, epoch, scenarios, &mut values, arena, true)?;
            }
            let best = self.best.expect("descent keeps a feasible composition");
            if self.pending[best].values[target] == start[target] {
                return Ok(());
            }
            start.copy_from_slice(&self.pending[best].values);
        }
    }

    /// Search one product of source domains up to `limit` visits. Returns whether
    /// it was covered completely.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn traverse_product(
        &mut self,
        bounds: &mut BoundsV1,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
        domains: &mut [AssignmentDomainV1<'_>],
        exact: &[Option<Arc<SourceCharacterV1>>],
        limit: u64,
        mut polish: Option<&mut Option<Vec<(usize, Srgb8)>>>,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        struct Split<'a> {
            target: usize,
            parent: AssignmentDomainV1<'a>,
            sibling: Option<AssignmentDomainV1<'a>>,
        }
        let count = domains.len();
        if self.evidence.visited >= limit {
            return Ok(false);
        }
        let depth = domains
            .iter()
            .enumerate()
            .filter(|(index, _)| self.context.represents_target(*index))
            .map(|(_, domain)| domain)
            .try_fold(0_usize, |sum, domain| sum.checked_add(domain.split_depth()))
            .ok_or_else(|| allocation(()))?;
        let mut stack = Vec::<Split>::new();
        stack.try_reserve_exact(depth).map_err(|_| allocation(()))?;
        let mut first_profile = buffer(
            self.peers
                .as_ref()
                .expect("joint profiles")
                .current_profile()
                .len(),
            0.0,
        )
        .map_err(allocation)?;
        let mut values = buffer(count, Srgb8::new([0; 3])).map_err(allocation)?;
        let maximum_polish_work = ((0..count)
            .filter(|&index| self.context.represents_target(index))
            .count() as u64)
            .saturating_mul(256)
            .min(self.budget / COORDINATE_BUDGET_DIVISOR);

        self.evidence.visited += 1;
        self.evidence.regions += 1;
        self.evidence.open_regions += 1;
        let mut active = self.joint_region(bounds, runtime, epoch, scenarios, domains)?;
        if !active {
            self.evidence.close_region().map_err(allocation)?;
        }
        loop {
            if !active {
                // Undo the preceding split, or activate its still-open sibling.
                // Only the modified domain is stored on the stack.
                while let Some(frame) = stack.last_mut() {
                    if let Some(sibling) = frame.sibling.take() {
                        domains[frame.target] = sibling;
                        // The sibling was already assessed when its split was
                        // created. Its open status is not a feasibility or
                        // optimality claim. Apply new incumbent and case
                        // information to its children (or fully assess a leaf).
                        // Each product region is assessed once, within budget.
                        active = true;
                        break;
                    } else {
                        domains[frame.target] = frame.parent;
                        stack.pop();
                    }
                }
                if !active {
                    return Ok(true);
                }
            }

            let remaining = limit.saturating_sub(self.evidence.visited);
            if let Some(proposals) = polish
                .as_deref_mut()
                .filter(|_| self.best.is_some() && remaining <= maximum_polish_work)
            {
                if proposals.is_none() {
                    *proposals = Some(
                        polish_plan(
                            self.context
                                .targets
                                .iter()
                                .zip(&self.context.domains)
                                .enumerate()
                                .filter(|(index, _)| self.context.represents_target(*index))
                                .map(|(index, (target, &domain))| {
                                    (index, target.character_source(), domain)
                                }),
                            usize::try_from(remaining).map_err(|_| allocation(()))?,
                        )
                        .map_err(allocation)?,
                    );
                }
                if remaining <= proposals.as_ref().expect("prepared reserve").len() as u64 {
                    break;
                }
            }
            if remaining == 0 {
                break;
            }
            // Narrow the inputs to local tone curves before the tones they
            // determine. Within each tier balance subdivision depth.
            let split = domains
                .iter()
                .enumerate()
                .filter(|(index, domain)| {
                    self.context.represents_target(*index) && domain.split_depth() != 0
                })
                .max_by_key(|(index, domain)| {
                    (
                        !self.context.targets[*index].dependent_tone,
                        self.context.targets[*index].has_explicit_tone(),
                        domain.split_depth(),
                        std::cmp::Reverse(*index),
                    )
                });
            let Some((target, &parent)) = split else {
                for (value, domain) in values.iter_mut().zip(domains.iter()) {
                    *value = Srgb8::new(domain.bounds().0);
                }
                self.assess_tuple_inner(runtime, epoch, scenarios, &mut values, arena, true)?;
                self.evidence.close_region().map_err(allocation)?;
                active = false;
                continue;
            };
            if remaining < 2 {
                break;
            }
            self.evidence.visited += 2;
            self.evidence.regions += 2;
            self.evidence.open_regions += 2;
            self.evidence.close_region().map_err(allocation)?;
            let (mut left, mut right) = parent.split();
            if let Some(character) = &exact[target] {
                let sources = &character
                    .exact
                    .get()
                    .expect("complete exact source domain")
                    .colors;
                left = exact_source_box(left, sources)
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                right = exact_source_box(right, sources)
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            }
            domains[target] = left;
            let left_possible = self.joint_region(bounds, runtime, epoch, scenarios, domains)?;
            if left_possible {
                first_profile.copy_from_slice(
                    self.peers
                        .as_ref()
                        .expect("joint reference component")
                        .current_profile(),
                );
            } else {
                self.evidence.close_region().map_err(allocation)?;
            }
            domains[target] = right;
            let right_possible = self.joint_region(bounds, runtime, epoch, scenarios, domains)?;
            if !right_possible {
                self.evidence.close_region().map_err(allocation)?;
            }
            let (first, sibling) = match (left_possible, right_possible) {
                (false, false) => {
                    domains[target] = parent;
                    active = false;
                    continue;
                }
                (true, false) => (left, None),
                (false, true) => (right, None),
                (true, true) => {
                    let right_profile = self
                        .peers
                        .as_ref()
                        .expect("joint reference component")
                        .current_profile();
                    if peers::compare(&first_profile, right_profile) == Ordering::Greater {
                        (right, Some(left))
                    } else {
                        (left, Some(right))
                    }
                }
            };
            domains[target] = first;
            stack.push(Split {
                target,
                parent,
                sibling,
            });
        }
        Ok(false)
    }

    fn step(
        &mut self,
        capacity: Option<usize>,
        bounds: &mut BoundsV1,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let job_index = if let Some(capacity) = capacity {
            let Some(job) = self.prepare_capacity_job(capacity).map_err(allocation)? else {
                return Ok(false);
            };
            job
        } else {
            0
        };
        let Some(mut job) = self.jobs[job_index].take() else {
            return Ok(false);
        };
        if capacity.is_some_and(|index| self.capacities[index].complete) {
            self.cancel_traversal(job).map_err(allocation)?;
            return Ok(true);
        }
        let Some(mut frame) = job.stack.pop() else {
            return Ok(false);
        };
        let node = frame.node;
        let volume = node
            .domain
            .cardinality()
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        let mut progressed = true;
        match node.ordinal {
            None => {
                let possible =
                    bounds.may_pass(&self.context, runtime, epoch, scenarios, node, &job.values)?;
                self.evidence.endpoint_evaluations = bounds.evaluations;
                let capacity_bound = capacity.map(|index| self.capacity_upper(index, bounds));
                let rejected = !possible
                    || if let Some(bound) = capacity_bound {
                        bound.is_none_or(|upper| {
                            upper <= self.capacities[capacity.expect("capacity job")].ratio_lower
                        })
                    } else {
                        self.region_cannot_improve(bounds)
                    };
                if rejected {
                    self.evidence.close_region().map_err(allocation)?;
                } else {
                    if let Some(Some(upper)) = capacity_bound {
                        frame.capacity_upper = frame.capacity_upper.min(upper);
                    }
                    if volume > 64 {
                        if self.budget.saturating_sub(self.evidence.visited) < 2 {
                            job.stack.push(frame);
                            progressed = false;
                        } else {
                            let (left, right) = node.domain.split();
                            let case = self.context.local_cases.order[0];
                            let preferred = self.context.preferred
                                [case * self.context.targets.len() + node.depth];
                            let left = region_node(
                                node.depth,
                                left,
                                self.budget,
                                preferred,
                                &mut self.evidence,
                            )
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                            let right = region_node(
                                node.depth,
                                right,
                                self.budget,
                                preferred,
                                &mut self.evidence,
                            )
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                            self.evidence.close_region().map_err(allocation)?;
                            let (first, second) = if left.lower_score <= right.lower_score {
                                (left, right)
                            } else {
                                (right, left)
                            };
                            job.stack.push(WorkRegionV1 {
                                node: second,
                                capacity_upper: frame.capacity_upper,
                            });
                            job.stack.push(WorkRegionV1 {
                                node: first,
                                capacity_upper: frame.capacity_upper,
                            });
                        }
                    } else {
                        frame.node.ordinal = Some(0);
                        job.stack.push(frame);
                    }
                }
            }
            Some(ordinal) => {
                let partial = node.depth + 1 < self.context.targets.len();
                let required = if partial { 2 } else { 1 };
                if self.budget.saturating_sub(self.evidence.visited) < required {
                    job.stack.push(frame);
                    progressed = false;
                } else {
                    if ordinal + 1 < volume {
                        frame.node.ordinal = Some(ordinal + 1);
                        job.stack.push(frame);
                    } else {
                        self.evidence.close_region().map_err(allocation)?;
                    }
                    job.values[node.depth] = node.domain.value(ordinal);
                    if partial {
                        self.evidence.visited += 1;
                        self.evidence.points += 1;
                        let depth = node.depth + 1;
                        let case = self.context.local_cases.order[0];
                        let next = region_node(
                            depth,
                            self.context.domains[depth],
                            self.budget,
                            self.context.preferred[case * self.context.targets.len() + depth],
                            &mut self.evidence,
                        )
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        job.stack.push(WorkRegionV1 {
                            node: next,
                            capacity_upper: frame.capacity_upper,
                        });
                    } else {
                        self.assess_tuple_inner(
                            runtime,
                            epoch,
                            scenarios,
                            &mut job.values,
                            arena,
                            true,
                        )?;
                    }
                }
            }
        }
        if let Some(index) = capacity {
            if self.capacities[index].complete {
                self.cancel_traversal(job).map_err(allocation)?;
                return Ok(progressed);
            }
            let upper = job
                .stack
                .iter()
                .fold(self.capacities[index].ratio_lower, |upper, frame| {
                    upper.max(frame.capacity_upper)
                });
            self.capacities[index].ratio_upper = self.capacities[index]
                .ratio_upper
                .min(upper)
                .max(self.capacities[index].ratio_lower);
            if job.stack.is_empty() {
                self.capacities[index].complete = true;
                self.capacities[index].ratio_upper = self.capacities[index].ratio_lower;
            }
        } else if job.stack.is_empty() {
            self.point_closed = true;
        }
        if !job.stack.is_empty() {
            self.jobs[job_index] = Some(job);
        }
        Ok(progressed)
    }

    fn polish(
        &mut self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
        proposals: &[(usize, Srgb8)],
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let Some(best) = self.best else {
            return Ok(());
        };
        let mut values = cloned(&self.pending[best].values)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        // A better early paint can reach the DFS with an almost unsearched
        // suffix. Refine the current composition in priority order, so later
        // uses see the selected earlier paints. Tonal proposals only discover
        // points: full-domain traversal, hard checks and typed keys still own
        // acceptance and completeness, including backward graph dependencies.
        for &(target, source) in proposals {
            if self.evidence.visited >= self.budget {
                return Ok(());
            }
            let best = self.best.expect("polish retains a feasible point");
            values.copy_from_slice(&self.pending[best].values);
            // Visit every admitted proposal, even if an earlier coordinate
            // move has made it the current source. This fixed work set is
            // exactly what the scheduler reserves; each visit is assessed.
            values[target] = source;
            self.assess_tuple_inner(runtime, epoch, scenarios, &mut values, arena, true)?;
        }
        Ok(())
    }

    // Changing a surface can invalidate an otherwise good foreground. Fit the
    // layers in physical order, then offer the result as a single composition.
    fn project_character(
        &mut self,
        values: &mut [Srgb8],
        work: &mut u64,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let Some(best) = self.best else { return Ok(()) };
        if self.peers.is_none()
            || values.len() < 2
            || self.context.local_cases.order.len() != 1
            || !self
                .context
                .targets
                .iter()
                .any(|t| t.backdrop_level.is_some_and(|level| level > 0) && !t.has_explicit_tone())
        {
            return Ok(());
        }
        values.copy_from_slice(&self.pending[best].values);
        let mut order = self.repair_order(epoch)?;
        order.retain(|&(level, i)| {
            let target = &self.context.targets[i];
            level != usize::MAX
                && target.opaque
                && target.character.is_some()
                && self.capacity_enabled(i)
        });
        for (index, &(_, local)) in order.iter().enumerate() {
            let mut available = *work / (order.len() - index) as u64;
            let allowance = available;
            self.context.expand_sources(values);
            apply_targets::<E>(self.context.targets, runtime, values)?;
            if let Some(source) = self.context.opaque_contrast_source(
                local,
                runtime,
                epoch,
                scenarios,
                &mut available,
                |backdrop, work, accepts| {
                    self.peers.as_mut()?.character_start(
                        &self.context,
                        local,
                        backdrop,
                        work,
                        accepts,
                    )
                },
            )? {
                values[local] = source;
            }
            *work -= allowance - available;
        }
        if *values != self.pending[best].values {
            self.assess_tuple(runtime, epoch, scenarios, values, arena)?;
        }
        Ok(())
    }

    // The projected source is a feasibility hint, not an optimal pigment.
    // Once a complete frame exists, move each explicitly preferred character
    // towards its authored tone, retaining the existing joint profile order.
    // Subdivision is only a proposal order: neither gamut mapping nor the
    // simultaneous hard predicates are assumed monotone.
    #[allow(clippy::too_many_arguments)]
    fn polish_character(
        &mut self,
        values: &mut [Srgb8],
        work: &mut u64,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        arena: &mut ProgramEvaluationArenaV1<E>,
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        if self.peers.is_none() {
            return Ok(());
        }
        if self.best.is_none() {
            return Ok(());
        }
        let uses = self
            .context
            .constraint_indices
            .map_or(0, <[_]>::len)
            .saturating_add(values.len());
        let cases = self.context.local_cases.order.len();
        for local in 0..values.len() {
            let target = &self.context.targets[local];
            let Some(character) = target.character.as_ref().map(|c| c.reference) else {
                continue;
            };
            if self.context.target_representative(local) != local || target.has_explicit_tone() {
                continue;
            }
            let anchor = target.character_source();
            let domain = self.context.domains[local];
            let current = self.pending[self.best.expect("feasible frame")].values[local];
            let current_lab = lab(current);
            if character.loss(current, current_lab) == 0.0 {
                continue;
            }
            let tone = |lightness: f64| (lightness.clamp(0.0, 1.0) * 255.0).round() as u8;
            let mut near = tone(current_lab[0]);
            let mut far = tone(lab(anchor)[0]);
            let mut next = anchor;
            let mut step = far;
            loop {
                let best = self.best.expect("feasible frame");
                let incumbent = self.pending[best].values[local];
                let loss = character.loss(incumbent, lab(incumbent));
                if loss == 0.0 {
                    break;
                }
                let improved_character =
                    domain.contains(next) && character.loss(next, lab(next)) < loss;
                let feasible = if improved_character {
                    if self.evidence.visited >= self.budget
                        || !self.reserve_projection(work, runtime, epoch, cases, uses)
                    {
                        return Ok(());
                    }
                    values.copy_from_slice(&self.pending[best].values);
                    values[local] = next;
                    self.assess_tuple_inner(runtime, epoch, scenarios, values, arena, true)?
                        == Some(0)
                } else {
                    false
                };
                if feasible {
                    near = step;
                } else {
                    far = step;
                }
                // The endpoints delimit proposals, not a feasibility proof.
                if near.abs_diff(far) <= 1 {
                    break;
                }
                step = ((u16::from(near) + u16::from(far)) / 2) as u8;
                next = color_at_lightness(anchor, f64::from(step) / 255.0);
            }
        }
        Ok(())
    }

    fn authored_exact(&self) -> bool {
        let Some(best) = self.best else {
            return false;
        };
        if let Some(peers) = &self.peers {
            return peers.authored_exact();
        }
        let point = &self.pending[best];
        point
            .values
            .iter()
            .zip(self.context.targets.iter())
            .all(|(value, target)| *value == target.declaration.anchor)
            && (0..point.keys.len()).all(|target| self.effective_key(point, target, true).is_zero())
    }

    fn reference_reports(
        &self,
        selected: usize,
        target_order: impl IntoIterator<Item = usize>,
    ) -> Result<std::sync::Arc<[ProgramReferenceSelectionV1]>, ()> {
        reports(&self.context, &self.appearance, target_order, |target| {
            Ok(self.pending[selected].capacities[target].map(|index| {
                let capacity = &self.capacities[index];
                ProgramReferenceCapacityV1 {
                    ratio_lower_bits: capacity.ratio_lower.to_bits(),
                    ratio_upper_bits: capacity.ratio_upper.to_bits(),
                    complete: capacity.complete,
                }
            }))
        })
    }
}

fn reports(
    context: &ContextV1<'_>,
    appearance: &[AppearancePointV1],
    target_order: impl IntoIterator<Item = usize>,
    mut capacity: impl FnMut(usize) -> Result<Option<ProgramReferenceCapacityV1>, ()>,
) -> Result<std::sync::Arc<[ProgramReferenceSelectionV1]>, ()> {
    let count = context.targets.len();
    let mut reports = Vec::new();
    reports
        .try_reserve_exact(
            context
                .targets
                .iter()
                .filter(|target| target.reference_backdrop.is_some())
                .count(),
        )
        .map_err(|_| ())?;
    for target in target_order {
        let compiled = &context.targets[target];
        let Some(backdrop) = compiled.reference_backdrop else {
            continue;
        };
        let model = ReferenceTransportV1::new(compiled.effective_anchor(), backdrop);
        let capacity_enabled = !compiled.has_explicit_tone();
        let mut cases = Vec::new();
        cases
            .try_reserve_exact(appearance.len() / count)
            .map_err(|_| ())?;
        for case_index in 0..appearance.len() / count {
            let appearance = appearance[case_index * count + target];
            let direction = polarity(appearance.visible, appearance.backdrop);
            let actual_contrast = contrast_ratio(appearance.visible, appearance.backdrop);
            let mut preferred = model.lab_for(appearance.backdrop, direction);
            if !capacity_enabled {
                preferred[0] = compiled.backdrop_curve().map_or_else(
                    || context.preferred[case_index * count + target][0],
                    |curve| curve.preferred_lightness(appearance.backdrop),
                );
            }
            cases.push(ProgramReferenceCaseV1 {
                case_index,
                reference_visible: compiled.effective_anchor(),
                reference_backdrop: compiled.reference_backdrop.ok_or(())?,
                actual_visible: appearance.visible,
                actual_backdrop: appearance.backdrop,
                reference_contrast_bits: model.reference_contrast().to_bits(),
                actual_contrast_bits: actual_contrast.to_bits(),
                polarity: direction,
                strength_loss_bits: (model.reference_log_contrast() - actual_contrast.ln())
                    .max(0.0)
                    .to_bits(),
                virtual_distance_squared_bits: squared_distance(appearance.lab, preferred)
                    .to_bits(),
            });
        }
        let capacity = capacity(target)?;
        reports.push(ProgramReferenceSelectionV1 {
            target_id: compiled.id.value(),
            occurrence_id: compiled
                .declaration
                .intent
                .as_ref()
                .and_then(|intent| intent.appearance)
                .ok_or(())?
                .value(),
            preference: if capacity_enabled {
                ProgramReferencePreferenceV1::ReferenceStrength
            } else {
                ProgramReferencePreferenceV1::ExplicitTone
            },
            prefer_hue_chroma: compiled.declaration.prefer_hue_chroma(),
            capacity,
            cases: cases.into(),
        });
    }
    Ok(reports.into())
}

pub(super) fn reports_for_values<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1<'_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
    capacity: impl FnMut(usize) -> Result<Option<ProgramReferenceCapacityV1>, ()>,
) -> Result<
    std::sync::Arc<[ProgramReferenceSelectionV1]>,
    ProgramSessionEvaluationError<ProgramEvaluatorError<E>>,
> {
    let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
    let mut scores = buffer(context.targets.len(), 0.0).map_err(allocation)?;
    let mut appearance =
        buffer(context.preferred.len(), AppearancePointV1::default()).map_err(allocation)?;
    observe_selected(
        context,
        runtime,
        epoch,
        scenarios,
        values,
        &mut scores,
        &mut appearance,
    )?;
    reports(context, &appearance, 0..context.targets.len(), capacity).map_err(allocation)
}

fn observe_selected<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1<'_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
    scores: &mut [f64],
    appearance: &mut [AppearancePointV1],
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    apply_targets::<E>(context.targets, runtime, values)?;
    let mut collector = IntentScoreCollectorV1::new(context, values, scores);
    collector.appearance = Some(appearance);
    observe_intents(context, runtime, epoch, scenarios, &mut collector)?;
    if collector.violations() != 0 {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }
    Ok(())
}

pub(in crate::program_session::computed_assignment) fn refresh_reports<
    E: ProgramConstraintEvaluatorSetV1,
>(
    selection: &ComputedSelectionV1,
    observation: LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    values: &[Srgb8],
    previous: &[ProgramReferenceSelectionV1],
) -> Result<
    std::sync::Arc<[ProgramReferenceSelectionV1]>,
    ProgramSessionEvaluationError<ProgramEvaluatorError<E>>,
> {
    let scenarios = observation.scenarios;
    let context = ContextV1::for_observation::<E>(selection, observation, None)?;
    // Capacity and search completeness describe the same local support. Case
    // indexes and appearances describe this observation and must be rebuilt.
    let mut previous = previous.iter();
    reports_for_values(&context, runtime, epoch, scenarios, values, |target| {
        let report = previous.next().ok_or(())?;
        if report.target_id != context.targets[target].id.value() {
            return Err(());
        }
        Ok(report.capacity)
    })
}

fn interval_distance(left: [f64; 2], right: [f64; 2]) -> f64 {
    (left[0] - right[1]).max(right[0] - left[1]).max(0.0)
}

fn point_box_distance(point: [f64; 3], lower: [f64; 3], upper: [f64; 3]) -> f64 {
    let d = std::array::from_fn::<_, 3, _>(|axis| {
        interval_distance([lower[axis], upper[axis]], [point[axis]; 2])
    });
    (d[0] * d[0] + d[1] * d[1]) + d[2] * d[2]
}

#[allow(clippy::too_many_arguments)]
pub(in crate::program_session::computed_assignment) fn select_component<
    E: ProgramConstraintEvaluatorSetV1,
>(
    selection: &ComputedSelectionV1,
    mut observation: LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    arena: &mut ProgramEvaluationArenaV1<E>,
    prepared: Option<&mut PreparedPointSelectionV1<'_, '_, E>>,
) -> Result<SearchResultV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let component = observation.component;
    let scenarios = observation.scenarios;
    let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
    let mut order = if let Some(graph) = &component.peer_graph {
        graph
            .order(&observation.cases.order, scenarios)
            .map_err(allocation)?
    } else {
        None
    };
    if let Some(order) = order
        .as_mut()
        .filter(|_| component.point_equivalence.is_some())
    {
        order
            .constraints
            .retain(|index| component.point_constraints().contains(index));
    }
    let retained = observation.retained;
    let mut standalone_work = selection.budget.min(EXECUTION_NODE_LIMIT_V1);
    let work = observation
        .proposal_work
        .take()
        .unwrap_or(&mut standalone_work);
    let mut search = ReferenceRuntimeV1::new(selection, observation, order.as_ref(), prepared)?;
    let count = search.context.targets.len();
    let mut authored = buffer(count, Srgb8::new([0; 3])).map_err(allocation)?;
    for (value, target) in authored.iter_mut().zip(search.context.targets.iter()) {
        *value = target.declaration.anchor;
    }
    let mut working = cloned(&authored).map_err(allocation)?;
    search.assess_tuple(runtime, epoch, scenarios, &mut working, arena)?;
    if let Some(peers) = &mut search.peers {
        peers.prepare(&search.context, &search.appearance);
    }
    // First-frame returns after its fully checked starting tuples. Only quality
    // enters finite character optimization and the unrestricted product search.
    if runtime.goal == ProgramResolutionGoalV1::FirstFrame {
        let used_retained_fallback = if search.authored_exact() {
            search.evidence.completion = CompletionV1::AuthoredExact;
            false
        } else if search.best.is_none()
            && search
                .context
                .targets
                .propose_retained(retained, &mut working)
        {
            search.assess_tuple(runtime, epoch, scenarios, &mut working, arena)?;
            search.best.is_some()
        } else {
            false
        };
        // Try current intent on its physical supports before searching support
        // combinations. Retain a failed projection for repair without replaying it.
        let failed_projection = if !used_retained_fallback
            && *work != 0
            && !search.authored_exact()
            && search.evidence.visited < search.budget
            && search
                .context
                .targets
                .iter()
                .all(|target| target.backdrop_level.is_some())
        {
            let order = search.repair_order(epoch)?;
            let mut projected = cloned(&authored).map_err(allocation)?;
            search
                .project_start(
                    &mut projected,
                    &order,
                    work,
                    runtime,
                    epoch,
                    scenarios,
                    arena,
                )?
                .map(|failures| (projected, order, failures))
        } else {
            None
        };
        // A valid incumbent can still be far from the requested surface tone.
        // Let the repaired projection compete under the same joint preference.
        if let Some((mut projected, order, failures)) = failed_projection.filter(|_| *work != 0) {
            search.repair_sources(
                &mut projected,
                &order,
                runtime,
                epoch,
                scenarios,
                work,
                arena,
                source_repair::RepairStart::Assessed { failures },
            )?;
        }
        let limit = search.budget;
        separation::start(
            &mut search,
            &working,
            limit,
            work,
            runtime,
            epoch,
            scenarios,
            arena,
        )?;
        let compare_sides = count == 1
            && !used_retained_fallback
            && search.peers.is_some()
            && search.context.targets[0].character.is_some()
            && search.capacity_enabled(0)
            && !search.authored_exact();
        if count == 1
            && (search.best.is_none() || compare_sides)
            && search.evidence.visited < search.budget
        {
            if let Some(source) = search.context.opaque_contrast_source(
                0,
                runtime,
                epoch,
                scenarios,
                work,
                |backdrop, work, accepts| {
                    search.peers.as_mut()?.character_start(
                        &search.context,
                        0,
                        backdrop,
                        work,
                        accepts,
                    )
                },
            )? {
                working[0] = source;
                search.assess_tuple(runtime, epoch, scenarios, &mut working, arena)?;
            }
        }
        if !used_retained_fallback && !search.authored_exact() && *work != 0 {
            search.project_character(&mut working, work, runtime, epoch, scenarios, arena)?;
            search.polish_character(&mut working, work, runtime, epoch, scenarios, arena)?;
        }
        return finish(
            search,
            component,
            order.as_ref(),
            runtime,
            epoch,
            scenarios,
            false,
        );
    }
    let finite_minimum = search.exact_character_minimum(runtime, epoch, scenarios, arena)?
        || search.admit_independent_minimum(runtime, epoch, scenarios, &working, arena)?;
    let mut current_scores = cloned(&search.legacy_scores).map_err(allocation)?;
    if !finite_minimum && !search.authored_exact() && search.evidence.visited < search.budget {
        let seed_limit = (search.budget / COORDINATE_BUDGET_DIVISOR).max(search.evidence.visited);
        let initial_appearance = cloned(&search.appearance).map_err(allocation)?;
        let mut seed_values = cloned(&authored).map_err(allocation)?;
        let mut source_tones = buffer(count, Vec::new()).map_err(allocation)?;
        let mut proposal = cloned(&working).map_err(allocation)?;
        if search.best.is_none()
            && search.evidence.visited < seed_limit
            && search
                .context
                .propose_sources_in_authored_ranges(&mut proposal)
        {
            search.assess_tuple(runtime, epoch, scenarios, &mut proposal, arena)?;
        }
        // Try the complete layered composition first. Pair sampling can spend
        // all proposal work on a relation the projected colors already meet.
        let repair_order = search.repair_order(epoch)?;
        let dependent_preference = search.context.targets.iter().any(|target| {
            target.backdrop_curve().is_some()
                || (component.mode == ProgramSelectionModeV1::JointReferencePeersV1
                    && search.evidence.visited < seed_limit
                    && target.backdrop_level.is_some_and(|level| level > 0)
                    && matches!(
                        target.preferred_intent(),
                        CompiledPreferredIntentV1::ImplicitReference
                    ))
        });
        if *work != 0 && (dependent_preference || search.best.is_none()) {
            // A shared pigment may be constrained on its support and on another
            // surface. Repair both uses in physical order when no tuple is viable.
            proposal.copy_from_slice(&authored);
            if let Some(failures) = search.project_start(
                &mut proposal,
                &repair_order,
                work,
                runtime,
                epoch,
                scenarios,
                arena,
            )? {
                search.repair_sources(
                    &mut proposal,
                    &repair_order,
                    runtime,
                    epoch,
                    scenarios,
                    work,
                    arena,
                    source_repair::RepairStart::Assessed { failures },
                )?;
            }
        }
        // Only the remaining seed budget is available for combinations of physical tones.
        if search.evidence.visited < seed_limit {
            separation::start(
                &mut search,
                &working,
                seed_limit,
                work,
                runtime,
                epoch,
                scenarios,
                arena,
            )?;
        }
        if search.best.is_none() && count >= 2 {
            let targets = search.context.targets;
            let proposals = search
                .context
                .constraint_indices
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?
                .iter()
                .filter_map(|&index| paired_tones(targets, &epoch.constraints[index]))
                .flatten();
            for (_, [(left, first), (right, second)]) in
                (search.evidence.visited..seed_limit).zip(proposals)
            {
                proposal.copy_from_slice(&authored);
                proposal[left] = first;
                proposal[right] = second;
                search.assess_tuple(runtime, epoch, scenarios, &mut proposal, arena)?;
            }
        }
        if !search.authored_exact() && *work != 0 && search.evidence.visited < seed_limit {
            search.project_character(&mut proposal, work, runtime, epoch, scenarios, arena)?;
        }
        let mut current_hard_failures =
            buffer(search.context.probe.borrow().cells.len(), false).map_err(allocation)?;
        let mut proposal_hard_failures =
            buffer(search.context.probe.borrow().cells.len(), false).map_err(allocation)?;
        let mut proposal_scores = buffer(count, 0.0).map_err(allocation)?;
        let mut opposite_siblings = cloned(&repair_order).map_err(allocation)?;
        let coordinates = repair_order.len();
        let multiple_depths = repair_order[0].0 != repair_order[coordinates - 1].0;
        for siblings in opposite_siblings.chunk_by_mut(|left, right| left.0 == right.0) {
            siblings.reverse();
        }
        let sibling_orders = 1 + usize::from(opposite_siblings != repair_order);
        let depth_orders = 1 + usize::from(multiple_depths);
        let trajectories = sibling_orders * depth_orders;
        let starts = search
            .context
            .local_cases
            .order
            .len()
            .checked_mul(2)
            .and_then(|count| count.checked_add(1))
            .and_then(|seeds| seeds.checked_mul(trajectories))
            .ok_or(ProgramSessionEvaluationError::ResourceExhausted)?;
        // Each branch gets its own repair trajectory. A jointly infeasible
        // branch can be close to a feasible composition even when no single
        // coordinate move from the authored paints improves the failure count.
        // Reverse dependency depth and sibling order independently. An upstream
        // move can satisfy both a backdrop and its authored foreground. Other
        // compositions need to repair a downstream relation first. On a chain
        // only depth varies; on a single level only sibling order varies.
        // All starts share the existing quarter-budget; unused work passes on.
        // The conditional search covers every single-paint move of a feasible
        // composition. Repair then only has to find the first one.
        let settled_seeds = search.peers.is_some() && coordinates > CONDITIONAL_PAINTS;
        for start in 0..starts {
            if search.evidence.visited >= seed_limit || settled_seeds && search.best.is_some() {
                break;
            }
            let limit = search.evidence.visited
                + (seed_limit - search.evidence.visited) / (starts - start) as u64;
            let seed = start / trajectories;
            let trajectory = start % trajectories;
            if seed > 0 && trajectory == 0 {
                let case = search.context.local_cases.order[(seed - 1) / 2];
                let direction = if seed % 2 == 1 { -1 } else { 1 };
                for target in 0..count {
                    if !search.context.represents_target(target) {
                        continue;
                    }
                    let point = initial_appearance[case * count + target];
                    seed_values[target] = if search.models[target].is_some() {
                        let preferred = search
                            .virtual_lab(target, case, point.backdrop, direction)
                            .map_err(allocation)?;
                        search
                            .source_hint(target, point, preferred, &mut source_tones[target])
                            .map_err(allocation)?
                    } else {
                        source_for_preference(
                            &search.context.targets[target],
                            search.context.preferred_rgb[case * count + target],
                            point.backdrop.bytes(),
                            point.alpha,
                        )
                    };
                }
            }
            working.copy_from_slice(&seed_values);
            let mut current_failures = search
                .assess_tuple_inner(runtime, epoch, scenarios, &mut working, arena, true)?
                .unwrap_or(usize::MAX);
            if current_failures == 0 {
                continue;
            }
            current_scores.copy_from_slice(&search.legacy_scores);
            for (failed, cell) in current_hard_failures
                .iter_mut()
                .zip(&search.context.probe.borrow().cells)
            {
                *failed = cell.violation;
            }
            // The legacy distance only guides repair. Every hard-valid point
            // is retained and compared by the unchanged typed reference key.
            let order = if trajectory % sibling_orders == 0 {
                &repair_order
            } else {
                &opposite_siblings
            };
            let downstream_first = trajectory < sibling_orders;
            'repair: for pass in 0.. {
                let mut changed = false;
                for position in 0..coordinates {
                    let coordinate = if (pass % 2 == 0) == downstream_first {
                        coordinates - 1 - position
                    } else {
                        position
                    };
                    let target = order[coordinate].1;
                    if search.context.targets[target].declaration.intent.is_none() {
                        continue;
                    }
                    let anchor = search.context.targets[target].character_source();
                    let mut previous = None;
                    for step in 0..=u8::MAX {
                        if search.evidence.visited >= limit {
                            break 'repair;
                        }
                        let source = source_tone_step(&mut source_tones[target], anchor, step)
                            .map_err(allocation)?;
                        if previous == Some(source) {
                            continue;
                        }
                        previous = Some(source);
                        if source == working[target] {
                            continue;
                        }
                        proposal.copy_from_slice(&working);
                        proposal[target] = source;
                        if !search.context.domains[target].contains(proposal[target]) {
                            continue;
                        }
                        let case_count = search.context.case_refinement.borrow().cases.len();
                        let Some(failures) = search.assess_tuple_inner(
                            runtime,
                            epoch,
                            scenarios,
                            &mut proposal,
                            arena,
                            true,
                        )?
                        else {
                            break 'repair;
                        };
                        if failures == 0 {
                            break 'repair;
                        }
                        proposal_scores.copy_from_slice(&search.legacy_scores);
                        let proposal_cell_count = search.context.probe.borrow().cells.len();
                        for (failed, cell) in proposal_hard_failures
                            .iter_mut()
                            .zip(&search.context.probe.borrow().cells)
                        {
                            *failed = cell.violation;
                        }
                        let refined_case_count =
                            search.context.case_refinement.borrow().cases.len();
                        if case_count != refined_case_count {
                            if search.evidence.visited >= limit {
                                break 'repair;
                            }
                            current_failures = search
                                .assess_tuple_inner(
                                    runtime,
                                    epoch,
                                    scenarios,
                                    &mut working,
                                    arena,
                                    true,
                                )?
                                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                            // Current already failed on the old probe, a subset
                            // of the enlarged one. Unless that set is complete,
                            // its retained violation makes probe_cases return
                            // immediately. A complete set cannot grow either.
                            debug_assert_ne!(current_failures, 0);
                            debug_assert_eq!(
                                search.context.case_refinement.borrow().cases.len(),
                                refined_case_count
                            );
                            current_scores.copy_from_slice(&search.legacy_scores);
                            for (failed, cell) in current_hard_failures
                                .iter_mut()
                                .zip(&search.context.probe.borrow().cells)
                            {
                                *failed = cell.violation;
                            }
                        }
                        // With equal failure counts, exchanging a violated
                        // relation for a violated readability requirement is not
                        // progress toward feasibility. Keep satisfied hard cells
                        // while the legacy preference guides movement on a plateau.
                        if failures < current_failures
                            || failures == current_failures
                                && proposal_hard_failures[..proposal_cell_count]
                                    .iter()
                                    .zip(&current_hard_failures)
                                    .all(|(&failed, &was_failed)| !failed || was_failed)
                                && compare_scores(&proposal_scores, &current_scores)
                                    == Ordering::Less
                        {
                            working.copy_from_slice(&proposal);
                            changed = true;
                            current_failures = failures;
                            current_scores.copy_from_slice(&proposal_scores);
                            current_hard_failures.copy_from_slice(&proposal_hard_failures);
                        }
                    }
                }
                if !changed {
                    break;
                }
            }
        }
    }
    if search.authored_exact() {
        search.evidence.completion = CompletionV1::AuthoredExact;
    } else if finite_minimum {
        search.evidence.completion = CompletionV1::Complete;
    } else if search.evidence.visited < search.budget {
        let constraints =
            region_constraints(epoch, search.context.constraint_indices).map_err(allocation)?;
        let mut bounds = BoundsV1::new(count, constraints).map_err(allocation)?;
        bounds.appearance = Some(
            buffer(search.appearance.len(), [RegionPointV1::default(); 2]).map_err(allocation)?,
        );
        if search.peers.is_some() {
            search.joint_search(
                &mut bounds,
                runtime,
                epoch,
                scenarios,
                arena,
                work,
                &selection.factors,
            )?;
        } else {
            let initial = if let Some(best) = search.best {
                cloned(&search.pending[best].values)
            } else {
                cloned(&authored)
            }
            .map_err(allocation)?;
            let point_job = search.traversal(0, &initial).map_err(allocation)?;
            pushed(&mut search.jobs, point_job).map_err(allocation)?;
            // A capacity query and the outer search advance in the same scheduler
            // and spend the same node budget. A short quantum prevents an unknown
            // context from blocking discovery of a better feasible composition.
            let mut capacity_steps = 0_u8;
            let maximum_polish_work = if count > 1 {
                (count as u64)
                    .saturating_mul(256)
                    .min(search.budget / COORDINATE_BUDGET_DIVISOR)
            } else {
                0
            };
            let mut polish_proposals = None;
            while search.evidence.visited < search.budget {
                if maximum_polish_work != 0
                    && search.best.is_some()
                    && search.budget - search.evidence.visited <= maximum_polish_work
                {
                    if search.point_closed
                        && search.needed_capacity().map_err(allocation)?.is_none()
                    {
                        break;
                    }
                    // Most complete searches never reach this reserve. When one
                    // does, cache only the executable prefix, at most a quarter
                    // of the shared budget. Counting and execution reuse the RGBs.
                    if polish_proposals.is_none() {
                        polish_proposals = Some(
                            polish_plan(
                                search
                                    .context
                                    .targets
                                    .iter()
                                    .zip(&search.context.domains)
                                    .enumerate()
                                    .map(|(index, (target, &domain))| {
                                        (index, target.character_source(), domain)
                                    }),
                                usize::try_from(maximum_polish_work).map_err(|_| allocation(()))?,
                            )
                            .map_err(allocation)?,
                        );
                    }
                    if search.budget - search.evidence.visited
                        <= polish_proposals.as_ref().expect("prepared reserve").len() as u64
                    {
                        break;
                    }
                }
                let needed = search.needed_capacity().map_err(allocation)?;
                let run_point = !search.point_closed && (needed.is_none() || capacity_steps == 32);
                let mut progressed = if run_point {
                    capacity_steps = 0;
                    search.step(None, &mut bounds, runtime, epoch, scenarios, arena)?
                } else if let Some(capacity) = needed {
                    capacity_steps = capacity_steps.saturating_add(1);
                    search.step(
                        Some(capacity),
                        &mut bounds,
                        runtime,
                        epoch,
                        scenarios,
                        arena,
                    )?
                } else {
                    break;
                };
                if !progressed {
                    // Splitting a region or extending a partial tuple needs two
                    // visits. The other traversal may still evaluate a leaf with
                    // the final visit, and that tuple may replace the current best.
                    if run_point {
                        if let Some(capacity) = needed {
                            capacity_steps = capacity_steps.saturating_add(1);
                            progressed = search.step(
                                Some(capacity),
                                &mut bounds,
                                runtime,
                                epoch,
                                scenarios,
                                arena,
                            )?;
                        }
                    } else if !search.point_closed {
                        capacity_steps = 0;
                        progressed =
                            search.step(None, &mut bounds, runtime, epoch, scenarios, arena)?;
                    }
                }
                if !progressed {
                    break;
                }
            }
            if search.point_closed && search.needed_capacity().map_err(allocation)?.is_none() {
                for index in 0..search.jobs.len() {
                    if let Some(job) = search.jobs[index].take() {
                        search.cancel_traversal(job).map_err(allocation)?;
                    }
                }
                if search.evidence.open_regions != 0 {
                    return Err(ProgramSessionEvaluationError::InternalInvariant);
                }
                search.evidence.completion = CompletionV1::Complete;
            } else if let Some(proposals) = polish_proposals.as_deref().filter(|proposals| {
                !proposals.is_empty() && search.evidence.visited < search.budget
            }) {
                // Do this after the last domain-search step. Resuming DFS could
                // accept another earlier paint with a still-unsearched suffix and
                // undo the improvement. The exact admitted-proposal count reserves
                // only executable work; the pass consumes the remaining visits.
                // Open regions still keep completeness explicitly unfinished.
                search.polish(runtime, epoch, scenarios, arena, proposals)?;
            }
        }
    }
    finish(
        search,
        component,
        order.as_ref(),
        runtime,
        epoch,
        scenarios,
        finite_minimum,
    )
}

fn finish<E: ProgramConstraintEvaluatorSetV1>(
    mut search: ReferenceRuntimeV1<'_, '_, '_, '_, E>,
    component: &ComputedComponentV1,
    order: Option<&identity::ObservedComponentOrder>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    finite_minimum: bool,
) -> Result<SearchResultV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
    let count = search.context.targets.len();
    search.evidence.numerical_order_unresolved = !finite_minimum
        && search.evidence.completion != CompletionV1::AuthoredExact
        && search.peers.as_ref().is_some_and(PeerProfiles::unresolved);
    let (values, reference_selections) = if let Some(best) = search.best {
        let mut values = cloned(&search.pending[best].values).map_err(allocation)?;
        // Pending tuples need their typed keys and source paints, not a copy
        // of every physical case. Recompose only the selected report, without
        // running another search or another constraint evaluator. The caller
        // still performs the normal full-tuple validation before publication.
        observe_selected(
            &search.context,
            runtime,
            epoch,
            scenarios,
            &values,
            &mut search.legacy_scores,
            &mut search.appearance,
        )?;
        // Snapshot storage and history use the compiled component order.
        // Project both the full tuple and the subset of reference reports from
        // the same mapping, before filtering out non-reference targets.
        let local_order = if let Some(order) = order {
            let mut local_order = buffer(count, 0).map_err(allocation)?;
            for (local, ordinal) in order.targets.iter().enumerate() {
                let dst = component
                    .targets
                    .binary_search(ordinal)
                    .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                local_order[dst] = local;
                values[dst] = search.pending[best].values[local];
            }
            Some(local_order)
        } else {
            None
        };
        let target_order =
            (0..count).map(|target| local_order.as_ref().map_or(target, |order| order[target]));
        let reports = search
            .reference_reports(best, target_order)
            .map_err(allocation)?;
        let reports = (!reports.is_empty()).then_some(reports);
        (Some(values), reports)
    } else {
        (None, None)
    };
    Ok(SearchResultV1 {
        evidence: search.evidence,
        values,
        reference_selections,
    })
}
