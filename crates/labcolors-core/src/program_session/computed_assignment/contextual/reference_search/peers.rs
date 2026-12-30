//! Authored uses compare each criterion across the whole tuple.
//! A backdrop can depend on another paint in that same tuple.

use super::super::point_search::{FeasibleIncumbentV1, measured, profile_order};
use super::super::reference_completion::{
    PointMeasurementPrecisionV1, PointMeasurementV1, PreparedPointSelectionV1,
};
use super::*;
use crate::certified_numeric::{CertifiedScalarV1, sort_descending_profile};
use crate::color_intent::character::HueChromaReferenceV1;
use crate::composition::source_over_channel_srgb8;

#[derive(Clone, Copy)]
struct Direction {
    physical_shortfall: f64,
    preferred: [f64; 3],
}

struct UseCase {
    directions: [Option<Direction>; 3],
    backdrop: Srgb8,
    alpha: f64,
}

// Monotonic encoded source-over and luminance enclose every physical paint.
// The ratio uses independent numerator/denominator extrema when the backdrop
// varies. A fixed backdrop recovers the exact operational ceiling.
pub(super) fn physical_ceilings(
    domain: AssignmentDomainV1,
    alpha: f64,
    backdrops: [Srgb8; 2],
) -> [f64; 3] {
    // At zero opacity the subject and backdrop are the same physical paint.
    if alpha == 0.0 {
        return [1.0; 3];
    }
    let (low, high) = domain.bounds();
    let visible_y = |source: [u8; 3], backdrop: Srgb8| {
        luminance(Srgb8::new(std::array::from_fn(|i| {
            source_over_channel_srgb8(source[i], alpha, backdrop.bytes()[i])
        })))
    };
    [
        (luminance(backdrops[1]) + 0.05) / (visible_y(low, backdrops[0]) + 0.05),
        1.0,
        (visible_y(high, backdrops[1]) + 0.05) / (luminance(backdrops[0]) + 0.05),
    ]
}

impl UseCase {
    fn new(backdrop: Srgb8, alpha: f64) -> Self {
        Self {
            directions: [None; 3],
            backdrop,
            alpha,
        }
    }

    fn direction_at(
        &mut self,
        domain: AssignmentDomainV1,
        model: ReferenceTransportV1,
        index: usize,
    ) -> Direction {
        let backdrop = self.backdrop;
        let alpha = self.alpha;
        *self.directions[index].get_or_insert_with(|| {
            let ceiling = physical_ceilings(domain, alpha, [backdrop; 2])[index];
            Direction {
                physical_shortfall: 1.0 - (ceiling / model.reference_contrast()).min(1.0),
                preferred: model.lab_for(backdrop, from_sign(index as i8 - 1)),
            }
        })
    }

    fn transport_loss(
        &mut self,
        domain: AssignmentDomainV1,
        model: ReferenceTransportV1,
        point: AppearancePointV1,
    ) -> [f64; 2] {
        if self.backdrop != point.backdrop || self.alpha != point.alpha {
            *self = Self::new(point.backdrop, point.alpha);
        }
        let sign = if model.reference_contrast() == 1.0 {
            0
        } else {
            sign(polarity(point.visible, point.backdrop))
        };
        let direction = self.direction_at(domain, model, (sign + 1) as usize);
        [
            direction.physical_shortfall,
            squared_distance(point.lab, direction.preferred),
        ]
    }

    fn lower_bounds(
        &mut self,
        context: &ContextV1<'_>,
        model: ReferenceTransportV1,
        target: usize,
        [lower, upper]: [RegionPointV1; 2],
    ) -> [f64; 3] {
        let (lab_lo, lab_hi) = if context.targets.len() == 1 {
            crate::spaces::oklab::correlated_bounds(lower.visible, upper.visible)
        } else {
            crate::spaces::oklab::srgb8_box_oklab_bounds(lower.visible, upper.visible)
        };
        let backdrops = [Srgb8::new(lower.backdrop), Srgb8::new(upper.backdrop)];
        let fixed = backdrops[0] == backdrops[1];
        if fixed && self.backdrop != backdrops[0] {
            *self = Self::new(backdrops[0], self.alpha);
        }
        let background = backdrops.map(luminance);
        let visible = [Srgb8::new(lower.visible), Srgb8::new(upper.visible)].map(luminance);
        let domain = context.domains[target];
        let ceilings = (!fixed).then(|| physical_ceilings(domain, self.alpha, backdrops));
        let reference = model.reference_lab();
        let mut shortfall = 1.0_f64;
        let mut distance = f64::INFINITY;
        for index in 0..3 {
            let direction = index as i8 - 1;
            let possible = if model.reference_contrast() == 1.0 || self.alpha == 0.0 {
                direction == 0
            } else {
                match direction {
                    -1 => visible[0] < background[1],
                    1 => visible[1] > background[0],
                    _ => visible[0] <= background[1] && background[0] <= visible[1],
                }
            };
            if !possible {
                continue;
            }
            let (branch_shortfall, target_l) = if let Some(ceilings) = ceilings {
                (
                    1.0 - (ceilings[index] / model.reference_contrast()).min(1.0),
                    model.virtual_lightness_bounds(background, from_sign(direction)),
                )
            } else {
                let branch = self.direction_at(domain, model, index);
                (branch.physical_shortfall, [branch.preferred[0]; 2])
            };
            let dl = interval_distance([lab_lo[0], lab_hi[0]], target_l);
            let da = interval_distance([lab_lo[1], lab_hi[1]], [reference[1]; 2]);
            let db = interval_distance([lab_lo[2], lab_hi[2]], [reference[2]; 2]);
            shortfall = shortfall.min(branch_shortfall);
            distance = distance.min((dl * dl + da * da) + db * db);
        }
        [0.0, shortfall, distance]
    }
}

