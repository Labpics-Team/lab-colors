//! Поиск контекстных применений: физический граф, характер, предпочтение.
//! Тональные начальные приближения ускоряют поиск, но не сужают его область.

use super::*;
use crate::color_intent::color_at_lightness;
use crate::observation::PhysicalValuesV1;
use std::borrow::Cow;
use std::cell::{RefCell, RefMut};

// Performance policy: an initial repair and a final repair each receive at
// most one quarter of the existing synchronous budget. At least half remains
// for unrestricted domain search; mathematical acceptance never uses this split.
const COORDINATE_BUDGET_DIVISOR: u64 = 4;

// All paints together, after each was searched against a fixed composition.
// A larger share only repeats combinations of settled choices.
const JOINT_BUDGET_DIVISOR: u64 = 16;

// One paint against a fixed composition.
const PAINT_BUDGET_DIVISOR: u64 = 64;

// Up to this many connected paints, repair explores every start.
const CONDITIONAL_PAINTS: usize = 3;

// Sample the actual RGB grid without clamping different neighbours to the same edge.
fn neighbors(center: Srgb8, stride: u8) -> impl Iterator<Item = Srgb8> {
    let [red, green, blue] = center
        .bytes()
        .map(|v| [v.checked_sub(stride), Some(v), v.checked_add(stride)]);
    red.into_iter()
        .flatten()
        .flat_map(move |r| {
            green.into_iter().flatten().flat_map(move |g| {
                blue.into_iter()
                    .flatten()
                    .map(move |b| Srgb8::new([r, g, b]))
            })
        })
        .filter(move |&rgb| rgb != center)
}

// On the two authored hue/chroma rays, d² = ΔL² + Δa² + Δb². Split the
// required lightness gap between the two sources, respecting their available
// travel. Gamut mapping, byte rounding and compositing make these hints only.
fn paired_tones<'a, Invocation>(
    targets: ComputedTargetsV1<'a>,
    constraint: &CompiledPointConstraint<Invocation>,
) -> Option<impl Iterator<Item = [(usize, Srgb8); 2]> + 'a> {
    let CompiledProgramConstraintBodyV1::VisibleRelation {
        reference,
        candidates,
        invocation: CompiledCoreRelationInvocationV1::PairSeparation(bounds),
    } = &constraint.body
    else {
        return None;
    };
    let [peer] = candidates.as_ref() else {
        return None;
    };
    let source = |slot| {
        targets
            .iter()
            .enumerate()
            .find(|(_, target)| target.appearance == Some(slot))
    };
    let mut sources = [source(reference.slot)?, source(peer.slot)?];
    sources.sort_unstable_by_key(|(local, _)| *local);
    let [(left_index, left), (right_index, right)] = sources;
    let [l1, a1, b1] = left.anchor_lab;
    let [l2, a2, b2] = right.anchor_lab;
    let chromatic_squared = (a1 - a2).powi(2) + (b1 - b2).powi(2);
    let travel = |target: &CompiledComputedTargetV1| {
        let radius = f64::from_bits(target.declaration.max_delta_bits);
        [
            (target.anchor_lab[0] - radius).max(0.0),
            (target.anchor_lab[0] + radius).min(1.0),
        ]
    };
    let [low1, high1] = travel(left);
    let [low2, high2] = travel(right);
    let lightness_gap = |distance: f64| (distance * distance - chromatic_squared).max(0.0).sqrt();
    let min_gap = lightness_gap(bounds.minimum());
    let max_gap = lightness_gap(bounds.maximum());
    let gaps = [(min_gap, max_gap), (-max_gap, -min_gap)]
        .into_iter()
        .flat_map(move |(min, max)| {
            // A broad declaration can extend beyond both sources' available travel.
            let min = min.max(low1 - high2);
            let max = max.min(high1 - low2);
            let middle = min.midpoint(max);
            [
                (min <= max).then_some(middle),
                (min < middle).then_some(min),
                (middle < max).then_some(max),
            ]
            .into_iter()
            .flatten()
        });
    Some(gaps.filter_map(move |gap| {
        // L1' - L2' = gap. The midpoint minimizes the larger movement;
        // clamping it to the intersection lets the freer source travel farther.
        let low = low1.max(low2 + gap);
        let high = high1.min(high2 + gap);
        if low > high {
            return None;
        }
        let first = l1.midpoint(l2 + gap).clamp(low, high);
        let colors = [
            color_at_lightness(left.declaration.anchor, first),
            color_at_lightness(right.declaration.anchor, (first - gap).clamp(0.0, 1.0)),
        ];
        (left.search_domain().contains(colors[0]) && right.search_domain().contains(colors[1]))
            .then_some([(left_index, colors[0]), (right_index, colors[1])])
    }))
}

pub(super) fn execution_profile_identity(budget: u64) -> [u8; 32] {
    const DOMAIN: &[u8] = b"labcolors.assignment-execution.v17.nominal-visible-boxes.continuous-preferred-point.domain-preserving-neutral.independent-components.unique-zero-prefix.local-prefix-polish.conditional-factors.local-context-seeds.visible-oklab-max-cases.unchanged-authored-source.lex-rgb.independent-authored-context-seeds.reverse-forward-coordinate-tonal256.quarter-budget.full-domain-dfs.bounded-prefix-refinement.endpoints.canonical-case-refinement.full-recheck\0";
    execution_identity_with_budget(DOMAIN, budget)
}

pub(super) fn reference_peer_profile_identity(base: [u8; 32]) -> [u8; 32] {
    const DOMAIN: &[u8] = b"labcolors.reference-peers.v21.wide-tonal-slices.layered-character.correlated-bounds.dependent-tones.conditional-paints.reserved-backdrop-work.movable-backdrop-support.physical-source-start.visible-source-order.dependent-reference-start.authored-range-start.typed-mixed-preferences.tuple-dependent-backdrops.domain-opacity-physical-polarity-ceiling.shared-certified-point-tone-and-source.sorted-operational-transport.immutable-expression-cancellation.observed-component-order.exact-marginal-refinement.joint-domain-bounds.single-assessment-per-region.substitution-equivalent-leaf-variables.measured-incumbent-recovery.independent-finite-transport-minimum\0";
    profile_with_policy(base, DOMAIN)
}

pub(super) fn profile_with_policy(base: [u8; 32], policy: &[u8]) -> [u8; 32] {
    let mut hash = crate::sha256::Hasher::new();
    hash.update(policy);
    hash.update(&base);
    *hash.finalize().as_bytes()
}

pub(super) fn reference_execution_profile_identity(budget: u64) -> [u8; 32] {
    const DOMAIN: &[u8] = b"labcolors.assignment-reference.v15.direct-projection-before-support-search.reserved-backdrop-work.movable-backdrop-support.physical-source-start.authored-range-start.paired-source-tones.independent-depth-and-sibling-directions.nominal-visible-boxes.continuous-preferred-point.source-identity.immutable-visible-reference.upper-monotone-cubic.continuous-explicit-tone.conditional-prior-paints.actual-backdrop-vector.joint-capped-capacity.ordered-use-keys.shared-component-budget.final-visit-fallback.pending-points.source-tie.identity-projected-tonal256.branch-local-depth-priority-bidirectional-repair.hard-cell-preserving-plateaus.quarter-budget.canonical-case-refinement.full-capacity.terminal-exact-proposal-reserve-tonal256\0";
    execution_identity_with_budget(DOMAIN, budget)
}

