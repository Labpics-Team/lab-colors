//! Choose the paints of one connected group.
//!
//! A ground keeps its own color and its content adapts to it. An explicitly
//! preferred ink can borrow color from its grounds, but it cannot spend an
//! unlimited amount of their identity just because no hard limit was set.
//! Neighbours on one ground are equals and share what they have to give up.
//!
//! What a paint wants depends on where it lies. A layer steps from its ground,
//! text keeps the strength it had in the original scene, a translucent paint is
//! judged after compositing. Its list is therefore ordered once its grounds are
//! placed, nearest to that wish first.
//!
//! Paints are placed from the ground up. Every placed paint narrows the lists
//! of the ones still to come; a dead end returns to the latest paint which took
//! part in it, so neighbours on one card do not multiply their work.
use super::*;
use crate::appearance::ResolvedOccurrence;
use crate::color_intent::reference_transport::{ReferenceTransportV1, contrast_ratio, polarity};
use crate::constraints::TonalPolarityV1;
use crate::constraints::{ProgramVisibleSeparationMeasurementV1, VisibleSeparationBoundsV1};
use crate::wcag22::{Wcag22ApplicableDecisionV1, Wcag22AssessmentV1, Wcag22CriterionV1};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

type Failure<E> = ProgramSessionEvaluationError<ProgramEvaluatorError<E>>;

/// Concessions closer than this look equal.
const SAME_COLOR: f64 = 0.004;
const BALANCE_STEPS: usize = 8;
const BALANCE_WORK: u64 = 32;

/// RGB step of the closer look at a scene without an ordinary answer.
const WIDE_STEP: usize = 5;
/// Fewer readable paints than this make a narrow window.
const WINDOW: usize = 32;

fn neighbours(rgb: Srgb8) -> impl Iterator<Item = Srgb8> {
    let around = |v: u8| v.saturating_sub(3)..=v.saturating_add(3);
    let [r, g, b] = rgb.bytes();
    around(r).flat_map(move |r| {
        around(g).flat_map(move |g| around(b).map(move |b| Srgb8::new([r, g, b])))
    })
}

/// One paint of a list with everything that does not depend on the ground.
pub(super) struct Known {
    rgb: Srgb8,
    lab: [f64; 3],
    /// Departure from the tint available at this source's lightness.
    tint_error: f64,
    /// Distance from the authored hue and chroma, when the author asked to keep them.
    character: f64,
    /// The source itself satisfies the authored identity.
    own: bool,
}

impl Known {
    fn new(target: &CompiledComputedTargetV1, rgb: Srgb8) -> Self {
        let lab = lab(rgb);
        let intent = target.declaration.intent.as_ref();
        let own = intent.is_none_or(|intent| intent.identity.contains_lab(rgb, lab));
        let usable = own || !(target.opaque || target.declaration.source_identity());
        Self {
            rgb,
            lab,
            own,
            tint_error: intent
                .filter(|_| usable && target.keeps_tint())
                .map_or(0.0, |intent| {
                    let [a, b] = intent.identity.tint_at(lab[0]);
                    (lab[1] - a).hypot(lab[2] - b)
                }),
            // An explicit tone outranks it: a white level is white. A loss nobody
            // can see must not outweigh the strength of a text.
            character: target
                .character
                .as_ref()
                .filter(|_| usable && !target.has_explicit_tone())
                .map_or(0.0, |character| {
                    let lost = character.reference.loss(rgb, lab).sqrt();
                    if matches!(target.declaration.domain, SourceDomainV1::Palette(_)) {
                        (lost / SAME_COLOR).floor() * SAME_COLOR
                    } else {
                        lost
                    }
                }),
        }
    }

    fn list(target: &CompiledComputedTargetV1, paints: impl Iterator<Item = Srgb8>) -> Box<[Self]> {
        let domain = target.search_domain();
        let physical = target.opaque || target.declaration.source_identity();
        paints
            .filter(|&rgb| domain.contains(rgb))
            .map(|rgb| Self::new(target, rgb))
            // A visible identity through a film need not hold for its pigment.
            .filter(|paint| !physical || paint.own)
            .collect()
    }
}

fn known(target: &CompiledComputedTargetV1, wide: bool) -> &[Known] {
    let near = target
        .known
        .get_or_init(|| Known::list(target, target.paints.iter().copied()));
    if !wide {
        return near;
    }
    target.known_wide.get_or_init(|| {
        let mut paints = target.paints.to_vec();
        if let (SourceDomainV1::Cube { .. }, Some(intent)) =
            (&target.declaration.domain, target.effective_intent())
        {
            for tone in -256..=256 {
                for angle in SAMPLE_ANGLES {
                    paints.extend(intent.identity.sample_ray(
                        f64::from(tone) / 256.0,
                        angle,
                        [0.0, 0.25, 0.5, 0.75, 1.0],
                    ));
                }
            }
            let domain = target.search_domain();
            let steps = || (0..=255_u8).step_by(WIDE_STEP).chain([255]);
            for r in steps() {
                for g in steps() {
                    for b in steps() {
                        let rgb = Srgb8::new([r, g, b]);
                        if domain.contains(rgb) && intent.identity.contains(rgb) {
                            paints.push(rgb);
                        }
                    }
                }
            }
            paints.sort_unstable();
            paints.dedup();
        }
        Known::list(target, paints.into_iter())
    })
}

/// One constraint over the values it reads. The same tuple is judged again on
/// every backtrack, so the answer is kept for the whole solve.
#[derive(PartialEq, Eq, Hash)]
struct Judge {
    constraint: usize,
    values: [Srgb8; 3],
    used: usize,
}

/// One place of a paint under one observed background.
#[derive(Clone, Copy)]
struct Spot {
    backdrop: Srgb8,
    /// Unrounded backdrop for tone and appearance; constraints use emitted bytes.
    under: [f64; 3],
    opacity: f64,
    /// Lightness asked by a curve or an application input.
    lightness: Option<f64>,
    /// A reference has one destination per polarity, not one per candidate.
    directions: Option<[(f64, [f64; 3]); 3]>,
    /// Resolved occurrence of this use, for material radii of a pair check.
    occurrence: Option<ResolvedOccurrence>,
}

impl Spot {
    fn composite(&self, source: Srgb8) -> Srgb8 {
        if self.opacity == 1.0 {
            return source;
        }
        let (over, under) = (source.bytes(), self.backdrop.bytes());
        Srgb8::new(std::array::from_fn(|i| {
            crate::composition::source_over_channel_srgb8(over[i], self.opacity, under[i])
        }))
    }

    /// A side that cannot reach the reference even at its lightest or
    /// darkest loses to a side that can. Within a side, approach its target
    /// color instead of maximizing contrast at the expense of the pigment.
    fn directions(
        &self,
        model: ReferenceTransportV1,
        domain: AssignmentDomainV1<'_>,
    ) -> [(f64, [f64; 3]); 3] {
        use TonalPolarityV1::{Darker, Equal, Lighter};
        let (low, high) = domain.bounds();
        let end = |color| contrast_ratio(self.composite(Srgb8::new(color)), self.backdrop);
        [(Darker, end(low)), (Equal, 1.0), (Lighter, end(high))].map(|(direction, limit)| {
            let shortfall = 1.0 - (limit / model.reference_contrast()).min(1.0);
            (shortfall, model.lab_for(self.backdrop, direction))
        })
    }

    /// The source which shows this color here, if any does.
    fn source_of(&self, visible: Srgb8) -> Option<Srgb8> {
        crate::program_wire::raster_paint_proposal(
            visible.bytes(),
            self.backdrop.bytes(),
            self.opacity,
        )
        .map(Srgb8::new)
    }

    /// Back-project a desired appearance before clipping or rounding the layer.
    fn project(&self, lab: [f64; 3]) -> Srgb8 {
        let channels = crate::spaces::oklab::oklab_to_srgb_linear(lab);
        Srgb8::new(std::array::from_fn(|i| {
            let visible = 255.0 * crate::spaces::srgb::srgb_gamma(channels[i]);
            (self.under[i] + (visible - self.under[i]) / self.opacity).round() as u8
        }))
    }