#[derive(Clone, Copy)]
enum Preference {
    Point,
    Tone,
    BackdropTone,
    Transport {
        model: ReferenceTransportV1,
        case_start: usize,
    },
}

impl Preference {
    fn lower_loss(
        self,
        cases: &mut [UseCase],
        context: &ContextV1<'_>,
        target: usize,
        case: usize,
        row: usize,
        points: [RegionPointV1; 2],
    ) -> [f64; 3] {
        match self {
            // The region's continuous physical backdrop determines this term.
            // lower_profile installs its measured bound after assess_profile.
            Self::BackdropTone => [0.0; 3],
            Self::Transport { model, case_start } => {
                cases[case_start + row].lower_bounds(context, model, target, points)
            }
            Self::Point | Self::Tone => {
                let preferred = context.preferred[case * context.targets.len() + target];
                let [lower, upper] = points;
                let (lo, hi) =
                    crate::spaces::oklab::srgb8_box_oklab_bounds(lower.visible, upper.visible);
                let distance = point_box_distance(preferred, lo, hi);
                match self {
                    Self::Point => [0.0, 0.0, distance],
                    Self::Tone => [distance, 0.0, 0.0],
                    _ => unreachable!("point preference"),
                }
            }
        }
    }
}

type EvaluationError<E> = ProgramSessionEvaluationError<ProgramEvaluatorError<E>>;
type SourceBounds = ([u8; 3], [u8; 3]);

fn zero() -> CertifiedScalarV1 {
    CertifiedScalarV1::exact(0.0).expect("zero is finite")
}

struct ContinuousProfiles<'a, 'p, 'program, 'scratch, E: ProgramConstraintEvaluatorSetV1> {
    component: &'a ComputedComponentV1,
    prepared: &'p mut PreparedPointSelectionV1<'program, 'scratch, E>,
    compiled_to_observed: Vec<usize>,
    observed_to_compiled: Vec<usize>,
    screened: MeasuredDomains,
    refined: MeasuredDomains,
}

// Sibling boxes usually change a single paint. Keep the last successful
// measurement per precision so resolving a tie doesn't evict the screen.
#[derive(Default)]
struct MeasuredDomains {
    point: Vec<CertifiedScalarV1>,
    source: Vec<CertifiedScalarV1>,
    last: Vec<SourceBounds>,
    valid: bool,
    changed: Vec<bool>,
    dirty: Vec<bool>,
    cone: Option<CompiledAppearanceConeV1>,
}

impl<E: ProgramConstraintEvaluatorSetV1> ContinuousProfiles<'_, '_, '_, '_, E> {
    fn measure(
        &mut self,
        context: &ContextV1<'_>,
        domain_at: impl Fn(usize) -> SourceBounds,
        profile: &mut [CertifiedScalarV1],
        precision: PointMeasurementPrecisionV1,
    ) -> Result<bool, EvaluationError<E>> {
        let count = context.targets.len();
        // Bounds can describe a tuple or a region. Cases, bindings and the
        // component stay fixed for this search. A failed pass may have written
        // only part of the profile, so invalidate it before measuring.
        let cache = match precision {
            PointMeasurementPrecisionV1::Screened => &mut self.screened,
            PointMeasurementPrecisionV1::Refined => &mut self.refined,
        };
        if cache.last.is_empty() {
            let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
            cache.last = buffer(count, ([0; 3], [0; 3])).map_err(allocation)?;
            cache.changed = buffer(count, false).map_err(allocation)?;
            cache.dirty =
                buffer(self.component.point_variable_count(), false).map_err(allocation)?;
        }
        let incremental = std::mem::take(&mut cache.valid);
        let mut rebuild = false;
        for (local, old) in cache.last.iter_mut().enumerate() {
            let next = domain_at(self.compiled_to_observed[local]);
            let changed = incremental && *old != next;
            rebuild |= cache.changed[local] != changed;
            cache.changed[local] = changed;
            *old = next;
        }
        if rebuild {
            cache.cone = self
                .prepared
                .changed_terms(self.component, &cache.changed, &mut cache.dirty)
                .map_err(map_program_execution_binding_error)?;
        }
        let measured = incremental && !cache.changed.contains(&true)
            || measured::<E>(self.prepared.measure_point_domains(
                self.component,
                |local| {
                    let (lo, hi) = cache.last[local];
                    (lo.map(f64::from), hi.map(f64::from))
                },
                &context.local_cases.order,
                &mut cache.point,
                &mut cache.source,
                PointMeasurementV1::Profile(precision),
                incremental.then_some(super::super::reference_completion::PointDelta {
                    sources: &cache.changed,
                    terms: &cache.dirty,
                    physical: cache.cone.as_ref(),
                }),
            ))?;
        if measured {
            cache.valid = true;
            for variable in 0..self.component.point_variable_count() {
                let local = self.component.point_variable(variable);
                let target = self.compiled_to_observed[local];
                match context.targets[target].preferred_intent() {
                    CompiledPreferredIntentV1::Point { .. }
                        if context.targets[target].has_explicit_tone() =>
                    {
                        profile[target] = cache.point[variable];
                    }
                    CompiledPreferredIntentV1::Point { .. } => {
                        profile[2 * count + target] = cache.point[variable];
                    }
                    CompiledPreferredIntentV1::ImplicitReference => {}
                }
                profile[3 * count + target] = cache.source[variable];
            }
        }
        Ok(measured)
    }