#[derive(Clone, Copy)]
struct VisibleLabV1 {
    rgb: Srgb8,
    lab: [f64; 3],
}

struct ContextV1<'a> {
    targets: ComputedTargetsV1<'a>,
    constraint_indices: Option<&'a [usize]>,
    physical: Option<&'a CompiledAppearanceConeV1>,
    domains: Vec<AssignmentDomainV1<'a>>,
    preferred: Vec<[f64; 3]>,
    preferred_rgb: Vec<Srgb8>,
    local_cases: LocalCasesV1,
    case_refinement: RefCell<CaseRefinementV1>,
    probe: RefCell<SearchProbe>,
    score_extrema: RefCell<Vec<usize>>,
    identity_memberships: RefCell<Vec<Option<(Srgb8, bool)>>>,
    visible_labs: RefCell<Vec<Option<VisibleLabV1>>>,
    opaque: Vec<bool>,
    target_representatives: Option<Cow<'a, [usize]>>,
    shared_characters: Vec<(usize, ColorIdentityDomainV1)>,
}

#[derive(Default)]
struct LocalCasesV1 {
    order: Vec<usize>,
    representatives: Vec<usize>,
}

/// The admitted observation of one component. Cache support, search and
/// report witnesses derive from the same partition of its physical cases.
pub(super) struct LocalObservationV1<'a, 's> {
    component: &'a ComputedComponentV1,
    scenarios: NonEmptyScenarioSetV1<'s>,
    pub(super) shared_paints: &'s [bool],
    pub(super) retained: Option<&'s [Srgb8]>,
    pub(super) work_limit: u64,
    // One allowance for constructing physical starting proposals across the
    // material choices of this component. RGB search visits remain separate.
    pub(super) proposal_work: Option<&'s mut u64>,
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
            retained: None,
            work_limit: u64::MAX,
            proposal_work: None,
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

// Search probes use a growing subset of canonical local cases. Its maxima
// are lower bounds and its minima are upper bounds on the complete support.
// Only complete assessments may supply incumbent objectives or capacities.
struct CaseRefinementV1 {
    cases: Vec<usize>,
    ranks: Vec<usize>,
    present: Vec<bool>,
    count: usize,
}

impl CaseRefinementV1 {
    fn new(local: &LocalCasesV1, count: usize) -> Result<Self, ()> {
        let mut result = Self {
            cases: Vec::new(),
            ranks: buffer(count, usize::MAX).map_err(|_| ())?,
            present: buffer(count, false).map_err(|_| ())?,
            count: local.order.len(),
        };
        result
            .cases
            .try_reserve_exact(local.order.len())
            .map_err(|_| ())?;
        for (rank, &case) in local.order.iter().enumerate() {
            result.ranks[case] = rank;
        }
        if let Some(&first) = local.order.first() {
            result.add(first);
        }
        if let Some(&last) = local.order.last() {
            result.add(last);
        }
        #[cfg(test)]
        if case_refinement_tests::eager() {
            for &case in &local.order {
                result.add(case);
            }
        }
        Ok(result)
    }

    fn complete(&self) -> bool {
        self.cases.len() == self.count
    }

    fn add(&mut self, case: usize) {
        if self.ranks[case] == usize::MAX || self.present[case] {
            return;
        }
        let rank = self.ranks[case];
        let position = self
            .cases
            .partition_point(|&other| self.ranks[other] < rank);
        self.cases.insert(position, case);
        self.present[case] = true;
    }

    fn first_case(&self, cases: impl Iterator<Item = usize>) -> Option<usize> {
        cases
            .filter(|&case| self.ranks[case] != usize::MAX)
            .min_by_key(|&case| self.ranks[case])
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

impl LocalCasesV1 {
    /// An observed input permutation changes scheduling, but cannot change the
    /// partition into distinct physical rows. Keep the original witnesses.
    fn reorder<E: ProgramConstraintEvaluatorSetV1>(
        &mut self,
        inputs: &[usize],
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let mut rows = Vec::new();
        rows.try_reserve_exact(self.order.len())
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        for &case in &self.order {
            let values = scenarios
                .physical_values(case)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            if inputs.iter().any(|&input| input >= values.len()) {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            }
            rows.push((case, values));
        }
        rows.sort_unstable_by(|left, right| compare_local_rows(inputs, left.1, right.1));
        for (case, row) in self.order.iter_mut().zip(rows) {
            *case = row.0;
        }
        Ok(())
    }
}

pub(super) use reference_search::refresh_reports;

/// What the chosen paints do on the observed backgrounds, for the report.
pub(super) fn reports_of<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    observation: LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    values: &[Srgb8],
) -> Result<
    std::sync::Arc<[crate::program_wire::ProgramReferenceSelectionV1]>,
    ProgramSessionEvaluationError<ProgramEvaluatorError<E>>,
> {
    let scenarios = observation.scenarios;
    let context = ContextV1::for_observation::<E>(selection, observation, None)?;
    reference_search::reports_for_values(&context, runtime, epoch, scenarios, values, |_| Ok(None))
}

impl<'a> ContextV1<'a> {
    /// Предлагает один совместный старт для красок, чья авторская область
    /// относится к физическому источнику. Прозрачное применение с областью
    /// на видимом результате требует учёта фона в обычном поиске.
    fn propose_sources_in_authored_ranges(&self, values: &mut [Srgb8]) -> bool {
        let mut changed = false;
        for (index, (value, target)) in values.iter_mut().zip(self.targets.iter()).enumerate() {
            if !self.represents_target(index)
                || !(target.opaque || target.declaration.source_identity())
            {
                continue;
            }
            if let Some(source) = target
                .effective_intent()
                .and_then(|intent| intent.identity.source_in_authored_range())
                .filter(|&source| self.domains[index].contains(source))
            {
                *value = source;
                changed = true;
            }
        }
        changed
    }

    fn new<E: ProgramConstraintEvaluatorSetV1>(
        selection: &'a ComputedSelectionV1,
        component: Option<&'a ComputedComponentV1>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        material_ports: &[OpacityInputId],
    ) -> Result<Self, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        if let Some(component) = component {
            Self::for_observation::<E>(
                selection,
                LocalObservationV1::prepare::<E>(component, scenarios, material_ports)?,
                None,
            )
        } else {
            Self::with_cases::<E>(
                selection,
                None,
                scenarios,
                None,
                LocalCasesV1::default(),
                &[],
            )
        }
    }

    fn for_observation<E: ProgramConstraintEvaluatorSetV1>(
        selection: &'a ComputedSelectionV1,
        observation: LocalObservationV1<'a, '_>,
        order: Option<&'a identity::ObservedComponentOrder>,
    ) -> Result<Self, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let LocalObservationV1 {
            component,
            scenarios,
            mut cases,
            shared_paints,
            ..
        } = observation;
        if let Some(order) = order {
            if cases.order.len() > 1 && order.inputs.as_slice() != component.inputs.as_ref() {
                cases.reorder::<E>(&order.inputs, scenarios)?;
            }
        }
        Self::with_cases::<E>(
            selection,
            Some(component),
            scenarios,
            order,
            cases,
            shared_paints,
        )
    }