    fn composite_lab(&self, source: Srgb8) -> [f64; 3] {
        if self.opacity == 1.0 {
            return encoded_lab(source.bytes().map(f64::from));
        }
        let (over, under) = (source.bytes().map(f64::from), self.under);
        encoded_lab(std::array::from_fn(|i| {
            crate::composition::source_over_channel_continuous_value(
                over[i],
                self.opacity,
                under[i],
            )
        }))
    }
}

pub(super) fn encoded_lab(encoded: [f64; 3]) -> [f64; 3] {
    let linear = encoded.map(|v| crate::spaces::srgb::srgb_gamma_inv(v / 255.0));
    crate::spaces::oklab::srgb_linear_to_oklab(linear)
}

struct Paint {
    /// Position inside the component.
    local: usize,
    /// Strength of the original scene. A pigment and a layer do not carry it.
    transport: Option<ReferenceTransportV1>,
    /// The one paint to try here instead of the ordinary list.
    favored: Option<Srgb8>,
    /// Squared source displacement allowed when yielding to preferred ink.
    allowance: f64,
    /// The furthest from its wish this paint may be placed.
    reach: f64,
    /// Chromatic character this pigment shows in more than one place.
    family: Option<ColorIdentityDomainV1>,
    /// Places this paint lies on.
    grounds: Vec<usize>,
    /// Conditions which can be asked once this paint is placed.
    checks: Vec<usize>,
    /// Uses of this paint which some condition reads, apart from its own spots.
    slots: Vec<CompiledOccurrenceSlotV1>,
    contrasts: Vec<Contrast>,
    /// Uses with a required nominal cleanliness check.
    clean: Vec<usize>,
    /// Colors a condition demands by value, with the use which must show them.
    demanded: Vec<(usize, Srgb8)>,
}

/// A contrast this paint must have on one of its grounds.
struct Contrast {
    slot: usize,
    criterion: Wcag22CriterionV1,
    /// The only selected ground of that use, to blame it alone.
    ground: Option<usize>,
}

impl Paint {
    fn slot(&mut self, slot: CompiledOccurrenceSlotV1) -> usize {
        self.slots
            .iter()
            .position(|&known| known == slot)
            .unwrap_or_else(|| {
                self.slots.push(slot);
                self.slots.len() - 1
            })
    }

    fn failed_contrast(&self, source: Srgb8, views: &[Vec<Spot>]) -> Option<&Contrast> {
        self.contrasts
            .iter()
            .find(|c| !contrast_holds(c.criterion, source, &views[c.slot]))
    }

    /// Whether a cleaner color was in reach and is not used, then hue and
    /// chroma lost by a paint which must keep them, then contrast lost,
    /// then family left, then distance from the wish, then drift from the
    /// source. None breaks its own limits.
    fn loss(
        &self,
        target: &CompiledComputedTargetV1,
        paint: &Known,
        spots: &[Spot],
    ) -> Option<[f64; 6]> {
        let source = paint.rgb;
        let outside = self
            .family
            .as_ref()
            .is_some_and(|family| !family.contains_lab(source, paint.lab));
        let drift = squared_distance(paint.lab, target.source_anchor_lab);
        if drift > self.allowance {
            return None;
        }
        let measures_source = target.declaration.measures_source();
        let source_identity = target.declaration.source_identity();
        // A derived paint takes its tone from one color and its tint from
        // another, so a white label turns into tinted ink, not into gray.
        // Both count alike: far from its tone a label still keeps its tint.
        // So does a paint whose author asked to keep its hue and chroma.
        let tinted = target.keeps_tint();
        let reach = target
            .declaration
            .clean_radius
            .map(|bits| f64::from_bits(bits.get()));
        // Replacing a deliberate tint by a neutral is not a cleaning pass.
        let soiled = reach.is_some_and(|reach| {
            drift > reach * reach
                || source.is_achromatic() && !target.declaration.anchor.is_achromatic()
        });
        let mut worst = [
            f64::from(soiled),
            paint.character,
            0.0,
            f64::from(outside),
            0.0,
            drift,
        ];
        for spot in spots {
            let opaque = spot.opacity == 1.0;
            let visible = spot.composite(source);
            let point = if opaque || measures_source {
                paint.lab
            } else {
                lab(visible)
            };
            let own = if opaque || source_identity {
                paint.own
            } else {
                target
                    .effective_intent()
                    .is_none_or(|intent| intent.identity.contains(visible))
            };
            if !own || !target.admits_displacement(point) {
                return None;
            }
            let mut weaker = 0.0;
            let mut wish = target.wish_lab;
            if let Some(lightness) = spot.lightness {
                wish[0] = lightness;
            } else if let Some(directions) = &spot.directions {
                let side = match polarity(visible, spot.backdrop) {
                    TonalPolarityV1::Darker => 0,
                    TonalPolarityV1::Equal => 1,
                    TonalPolarityV1::Lighter => 2,
                };
                (weaker, wish) = directions[side];
            }
            let seen = if opaque || measures_source || spot.directions.is_some() {
                point
            } else {
                spot.composite_lab(source)
            };
            // The physical paint's hue is already measured by `character`.
            // Its composite need not have that hue, even in the authored scene.
            let distance = if tinted && (opaque || measures_source) {
                ((seen[0] - wish[0]).abs() + paint.tint_error).powi(2)
            } else {
                squared_distance(seen, wish)
            };
            if reach.is_some()
                && matches!(
                    crate::clean_set::ExactNominalSrgb8CleanSetV2.classify(visible),
                    crate::clean_set::ExactNominalSrgb8CleanSetDecisionV1::Rejected(_)
                )
            {
                worst[0] = 1.0;
            }
            worst[2] = worst[2].max(weaker);
            worst[4] = worst[4].max(distance);
        }
        Some(worst)
    }
}

/// A ground's contrast ceiling decides which polarity to aim for. It is
/// not a color error to trade against the visible distance of a neighbour.
fn miss([_, character, _, _, wish, _]: [f64; 6]) -> f64 {
    character + wish.sqrt()
}

struct Condition {
    constraint: usize,
    /// Places whose values decide this condition.
    places: Vec<usize>,
    /// The lists were already narrowed by direct arithmetic. The complete
    /// condition is still asked once, about the paints actually placed.
    narrowed: bool,
    /// Test a new paint where the previous paint failed before scanning the rest.
    failed_case: Option<Cell<usize>>,
}

/// Adjacent contrasts of one hierarchy, computed from visible luminances.
#[derive(Clone, Copy)]
struct Strength {
    other: usize,
    constraint: usize,
    pair: usize,
    /// Slots of this paint and of the other one.
    slots: [usize; 2],
    stronger: bool,
}

/// A pair separation between two places, computed from visible Oklab colors.
#[derive(Clone, Copy)]
struct PairRule {
    other: usize,
    bounds: VisibleSeparationBoundsV1,
    same_pixel_input: Option<usize>,
    /// Whether this place is the reference end of the compiled condition.
    reference_first: bool,
}

enum Outcome {
    Found(Vec<Srgb8>),
    Impossible,
    OutOfBudget,
}

enum Step {
    Found,
    Conflict(Vec<bool>),
    OutOfBudget,
}

fn contrast_holds(criterion: Wcag22CriterionV1, source: Srgb8, spots: &[Spot]) -> bool {
    spots.iter().all(|spot| {
        let visible = spot.composite(source).bytes();
        let backdrop = spot.backdrop.bytes();
        // The rendered material can round differently from the modeled point.
        // Use the same bounds as the final check; an unresolved pair stays in.
        if let Some(sample) = spot.occurrence.filter(|s| !s.emission().exact()) {
            let emission = sample.emission();
            return !matches!(
                crate::constraints::wcag22::emission_decision(
                    crate::emission::rgb_bounds(visible, emission.visible_radius),
                    crate::emission::rgb_bounds(backdrop, emission.backdrop_radius),
                    criterion,
                ),
                Ok(Wcag22ApplicableDecisionV1::Fail)
            );
        }
        !matches!(
            crate::wcag22::evaluate_wcag22_srgb8(visible, backdrop, criterion),
            Ok(Wcag22AssessmentV1::Evaluated {
                decision: Wcag22ApplicableDecisionV1::Fail,
                ..
            })
        )
    })
}