    fn same_expression(&self, observed: usize, equal: impl Fn(usize) -> bool) -> bool {
        self.prepared.same_preference_expression(
            self.component,
            self.observed_to_compiled[observed],
            |local| equal(self.compiled_to_observed[local]),
        )
    }
}

type CasePreferenceBounds = BoundMemo<(usize, [RegionPointV1; 2]), [f64; 3]>;

pub(super) struct PeerProfiles<'a, 'p, 'program, 'scratch, E: ProgramConstraintEvaluatorSetV1> {
    continuous: ContinuousProfiles<'a, 'p, 'program, 'scratch, E>,
    preferences: Vec<(usize, Preference)>,
    has_dependent_tones: bool,
    backdrop_tones: Vec<usize>,
    characters: Vec<(usize, HueChromaReferenceV1)>,
    clean: Vec<(usize, f64)>,
    clean_misses: usize,
    best_clean_misses: usize,
    cases: Vec<UseCase>,
    character_memo: Vec<BoundMemo<RgbBox, f64>>,
    source_memo: Vec<BoundMemo<RgbBox, f64>>,
    preference_memo: Vec<CasePreferenceBounds>,
    // Machine lower scores rank traversal children only.
    current: Vec<f64>,
    candidate: Vec<CertifiedScalarV1>,
    best: Vec<CertifiedScalarV1>,
    best_values: Vec<Srgb8>,
    left: Vec<CertifiedScalarV1>,
    right: Vec<CertifiedScalarV1>,
    sort: Vec<CertifiedScalarV1>,
    incumbent: FeasibleIncumbentV1,
    authored_exact: bool,
}