    fn with_cases<E: ProgramConstraintEvaluatorSetV1>(
        selection: &'a ComputedSelectionV1,
        component: Option<&'a ComputedComponentV1>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        order: Option<&'a identity::ObservedComponentOrder>,
        local_cases: LocalCasesV1,
        shared_paints: &[bool],
    ) -> Result<Self, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let mut targets = ComputedTargetsV1::new(selection, component);
        if let Some(order) = order {
            targets.indices = Some(&order.targets);
        }
        let count = targets.len();
        let cells = count
            .checked_mul(scenarios.len().get())
            .ok_or(ProgramSessionEvaluationError::ResourceExhausted)?;
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let joint_point = component
            .is_some_and(|component| component.mode == ProgramSelectionModeV1::JointPointV1);
        let mut preferred = buffer(cells, [0.0; 3]).map_err(allocation)?;
        let mut preferred_rgb = buffer(cells, Srgb8::new([0; 3])).map_err(allocation)?;
        let mut opaque = buffer(count, true).map_err(allocation)?;
        for (index, target) in targets.iter().enumerate() {
            opaque[index] = target.opaque;
        }
        for case in (0..scenarios.len().get())
            .filter(|&case| !joint_point || local_cases.representatives[case] == case)
        {
            let inputs = scenarios
                .physical_values(case)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            for (index, target) in targets.iter().enumerate() {
                #[cfg(test)]
                if joint_point {
                    point_search::tests::refreshed_point_seed(target.id);
                }
                let mut rgb = target.effective_anchor();
                let mut preferred_lab = target.anchor_lab;
                if let Some(intent) = target.effective_intent() {
                    if let (Some(curve), Some(ToneSourceV1::Input(input))) =
                        (&intent.tone, target.tone_input)
                    {
                        let source = if !target.declaration.reference_appearance()
                            && intent.identity.neutral()
                        {
                            Srgb8::new([128; 3])
                        } else {
                            rgb
                        };
                        rgb = curve.preferred_color(source, inputs[input].srgb8());
                        // Gamut compression and RGB8 rounding produce only a
                        // search seed. Tone replaces L, retaining the authored
                        // chromatic preference even outside the source gamut.
                        preferred_lab[0] = curve.preferred_lightness(inputs[input].srgb8());
                    }
                }
                let cell = case * count + index;
                preferred_rgb[cell] = rgb;
                preferred[cell] = preferred_lab;
            }
        }
        if joint_point {
            // The legacy hard observer and public reports address physical
            // cases directly. Reuse each local preference for its duplicate
            // cases without repeating tone, gamut, or Oklab calculations.
            for (case, &representative) in local_cases.representatives.iter().enumerate() {
                if representative == case {
                    continue;
                }
                let start = representative * count;
                preferred.copy_within(start..start + count, case * count);
                preferred_rgb.copy_within(start..start + count, case * count);
            }
        }
        let mut domains = Vec::new();
        domains
            .try_reserve_exact(count)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        for target in targets.iter() {
            domains.push(target.search_domain());
        }
        let case_refinement = RefCell::new(
            CaseRefinementV1::new(&local_cases, scenarios.len().get()).map_err(allocation)?,
        );
        let target_representatives = match (component, order) {
            (Some(component), Some(order)) if component.point_equivalence.is_some() => {
                let mut compiled_to_observed = buffer(count, usize::MAX).map_err(allocation)?;
                for (observed, target) in order.targets.iter().enumerate() {
                    let local = component
                        .targets
                        .binary_search(target)
                        .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                    compiled_to_observed[local] = observed;
                }
                let mut representatives = buffer(count, usize::MAX).map_err(allocation)?;
                for local in 0..count {
                    representatives[compiled_to_observed[local]] =
                        compiled_to_observed[component.point_representative(local)];
                }
                Some(Cow::Owned(representatives))
            }
            (Some(component), _) => component
                .point_equivalence
                .as_ref()
                .map(|equivalence| Cow::Borrowed(equivalence.representatives.as_ref())),
            _ => None,
        };
        let mut shared_characters = Vec::new();
        for (local, target) in targets.iter().enumerate() {
            let global = targets.indices.map_or(local, |indices| indices[local]);
            let exposed = target.shared_paint == SharedPaintExposureV1::Always
                || shared_paints.get(global) == Some(&true);
            let representative = target_representatives
                .as_ref()
                .is_none_or(|reps| reps[local] == local);
            if !exposed || !representative {
                continue;
            }
            if let Some(family) = target.shared_chromatic_family() {
                shared_characters
                    .try_reserve(1)
                    .map_err(|_| allocation(()))?;
                shared_characters.push((local, family));
            }
        }
        let physical_cases = component.map_or(scenarios.len().get(), |_| local_cases.order.len());
        Ok(Self {
            targets,
            constraint_indices: order
                .map(|order| order.constraints.as_slice())
                .or_else(|| component.map(ComputedComponentV1::point_constraints)),
            physical: component.map(|component| &component.physical),
            domains,
            preferred,
            preferred_rgb,
            local_cases,
            case_refinement,
            probe: RefCell::new(SearchProbe::new(physical_cases)),
            score_extrema: RefCell::new(buffer(count, usize::MAX).map_err(allocation)?),
            identity_memberships: RefCell::new(buffer(count, None).map_err(allocation)?),
            visible_labs: RefCell::new(buffer(count, None).map_err(allocation)?),
            opaque,
            target_representatives,
            shared_characters,
        })
    }

    fn target_representative(&self, local: usize) -> usize {
        self.target_representatives
            .as_ref()
            .map_or(local, |representatives| representatives[local])
    }

    fn represents_target(&self, local: usize) -> bool {
        self.target_representative(local) == local
    }

    // Sorting one binary loss per distinct physical paint is equivalent to
    // counting misses. For a region only a disjoint box proves a miss.
    fn shared_character_misses(&self, bounds: impl Fn(usize) -> ([u8; 3], [u8; 3])) -> usize {
        self.shared_characters
            .iter()
            .filter(|(local, family)| {
                let (lo, hi) = bounds(*local);
                !family.may_intersect_rgb_box(lo, hi)
            })
            .count()
    }

    fn shared_point_misses(&self, values: &[Srgb8]) -> usize {
        self.shared_character_misses(|local| {
            let rgb = values[local].bytes();
            (rgb, rgb)
        })
    }

    fn expand_sources(&self, values: &mut [Srgb8]) {
        if let Some(representatives) = &self.target_representatives {
            for (local, &representative) in representatives.iter().enumerate() {
                values[local] = values[representative];
            }
        }
    }

    fn represents_case(&self, case: usize) -> bool {
        self.local_cases.representatives.is_empty()
            || self.local_cases.representatives[case] == case
    }

    fn exact_optimum(&self, values: &[Srgb8], scores: &[f64]) -> bool {
        scores.iter().all(|score| *score == 0.0)
            && (self.opaque.iter().all(|value| *value)
                || self
                    .targets
                    .iter()
                    .zip(values)
                    .all(|(target, &value)| value == target.declaration.anchor))
    }
}

// An unchanged authored source wins only when every visible objective ties.
// The flags follow authored target priority; they add no perceptual metric.
fn compare_tuples(
    context: &ContextV1,
    scores: &[f64],
    values: &[Srgb8],
    other_scores: &[f64],
    other_values: &[Srgb8],
) -> Ordering {
    compare_scores(scores, other_scores)
        .then_with(|| {
            context
                .targets
                .iter()
                .zip(values)
                .map(|(target, &value)| value != target.declaration.anchor)
                .cmp(
                    context
                        .targets
                        .iter()
                        .zip(other_values)
                        .map(|(target, &value)| value != target.declaration.anchor),
                )
        })
        .then_with(|| values.cmp(other_values))
}