fn strength_holds<E: ProgramConstraintEvaluatorSetV1>(
    rule: &Strength,
    value: Srgb8,
    views: &[Vec<Spot>],
    other_value: Srgb8,
    other_views: &[Vec<Spot>],
    epoch: &ProgramEpochV1<E>,
) -> bool {
    let CompiledProgramConstraintBodyV1::ComputedVisibleRelation { hierarchy, .. } =
        &epoch.constraints[rule.constraint].body
    else {
        return true;
    };
    views[rule.slots[0]]
        .iter()
        .zip(&other_views[rule.slots[1]])
        .all(|(mine, theirs)| {
            let mine = (mine.composite(value), mine.backdrop);
            let theirs = (theirs.composite(other_value), theirs.backdrop);
            let (strong, weak) = if rule.stronger {
                (mine, theirs)
            } else {
                (theirs, mine)
            };
            hierarchy
                .measure_local_pair(rule.pair, strong.0, weak.0, strong.1, weak.1)
                .satisfied()
        })
}

struct Group<'a> {
    component: &'a ComputedComponentV1,
    targets: ComputedTargetsV1<'a>,
    paints: Vec<Paint>,
    conditions: Vec<Condition>,
    /// Conditions no paint can change: they read fixed colors and opacities.
    settled: Vec<usize>,
    rules: Vec<Vec<PairRule>>,
    strengths: Vec<Vec<Strength>>,
    wide: bool,
    judged: RefCell<HashMap<Judge, bool>>,
    continuous: RefCell<Option<crate::appearance::ContinuousAppearanceWorkspace>>,
}

/// Ranked candidates of one place, with the ones already ruled out by placed
/// paints marked dead along with the paint that ruled each of them out.
struct Domain {
    list: Vec<Srgb8>,
    alive: Vec<bool>,
    killer: Vec<Option<usize>>,
    /// Places of a condition which ruled out candidates of this list.
    blamed: Vec<usize>,
    spots: Rc<Vec<Spot>>,
    /// The same for every slot a condition reads.
    views: Rc<Vec<Vec<Spot>>>,
    /// Ground values this list was computed under.
    grounds: Vec<Srgb8>,
    /// Rebuilds make earlier undo records for this place stale.
    generation: u64,
}

struct Search {
    values: Vec<Srgb8>,
    domains: Vec<Option<Domain>>,
    assigned: Vec<bool>,
    trail: Vec<usize>,
    cursor: Vec<usize>,
    marks: Vec<usize>,
    /// Candidate slots revived since each level's mark.
    log: Vec<(usize, u64, usize)>,
    next_generation: u64,
}

impl<'a> Group<'a> {
    fn new<E: ProgramConstraintEvaluatorSetV1>(
        selection: &'a ComputedSelectionV1,
        component: &'a ComputedComponentV1,
        shared_paints: &[bool],
        epoch: &ProgramEpochV1<E>,
    ) -> Result<Self, Failure<E>> {
        let targets = ComputedTargetsV1::new(selection, Some(component));
        let mut order: Vec<usize> = (0..targets.len()).collect();
        order.sort_by_key(|&local| targets[local].depth);
        let places = |members: &[usize]| -> Vec<usize> {
            let mut places: Vec<usize> = members
                .iter()
                .filter_map(|target| component.targets.binary_search(target).ok())
                .filter_map(|local| order.iter().position(|&placed| placed == local))
                .collect();
            places.sort_unstable();
            places.dedup();
            places
        };
        let mut paints: Vec<Paint> = order
            .iter()
            .map(|&local| -> Result<Paint, Failure<E>> {
                let target = &targets[local];
                let carries_strength =
                    !target.has_explicit_tone() && !target.declaration.measures_source();
                let exposed = target.shared_paint == SharedPaintExposureV1::Always
                    || shared_paints.get(component.targets[local]) == Some(&true);
                // A label which prefers white was meant to read as white does,
                // even where its ordinary color would be lost on the fill.
                let transport = target.transport.filter(|_| carries_strength).map(|own| {
                    match (target.declaration.preferred, target.reference_backdrop) {
                        (Some(preferred), Some(ground)) => {
                            own.at_least(contrast_ratio(preferred, ground))
                        }
                        _ => own,
                    }
                });
                Ok(Paint {
                    local,
                    transport,
                    favored: None,
                    allowance: f64::INFINITY,
                    reach: f64::INFINITY,
                    family: exposed.then(|| target.shared_chromatic_family()).flatten(),
                    grounds: places(&target.grounds),
                    checks: Vec::new(),
                    slots: Vec::new(),
                    contrasts: Vec::new(),
                    clean: Vec::new(),
                    demanded: Vec::new(),
                })
            })
            .collect::<Result<Vec<_>, Failure<E>>>()?;
        let mut conditions = Vec::new();
        let mut settled = Vec::new();
        let mut rules = vec![Vec::new(); paints.len()];
        let mut strengths = vec![Vec::new(); paints.len()];
        for factor in &selection.factors {
            let Some(constraint) = factor.constraint() else {
                continue;
            };
            let compiled = &epoch.constraints[constraint];
            if !component.constraints.contains(&constraint)
                || !ProgramEvaluationPhaseV1::Hard.includes(compiled.mode)
            {
                continue;
            }
            let direct = match &compiled.body {
                CompiledProgramConstraintBodyV1::VisibleRelation {
                    reference,
                    candidates,
                    invocation: CompiledCoreRelationInvocationV1::PairSeparation(bounds),
                } if candidates.len() == 1 => {
                    let slot_place = |slot| {
                        paints
                            .iter()
                            .position(|paint| targets[paint.local].appearance == Some(slot))
                    };
                    slot_place(reference.slot)
                        .zip(slot_place(candidates[0].slot))
                        .map(|(reference, candidate)| (reference, candidate, *bounds))
                }
                _ => None,
            };

            if let Some((reference, candidate, bounds)) = direct.filter(|&(a, b, _)| {
                a != b
                    && ![a, b]
                        .iter()
                        .any(|&place| targets[paints[place].local].cyclic)
            }) {
                let same_pixel_input = compiled.same_pixel_input;
                rules[reference].push(PairRule {
                    other: candidate,
                    bounds,
                    same_pixel_input,
                    reference_first: true,
                });
                rules[candidate].push(PairRule {
                    other: reference,
                    bounds,
                    same_pixel_input,
                    reference_first: false,
                });
                continue;
            }
            let members = places(&factor.targets);
            let subject = |ordinal: usize| {
                factor
                    .subjects
                    .get(ordinal)
                    .copied()
                    .flatten()
                    .and_then(|target| {
                        let local = component.targets.binary_search(&target).ok()?;
                        if targets[local].cyclic {
                            return None;
                        }
                        order.iter().position(|&placed| placed == local)
                    })
            };
            let mut narrowed = false;
            match &compiled.body {
                CompiledProgramConstraintBodyV1::VisibleUnary {
                    slot, invocation, ..
                } => {
                    if let (Some(place), ProgramConstraintContentV1::NominalSrgb8Visible { .. }) =
                        (subject(0), epoch.evaluator.constraint_content(*invocation))
                    {
                        let slot = paints[place].slot(*slot);
                        paints[place].clean.push(slot);
                    }
                    if let (Some(place), ProgramConstraintContentV1::ExactSrgb8 { expected, .. }) =
                        (subject(0), epoch.evaluator.constraint_content(*invocation))
                    {
                        let slot = paints[place].slot(*slot);
                        paints[place].demanded.push((slot, expected));
                    }
                    if let (
                        Some(place),
                        ProgramConstraintContentV1::Wcag22Srgb8 { criterion, .. },
                    ) = (subject(0), epoch.evaluator.constraint_content(*invocation))
                    {
                        let mut grounds = members.iter().copied().filter(|&member| member != place);
                        let ground = grounds.next().filter(|_| grounds.next().is_none());
                        let slot = paints[place].slot(*slot);
                        paints[place].contrasts.push(Contrast {
                            slot,
                            criterion,
                            ground,
                        });
                        narrowed = true;
                    }
                }
                CompiledProgramConstraintBodyV1::ComputedVisibleRelation {
                    occurrences, ..
                } => {
                    narrowed = true;
                    for (pair, uses) in occurrences.windows(2).enumerate() {
                        let (Some(strong), Some(weak)) = (subject(pair), subject(pair + 1)) else {
                            narrowed = false;
                            continue;
                        };
                        if strong == weak {
                            narrowed = false;
                            continue;
                        }
                        let slots = [
                            paints[strong].slot(uses[0].slot),
                            paints[weak].slot(uses[1].slot),
                        ];
                        strengths[strong].push(Strength {
                            other: weak,
                            constraint,
                            pair,
                            slots,
                            stronger: true,
                        });
                        strengths[weak].push(Strength {
                            other: strong,
                            constraint,
                            pair,
                            slots: [slots[1], slots[0]],
                            stronger: false,
                        });
                    }
                }
                _ => {}
            }
            if members.is_empty() {
                settled.push(constraint);
            } else {
                let index = conditions.len();
                for &place in &members {
                    paints[place].checks.push(index);
                }
                // Only pure measurements can stop on a counterexample. An
                // evaluator error in a later case must still reach the caller.
                let infallible = match compiled.body {
                    CompiledProgramConstraintBodyV1::VisibleUnary { invocation, .. } => {
                        E::reusable_point_verdict(invocation)
                            && matches!(
                                epoch.evaluator.constraint_content(invocation),
                                ProgramConstraintContentV1::VisibleSeparation { .. }
                                    | ProgramConstraintContentV1::VisibleLpc { .. }
                            )
                    }
                    CompiledProgramConstraintBodyV1::VisibleRelation {
                        invocation: CompiledCoreRelationInvocationV1::PairSeparation(_),
                        ..
                    } => true,
                    _ => false,
                };
                conditions.push(Condition {
                    constraint,
                    places: members,
                    narrowed,
                    failed_case: infallible.then(|| Cell::new(0)),
                });
            }
        }
        Ok(Self {
            component,
            targets,
            paints,
            conditions,
            settled,
            rules,
            strengths,
            wide: false,
            judged: RefCell::new(HashMap::new()),
            continuous: RefCell::new(None),
        })
    }