impl<'a, 'p, 'program, 'scratch, E: ProgramConstraintEvaluatorSetV1>
    PeerProfiles<'a, 'p, 'program, 'scratch, E>
{
    pub(super) fn new(
        context: &ContextV1<'_>,
        component: &'a ComputedComponentV1,
        prepared: &'p mut PreparedPointSelectionV1<'program, 'scratch, E>,
    ) -> Result<Self, EvaluationError<E>> {
        let allocation = |_| ProgramSessionEvaluationError::ResourceExhausted;
        let count = context.targets.len();
        let mut characters = Vec::new();
        let mut clean = Vec::new();
        let mut preferences = Vec::new();
        preferences
            .try_reserve_exact(count)
            .map_err(|_| allocation(()))?;
        let mut case_slots = 0_usize;
        let mut backdrop_tones = Vec::new();
        for (index, target) in context.targets.iter().enumerate() {
            if !context.represents_target(index) {
                continue;
            }
            if let Some(character) = &target.character {
                pushed(&mut characters, (index, character.reference)).map_err(allocation)?;
            }
            if let Some(bits) = target.declaration.clean_radius {
                let radius = f64::from_bits(bits.get());
                pushed(&mut clean, (index, radius * radius)).map_err(allocation)?;
            }
            let preference = match target.preferred_intent() {
                CompiledPreferredIntentV1::Point { tone: None, .. }
                    if !target.has_explicit_tone() =>
                {
                    Preference::Point
                }
                CompiledPreferredIntentV1::Point {
                    tone: Some((_, ToneSourceV1::Backdrop)),
                    ..
                } => {
                    pushed(&mut backdrop_tones, index).map_err(allocation)?;
                    Preference::BackdropTone
                }
                CompiledPreferredIntentV1::Point { .. } => Preference::Tone,
                CompiledPreferredIntentV1::ImplicitReference => {
                    let case_start = case_slots;
                    case_slots = case_slots
                        .checked_add(context.local_cases.order.len())
                        .ok_or_else(|| allocation(()))?;
                    let backdrop = target
                        .reference_backdrop
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    Preference::Transport {
                        model: ReferenceTransportV1::new(target.effective_anchor(), backdrop),
                        case_start,
                    }
                }
            };
            preferences.push((index, preference));
        }
        let length = count
            .checked_mul(4 + usize::from(!characters.is_empty()))
            .ok_or_else(|| allocation(()))?;
        let mut cases = Vec::new();
        cases
            .try_reserve_exact(case_slots)
            .map_err(|_| allocation(()))?;
        let mut compiled_to_observed = buffer(count, usize::MAX).map_err(allocation)?;
        let mut observed_to_compiled = buffer(count, usize::MAX).map_err(allocation)?;
        let observed = context
            .targets
            .indices
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        for (index, &target) in observed.iter().enumerate() {
            let local = component
                .targets
                .binary_search(&target)
                .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
            compiled_to_observed[local] = index;
            observed_to_compiled[index] = local;
        }
        prepared.refresh_point_component(component, &context.local_cases.order)
            .map_err(|error| match error {
                super::super::reference_completion::ReferenceCompletionErrorV1::ResourceExhausted => ProgramSessionEvaluationError::ResourceExhausted,
                _ => ProgramSessionEvaluationError::InternalInvariant,
            })?;
        Ok(Self {
            continuous: ContinuousProfiles {
                component,
                prepared,
                compiled_to_observed,
                observed_to_compiled,
                screened: MeasuredDomains::default(),
                refined: MeasuredDomains::default(),
            },
            preferences,
            has_dependent_tones: context.targets.iter().any(|target| target.dependent_tone),
            backdrop_tones,
            characters,
            clean,
            clean_misses: 0,
            best_clean_misses: 0,
            cases,
            character_memo: buffer(count, BoundMemo::new()).map_err(allocation)?,
            source_memo: buffer(count, BoundMemo::new()).map_err(allocation)?,
            preference_memo: buffer(count, BoundMemo::new()).map_err(allocation)?,
            current: buffer(length, 0.0).map_err(allocation)?,
            candidate: buffer(length, zero()).map_err(allocation)?,
            best: buffer(length, zero()).map_err(allocation)?,
            best_values: buffer(count, Srgb8::new([0; 3])).map_err(allocation)?,
            left: buffer(count, zero()).map_err(allocation)?,
            right: buffer(count, zero()).map_err(allocation)?,
            sort: buffer(count, zero()).map_err(allocation)?,
            incumbent: FeasibleIncumbentV1::default(),
            authored_exact: false,
        })
    }

    // A feasible tint can still be a poor transfer of the original contrast.
    // Compare both sides of the backdrop before committing the first frame.
    pub(super) fn character_start(
        &mut self,
        context: &ContextV1<'_>,
        local: usize,
        backdrop: Srgb8,
        work: &mut u64,
        mut accepts: impl FnMut(Srgb8) -> bool,
    ) -> Option<Srgb8> {
        let &(_, Preference::Transport { model, .. }) =
            self.preferences.iter().find(|(index, _)| *index == local)?
        else {
            return None;
        };
        let target = &context.targets[local];
        if !target.opaque || context.local_cases.order.len() != 1 {
            return None;
        }
        let reference = target.character.as_ref()?.reference;
        let mut case = UseCase::new(backdrop, 1.0);
        let domain = context.domains[local];
        let anchor = target.character_source();
        let mut best = None;
        let mut score = [f64::INFINITY; 3];
        // A tone that clips against a gamut edge can lose the whole comparison
        // before its neighbours get a chance. Refine each polarity separately.
        for direction in [-1, 1] {
            let aim = model.lab_for(backdrop, from_sign(direction))[0].clamp(0.0, 1.0);
            let pivot = (aim * 255.0).round() as u8;
            let mut branch = None;
            let mut key = [f64::INFINITY; 3];
            let mut offer = |source, key: &mut [f64; 3], branch: &mut Option<Srgb8>| {
                if sign(polarity(source, backdrop)) != direction {
                    return;
                }
                let lab = lab(source);
                let loss = reference.loss(source, lab);
                if loss > key[0] || !accepts(source) {
                    return;
                }
                let point = AppearancePointV1 {
                    visible: source,
                    backdrop,
                    alpha: 1.0,
                    lab,
                };
                let [shortfall, distance] = case.transport_loss(domain, model, point);
                let candidate = [loss, shortfall, distance];
                if candidate < *key {
                    *key = candidate;
                    *branch = Some(source);
                }
            };
            for distance in 0..=u8::MAX {
                for step in tonal_ray::steps_at_distance(pivot, distance) {
                    *work = work.checked_sub(1)?;
                    offer(
                        tonal_ray::tone_source(anchor, domain, step),
                        &mut key,
                        &mut branch,
                    );
                }
                if key[0] == 0.0 {
                    break;
                }
            }
            if branch.is_none() {
                continue;
            }
            for bit in (0..6).rev() {
                loop {
                    let center = branch?;
                    for source in neighbors(center, 1 << bit) {
                        *work = work.checked_sub(1)?;
                        offer(source, &mut key, &mut branch);
                    }
                    if branch == Some(center) {
                        break;
                    }
                }
            }
            if key < score {
                score = key;
                best = branch;
            }
        }
        best
    }

    pub(super) fn authored_exact(&self) -> bool {
        self.authored_exact
    }

    pub(super) fn unresolved(&self) -> bool {
        self.incumbent.unresolved()
    }

    /// No earlier explicit-tone term can compensate for a positive character
    /// loss. A measured feasible zero-character tuple therefore excludes every
    /// source with positive loss from the set of possible improvements.
    pub(super) fn zero_character_prefix(&self, context: &ContextV1<'_>) -> bool {
        self.incumbent.precision().is_some()
            && self.best_clean_misses == 0
            && !self.characters.is_empty()
            && self
                .preferences
                .iter()
                .all(|&(i, _)| !context.targets[i].has_explicit_tone())
            && self.characters.iter().all(|&(i, reference)| {
                let source = self.best_values[i];
                reference.loss(source, lab(source)) == 0.0
            })
    }

    /// A feasible composition already realizes the ordinary paints. Only one
    /// local tone remains. Use this to schedule refinement, not to claim an
    /// exact minimum: another polarity may tie the current reference loss.
    pub(super) fn remaining_tone(&self, context: &ContextV1<'_>) -> Option<usize> {
        if !self.has_dependent_tones
            || self.incumbent.precision().is_none()
            || self.best_clean_misses != 0
            || context.shared_point_misses(&self.best_values) != 0
        {
            return None;
        }
        let mut tone = None;
        let count = context.targets.len();
        for &(i, _) in &self.preferences {
            if context.targets[i].dependent_tone {
                if tone.replace(i).is_some() {
                    return None;
                }
            } else if self.best[i..]
                .iter()
                .step_by(count)
                .enumerate()
                .any(|(tier, loss)| tier != 3 && !loss.proves_equal(zero()))
            {
                return None;
            }
        }
        tone
    }

    pub(super) fn prepare(&mut self, context: &ContextV1<'_>, points: &[AppearancePointV1]) {
        let count = context.targets.len();
        let local_cases = &context.local_cases.order;
        if self.cases.is_empty() {
            for &(target, preference) in &self.preferences {
                if let Preference::Transport { case_start, .. } = preference {
                    debug_assert_eq!(case_start, self.cases.len());
                    for &case in local_cases {
                        self.cases.push(UseCase::new(
                            points[case * count + target].backdrop,
                            points[case * count + target].alpha,
                        ));
                    }
                }
            }
        }
    }

    pub(super) fn consider(
        &mut self,
        context: &ContextV1<'_>,
        points: &[AppearancePointV1],
        values: &[Srgb8],
    ) -> Result<bool, EvaluationError<E>> {
        let count = values.len();
        let local_cases = &context.local_cases.order;
        self.prepare(context, points);
        self.candidate.fill(zero());
        // A bonus, not a veto. The radius limits how far the physical paint
        // may move to earn it; judge the resulting composite in every case.
        self.clean_misses = self
            .clean
            .iter()
            .filter(|&&(i, radius)| {
                squared_distance(lab(values[i]), context.targets[i].source_anchor_lab) > radius
                    || local_cases.iter().any(|&case| {
                        let visible = points[case * count + i].visible;
                        matches!(
                            crate::clean_set::ExactNominalSrgb8CleanSetV2.classify(visible),
                            crate::clean_set::ExactNominalSrgb8CleanSetDecisionV1::Rejected(_)
                        )
                    })
            })
            .count();
        let mut authored_transport_minimum = self.clean_misses == 0;
        for &(target, reference) in &self.characters {
            let source = values[target];
            let character = reference.loss(source, lab(source));
            self.candidate[4 * count + target] = CertifiedScalarV1::exact(character)
                .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
            authored_transport_minimum &= character == 0.0;
        }
        for &(target, preference) in &self.preferences {
            let Preference::Transport { model, case_start } = preference else {
                continue;
            };
            for (prepared, &case) in self.cases[case_start..].iter_mut().zip(local_cases) {
                let point = points[case * count + target];
                let [shortfall, distance] =
                    prepared.transport_loss(context.domains[target], model, point);
                for (index, loss) in [(count + target, shortfall), (2 * count + target, distance)] {
                    // Reference transport is an explicitly operational RGB8
                    // objective. Lift its binary64 value exactly, never a
                    // rounded proxy for a continuous Point or Tone expression.
                    self.candidate[index] = self.candidate[index]
                        .max(
                            CertifiedScalarV1::exact(loss)
                                .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?,
                        )
                        .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                    authored_transport_minimum &= loss == 0.0;
                }
            }
        }
        let domain_at = |index: usize| {
            let rgb = values[index].bytes();
            (rgb, rgb)
        };
        let (measured, precision, order) = self.assess_profile(context, &domain_at)?;
        let improved = self.incumbent.consider(
            measured,
            precision,
            order,
            values.cmp(self.best_values.as_slice()),
        );
        if improved {
            std::mem::swap(&mut self.best, &mut self.candidate);
            self.best_values.copy_from_slice(values);
            self.best_clean_misses = self.clean_misses;
            self.authored_exact = false;
            if authored_transport_minimum
                && context.shared_point_misses(values) == 0
                && values
                    .iter()
                    .zip(context.targets.iter())
                    .all(|(&value, target)| value == target.declaration.anchor)
            {
                self.authored_exact = match self
                    .continuous
                    .prepared
                    .authored_continuous_terms_minimal(self.continuous.component, local_cases)
                {
                    Ok(proven) => proven,
                    Err(error) => {
                        super::super::point_search::measured::<E>(Err(error))?;
                        false
                    }
                };
            }
        }
        Ok(improved)
    }

    fn compare_profile(
        &mut self,
        context: &ContextV1<'_>,
        domain_at: &dyn Fn(usize) -> SourceBounds,
        include_source: bool,
    ) -> Option<Ordering> {
        let count = context.targets.len();
        let equal = |index: usize| {
            let (lo, hi) = domain_at(index);
            lo == hi && lo == self.best_values[index].bytes()
        };
        let visible_tiers: &[usize] = if self.characters.is_empty() {
            &[0, 1, 2]
        } else {
            &[0, 4, 1, 2]
        };
        // Keep the original competition between paints. A local curve fits
        // their result, including when bounding a whole region of candidates.
        let deferred = if self.has_dependent_tones {
            &visible_tiers[..visible_tiers.len() - 2]
        } else {
            &[]
        };
        for (dependent, tier) in visible_tiers
            .iter()
            .map(|&tier| (false, tier))
            .chain(deferred.iter().map(|&tier| (true, tier)))
            .chain(include_source.then_some((false, 3)))
        {
            if !dependent && (tier == 4 || tier == 1 && self.characters.is_empty()) {
                let order = self.clean_misses.cmp(&self.best_clean_misses);
                if order != Ordering::Equal {
                    return Some(order);
                }
            }
            if tier == 1 && !context.shared_characters.is_empty() {
                let order = context
                    .shared_character_misses(domain_at)
                    .cmp(&context.shared_point_misses(&self.best_values));
                if order != Ordering::Equal {
                    return Some(order);
                }
            }
            let mut used = 0;
            for &(target, _) in &self.preferences {
                if tier != 3 && context.targets[target].dependent_tone != dependent {
                    continue;
                }
                let same = if tier >= 3 {
                    equal(target)
                } else {
                    self.continuous.same_expression(target, equal)
                };
                if same {
                    continue;
                }
                let index = tier * count + target;
                self.left[used] = self.candidate[index];
                self.right[used] = self.best[index];
                used += 1;
            }
            let left = &mut self.left[..used];
            let right = &mut self.right[..used];
            sort_descending_profile(left, &mut self.sort).ok()?;
            sort_descending_profile(right, &mut self.sort).ok()?;
            match profile_order(left, right)? {
                Ordering::Equal => {}
                order => return Some(order),
            }
        }
        Some(Ordering::Equal)
    }

    fn assess_profile(
        &mut self,
        context: &ContextV1<'_>,
        domain_at: &dyn Fn(usize) -> SourceBounds,
    ) -> Result<(bool, PointMeasurementPrecisionV1, Option<Ordering>), EvaluationError<E>> {
        let mut precision = PointMeasurementPrecisionV1::Screened;
        let mut measured =
            self.continuous
                .measure(context, domain_at, &mut self.candidate, precision)?;
        if !measured {
            precision = PointMeasurementPrecisionV1::Refined;
            measured =
                self.continuous
                    .measure(context, domain_at, &mut self.candidate, precision)?;
        }
        if self.incumbent.precision().is_none() || !measured {
            return Ok((measured, precision, None));
        }
        let mut order = self.compare_profile(context, domain_at, true);
        if order.is_none() {
            if self.incumbent.precision() == Some(PointMeasurementPrecisionV1::Screened) {
                let values = &self.best_values;
                if self.continuous.measure(
                    context,
                    |index| {
                        let rgb = values[index].bytes();
                        (rgb, rgb)
                    },
                    &mut self.best,
                    PointMeasurementPrecisionV1::Refined,
                )? {
                    self.incumbent.refined();
                }
            }
            if precision == PointMeasurementPrecisionV1::Screened
                && self.continuous.measure(
                    context,
                    domain_at,
                    &mut self.candidate,
                    PointMeasurementPrecisionV1::Refined,
                )?
            {
                precision = PointMeasurementPrecisionV1::Refined;
            }
            order = self.compare_profile(context, domain_at, true);
        }
        Ok((measured, precision, order))
    }

    pub(super) fn lower_profile<'d>(
        &mut self,
        context: &ContextV1<'_>,
        points: &[[RegionPointV1; 2]],
        domain_at: impl Fn(usize) -> AssignmentDomainV1<'d>,
    ) -> Result<bool, EvaluationError<E>> {
        let count = context.targets.len();
        let refinement = context.case_refinement.borrow();
        // A whole region can miss the bonus only if no source lies in the
        // edit budget or at least one rendered case cannot reach the zone.
        self.clean_misses = self
            .clean
            .iter()
            .filter(|&&(target, radius)| {
                domain_at(target).lower_score(context.targets[target].source_anchor_lab) > radius
                    || refinement.cases.iter().any(|&case| {
                        let [lo, hi] = points[case * count + target];
                        !crate::clean_set::ExactNominalSrgb8CleanSetV2
                            .intersects_box(lo.visible, hi.visible)
                    })
            })
            .count();
        self.current.fill(0.0);
        self.candidate.fill(zero());
        let (explicit, remainder) = self.current.split_at_mut(count);
        let (character, remainder) =
            remainder.split_at_mut(if self.characters.is_empty() { 0 } else { count });
        let (shortfalls, distances) = remainder.split_at_mut(count);
        let (visible, source) = distances.split_at_mut(count);
        for &(target, reference) in &self.characters {
            let (low, high) = domain_at(target).bounds();
            let loss = self.character_memo[target].get((low, high), || {
                if count == 1 {
                    reference.lower_bound_with(low, high, crate::spaces::oklab::correlated_bounds)
                } else {
                    reference.lower_bound(low, high)
                }
            });
            character[target] = loss;
            self.candidate[4 * count + target] = CertifiedScalarV1::exact(loss)
                .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
        }
        for &case in &refinement.cases {
            let row = refinement.ranks[case];
            for &(target, preference) in &self.preferences {
                let mut point = points[case * count + target];
                if context.targets[target].declaration.measures_source() {
                    let (low, high) = domain_at(target).bounds();
                    point[0].visible = low;
                    point[1].visible = high;
                }
                let [tone, shortfall, distance] = self.preference_memo[target]
                    .get((case, point), || {
                        preference.lower_loss(&mut self.cases, context, target, case, row, point)
                    });
                explicit[target] = explicit[target].max(tone);
                shortfalls[target] = shortfalls[target].max(shortfall);
                visible[target] = visible[target].max(distance);
                if matches!(preference, Preference::Transport { .. }) {
                    for (index, loss) in
                        [(count + target, shortfall), (2 * count + target, distance)]
                    {
                        // The machine-domain bound follows monotonic source-over,
                        // luminance and the operational Oklab box evaluator. A
                        // sampled-case maximum remains a lower bound. If a
                        // bound is unavailable, zero is the nonnegative floor.
                        if let Ok(loss) = CertifiedScalarV1::exact(loss) {
                            self.candidate[index] = self.candidate[index]
                                .max(loss)
                                .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
                        }
                    }
                }
            }
        }
        for (target, compiled) in context.targets.iter().enumerate() {
            if !context.represents_target(target) {
                continue;
            }
            let domain = domain_at(target);
            let (lo, hi) = domain.bounds();
            source[target] = self.source_memo[target].get((lo, hi), || {
                if lo == hi {
                    squared_distance(lab(Srgb8::new(lo)), compiled.source_anchor_lab)
                } else {
                    domain.lower_score(compiled.source_anchor_lab)
                }
            });
        }
        let mut reject = false;
        if self.incumbent.precision().is_some() || !self.backdrop_tones.is_empty() {
            let domain_bounds = |index| domain_at(index).bounds();
            // An all-transport region already has its operational RGB8 bounds.
            // Strict order here makes the last, continuous source tier irrelevant.
            if self.incumbent.precision().is_some()
                && !self
                    .continuous
                    .prepared
                    .has_point_terms(self.continuous.component)
            {
                let prefix = self.compare_profile(context, &domain_bounds, false);
                if let Some(order @ (Ordering::Less | Ordering::Greater)) = prefix {
                    sort_tiers(&mut self.current, count);
                    return Ok(order == Ordering::Greater);
                }
            }
            let (measured, _, order) = self.assess_profile(context, &domain_bounds)?;
            if measured {
                // The certified Point profile already includes the curve over
                // this region's composed backdrop and every enclosed knot.
                for &target in &self.backdrop_tones {
                    self.current[target] = self.candidate[target].lower_f64().unwrap_or(0.0);
                }
                reject = order == Some(Ordering::Greater);
            }
        }
        sort_tiers(&mut self.current, count);
        // Equality of a lower profile is insufficient to reject a region:
        // it may contain a canonical representative of a proved tie.
        Ok(reject)
    }

    pub(super) fn current_profile(&self) -> &[f64] {
        &self.current
    }

    // Dropping the joint hard conditions bounds every sorted preference tier.
    // Unique local minima attain the bound together if their whole tuple passes.
    pub(super) fn independent_minimum(
        &self,
        context: &ContextV1<'_>,
        initial: &[Srgb8],
        mut remaining: u64,
    ) -> Result<Option<Vec<Srgb8>>, ()> {
        if remaining == 0
            || self.preferences.len() < 2
            || self.preferences.iter().any(|&(index, preference)| {
                !matches!(preference, Preference::Transport { .. })
                    || !context.targets[index].independent_backdrop
                    || (context.targets[index].character.is_none()
                        && context.domains[index]
                            .cardinality()
                            .is_none_or(|size| size > remaining))
            })
        {
            return Ok(None);
        }
        let mut values = cloned(initial)?;
        let mut minima = HashMap::new();
        let rows = context.local_cases.order.len();
        for &(index, preference) in &self.preferences {
            let Preference::Transport { model, case_start } = preference else {
                unreachable!("all preferences were checked above")
            };
            let target = &context.targets[index];
            let domain = context.domains[index];
            let mut support = Vec::new();
            support.try_reserve_exact(rows).map_err(|_| ())?;
            support.extend(
                self.cases[case_start..case_start + rows]
                    .iter()
                    .map(|case| (case.backdrop, case.alpha.to_bits())),
            );
            support.sort_unstable();
            support.dedup();
            let key = (
                target.effective_anchor(),
                target.reference_backdrop,
                domain,
                support,
                target.character.as_ref().map(|_| target.character_source()),
            );
            values[index] = if let Some(&minimum) = minima.get(&key) {
                minimum
            } else {
                let exact = target
                    .character
                    .as_ref()
                    .map(|value| value.exact_sources())
                    .transpose()?;
                let size = exact.map_or_else(
                    || domain.cardinality().ok_or(()),
                    |colors| Ok(colors.len() as u64),
                )?;
                let Some(rest) = remaining.checked_sub(size) else {
                    return Ok(None);
                };
                remaining = rest;
                let minimum = if let Some(colors) = exact {
                    strict_transport_minimum(
                        domain,
                        model,
                        &key.3,
                        colors.iter().copied().filter(|&rgb| domain.contains(rgb)),
                    )?
                } else {
                    strict_transport_minimum(
                        domain,
                        model,
                        &key.3,
                        (0..size).map(|ordinal| domain.value(ordinal)),
                    )?
                };
                let Some(minimum) = minimum else {
                    return Ok(None);
                };
                minima.try_reserve(1).map_err(|_| ())?;
                minima.insert(key, minimum);
                minimum
            };
        }
        context.expand_sources(&mut values);
        Ok(Some(values))
    }
}