struct IntentScoreCollectorV1<'a, 'context> {
    context: &'a ContextV1<'context>,
    values: &'a [Srgb8],
    scores: &'a mut [f64],
    violations: usize,
    has_violation: bool,
    appearance: Option<&'a mut [AppearancePointV1]>,
    violation_case: Option<usize>,
    extrema: RefMut<'a, Vec<usize>>,
    identity_memberships: RefMut<'a, Vec<Option<(Srgb8, bool)>>>,
    visible_labs: RefMut<'a, Vec<Option<VisibleLabV1>>>,
}

#[derive(Clone, Copy)]
struct AppearancePointV1 {
    visible: Srgb8,
    backdrop: Srgb8,
    lab: [f64; 3],
    alpha: f64,
}

impl Default for AppearancePointV1 {
    fn default() -> Self {
        Self {
            visible: Srgb8::new([0; 3]),
            backdrop: Srgb8::new([0; 3]),
            lab: [0.0; 3],
            alpha: 1.0,
        }
    }
}

impl<'a, 'context> IntentScoreCollectorV1<'a, 'context> {
    fn new(context: &'a ContextV1<'context>, values: &'a [Srgb8], scores: &'a mut [f64]) -> Self {
        scores.fill(0.0);
        let mut extrema = context.score_extrema.borrow_mut();
        extrema.fill(usize::MAX);
        Self {
            context,
            values,
            scores,
            violations: 0,
            has_violation: false,
            appearance: None,
            violation_case: None,
            extrema,
            identity_memberships: context.identity_memberships.borrow_mut(),
            visible_labs: context.visible_labs.borrow_mut(),
        }
    }

    fn violations(&self) -> usize {
        // Representatives normalize the heuristic count. Any observed failure
        // remains nonzero; only a complete pass can establish a valid tuple.
        self.violations.max(usize::from(self.has_violation))
    }

    fn refine_cases(&self) {
        let mut refinement = self.context.case_refinement.borrow_mut();
        if let Some(case) = self.violation_case {
            refinement.add(case);
        } else {
            // Each target is a separate lexicographic dimension. A smaller
            // distance on a later target can still supply its essential case.
            for &case in self.extrema.iter().filter(|&&case| case != usize::MAX) {
                refinement.add(case);
            }
        }
    }
}

impl ProgramPhysicalCaseObserverV1 for IntentScoreCollectorV1<'_, '_> {
    fn observe(
        &mut self,
        case: usize,
        evaluation: &AppearanceEvaluationView<'_, '_>,
    ) -> Result<(), ProgramPhysicalCaseObserverErrorV1> {
        #[cfg(test)]
        case_refinement_tests::point_case();
        let context = self.context;
        let count = context.targets.len();
        for (index, target) in context.targets.iter().enumerate() {
            let rgb = if let Some(slot) = target.appearance {
                Srgb8::new(
                    evaluation
                        .occurrence_at(slot)
                        .ok_or(ProgramPhysicalCaseObserverErrorV1::InternalInvariant)?
                        .visible(),
                )
            } else {
                self.values[index]
            };
            let visible = rgb;
            let rgb = target.declaration.operand(self.values[index], visible);
            // The objective operand determines this exact conversion.
            // Other case data and all case accounting still follow below.
            let entry = &mut self.visible_labs[index];
            let point_lab = match *entry {
                Some(previous) if previous.rgb == rgb => previous.lab,
                _ => {
                    #[cfg(test)]
                    case_refinement_tests::visible_lab_conversion();
                    let point_lab = lab(rgb);
                    *entry = Some(VisibleLabV1 {
                        rgb,
                        lab: point_lab,
                    });
                    point_lab
                }
            };
            if let Some(points) = &mut self.appearance {
                let backdrop = if let Some(slot) = target.appearance {
                    Srgb8::new(
                        evaluation
                            .occurrence_at(slot)
                            .ok_or(ProgramPhysicalCaseObserverErrorV1::InternalInvariant)?
                            .certificate()
                            .backdrop_rgb(),
                    )
                } else {
                    rgb
                };
                points[case * count + index] = AppearancePointV1 {
                    visible,
                    backdrop,
                    lab: if visible == rgb {
                        point_lab
                    } else {
                        lab(visible)
                    },
                    alpha: if let Some(slot) = target.appearance {
                        evaluation
                            .occurrence_at(slot)
                            .ok_or(ProgramPhysicalCaseObserverErrorV1::InternalInvariant)?
                            .certificate()
                            .subject_opacity()
                            .value()
                    } else {
                        1.0
                    },
                };
            }
            if !context.represents_target(index) {
                continue;
            }
            let identity_failed = target.effective_intent().is_some_and(|intent| {
                let point = target.identity_point(self.values[index], rgb);
                // This Context fixes the target's identity. Only its actual
                // RGB8 argument can change between cases or complete tuples;
                // source and explicit visible identities share this same key.
                let entry = &mut self.identity_memberships[index];
                let contains = match *entry {
                    Some((previous, contains)) if previous == point => contains,
                    _ => {
                        #[cfg(test)]
                        case_refinement_tests::identity_check();
                        let contains = intent.identity.contains(point);
                        *entry = Some((point, contains));
                        contains
                    }
                };
                !contains
            });
            if identity_failed || !target.admits_displacement(point_lab) {
                self.has_violation = true;
                self.violations += usize::from(context.represents_case(case));
                self.violation_case = context
                    .case_refinement
                    .borrow()
                    .first_case(self.violation_case.into_iter().chain(std::iter::once(case)));
            }
            let score = squared_distance(point_lab, context.preferred[case * count + index]);
            let previous = self.extrema[index];
            if context.represents_case(case)
                && (previous == usize::MAX
                    || score > self.scores[index]
                    || score == self.scores[index]
                        && context.case_refinement.borrow().ranks[case]
                            < context.case_refinement.borrow().ranks[previous])
            {
                self.extrema[index] = case;
            }
            self.scores[index] = self.scores[index].max(score);
        }
        Ok(())
    }
}

fn intent_scores<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
    scores: &mut [f64],
) -> Result<usize, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let mut collector = IntentScoreCollectorV1::new(context, values, scores);
    observe_intents(context, runtime, epoch, scenarios, &mut collector)?;
    Ok(collector.violations())
}

fn observe_intents<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    collector: &mut impl ProgramPhysicalCaseObserverV1,
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let schema = epoch.observation_group.schema.as_slice();
    let mut paints = prepare_candidate_paints(
        &epoch.graph,
        context.physical,
        runtime.bindings,
        schema,
        runtime.workspace,
    )
    .map_err(map_program_execution_binding_error)?;
    for case in 0..scenarios.len().get() {
        let inputs = scenarios
            .physical_values(case)
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        let evaluation = paints.evaluate_physical_case(inputs);
        collector
            .observe(case, &evaluation)
            .map_err(map_physical_case_error)?;
    }
    Ok(())
}

fn assess<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
    scores: &mut [f64],
    arena: &mut ProgramEvaluationArenaV1<E>,
) -> Result<usize, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let mut collector = IntentScoreCollectorV1::new(context, values, scores);
    let failures = assess_observed(
        context,
        runtime,
        epoch,
        scenarios,
        values,
        &mut collector,
        arena,
    )?;
    collector.refine_cases();
    Ok(failures + collector.violations())
}