    fn targets(&self) -> ComputedTargetsV1<'a> {
        self.targets
    }

    fn spots<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        paint: &Paint,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<(Vec<Spot>, Vec<Vec<Spot>>), Failure<E>> {
        let target = &self.targets[paint.local];
        let broken = || ProgramSessionEvaluationError::InternalInvariant;
        let mut paints = prepare_candidate_paints(
            &epoch.graph,
            Some(&self.component.physical),
            runtime.bindings,
            epoch.observation_group.schema.as_slice(),
            runtime.workspace,
        )
        .map_err(map_program_execution_binding_error)?;
        let mut workspace = self.continuous.borrow_mut();
        let nested = target.appearance.filter(|&slot| {
            epoch.graph.has_composed_backdrop(slot)
                && (target.backdrop_curve().is_some()
                    || !target.opaque && !target.declaration.measures_source())
        });
        let mut continuous = if let Some(slot) = nested {
            if workspace.is_none() {
                *workspace = Some(
                    epoch
                        .graph
                        .new_continuous_workspace()
                        .map_err(map_program_execution_binding_error)?,
                );
            }
            let prepared = epoch
                .graph
                .prepare_continuous_bindings(
                    Some(&self.component.physical),
                    runtime.bindings,
                    workspace.as_mut().ok_or_else(broken)?,
                )
                .map_err(map_program_execution_binding_error)?;
            Some((slot, prepared))
        } else {
            None
        };
        let mut spots = Vec::new();
        let mut views = vec![Vec::new(); paint.slots.len()];
        for case in 0..scenarios.len().get() {
            let inputs = scenarios.physical_values(case).ok_or_else(broken)?;
            let view = paints.evaluate_physical_case(inputs);
            let (backdrop, opacity, occurrence) = match target.appearance {
                Some(slot) => {
                    let sample = view.occurrence_at(slot).ok_or_else(broken)?;
                    let certificate = sample.certificate();
                    (
                        Srgb8::new(certificate.backdrop_rgb()),
                        certificate.subject_opacity().value(),
                        Some(*sample),
                    )
                }
                None => (target.declaration.anchor, 1.0, None),
            };
            let under = match &mut continuous {
                Some((slot, prepared)) => prepared
                    .evaluate_physical_case(inputs)
                    .occurrence_at(*slot)
                    .ok_or_else(broken)?
                    .backdrop()
                    .channels(),
                None => backdrop.bytes().map(f64::from),
            };
            let curve = target.effective_intent().and_then(|intent| intent.tone);
            let lightness = match (curve, target.tone_input) {
                (Some(curve), Some(ToneSourceV1::Input(input))) => {
                    Some(curve.preferred_lightness(inputs[input].srgb8()))
                }
                (Some(curve), _) => Some(curve.at_lightness(encoded_lab(under)[0])),
                _ => None,
            };
            let mut spot = Spot {
                backdrop,
                under,
                opacity,
                lightness,
                directions: None,
                occurrence,
            };
            if let Some(model) = paint.transport {
                let pigment = paint.contrasts.is_empty()
                    && target.declaration.prefer_hue_chroma()
                    && opacity == 1.0;
                let original = target.reference_backdrop == Some(backdrop)
                    && target.effective_anchor() == spot.composite(target.declaration.anchor);
                if !pigment && !original {
                    spot.directions = Some(spot.directions(model, target.search_domain()));
                }
            }
            spots.push(spot);
            for (view_spots, &slot) in views.iter_mut().zip(&paint.slots) {
                let sample = view.occurrence_at(slot).ok_or_else(broken)?;
                let certificate = sample.certificate();
                view_spots.push(Spot {
                    backdrop: Srgb8::new(certificate.backdrop_rgb()),
                    under: certificate.backdrop_rgb().map(f64::from),
                    opacity: certificate.subject_opacity().value(),
                    lightness: None,
                    directions: None,
                    occurrence: Some(*sample),
                });
            }
        }
        Ok((spots, views))
    }

    /// Nearest to the wish last: the search takes paints from the end.
    fn candidates(&self, paint: &Paint, spots: &[Spot], views: &[Vec<Spot>]) -> Vec<Srgb8> {
        let target = &self.targets[paint.local];
        let domain = target.search_domain();
        if let Some(favored) = paint.favored {
            return std::iter::once(favored)
                .filter(|&rgb| {
                    domain.contains(rgb)
                        && paint
                            .loss(target, &Known::new(target, rgb), spots)
                            .is_some()
                })
                .collect();
        }
        // Each channel of a composite, and therefore its luminance, is
        // monotone in the source. If neither endpoint reads at one use,
        // no tint can. Different uses may require different polarities.
        if !paint.contrasts.is_empty() {
            let (low, high) = domain.bounds();
            if paint.contrasts.iter().any(|c| {
                views[c.slot].iter().any(|spot| {
                    let one = std::slice::from_ref(spot);
                    !contrast_holds(c.criterion, Srgb8::new(low), one)
                        && !contrast_holds(c.criterion, Srgb8::new(high), one)
                })
            }) {
                return Vec::new();
            }
        }
        let mut mixed: Vec<_> = paint
            .demanded
            .iter()
            .flat_map(|&(slot, color)| {
                views[slot]
                    .iter()
                    .filter_map(move |spot| spot.source_of(color))
            })
            .filter(|&rgb| domain.contains(rgb))
            .collect();
        let known = known(target, self.wide);
        // Through a translucent paint the wanted colors are the visible ones.
        // Their sources may lie outside every tint of the authored paint.
        if matches!(domain, SourceDomainV1::Cube { .. }) && !target.declaration.measures_source() {
            for spot in spots.iter().filter(|s| s.opacity > 0.0) {
                if spot.lightness.is_some() || spot.opacity < 1.0 {
                    let mut wish = target.wish_lab;
                    if let Some(lightness) = spot.lightness {
                        wish[0] = lightness;
                    }
                    let center = spot.project(wish);
                    mixed.extend(neighbours(center).filter(|&rgb| domain.contains(rgb)));
                }
            }
        }
        if !target.declaration.measures_source() && !target.opaque {
            for spot in spots {
                mixed.extend(
                    spot.source_of(target.effective_anchor())
                        .filter(|&rgb| domain.contains(rgb)),
                );
            }
        }
        if self.wide && !target.declaration.source_identity() {
            for spot in spots
                .iter()
                .filter(|spot| spot.opacity > 0.0 && spot.opacity < 1.0)
            {
                mixed.extend(known.iter().filter_map(|paint| {
                    spot.source_of(paint.rgb)
                        .filter(|&rgb| domain.contains(rgb))
                }));
            }
        }
        mixed.sort_unstable();
        mixed.dedup();
        let readable = |rgb| paint.failed_contrast(rgb, views).is_none();
        let score = |sample: &Known| {
            let loss = paint.loss(target, sample, spots)?;
            (miss(loss) <= paint.reach).then_some((loss, sample.rgb))
        };
        let extra = |rgb| {
            readable(rgb)
                .then(|| score(&Known::new(target, rgb)))
                .flatten()
        };
        let mut ranked: Vec<_> = known
            .iter()
            .filter(|p| readable(p.rgb))
            .filter_map(score)
            .chain(mixed.into_iter().filter_map(extra))
            .collect();
        if self.wide && ranked.len() <= WINDOW * 2 {
            // Both inputs are unique, so the union has at least half the entries.
            // Count distinct readable colors before expanding a narrow window.
            // Keep their scores: only new neighbours need to be judged.
            ranked.sort_unstable_by_key(|&(_, rgb)| rgb);
            ranked.dedup_by_key(|p| p.1);
            if (1..=WINDOW).contains(&ranked.len()) {
                let mut near: Vec<_> = ranked
                    .iter()
                    .flat_map(|&(_, rgb)| neighbours(rgb))
                    .filter(|&rgb| domain.contains(rgb))
                    .collect();
                near.sort_unstable();
                near.dedup();
                ranked.extend(near.into_iter().filter_map(extra));
            }
        }
        ranked.sort_unstable_by(|(a, first), (b, second)| {
            b.iter()
                .zip(a)
                .map(|(b, a)| b.total_cmp(a))
                .find(|order| order.is_ne())
                .unwrap_or(core::cmp::Ordering::Equal)
                .then(second.cmp(first))
        });
        ranked.dedup();
        ranked.into_iter().map(|(_, source)| source).collect()
    }

    /// A tint ramp has no reason to pass through the nearest RGB code on a
    /// hard boundary. Refine the best admissible sample in the source cube.
    /// Keep the old list: other uses can still reject this proposal.
    fn refine(&self, paint: &Paint, spots: &[Spot], views: &[Vec<Spot>], list: &mut Vec<Srgb8>) {
        let target = &self.targets[paint.local];
        let domain = target.search_domain();
        if paint.favored.is_some()
            || !matches!(domain, SourceDomainV1::Cube { .. })
            || domain
                .cardinality()
                .is_none_or(|n| n <= CUBE_ENUMERATION_LIMIT)
            || !paint.demanded.is_empty()
        {
            return;
        }
        let material = !target.opaque && !target.declaration.measures_source();
        if !material
            && paint.clean.is_empty()
            && target.declaration.clean_radius.is_none()
            && paint.contrasts.is_empty()
        {
            return;
        }
        let passes = |rgb| {
            paint.failed_contrast(rgb, views).is_none()
                && paint.clean.iter().all(|&i| {
                    views[i].iter().all(|s| {
                        matches!(
                            crate::clean_set::ExactNominalSrgb8CleanSetV2
                                .classify(s.composite(rgb)),
                            crate::clean_set::ExactNominalSrgb8CleanSetDecisionV1::Accepted
                        )
                    })
                })
        };
        let Some(start) = list.iter().rev().copied().find(|&rgb| passes(rgb)) else {
            return;
        };
        let score = |rgb| paint.loss(target, &Known::new(target, rgb), spots);
        let Some(first) = score(start) else { return };
        if first == [0.0; 6] {
            return;
        }
        let mut best = (first, start);
        // Two scales per grid let two channels move at different speeds
        // along sloped gamut, hue and contrast boundaries.
        for step in [64, 32, 16, 8, 4, 2, 1] {
            let axis = |v: u8| {
                let mut values = [
                    v.saturating_sub(step),
                    v.saturating_sub(step / 4),
                    v,
                    v.saturating_add(step / 4),
                    v.saturating_add(step),
                ];
                values.sort_unstable();
                values
            };
            for _ in 0..4 {
                let center = best.1;
                let [r, g, b] = center.bytes().map(axis);
                let unique = |a: [u8; 5]| {
                    (0..5).filter_map(move |i| (i == 0 || a[i] != a[i - 1]).then_some(a[i]))
                };
                for red in unique(r) {
                    for green in unique(g) {
                        for blue in unique(b) {
                            let rgb = Srgb8::new([red, green, blue]);
                            if rgb == center || !domain.contains(rgb) || !passes(rgb) {
                                continue;
                            }
                            if let Some(loss) = score(rgb) {
                                if (loss, rgb) < best && miss(loss) <= paint.reach {
                                    best = (loss, rgb);
                                }
                            }
                        }
                    }
                }
                if best.1 == center {
                    break;
                }
            }
        }
        if best.1 != start {
            list.retain(|&v| v != best.1);
            list.push(best.1);
        }
    }

    /// Whether the constraint of one condition rejects the current values.
    fn judge<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        condition: &Condition,
        values: &[Srgb8],
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<bool, Failure<E>> {
        // The key holds up to three places. A wider condition is simply
        // judged each time; none is wider today.
        if condition.places.len() > 3 {
            return Ok(scan_program_candidate_scoped(
                runtime,
                epoch,
                scenarios,
                0,
                ProgramEvaluationPhaseV1::Hard,
                ProgramCandidateCollectionV1::none(),
                ProgramCandidateScanV1::Constraints {
                    indices: &[condition.constraint],
                    physical: Some(&self.component.physical),
                },
            )?);
        }
        let mut used = 0;
        let mut key = [Srgb8::new([0; 3]); 3];
        for &place in &condition.places {
            key[used] = values[self.paints[place].local];
            used += 1;
        }
        let judge = Judge {
            constraint: condition.constraint,
            values: key,
            used,
        };
        if let Some(&held) = self.judged.borrow().get(&judge) {
            return Ok(held);
        }
        let scope = match &condition.failed_case {
            Some(failed_case) => ProgramCandidateScanV1::Probe {
                index: &condition.constraint,
                physical: &self.component.physical,
                failed_case,
            },
            None => ProgramCandidateScanV1::Constraints {
                indices: std::slice::from_ref(&condition.constraint),
                physical: Some(&self.component.physical),
            },
        };
        let held = scan_program_candidate_scoped(
            runtime,
            epoch,
            scenarios,
            0,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1::none(),
            scope,
        )?;
        self.judged.borrow_mut().insert(judge, held);
        Ok(held)
    }

    /// The condition that rejects the values with this place just chosen.
    fn failed_condition<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        place: usize,
        state: &Search,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<Option<Vec<bool>>, Failure<E>> {
        for &check in &self.paints[place].checks {
            let condition = &self.conditions[check];
            if condition.places.len() < 2 && !condition.narrowed
                || condition
                    .places
                    .iter()
                    .any(|&member| member != place && !state.assigned[member])
            {
                continue;
            }
            if self.judge(condition, &state.values, runtime, epoch, scenarios)? {
                let mut conflict = vec![false; self.paints.len()];
                for &member in &condition.places {
                    conflict[member] = true;
                }
                return Ok(Some(conflict));
            }
        }
        Ok(None)
    }

    /// Whether all grounds of this place already have a chosen value.
    fn ready(&self, place: usize, state: &Search) -> bool {
        self.paints[place]
            .grounds
            .iter()
            .all(|&ground| state.assigned[ground])
    }

    fn ground_values(&self, place: usize, values: &[Srgb8]) -> Vec<Srgb8> {
        self.paints[place]
            .grounds
            .iter()
            .map(|&ground| values[self.paints[ground].local])
            .collect()
    }

    /// Rebuilds the list of a place when its grounds changed, then filters it
    /// against every placed paint. Returns whether the list was rebuilt.
    fn ensure_domain<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        place: usize,
        state: &mut Search,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<bool, Failure<E>> {
        let grounds = self.ground_values(place, &state.values);
        if state.domains[place]
            .as_ref()
            .is_some_and(|domain| domain.grounds == grounds)
        {
            return Ok(false);
        }
        apply_targets::<E>(self.targets(), runtime, &state.values)?;
        let paint = &self.paints[place];
        let (spots, views) = self.spots(paint, runtime, epoch, scenarios)?;
        // The color of a solid paint with a fixed wish is independent of its
        // backdrop. Keep every physical case for constraints, not for ranking.
        let wishes = if spots.len() > 1
            && spots
                .iter()
                .all(|s| s.opacity == 1.0 && s.lightness.is_none() && s.directions.is_none())
        {
            &spots[..1]
        } else {
            &spots[..]
        };
        let mut list = self.candidates(paint, wishes, &views);
        self.refine(paint, wishes, &views, &mut list);
        let size = list.len();
        let mut alive = vec![true; size];
        let mut killer = vec![None; size];
        // Only a favored singleton bypasses ranking. Keep the particular
        // ground that ruled it out rather than moving every other ground.
        if let (Some(favored), 1) = (paint.favored, size) {
            if let Some(failed) = paint.failed_contrast(favored, &views) {
                alive[0] = false;
                killer[0] = failed.ground;
            }
        }
        let generation = state.next_generation;
        state.next_generation += 1;
        state.domains[place] = Some(Domain {
            list,
            alive,
            killer,
            blamed: Vec::new(),
            spots: Rc::new(spots),
            views: Rc::new(views),
            grounds,
            generation,
        });
        // A condition which reads only this place is a property of the
        // candidate itself; it is dropped from the list before any search.
        let unary: Vec<usize> = paint
            .checks
            .iter()
            .copied()
            .filter(|&check| {
                let condition = &self.conditions[check];
                condition.places.len() == 1 && !condition.narrowed
            })
            .collect();
        if !unary.is_empty() {
            let local = paint.local;
            // Only stop when no later placement, cycle or budgeted check can
            // disqualify the best surviving paint. Otherwise keep every option.
            let alone = self.paints.len() == 1
                && !self.targets[local].cyclic
                && unary.len() == paint.checks.len()
                && unary
                    .iter()
                    .all(|&i| self.conditions[i].failed_case.is_some());
            for step in 0..size {
                let index = if alone { size - 1 - step } else { step };
                if !state.domains[place].as_ref().expect("fresh domain").alive[index] {
                    continue;
                }
                let candidate = state.domains[place].as_ref().expect("fresh domain").list[index];
                state.values[local] = candidate;
                apply_targets::<E>(self.targets(), runtime, &state.values)?;
                let mut dead = false;
                for &check in &unary {
                    if self.judge(
                        &self.conditions[check],
                        &state.values,
                        runtime,
                        epoch,
                        scenarios,
                    )? {
                        dead = true;
                        break;
                    }
                }
                let domain = state.domains[place].as_mut().expect("fresh domain");
                if dead {
                    domain.alive[index] = false;
                } else if alone {
                    domain.alive[..index].fill(false);
                    break;
                }
            }
            state.values[local] = self.targets[local].declaration.anchor;
            apply_targets::<E>(self.targets(), runtime, &state.values)?;
        }
        for by in state.trail.clone() {
            let value = state.values[self.paints[by].local];
            self.filter_domain(place, by, value, state, runtime, epoch, scenarios)?;
        }
        Ok(true)
    }

    fn filter_domain<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        place: usize,
        by: usize,
        value: Srgb8,
        state: &mut Search,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<bool, Failure<E>> {
        let rules: Vec<PairRule> = self.rules[place]
            .iter()
            .copied()
            .filter(|rule| rule.other == by)
            .collect();
        let checks: Vec<usize> = self.paints[place]
            .checks
            .iter()
            .copied()
            .filter(|&check| {
                let condition = &self.conditions[check];
                condition.places.len() >= 2
                    && !condition.narrowed
                    && condition.places.contains(&place)
                    && condition.places.contains(&by)
                    && condition
                        .places
                        .iter()
                        .all(|&member| member == place || state.assigned[member])
            })
            .collect();
        let strengths: Vec<Strength> = self.strengths[place]
            .iter()
            .copied()
            .filter(|strength| strength.other == by)
            .collect();
        if rules.is_empty() && checks.is_empty() && strengths.is_empty() {
            return Ok(state.domains[place]
                .as_ref()
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?
                .alive
                .iter()
                .any(|&alive| alive));
        }
        let (by_spots, by_views) = state.domains[by]
            .as_ref()
            .map(|domain| (Rc::clone(&domain.spots), Rc::clone(&domain.views)))
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        let local = self.paints[place].local;
        let anchor = self.targets[local].declaration.anchor;
        let Search {
            domains,
            values,
            assigned: _,
            trail: _,
            cursor: _,
            marks: _,
            log,
            next_generation: _,
        } = state;
        let domain = domains[place]
            .as_mut()
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        let generation = domain.generation;
        let Domain {
            list,
            alive,
            killer,
            blamed,
            spots,
            views,
            ..
        } = domain;
        let mut killed = Vec::new();
        for index in 0..list.len() {
            if !alive[index] {
                continue;
            }
            let candidate = list[index];
            let mut ok = if rules.is_empty() {
                true
            } else {
                self.rules_hold(&rules, candidate, spots, value, &by_spots, epoch, scenarios)?
            };
            ok = ok
                && strengths
                    .iter()
                    .all(|rule| strength_holds(rule, candidate, views, value, &by_views, epoch));
            if ok && !checks.is_empty() {
                values[local] = candidate;
                if let Err(error) = apply_targets::<E>(self.targets(), runtime, values) {
                    return Err(error);
                }
                for &check in &checks {
                    let condition = &self.conditions[check];
                    if self.judge(condition, values, runtime, epoch, scenarios)? {
                        ok = false;
                        for &member in &condition.places {
                            if member != place && !blamed.contains(&member) {
                                blamed.push(member);
                            }
                        }
                        break;
                    }
                }
            }
            if !ok {
                alive[index] = false;
                killer[index] = Some(by);
                killed.push(index);
            }
        }
        if !checks.is_empty() {
            values[local] = anchor;
            apply_targets::<E>(self.targets(), runtime, values)?;
        }
        for index in killed {
            log.push((place, generation, index));
        }
        let domain = domains[place].as_ref().expect("filtered domain");
        Ok(domain.alive.iter().any(|&alive| alive))
    }

    fn rules_hold<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        rules: &[PairRule],
        value: Srgb8,
        spots: &[Spot],
        other_value: Srgb8,
        other_spots: &[Spot],
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<bool, Failure<E>> {
        let broken = || ProgramSessionEvaluationError::InternalInvariant;
        for case in 0..scenarios.len().get() {
            let inputs = scenarios.physical_values(case).ok_or_else(broken)?;
            for &rule in rules {
                let same_pixel = rule
                    .same_pixel_input
                    .is_some_and(|slot| inputs[slot].srgb8() == Srgb8::new([1; 3]));
                let (first, first_value, second, second_value) = if rule.reference_first {
                    (spots[case], value, other_spots[case], other_value)
                } else {
                    (other_spots[case], other_value, spots[case], value)
                };
                let radii = match (first.occurrence, second.occurrence) {
                    (Some(left), Some(right)) => epoch.relation_radii(same_pixel, &left, &right),
                    _ => return Err(broken()),
                };
                let first_visible = first.composite(first_value);
                let second_visible = second.composite(second_value);
                let allowed = if radii == [0; 2] {
                    let distance = squared_distance(lab(first_visible), lab(second_visible)).sqrt();
                    (rule.bounds.minimum()..=rule.bounds.maximum()).contains(&distance)
                } else {
                    ProgramVisibleSeparationMeasurementV1::between(
                        first_visible,
                        second_visible,
                        radii,
                        rule.bounds,
                    )
                    .satisfied()
                };
                if !allowed {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// Grounds which shaped the list itself. A favored paint is the same on
    /// any ground, so only a ground that rejects it takes the blame.
    fn list_grounds(&self, place: usize, state: &Search) -> Vec<bool> {
        let mut grounds = vec![false; self.paints.len()];
        let paint = &self.paints[place];
        let rejected_alone = state.domains[place].as_ref().is_some_and(|domain| {
            domain
                .alive
                .iter()
                .zip(&domain.killer)
                .any(|(&alive, killer)| !alive && killer.is_none())
        });
        if paint.favored.is_none() || rejected_alone {
            for &ground in &paint.grounds {
                grounds[ground] = true;
            }
        }
        grounds
    }

    /// Paints whose placed values or grounds can explain an empty list.
    fn conflict_set(&self, place: usize, state: &Search) -> Vec<bool> {
        let mut conflict = self.list_grounds(place, state);
        let domain = state.domains[place]
            .as_ref()
            .expect("a conflict needs an existing domain");
        for &killer in &domain.killer {
            if let Some(by) = killer {
                conflict[by] = true;
            }
        }
        for &by in &domain.blamed {
            conflict[by] = true;
        }
        conflict
    }

    fn undo_to(&self, mark: usize, state: &mut Search) {
        while state.log.len() > mark {
            let (place, generation, index) = state.log.pop().expect("marked entry");
            if let Some(domain) = state.domains[place].as_mut() {
                if domain.generation == generation && index < domain.alive.len() {
                    domain.alive[index] = true;
                    domain.killer[index] = None;
                }
            }
        }
    }

    /// Builds every list whose grounds are placed and narrows the ready lists
    /// against a newly placed paint. Returns the first empty list's conflict.
    fn propagate<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        state: &mut Search,
        placed: Option<usize>,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<Option<Vec<bool>>, Failure<E>> {
        for place in 0..self.paints.len() {
            if state.assigned[place] || !self.ready(place, state) {
                continue;
            }
            let built = self.ensure_domain(place, state, runtime, epoch, scenarios)?;
            if !built {
                if let Some(by) = placed {
                    let value = state.values[self.paints[by].local];
                    self.filter_domain(place, by, value, state, runtime, epoch, scenarios)?;
                }
            }
            let alive = state.domains[place]
                .as_ref()
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?
                .alive
                .iter()
                .any(|&alive| alive);
            if !alive {
                return Ok(Some(self.conflict_set(place, state)));
            }
        }
        Ok(None)
    }

    /// The ready unplaced paint with the shortest list to choose from.
    fn next_place(&self, state: &Search) -> Option<usize> {
        let mut best = None;
        for place in 0..self.paints.len() {
            if state.assigned[place] || !self.ready(place, state) {
                continue;
            }
            let Some(domain) = state.domains[place].as_ref() else {
                continue;
            };
            let alive = domain.alive.iter().filter(|&&alive| alive).count();
            if alive == 0 {
                return Some(place);
            }
            let degree = self.rules[place]
                .iter()
                .filter(|rule| !state.assigned[rule.other])
                .count();
            let rank = (
                alive,
                !self.targets[self.paints[place].local].has_explicit_tone(),
                usize::MAX - degree,
            );
            if best.is_none_or(|(previous, at)| {
                rank < previous || rank == previous && self.precedes(place, at, state)
            }) {
                best = Some((rank, place));
            }
        }
        best.map(|(_, place)| place)
    }

    // When two related paints are interchangeable, compare the observed pairs
    // in a common row order. Neither port numbers nor case order are colors.
    fn precedes(&self, a: usize, b: usize, state: &Search) -> bool {
        if !self.rules[a].iter().any(|rule| rule.other == b) {
            return false;
        }
        let Some((left, right)) = state.domains[a].as_ref().zip(state.domains[b].as_ref()) else {
            return false;
        };
        let rows = |x: &Domain, y: &Domain| {
            let mut pairs: Vec<_> = x
                .spots
                .iter()
                .zip(y.spots.iter())
                .map(|(s, t)| {
                    (
                        (s.backdrop, s.opacity.to_bits()),
                        (t.backdrop, t.opacity.to_bits()),
                    )
                })
                .collect();
            pairs.sort_unstable();
            pairs
        };
        rows(left, right) < rows(right, left)
    }

    /// A paint which lies on itself was chosen before its ground was final.
    fn cycles_hold<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        values: &[Srgb8],
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<bool, Failure<E>> {
        for place in 0..self.paints.len() {
            if self.targets[self.paints[place].local].cyclic
                && self.missed(place, values, runtime, epoch, scenarios)? == f64::INFINITY
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn solve<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        state: &mut Search,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        visited: &mut u64,
        budget: u64,
    ) -> Result<Step, Failure<E>> {
        let count = self.paints.len();
        if state.trail.len() == count {
            return Ok(
                if self.cycles_hold(&state.values, runtime, epoch, scenarios)? {
                    Step::Found
                } else {
                    Step::Conflict(vec![true; count])
                },
            );
        }
        let Some(place) = self.next_place(state) else {
            return Ok(Step::Conflict(vec![false; count]));
        };
        // Neighbours which crossed paints off this list share the blame when it runs out.
        let mut blame = self.conflict_set(place, state);
        state.cursor[place] = state.domains[place]
            .as_ref()
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?
            .list
            .len();
        let local = self.paints[place].local;
        loop {
            let index = {
                let domain = state.domains[place]
                    .as_ref()
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                let mut index = state.cursor[place];
                let mut found = None;
                while index > 0 {
                    index -= 1;
                    if domain.alive[index] {
                        found = Some(index);
                        break;
                    }
                }
                found
            };
            let Some(index) = index else {
                state.values[local] = self.targets[local].declaration.anchor;
                return Ok(Step::Conflict(blame));
            };
            state.cursor[place] = index;
            if *visited >= budget {
                return Ok(Step::OutOfBudget);
            }
            *visited += 1;
            let candidate = state.domains[place].as_ref().expect("domain").list[index];
            state.values[local] = candidate;
            apply_targets::<E>(self.targets(), runtime, &state.values)?;
            if let Some(conflict) =
                self.failed_condition(place, state, runtime, epoch, scenarios)?
            {
                for (other, &bit) in conflict.iter().enumerate() {
                    if other != place {
                        blame[other] |= bit;
                    }
                }
                continue;
            }
            state.assigned[place] = true;
            state.trail.push(place);
            state.marks[place] = state.log.len();
            let step = match self.propagate(state, Some(place), runtime, epoch, scenarios)? {
                Some(conflict) => Step::Conflict(conflict),
                None => self.solve(state, runtime, epoch, scenarios, visited, budget)?,
            };
            match step {
                Step::Found => return Ok(Step::Found),
                Step::OutOfBudget => return Ok(Step::OutOfBudget),
                Step::Conflict(conflict) => {
                    self.undo_to(state.marks[place], state);
                    state.trail.pop();
                    state.assigned[place] = false;
                    state.values[local] = self.targets[local].declaration.anchor;
                    if conflict[place] {
                        for (other, &bit) in conflict.iter().enumerate() {
                            if other != place {
                                blame[other] |= bit;
                            }
                        }
                        continue;
                    }
                    return Ok(Step::Conflict(conflict));
                }
            }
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
        let mut state = Search {
            values: self
                .targets
                .iter()
                .map(|target| target.declaration.anchor)
                .collect(),
            domains: (0..count).map(|_| None).collect(),
            assigned: vec![false; count],
            trail: Vec::new(),
            cursor: vec![0; count],
            marks: vec![0; count],
            log: Vec::new(),
            next_generation: 1,
        };
        if count == 0 {
            return Ok(Outcome::Found(state.values));
        }
        if !self.settled.is_empty()
            && scan_program_candidate_scoped(
                runtime,
                epoch,
                scenarios,
                0,
                ProgramEvaluationPhaseV1::Hard,
                ProgramCandidateCollectionV1::none(),
                ProgramCandidateScanV1::Constraints {
                    indices: &self.settled,
                    physical: Some(&self.component.physical),
                },
            )?
        {
            return Ok(Outcome::Impossible);
        }
        if self
            .propagate(&mut state, None, runtime, epoch, scenarios)?
            .is_some()
        {
            return Ok(Outcome::Impossible);
        }
        match self.solve(&mut state, runtime, epoch, scenarios, visited, budget)? {
            Step::Found => Ok(Outcome::Found(state.values)),
            Step::Conflict(_) => Ok(Outcome::Impossible),
            Step::OutOfBudget => Ok(Outcome::OutOfBudget),
        }
    }

    /// How far a placed paint is from what it wants there.
    fn missed<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        place: usize,
        values: &[Srgb8],
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<f64, Failure<E>> {
        apply_targets::<E>(self.targets, runtime, values)?;
        let paint = &self.paints[place];
        let target = &self.targets[paint.local];
        let (spots, _) = self.spots(paint, runtime, epoch, scenarios)?;
        Ok(paint
            .loss(target, &Known::new(target, values[paint.local]), &spots)
            .map_or(f64::INFINITY, miss))
    }

    /// A preference alone may displace a ground no further than its distance
    /// to neutral at the same lightness. This default is a design choice, not
    /// a perceptual threshold. A declared limit replaces it, and mandatory
    /// changes made by the ordinary solve are never undone by this policy.
    fn prefer(&mut self, place: usize, ink: Srgb8, current: &[Srgb8]) -> Vec<usize> {
        self.paints[place].favored = Some(ink);
        let mut changed = Vec::new();
        for i in 0..self.paints[place].grounds.len() {
            let ground = self.paints[place].grounds[i];
            let paint = &mut self.paints[ground];
            let target = &self.targets[paint.local];
            if target.declaration.max_delta_bits.is_some()
                || paint.favored.is_some()
                || paint.allowance.is_finite()
            {
                continue;
            }
            let color = current[paint.local];
            if target.has_explicit_tone() {
                paint.favored = Some(color);
            } else {
                let origin = target.source_anchor_lab;
                let [_, a, b] = origin;
                paint.allowance = squared_distance(lab(color), origin).max(a * a + b * b);
            }
            changed.push(ground);
        }
        changed
    }

    /// Paints which must differ from a neighbour of the same standing: on the
    /// same grounds, and both or neither with a declared tone.
    fn equals(&self) -> Vec<usize> {
        let toned = |place: usize| self.targets[self.paints[place].local].has_explicit_tone();
        let tied = |a: usize, b: usize| {
            toned(a) == toned(b)
                && (self.rules[a].iter().any(|rule| rule.other == b)
                    || self.strengths[a].iter().any(|rule| rule.other == b))
        };
        (0..self.paints.len())
            .filter(|&a| {
                self.paints[a].favored.is_none()
                    && (0..self.paints.len()).any(|b| {
                        b != a
                            && self.paints[b].favored.is_none()
                            && (toned(a) || self.paints[a].grounds == self.paints[b].grounds)
                            && tied(a, b)
                    })
            })
            .collect()
    }

    /// Lowers the largest concession among equals while the scene still holds.
    /// Everyone else, their ground included, stays where it is.
    fn balance<E: ProgramConstraintEvaluatorSetV1>(
        &mut self,
        mut values: Vec<Srgb8>,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
        visited: &mut u64,
        budget: u64,
    ) -> Result<Vec<Srgb8>, Failure<E>> {
        let equals = self.equals();
        if equals.is_empty() {
            return Ok(values);
        }
        for place in (0..self.paints.len()).filter(|place| !equals.contains(place)) {
            self.paints[place].favored = Some(values[self.paints[place].local]);
        }
        let mut worst = 0.0_f64;
        for &place in &equals {
            worst = worst.max(self.missed(place, &values, runtime, epoch, scenarios)?);
        }
        let mut least = 0.0;
        for _ in 0..BALANCE_STEPS {
            if worst <= least {
                break;
            }
            let reach = (least + worst) / 2.0;
            for &place in &equals {
                self.paints[place].reach = reach;
            }
            // A nicer split is not worth proving that none exists.
            let limit = budget.min(*visited + BALANCE_WORK);
            match self.place(runtime, epoch, scenarios, visited, limit)? {
                Outcome::Found(found) => {
                    worst = 0.0;
                    for &place in &equals {
                        worst = worst.max(self.missed(place, &found, runtime, epoch, scenarios)?);
                    }
                    values = found;
                }
                _ => least = reach,
            }
        }
        Ok(values)
    }

    /// The source colors of the group, when they break none of its limits.
    fn authored<E: ProgramConstraintEvaluatorSetV1>(
        &self,
        runtime: &mut ProgramEvaluationRuntimeV1<'_>,
        epoch: &ProgramEpochV1<E>,
        scenarios: NonEmptyScenarioSetV1<'_>,
    ) -> Result<Option<Vec<Srgb8>>, Failure<E>> {
        let values: Vec<Srgb8> = self
            .targets
            .iter()
            .map(|target| target.declaration.anchor)
            .collect();
        apply_targets::<E>(self.targets, runtime, &values)?;
        for paint in &self.paints {
            let target = &self.targets[paint.local];
            let source = values[paint.local];
            let (spots, _) = self.spots(paint, runtime, epoch, scenarios)?;
            if !target.search_domain().contains(source)
                || paint
                    .loss(target, &Known::new(target, source), &spots)
                    .is_none()
            {
                return Ok(None);
            }
        }
        let failed = scan_program_candidate_scoped(
            runtime,
            epoch,
            scenarios,
            0,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1::none(),
            ProgramCandidateScanV1::Constraints {
                indices: &self.component.constraints,
                physical: Some(&self.component.physical),
            },
        )?;
        Ok((!failed).then_some(values))
    }
}

pub(super) fn select<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
    observation: &observed::LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    budget: u64,
) -> Result<SearchResultV1, Failure<E>> {
    let shared_paints = observation.shared_paints;
    let mut group = Group::new(selection, component, shared_paints, epoch)?;
    let mut visited = 0;
    let mut first = group.place(runtime, epoch, scenarios, &mut visited, budget)?;
    if matches!(first, Outcome::Impossible) {
        // The ordinary list steps over narrow windows; look closer once.
        group.wide = true;
        first = group.place(runtime, epoch, scenarios, &mut visited, budget)?;
    }
    // The refused scene was examined even when no paint was ever placed.
    visited = visited.max(1);
    let completion = match &first {
        Outcome::OutOfBudget => CompletionV1::BudgetExhausted,
        _ => CompletionV1::Complete,
    };
    let mut values = match first {
        Outcome::Found(values) => Some(values),
        Outcome::Impossible => None,
        // The authored colors may already satisfy the scene.
        Outcome::OutOfBudget => group.authored(runtime, epoch, scenarios)?,
    };
    for place in 0..group.paints.len() {
        let Some(current) = &values else { break };
        let local = group.paints[place].local;
        let Some(preferred) = group.targets[local].declaration.preferred else {
            continue;
        };
        let changed = group.prefer(place, preferred, current);
        if current[local] == preferred {
            continue;
        }
        match group.place(runtime, epoch, scenarios, &mut visited, budget)? {
            Outcome::Found(found) => values = Some(found),
            _ => {
                group.paints[place].favored = None;
                for ground in changed {
                    group.paints[ground].favored = None;
                    group.paints[ground].allowance = f64::INFINITY;
                }
            }
        }
    }
    if let Some(found) = values.take() {
        values = Some(group.balance(found, runtime, epoch, scenarios, &mut visited, budget)?);
    }
    let mut reference_selections = None;
    if let Some(values) = &values {
        apply_targets::<E>(group.targets, runtime, values)?;
        reference_selections = observed::reports(selection, observation, runtime, epoch, values)?;
    }
    Ok(SearchResultV1 {
        values,
        reference_selections,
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

/// The accepted colors again, against every use and every case of the whole
/// program. A miss here is an error of the choice, never a scene to refuse.
pub(super) fn recheck<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    values: &[Srgb8],
) -> Result<(), Failure<E>> {
    for component in &selection.components {
        let local: Vec<Srgb8> = component
            .targets
            .iter()
            .map(|&target| values[target])
            .collect();
        let group = Group::new(selection, component, &[], epoch)?;
        for place in 0..group.paints.len() {
            let target = &group.targets[group.paints[place].local];
            if !target
                .search_domain()
                .contains(local[group.paints[place].local])
                || group.missed(place, &local, runtime, epoch, scenarios)? == f64::INFINITY
            {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            }
        }
    }
    apply::<E>(selection, runtime, values)
}