fn strict_transport_minimum(
    domain: AssignmentDomainV1,
    model: ReferenceTransportV1,
    support: &[(Srgb8, u64)],
    sources: impl Iterator<Item = Srgb8>,
) -> Result<Option<Srgb8>, ()> {
    use crate::composition::{AdmittedOpacityV1, CompositionProfileV1};
    let mut cases = Vec::new();
    cases.try_reserve_exact(support.len()).map_err(|_| ())?;
    for &(backdrop, alpha) in support {
        let opacity = AdmittedOpacityV1::new(f64::from_bits(alpha)).map_err(|_| ())?;
        cases.push((UseCase::new(backdrop, opacity.value()), opacity));
    }
    let mut best = [f64::INFINITY; 2];
    let mut unique = None;
    for source in sources {
        let mut worst = [0.0_f64; 2];
        for (case, opacity) in &mut cases {
            let visible = Srgb8::new(CompositionProfileV1::EncodedSrgb8SourceOverV1.composite(
                source.bytes(),
                *opacity,
                case.backdrop.bytes(),
            ));
            let point = AppearancePointV1 {
                visible,
                backdrop: case.backdrop,
                alpha: case.alpha,
                lab: lab(visible),
            };
            let loss = case.transport_loss(domain, model, point);
            worst[0] = worst[0].max(loss[0]);
            worst[1] = worst[1].max(loss[1]);
        }
        match worst[0]
            .total_cmp(&best[0])
            .then_with(|| worst[1].total_cmp(&best[1]))
        {
            Ordering::Less => {
                best = worst;
                unique = Some(source);
            }
            Ordering::Equal => unique = None,
            Ordering::Greater => {}
        }
    }
    Ok(unique)
}