fn assess_refined<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
    scores: &mut [f64],
    arena: &mut ProgramEvaluationArenaV1<E>,
) -> Result<usize, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    if let Some(failures) = probe_cases(context, runtime, epoch, scenarios, values, scores, arena)?
    {
        return Ok(failures);
    }
    let failures = assess(context, runtime, epoch, scenarios, values, scores, arena)?;
    // A counterexample may have enlarged the probe. Repair comparisons must
    // use its current cells and scores, not the failed complete-pass count.
    if failures != 0 {
        if let Some(failures) =
            probe_cases(context, runtime, epoch, scenarios, values, scores, arena)?
        {
            return Ok(failures);
        }
    }
    Ok(failures)
}

// A successful probe says only that a complete assessment is still needed.
// No partially filled appearance buffer can escape this helper.
fn probe_cases<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
    scores: &mut [f64],
    arena: &mut ProgramEvaluationArenaV1<E>,
) -> Result<Option<usize>, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let refinement = context.case_refinement.borrow();
    if refinement.complete() {
        return Ok(None);
    }
    let mut collector = IntentScoreCollectorV1::new(context, values, scores);
    let failures = assess_observed_cases(
        context,
        runtime,
        epoch,
        scenarios,
        values,
        &mut collector,
        arena,
        Some(&refinement.cases),
    )? + collector.violations();
    Ok((failures != 0).then_some(failures))
}

fn assess_observed<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
    collector: &mut impl ProgramPhysicalCaseObserverV1,
    arena: &mut ProgramEvaluationArenaV1<E>,
) -> Result<usize, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    assess_observed_cases(
        context, runtime, epoch, scenarios, values, collector, arena, None,
    )
}

#[allow(clippy::too_many_arguments)]
fn assess_observed_cases<E: ProgramConstraintEvaluatorSetV1>(
    context: &ContextV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
    collector: &mut impl ProgramPhysicalCaseObserverV1,
    arena: &mut ProgramEvaluationArenaV1<E>,
    cases: Option<&[usize]>,
) -> Result<usize, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    apply_targets::<E>(context.targets, runtime, values)?;
    arena.clear();
    let mut probe = context.probe.borrow_mut();
    let hard_failed = scan_program_candidate_scoped(
        runtime,
        epoch,
        scenarios,
        0,
        ProgramEvaluationPhaseV1::Hard,
        ProgramCandidateCollectionV1 {
            evidence: ProgramConstraintEvidenceCaptureV1::Search(&mut probe),
            outputs: None,
            point_causal: None,
            physical_case: Some(collector),
        },
        cases.map_or_else(
            || {
                context.constraint_indices.map_or(
                    ProgramCandidateScanV1::Full { previous: None },
                    |indices| ProgramCandidateScanV1::Constraints {
                        indices,
                        physical: context.physical,
                    },
                )
            },
            |cases| ProgramCandidateScanV1::Cases {
                indices: context.constraint_indices,
                physical: context.physical,
                cases,
            },
        ),
    )?;
    if cases.is_none() {
        let witness = context.case_refinement.borrow().first_case(
            probe
                .cells
                .iter()
                .filter(|cell| cell.violation)
                .map(|cell| cell.case),
        );
        if let Some(case) = witness {
            context.case_refinement.borrow_mut().add(case);
        }
    }
    let hard_violations = probe
        .cells
        .iter()
        .filter(|cell| context.represents_case(cell.case) && cell.violation)
        .count();
    Ok(context
        .domains
        .iter()
        .zip(values)
        .enumerate()
        .filter(|(index, (domain, value))| {
            context.represents_target(*index) && !domain.contains(**value)
        })
        .count()
        + hard_violations.max(usize::from(hard_failed)))
}

/// Ближайший source по каждому encoded каналу — только начальное приближение.
/// Проверка всей композиции и всех требований всегда следует отдельно.
fn inverse_hint(desired: Srgb8, backdrop: [u8; 3], alpha: f64) -> Srgb8 {
    if alpha == 1.0 {
        return desired;
    }
    if alpha == 0.0 {
        return Srgb8::new([0; 3]);
    }
    Srgb8::new(std::array::from_fn(|index| {
        let goal = desired.bytes()[index];
        let evaluate =
            |source| crate::composition::source_over_channel_srgb8(source, alpha, backdrop[index]);
        let (mut lo, mut hi) = (0_u8, 255_u8);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if evaluate(mid) < goal {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo > 0 && evaluate(lo - 1).abs_diff(goal) <= evaluate(lo).abs_diff(goal) {
            lo - 1
        } else {
            lo
        }
    }))
}

/// Only a target specified on the visible result needs inverse compositing.
fn source_for_preference(
    target: &CompiledComputedTargetV1,
    desired: Srgb8,
    backdrop: [u8; 3],
    alpha: f64,
) -> Srgb8 {
    if target.declaration.measures_source() {
        desired
    } else {
        inverse_hint(desired, backdrop, alpha)
    }
}

fn tonal_hint(
    target: &CompiledComputedTargetV1,
    intent: &EffectiveColorIntentV1<'_>,
    lightness: f64,
    backdrop: [u8; 3],
    alpha: f64,
) -> Srgb8 {
    debug_assert!(!target.declaration.reference_appearance());
    let source = if intent.identity.neutral() {
        Srgb8::new([128; 3])
    } else {
        target.effective_anchor()
    };
    source_for_preference(
        target,
        color_at_lightness(source, lightness),
        backdrop,
        alpha,
    )
}

fn physical_context<E: ProgramConstraintEvaluatorSetV1>(
    target: &CompiledComputedTargetV1,
    physical: Option<&CompiledAppearanceConeV1>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    case: usize,
) -> Result<([u8; 3], f64), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    if target.appearance.is_none() {
        return Ok(([0; 3], 1.0));
    }
    let inputs = scenarios
        .physical_values(case)
        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    let mut paints = prepare_candidate_paints(
        &epoch.graph,
        physical,
        runtime.bindings,
        epoch.observation_group.schema.as_slice(),
        runtime.workspace,
    )
    .map_err(map_program_execution_binding_error)?;
    let evaluation = paints.evaluate_physical_case(inputs);
    let (backdrop, alpha) =
        context_of(target, &evaluation).ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    Ok((backdrop, target.declaration.operand(1.0, alpha)))
}

fn context_of(
    target: &CompiledComputedTargetV1,
    evaluation: &AppearanceEvaluationView<'_, '_>,
) -> Option<([u8; 3], f64)> {
    let Some(slot) = target.appearance else {
        return Some(([0; 3], 1.0));
    };
    let point = evaluation.occurrence_at(slot)?;
    Some((
        point.certificate().backdrop_rgb(),
        point.certificate().subject_opacity().value(),
    ))
}

pub(super) fn recheck_intents<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let context = ContextV1::new::<E>(selection, None, scenarios, &epoch.material_ports)?;
    let mut scores =
        buffer(values.len(), 0.0).map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    if context
        .domains
        .iter()
        .zip(values)
        .any(|(domain, value)| !domain.contains(*value))
        || intent_scores(&context, runtime, epoch, scenarios, values, &mut scores)? != 0
    {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }
    Ok(())
}

// A factor depends on its actual physical operands, not the other variables
// in the component. One entry per factor keeps reuse memory independent of
// the number of visited product regions.
#[derive(Clone, Copy)]
struct BoundMemo<K, V>(Option<(K, V)>);

impl<K: Copy + Eq, V: Copy> BoundMemo<K, V> {
    fn new() -> Self {
        Self(None)
    }

    fn get(&mut self, key: K, compute: impl FnOnce() -> V) -> V {
        if let Some((previous, value)) = self.0 {
            if key == previous {
                return value;
            }
        }
        let value = compute();
        self.0 = Some((key, value));
        value
    }
}

type RgbBox = ([u8; 3], [u8; 3]);
type TargetBoundKey = (usize, RgbBox, RgbBox);

struct BoundsV1 {
    constraint_memo: Vec<BoundMemo<[RegionConstraintPointV1; 2], Result<bool, ()>>>,
    target_memo: Vec<BoundMemo<TargetBoundKey, Option<f64>>>,
    lower: Vec<[u8; 3]>,
    constraints: Vec<RegionConstraintV1>,
    constraint_lower: Vec<Option<RegionConstraintPointV1>>,
    scores: Vec<f64>,
    changes_min: Vec<bool>,
    tuple_min: Vec<Srgb8>,
    evaluations: u64,
    appearance: Option<Vec<[RegionPointV1; 2]>>,
}

// The physical bound evaluator accepts the complete product of current source
// domains. Ordered search represents its fixed prefix as singleton domains.
fn prefix_domain<'a>(
    context: &ContextV1<'a>,
    node: RegionNodeV1<'a>,
    values: &[Srgb8],
    index: usize,
) -> AssignmentDomainV1<'a> {
    if index < node.depth {
        let point = values[index].bytes();
        AssignmentDomainV1::Cube {
            lower: point,
            upper: point,
        }
    } else if index == node.depth {
        node.domain
    } else {
        context.domains[index]
    }
}

impl BoundsV1 {
    fn new(count: usize, constraints: Vec<RegionConstraintV1>) -> Result<Self, ()> {
        Ok(Self {
            constraint_memo: buffer(constraints.len(), BoundMemo::new())?,
            target_memo: buffer(count, BoundMemo::new())?,
            constraint_lower: buffer(constraints.len(), None)?,
            constraints,
            lower: buffer(count, [0; 3])?,
            scores: buffer(count, 0.0)?,
            changes_min: buffer(count, false)?,
            tuple_min: buffer(count, Srgb8::new([0; 3]))?,
            evaluations: 0,
            appearance: None,
        })
    }

    fn may_pass<E: ProgramConstraintEvaluatorSetV1>(
        &mut self,
        context: &ContextV1,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        node: RegionNodeV1,
        values: &[Srgb8],
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        self.may_pass_domains(context, runtime, epoch, scenarios, false, |index| {
            prefix_domain(context, node, values, index)
        })
    }

    fn may_pass_domains<'a, E: ProgramConstraintEvaluatorSetV1>(
        &mut self,
        context: &ContextV1,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        exact_material: bool,
        domain_at: impl Fn(usize) -> AssignmentDomainV1<'a>,
    ) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
        let count = context.targets.len();
        self.scores.fill(0.0);
        for (index, target) in context.targets.iter().enumerate() {
            let domain = domain_at(index);
            self.tuple_min[index] = Srgb8::new(domain.bounds().0);
            self.changes_min[index] = !domain.contains(target.declaration.anchor);
        }
        let refinement = context.case_refinement.borrow();
        for &case in &refinement.cases {
            let inputs = scenarios
                .physical_values(case)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
            for high in [false, true] {
                for (index, target) in context.targets.iter().enumerate() {
                    let (lo, hi) = domain_at(index).bounds();
                    let rgb = Srgb8::new(if high { hi } else { lo });
                    runtime
                        .bindings
                        .overwrite_paint_input_at(
                            target.binding,
                            EncodedPointPaintValueV1::opaque(rgb),
                        )
                        .map_err(map_program_execution_binding_error)?;
                }
                let mut paints = prepare_candidate_paints(
                    &epoch.graph,
                    context.physical,
                    runtime.bindings,
                    epoch.observation_group.schema.as_slice(),
                    runtime.workspace,
                )
                .map_err(map_program_execution_binding_error)?;
                let evaluation = paints.evaluate_physical_case(inputs);
                self.evaluations += 1;
                #[cfg(test)]
                case_refinement_tests::bound_case();
                for (index, constraint) in self.constraints.iter().enumerate() {
                    let point = constraint
                        .point(&evaluation)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    if !high {
                        self.constraint_lower[index] = Some(point);
                    } else {
                        let lower = self.constraint_lower[index]
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        let possible = self.constraint_memo[index]
                            .get([lower, point], || constraint.may_pass(lower, point))
                            .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                        if !possible {
                            return Ok(false);
                        }
                    }
                }
                for (index, target) in context.targets.iter().enumerate() {
                    let (lo, hi) = domain_at(index).bounds();
                    let source = if high { hi } else { lo };
                    let (visible, backdrop) = if let Some(slot) = target.appearance {
                        let point = evaluation
                            .occurrence_at(slot)
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        (point.visible(), point.certificate().backdrop_rgb())
                    } else {
                        (source, source)
                    };
                    if let Some(points) = &mut self.appearance {
                        points[case * count + index][usize::from(high)] =
                            RegionPointV1 { visible, backdrop };
                    }
                    let rgb = target.declaration.operand(source, visible);
                    if !high {
                        self.lower[index] = rgb;
                        continue;
                    }
                    let lower = self.lower[index];
                    let identity_box = if target.declaration.source_identity() {
                        domain_at(index).bounds()
                    } else {
                        (lower, rgb)
                    };
                    let score =
                        self.target_memo[index].get((case, identity_box, (lower, rgb)), || {
                            if target.effective_intent().is_some_and(|intent| {
                                !intent
                                    .identity
                                    .may_intersect_rgb_box(identity_box.0, identity_box.1)
                            }) {
                                return None;
                            }
                            let domain = AssignmentDomainV1::Cube { lower, upper: rgb };
                            let delta = f64::from_bits(target.declaration.max_delta_bits);
                            if exact_material
                                && target.exact_visible_goal()
                                && !domain.contains(target.effective_anchor())
                            {
                                return None;
                            }
                            (domain.lower_score(target.anchor_lab) <= delta * delta).then(|| {
                                domain.lower_score(context.preferred[case * count + index])
                            })
                        });
                    let Some(score) = score else {
                        return Ok(false);
                    };
                    self.scores[index] = self.scores[index].max(score);
                }
            }
        }
        Ok(true)
    }
}

pub(super) fn select_component<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    observation: LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    arena: &mut ProgramEvaluationArenaV1<E>,
) -> Result<SearchResultV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    if observation.component.uses_reference_search(selection) {
        return reference_search::select_component(
            selection,
            observation,
            runtime,
            epoch,
            arena,
            None,
        );
    }
    select_component_inner(selection, observation, runtime, epoch, arena, true)
}