fn sort_tiers(profile: &mut [f64], count: usize) {
    for tier in profile.chunks_exact_mut(count) {
        tier.sort_unstable_by(|a, b| b.total_cmp(a));
    }
}

pub(super) fn compare(left: &[f64], right: &[f64]) -> Ordering {
    left.iter()
        .zip(right)
        .map(|(a, b)| a.total_cmp(b))
        .find(|order| *order != Ordering::Equal)
        .unwrap_or(Ordering::Equal)
}

#[cfg(test)]
fn with_tone_peers(
    nested: bool,
    run: impl FnOnce(
        &ContextV1<'_>,
        &mut PeerProfiles<'_, '_, '_, '_, Wcag22Srgb8V1>,
        &mut PeerProfiles<'_, '_, '_, '_, Wcag22Srgb8V1>,
    ),
) {
    use super::super::reference_completion::{ReferenceCompletionScratchV1, prepare_selection};
    use crate::program_session::computed_assignment::{
        reference_tests::white_backdrop_tone_peer, tests::update,
    };
    let owner = white_backdrop_tone_peer(nested);
    let epoch = &owner.owner_generation;
    let CompiledTargetSelectionV1::Computed(selection) = &epoch.target_selection else {
        unreachable!()
    };
    let component = &selection.components[0];
    assert_eq!(
        component.mode,
        ProgramSelectionModeV1::JointReferencePeersV1
    );
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .expect("compiled reference composition instantiates");
    session
        .prepare_update(update(1, 0))
        .expect("first observed update prepares")
        .commit();
    let crate::observation::ObservationHeadViewV1::Observed(observation) = session.raw_head()
    else {
        unreachable!()
    };
    let scenarios =
        NonEmptyScenarioSetV1::from_admitted(observation).expect("observed scenario is present");
    let context = ContextV1::new::<Wcag22Srgb8V1>(
        selection,
        Some(component),
        scenarios,
        &epoch.material_ports,
    )
    .expect("reference component admits the scenario");
    let mut scratch = ReferenceCompletionScratchV1::empty(epoch);
    let mut prepared =
        prepare_selection(epoch, observation, &mut scratch).expect("reference selection prepares");
    let mut peers = PeerProfiles::new(&context, component, &mut prepared)
        .expect("peer preference profiles exist");
    peers.prepare(&context, &[AppearancePointV1::default(); 2]);
    let mut other = ReferenceCompletionScratchV1::empty(epoch);
    let mut independent = prepare_selection(epoch, observation, &mut other).unwrap();
    let mut reference = PeerProfiles::new(&context, component, &mut independent).unwrap();
    run(&context, &mut peers, &mut reference);
}