fn select_component_inner<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    observation: LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    arena: &mut ProgramEvaluationArenaV1<E>,
    allow_conditional: bool,
) -> Result<SearchResultV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let budget = selection.budget.min(observation.work_limit);
    let retained = observation.retained;
    let allow_conditional = allow_conditional && observation.component.choices.is_empty();
    let component = observation.component;
    let scenarios = observation.scenarios;
    let targets = ComputedTargetsV1::new(selection, Some(component));
    let count = targets.len();
    let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
    let mut values = buffer(count, Srgb8::new([0; 3])).map_err(allocation)?;
    for (value, target) in values.iter_mut().zip(targets.iter()) {
        *value = target.declaration.anchor;
    }
    let mut evidence = SearchEvidenceV1 {
        completion: CompletionV1::BudgetExhausted,
        numerical_order_unresolved: false,
        visited: 0,
        regions: 0,
        points: 0,
        endpoint_evaluations: 0,
        examined: 0,
        open_regions: 0,
    };
    if budget == 0 {
        return Ok(SearchResultV1 {
            reference_selections: None,
            evidence,
            values: None,
        });
    }
    apply_targets::<E>(targets, runtime, &values)?;
    let context = ContextV1::for_observation::<E>(selection, observation, None)?;
    let seed_case = *context
        .local_cases
        .order
        .first()
        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    let mut scores = buffer(count, 0.0).map_err(allocation)?;
    let mut best_scores = buffer(count, 0.0).map_err(allocation)?;
    let mut best_values = buffer(count, Srgb8::new([0; 3])).map_err(allocation)?;
    let mut current_scores = buffer(count, 0.0).map_err(allocation)?;
    let mut current_values = buffer(count, Srgb8::new([0; 3])).map_err(allocation)?;
    let mut preferred_seed = buffer(count, Srgb8::new([0; 3])).map_err(allocation)?;
    let mut has_best = false;

    // Нулевая visible distance и сохранённые authored sources достигают
    // наименьшего возможного objective при любой прозрачности.
    let authored_failures = assess(
        &context,
        runtime,
        epoch,
        scenarios,
        &values,
        &mut scores,
        arena,
    )?;
    evidence.visited += 1;
    evidence.points += 1;
    evidence.examined += 1;
    current_scores.copy_from_slice(&scores);
    current_values.copy_from_slice(&values);
    if authored_failures == 0 {
        best_scores.copy_from_slice(&scores);
        best_values.copy_from_slice(&values);
        has_best = true;
        if context.exact_optimum(&values, &scores) {
            evidence.completion = CompletionV1::AuthoredExact;
            return Ok(SearchResultV1 {
                reference_selections: None,
                evidence,
                values: Some(values),
            });
        }
    }

    preferred_seed.copy_from_slice(&values);

    // Контекстные опоры строятся внутри Core. Изменение parent учитывается
    // физическим графом перед приготовлением source следующего применения.
    if evidence.visited < budget {
        for (index, target) in targets.iter().enumerate() {
            if target.declaration.intent.is_none() {
                continue;
            }
            apply_targets::<E>(targets, runtime, &values)?;
            let (backdrop, alpha) = physical_context(
                target,
                context.physical,
                runtime,
                epoch,
                scenarios,
                seed_case,
            )?;
            values[index] = source_for_preference(
                target,
                context.preferred_rgb[seed_case * count + index],
                backdrop,
                alpha,
            );
        }
        preferred_seed.copy_from_slice(&values);
        let failures = assess_refined(
            &context,
            runtime,
            epoch,
            scenarios,
            &values,
            &mut scores,
            arena,
        )?;
        evidence.visited += 1;
        evidence.points += 1;
        evidence.examined += 1;
        if failures == 0
            && (!has_best
                || compare_tuples(&context, &scores, &values, &best_scores, &best_values)
                    == Ordering::Less)
        {
            has_best = true;
            best_scores.copy_from_slice(&scores);
            best_values.copy_from_slice(&values);
        }
        if failures == 0 && context.exact_optimum(&values, &scores) {
            evidence.completion = CompletionV1::AuthoredExact;
            return Ok(SearchResultV1 {
                reference_selections: None,
                evidence,
                values: Some(values),
            });
        }
    }

    // Независимые исходные точки не отбрасывают контекстный замысел из-за
    // большего числа временных нарушений. Сначала меняются менее приоритетные
    // применения: надпись может приспособиться к панели, прежде чем панель
    // потеряет желаемый тон ради прежней надписи. Это направление одинаково
    // для каждой исходной точки: её порядковый номер не должен заставлять
    // parent обменивать одно нарушение на другое до приспособления child.
    // Обратный проход остаётся эвристикой поиска, а не семантикой порядка
    // графа или условием приёмки.
    if runtime.goal == ProgramResolutionGoalV1::FirstFrame {
        if !has_best && evidence.visited < budget && targets.propose_retained(retained, &mut values)
        {
            let failures = assess(
                &context,
                runtime,
                epoch,
                scenarios,
                &values,
                &mut scores,
                arena,
            )?;
            evidence.visited += 1;
            evidence.points += 1;
            evidence.examined += 1;
            if failures == 0 {
                has_best = true;
                best_values.copy_from_slice(&values);
            }
        }
        return Ok(SearchResultV1 {
            reference_selections: None,
            evidence,
            values: has_best.then_some(best_values),
        });
    }
    let seed_limit = (budget / COORDINATE_BUDGET_DIVISOR).max(evidence.visited);
    let distinct_origins = preferred_seed
        .iter()
        .zip(targets.iter())
        .any(|(value, target)| *value != target.declaration.anchor);
    let origin_count = if distinct_origins { 2 } else { 1 };
    let origin_budget = (seed_limit - evidence.visited) / origin_count;
    for origin in 0..origin_count {
        let origin_limit = if origin + 1 == origin_count {
            seed_limit
        } else {
            evidence.visited + origin_budget
        };
        if evidence.visited >= origin_limit {
            continue;
        }
        if origin == 0 {
            current_values.copy_from_slice(&preferred_seed);
        } else {
            for (value, target) in current_values.iter_mut().zip(targets.iter()) {
                *value = target.declaration.anchor;
            }
        }
        let mut current_failures = assess_refined(
            &context,
            runtime,
            epoch,
            scenarios,
            &current_values,
            &mut current_scores,
            arena,
        )?;
        evidence.visited += 1;
        evidence.points += 1;
        evidence.examined += 1;
        for pass in 0..2 {
            let mut changed = false;
            for position in 0..count {
                let index = if pass % 2 == 0 {
                    count - 1 - position
                } else {
                    position
                };
                let target = &targets[index];
                let Some(intent) = target.effective_intent() else {
                    continue;
                };
                for &case in &context.local_cases.order {
                    if evidence.visited >= origin_limit {
                        break;
                    }
                    values.copy_from_slice(&current_values);
                    apply_targets::<E>(targets, runtime, &values)?;
                    let (backdrop, alpha) = physical_context(
                        target,
                        context.physical,
                        runtime,
                        epoch,
                        scenarios,
                        case,
                    )?;
                    let mut previous = None;
                    for step in 0..=255_u32 {
                        if evidence.visited >= origin_limit {
                            break;
                        }
                        let candidate =
                            tonal_hint(target, &intent, f64::from(step) / 255.0, backdrop, alpha);
                        if previous == Some(candidate) {
                            continue;
                        }
                        previous = Some(candidate);
                        values.copy_from_slice(&current_values);
                        values[index] = candidate;
                        let case_count = context.case_refinement.borrow().cases.len();
                        let failures = assess_refined(
                            &context,
                            runtime,
                            epoch,
                            scenarios,
                            &values,
                            &mut scores,
                            arena,
                        )?;
                        evidence.visited += 1;
                        evidence.points += 1;
                        evidence.examined += 1;
                        if failures != 0
                            && current_failures != 0
                            && case_count != context.case_refinement.borrow().cases.len()
                        {
                            if evidence.visited >= origin_limit {
                                break;
                            }
                            current_failures = assess_refined(
                                &context,
                                runtime,
                                epoch,
                                scenarios,
                                &current_values,
                                &mut current_scores,
                                arena,
                            )?;
                            evidence.visited += 1;
                            evidence.points += 1;
                            evidence.examined += 1;
                        }
                        if failures < current_failures
                            || failures == current_failures
                                && compare_tuples(
                                    &context,
                                    &scores,
                                    &values,
                                    &current_scores,
                                    &current_values,
                                ) == Ordering::Less
                        {
                            current_failures = failures;
                            current_scores.copy_from_slice(&scores);
                            current_values.copy_from_slice(&values);
                            changed = true;
                        }
                        if failures == 0
                            && (!has_best
                                || compare_tuples(
                                    &context,
                                    &scores,
                                    &values,
                                    &best_scores,
                                    &best_values,
                                ) == Ordering::Less)
                        {
                            has_best = true;
                            best_scores.copy_from_slice(&scores);
                            best_values.copy_from_slice(&values);
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    let mut conditional_evidence = if allow_conditional && has_best {
        conditional::attempt(
            selection,
            component,
            runtime,
            epoch,
            scenarios,
            arena,
            conditional::CandidateV1 {
                context: &context,
                values: &mut best_values,
                scores: &mut best_scores,
                evidence: &mut evidence,
                mode: conditional::ModeV1::PreferredMinimum,
            },
        )?
    } else {
        None
    };
    if let Some(extra) = conditional_evidence {
        if extra.completion != CompletionV1::BudgetExhausted {
            components::merge_evidence(&mut evidence, extra).map_err(allocation)?;
            evidence.completion = CompletionV1::Complete;
            evidence.open_regions = 0;
            return Ok(SearchResultV1 {
                reference_selections: None,
                evidence,
                values: Some(best_values),
            });
        }
    }

    // Полный RGB8/gray domain остаётся доступен после приближений.
    let constraints = region_constraints(epoch, context.constraint_indices).map_err(allocation)?;
    let mut bounds = BoundsV1::new(count, constraints).map_err(allocation)?;
    let stack_limit = context
        .domains
        .iter()
        .try_fold(1_usize, |size, domain| {
            size.checked_add(domain.split_depth() + 1)
        })
        .ok_or(ProgramSessionEvaluationError::ResourceExhausted)?;
    let mut stack = Vec::new();
    stack
        .try_reserve_exact(stack_limit)
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    let reserve = refinement::reserved_work(&context, budget);
    let may_polish = allow_conditional && count > 1 && conditional_evidence.is_none();
    // Reserve one whole-tuple check only once a feasible result exists. If
    // search never finds one, its entire original budget stays available.
    let mut work_budget = budget - u64::from(may_polish && has_best && evidence.visited < budget);
    let mut search_limit = work_budget - if has_best { reserve } else { 0 };
    let mut complete = true;
    if let Some(root) = region_node(
        0,
        context.domains[0],
        search_limit,
        context.preferred[seed_case * count],
        &mut evidence,
    ) {
        stack.push(root);
    } else {
        complete = false;
    }
    values.copy_from_slice(&current_values);
    while let Some(mut node) = stack.pop() {
        let depth = node.depth;
        let volume = node
            .domain
            .cardinality()
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        if node.ordinal.is_none() {
            let possible = bounds.may_pass(&context, runtime, epoch, scenarios, node, &values)?;
            evidence.endpoint_evaluations = bounds.evaluations;
            let worse = has_best
                && match compare_scores(&bounds.scores, &best_scores) {
                    Ordering::Greater => true,
                    Ordering::Equal => {
                        bounds
                            .changes_min
                            .iter()
                            .copied()
                            .cmp(
                                context
                                    .targets
                                    .iter()
                                    .zip(&best_values)
                                    .map(|(target, &value)| value != target.declaration.anchor),
                            )
                            .then_with(|| bounds.tuple_min.cmp(&best_values))
                            != Ordering::Less
                    }
                    Ordering::Less => false,
                };
            if !possible || worse {
                evidence
                    .close_region()
                    .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                continue;
            }
            if volume > 64 {
                let (left, right) = node.domain.split();
                let Some(left) = region_node(
                    depth,
                    left,
                    search_limit,
                    context.preferred[seed_case * count + depth],
                    &mut evidence,
                ) else {
                    complete = false;
                    break;
                };
                let Some(right) = region_node(
                    depth,
                    right,
                    search_limit,
                    context.preferred[seed_case * count + depth],
                    &mut evidence,
                ) else {
                    complete = false;
                    break;
                };
                let (first, second) = if left.lower_score <= right.lower_score {
                    (left, right)
                } else {
                    (right, left)
                };
                evidence
                    .close_region()
                    .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                stack.push(second);
                stack.push(first);
            } else {
                node.ordinal = Some(0);
                stack.push(node);
            }
            continue;
        }
        if evidence.visited >= search_limit {
            complete = false;
            break;
        }
        evidence.visited += 1;
        evidence.points += 1;
        let ordinal = node
            .ordinal
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        if ordinal + 1 < volume {
            stack.push(RegionNodeV1 {
                ordinal: Some(ordinal + 1),
                ..node
            });
        } else {
            evidence
                .close_region()
                .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
        }
        values[depth] = node.domain.value(ordinal);
        if depth + 1 < count {
            let Some(next) = region_node(
                depth + 1,
                context.domains[depth + 1],
                search_limit,
                context.preferred[seed_case * count + depth + 1],
                &mut evidence,
            ) else {
                complete = false;
                break;
            };
            stack.push(next);
            continue;
        }
        evidence.examined += 1;
        if assess_refined(
            &context,
            runtime,
            epoch,
            scenarios,
            &values,
            &mut scores,
            arena,
        )? == 0
            && (!has_best
                || compare_tuples(&context, &scores, &values, &best_scores, &best_values)
                    == Ordering::Less)
        {
            has_best = true;
            work_budget = budget - u64::from(may_polish && evidence.visited < budget);
            search_limit = work_budget - reserve;
            best_scores.copy_from_slice(&scores);
            best_values.copy_from_slice(&values);
        }
    }
    if complete {
        if evidence.open_regions != 0 {
            return Err(ProgramSessionEvaluationError::InternalInvariant);
        }
        evidence.completion = CompletionV1::Complete;
    } else if has_best && reserve != 0 {
        refinement::improve(
            &context,
            runtime,
            epoch,
            scenarios,
            arena,
            refinement::StateV1 {
                best_values: &mut best_values,
                best_scores: &mut best_scores,
                values: &mut values,
                scores: &mut scores,
                current_values: &mut current_values,
                current_scores: &mut current_scores,
                pool: &mut preferred_seed,
                evidence: &mut evidence,
                budget: work_budget,
            },
        )?;
    }
    // If the first feasible point consumes the very last visit, keep it.
    // No conditional move may evade its accounted whole-tuple recheck.
    if !complete && has_best && may_polish && evidence.visited < budget {
        conditional_evidence = conditional::attempt(
            selection,
            component,
            runtime,
            epoch,
            scenarios,
            arena,
            conditional::CandidateV1 {
                context: &context,
                values: &mut best_values,
                scores: &mut best_scores,
                evidence: &mut evidence,
                mode: conditional::ModeV1::LocalPrefix,
            },
        )?;
    }
    if let Some(extra) = conditional_evidence {
        // The full fallback owns completion. Its proof also closes any open
        // conditional regions, while every attempted visit remains accounted.
        let completion = evidence.completion;
        let open_regions = evidence.open_regions;
        components::merge_evidence(&mut evidence, extra).map_err(allocation)?;
        evidence.completion = completion;
        evidence.open_regions = open_regions;
    }
    Ok(SearchResultV1 {
        reference_selections: None,
        evidence,
        values: has_best.then_some(best_values),
    })
}

mod conditional;
mod opaque_contrast;
pub(super) mod point_search;
pub(crate) mod reference_completion;
pub(super) mod reference_search;
mod refinement;
mod tonal_ray;

#[cfg(test)]
mod case_refinement_tests;