#[test]
fn changing_a_ground_remeasures_its_opaque_tone_even_when_the_source_is_fixed() {
    use PointMeasurementPrecisionV1::{Refined, Screened};
    for nested in [false, true] {
        with_tone_peers(nested, |context, peers, reference| {
            let mut full = vec![zero(); peers.candidate.len()];
            let mut incremental = full.clone();

            for (ground, ink) in [
                (0, 255),
                (90, 255),
                (90, 127),
                (90, 127),
                (255, 192),
                (0, 192),
            ] {
                let domain = |i: usize| {
                    let value = if context.targets[i].id.value() == 20 {
                        ink
                    } else {
                        ground
                    };
                    ([value; 3], [value; 3])
                };
                for precision in [Screened, Refined] {
                    assert!(
                        peers
                            .continuous
                            .measure(context, domain, &mut incremental, precision)
                            .unwrap()
                    );
                    reference.continuous.screened.valid = false;
                    reference.continuous.refined.valid = false;
                    assert!(
                        reference
                            .continuous
                            .measure(context, domain, &mut full, precision)
                            .unwrap()
                    );
                    for (&a, &b) in incremental.iter().zip(&full) {
                        if precision == Refined {
                            assert_eq!(a.bounds(), b.bounds());
                        } else {
                            assert!(!a.strictly_below(b) && !b.strictly_below(a));
                        }
                    }
                }
            }
        });
    }
}

#[test]
fn traversal_ranks_the_visible_backdrop_ahead_of_the_authored_source() {
    with_tone_peers(false, |context, peers, _| {
        let mut priority = |lower, upper| {
            let mut points = [[RegionPointV1::default(); 2]; 2];
            let mut domains = [AssignmentDomainV1::Gray {
                lower: 68,
                upper: 68,
            }; 2];
            for (i, target) in context.targets.iter().enumerate() {
                if target.id.value() == 20 {
                    domains[i] = AssignmentDomainV1::Gray { lower, upper };
                }
                let (lo, hi) = domains[i].bounds();
                points[i] = [lo, hi].map(|visible| RegionPointV1 {
                    visible,
                    backdrop: [0; 3],
                });
            }
            assert!(
                !peers
                    .lower_profile(context, &points, |i| domains[i])
                    .expect("region is admissible")
            );
            peers.current_profile()[0]
        };
        let dark = priority(0, 127);
        let light = priority(128, 255);
        assert!(
            dark < light,
            "identity tone over black must visit the dark region first: {dark} vs {light}"
        );
    });
}
