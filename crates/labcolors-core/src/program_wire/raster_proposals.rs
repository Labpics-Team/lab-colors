//! Private V3 trials retain the accepted definition, including edited anchors.
use super::*;
use crate::program::{ConstraintIdV1, OccurrenceIdV1, TargetIdV1};
use crate::program_session::raster_proposals::RasterPaintConditions;
use ProgramRuntimeErrorV1 as Error;
use std::sync::Arc;

/// Programs for one comparison. Only the selected opacity ports change authority
/// during a physical trial. Every trial preserves the complete original hard graph.
pub struct ProgramRasterProposals {
    definition: ProgramRasterDefinition,
    paints: RasterPaintConditions,
    observed: Vec<(u32, f64)>,
}

/// Immutable accepted declaration. It can outlive the source revision during a renderer callback.
#[derive(Clone)]
pub struct ProgramRasterDefinition {
    bytes: Arc<Vec<u8>>,
    trial: Option<Arc<RasterTrial>>,
    stream_id: u32,
    graph_start: usize,
}

impl ProgramSessionV1 {
    /// Pin the declaration without retaining the mutable session.
    pub fn raster_definition(&self) -> Result<ProgramRasterDefinition, Error> {
        let template = self.scenes.as_ref().ok_or(Error::Update)?;
        Ok(ProgramRasterDefinition {
            bytes: template.bytes.clone(),
            trial: template.trial.clone(),
            stream_id: template.stream_id,
            graph_start: self.material_field.as_ref().map_or(0, |f| f.graph_start),
        })
    }
}

impl ProgramRasterDefinition {
    /// Derive registered output routes from the retained scalar-material graph.
    pub fn composition_layout(&self, roots: &[u32]) -> Result<ProgramCompositionLayout, Error> {
        if self.graph_start != 0 {
            return Err(Error::UnsupportedMaterialField);
        }
        self.draft()?.composition_layout(roots)
    }
    /// Open the accepted program with every selectable opacity supplied through its
    /// original port and the given intrinsic target pigments fixed. Equal repeated
    /// pins on a shared target have one condition. None means the conditions exceed
    /// the hard-section or constraint-id space of the admitted definition.
    pub fn composition_trial(
        &self,
        pigments: &[(u32, Srgb8)],
    ) -> Result<Option<ProgramSessionV1>, Error> {
        self.composition_trial_with_visible(pigments, None)
    }

    /// Constrain an optional visible emission as well as the intrinsic pigments of this trial.
    pub fn composition_trial_with_visible(
        &self,
        pigments: &[(u32, Srgb8)],
        visible: Option<(u32, Srgb8)>,
    ) -> Result<Option<ProgramSessionV1>, Error> {
        let pigments = canonical_pigments(pigments)?;
        let draft = self.draft()?;
        self.open_trial(
            draft.raster_constraint_space(),
            &pigments,
            visible.as_slice(),
            true,
        )
    }

    fn draft(&self) -> Result<crate::program::DraftV1, Error> {
        let mut draft =
            decode_program_wire(&self.bytes[self.graph_start..]).map_err(runtime_wire_error)?;
        if let Some(trial) = &self.trial {
            trial.apply(&mut draft);
        }
        Ok(draft)
    }

    fn open_trial(
        &self,
        space: (Option<u32>, usize),
        pigments: &[(u32, Srgb8)],
        visible: &[(u32, Srgb8)],
        observe_opacities: bool,
    ) -> Result<Option<ProgramSessionV1>, Error> {
        let inherited = self.trial.as_deref();
        let previous = inherited.map_or(&[][..], |trial| trial.pins.as_slice());
        let additions = pigments
            .iter()
            .map(|&(id, rgb)| RasterPin::Intrinsic(TargetIdV1::new(id), rgb))
            .chain(
                visible
                    .iter()
                    .map(|&(id, rgb)| RasterPin::Visible(OccurrenceIdV1::new(id), rgb)),
            )
            .filter(|pin| {
                previous
                    .binary_search_by_key(pin, |&(_, existing)| existing)
                    .is_err()
            });
        let count = additions.clone().count();
        let Some(first) = constraint_start(space, count) else {
            return Ok(None);
        };
        let mut pins = Vec::new();
        pins.try_reserve_exact(previous.len() + count)
            .map_err(|_| Error::ResourceExhausted)?;
        pins.extend_from_slice(previous);
        for (i, pin) in additions.enumerate() {
            pins.push((ConstraintIdV1::new(first + i as u32), pin));
        }
        pins.sort_unstable_by_key(|&(_, pin)| pin);
        let trial = Arc::new(RasterTrial {
            observe_opacities: observe_opacities
                || inherited.is_some_and(|other| other.observe_opacities),
            pins,
        });
        let compiled = compile_document(&self.bytes, |mut draft| {
            trial.apply(&mut draft);
            compile_draft(draft)
        })?;
        let mut session = compiled.instantiate(self.stream_id)?;
        session.scenes = Some(Box::new(scene_session::ScenePrograms::new(
            self.bytes.clone(),
            self.stream_id,
            Some(trial),
        )));
        Ok(Some(session))
    }

    /// Inspect the complete ready frames of the authored reference and current observation.
    pub fn raster_proposals(
        &self,
        reference: &ProgramSnapshotV1,
        ordinary: &ProgramSnapshotV1,
        observed: &[(u32, f64)],
    ) -> Result<ProgramRasterProposals, Error> {
        if [reference, ordinary].iter().any(|snapshot| {
            snapshot.state() != ProgramSnapshotStateV1::Ready
                || snapshot
                    .assessment_report()
                    .is_some_and(|report| report.stream_id() != self.stream_id)
        }) {
            return Err(Error::Update);
        }
        let draft = self.draft()?;
        let observed = sorted_observations(observed)?;
        let paints = draft.raster_conditions(reference, ordinary, &observed)?;
        Ok(ProgramRasterProposals {
            definition: self.clone(),
            paints,
            observed,
        })
    }
}

impl ProgramRasterProposals {
    /// A retained plan belongs to one accepted declaration, stream, inherited
    /// trial and set of observed material values. A new placement or surface
    /// still needs its own hard evaluation and a complete renderer readback.
    #[must_use]
    pub fn applies_to(&self, session: &ProgramSessionV1, observed: &[(u32, f64)]) -> bool {
        let Some(current) = &session.scenes else {
            return false;
        };
        if self.definition.stream_id != current.stream_id
            || self.definition.graph_start
                != session
                    .material_field
                    .as_ref()
                    .map_or(0, |field| field.graph_start)
            || !Arc::ptr_eq(&self.definition.bytes, &current.bytes)
            || !match (&self.definition.trial, &current.trial) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
            || self.observed.len() != observed.len()
        {
            return false;
        }
        self.observed == observed
            || (!observed.is_sorted_by_key(|row| row.0)
                && sorted_observations(observed).is_ok_and(|sorted| self.observed == sorted))
    }

    /// Visit one joint path between the registered physical pigments. Missing or
    /// mismatched endpoints invalidate this optional proposal. The caller reuses
    /// its existing pins buffer for each of the seven possible RGB8 subdivisions.
    pub(crate) fn source_step(
        &self,
        authored: &[(u32, Srgb8)],
        shift: u32,
        pins: &mut Vec<(u32, Srgb8)>,
    ) -> bool {
        let mut moved = false;
        pins.clear();
        for &(id, end) in authored {
            let changes = &self.paints.source_changes;
            let Ok(index) = changes.binary_search_by_key(&id, |row| row.0) else {
                return false;
            };
            let (_, start, saved) = changes[index];
            if saved != end {
                return false;
            }
            let from = start.bytes();
            let to = end.bytes();
            let source = Srgb8::new(std::array::from_fn(|i| {
                let delta = i16::from(to[i]) - i16::from(from[i]);
                (i16::from(from[i]) + delta / (1 << shift)) as u8
            }));
            moved |= source != start;
            pins.push((id, source));
        }
        moved
    }

    /// A single authored restoration first lets the graph choose pigments for
    /// the desired visible colours. Its inverse is a fallback witness.
    pub(crate) fn restoration_attempts(&self) -> impl Iterator<Item = RasterAction> {
        [
            (RasterAction::TryVisible, !self.paints.visible.is_empty()),
            (RasterAction::TryInverse, !self.paints.inverse.is_empty()),
        ]
        .into_iter()
        .filter_map(|(action, present)| present.then_some(action))
        .chain(
            self.paints
                .mixable
                .iter()
                .filter(|_| self.has_mixed_targets())
                .map(|&(inverse_target, _)| RasterAction::TryMixed { inverse_target }),
        )
    }

    pub(crate) fn has_mixed_targets(&self) -> bool {
        self.paints.mixable.len() >= 2
    }

    /// Evaluate the joint restoration conditions at the opacity tuple supplied by
    /// the selector. Fixed and observed opacity inputs keep their original authority.
    pub fn program_at_opacities(
        &self,
        action: RasterAction,
    ) -> Result<RasterPreparation<ProgramSessionV1>, Error> {
        self.open(action, true)
    }

    /// Construct an independent evaluation session only when the renderer requires this alternative.
    pub fn program(
        &self,
        action: RasterAction,
    ) -> Result<RasterPreparation<ProgramSessionV1>, Error> {
        self.open(action, action == RasterAction::TryOpacity)
    }

    fn open(
        &self,
        action: RasterAction,
        observe: bool,
    ) -> Result<RasterPreparation<ProgramSessionV1>, Error> {
        let retained_visible;
        let (pigments, visible): (&[_], &[_]) = match action {
            RasterAction::TryInverse => (&self.paints.inverse, &[]),
            RasterAction::TryVisible => (&[], &self.paints.visible),
            RasterAction::TryMixed { inverse_target } => {
                let Some(&(_, occurrence)) = self
                    .paints
                    .mixable
                    .iter()
                    .find(|(id, _)| *id == inverse_target)
                else {
                    return Ok(RasterPreparation::NotReady);
                };
                let source = self
                    .paints
                    .inverse
                    .iter()
                    .find(|(id, _)| *id == inverse_target)
                    .ok_or(Error::InternalInvariant)?;
                retained_visible = self
                    .paints
                    .visible
                    .iter()
                    .copied()
                    .filter(|(id, _)| *id != occurrence)
                    .collect::<Vec<_>>();
                (std::slice::from_ref(source), &retained_visible)
            }
            RasterAction::TryOpacity => (&[], &[]),
            _ => return Err(Error::Update),
        };
        if action != RasterAction::TryOpacity && pigments.is_empty() && visible.is_empty() {
            return Ok(RasterPreparation::NotReady);
        }
        let space = (self.paints.first_constraint, self.paints.capacity);
        Ok(
            match self
                .definition
                .open_trial(space, pigments, visible, observe)?
            {
                Some(session) => RasterPreparation::Ready(session),
                None => RasterPreparation::ProposalLimit,
            },
        )
    }
}

fn sorted_observations(observed: &[(u32, f64)]) -> Result<Vec<(u32, f64)>, Error> {
    let mut sorted = Vec::new();
    sorted
        .try_reserve_exact(observed.len())
        .map_err(|_| Error::ResourceExhausted)?;
    sorted.extend_from_slice(observed);
    sorted.sort_unstable_by_key(|row| row.0);
    if sorted.windows(2).any(|rows| rows[0].0 == rows[1].0)
        || sorted
            .iter()
            .any(|&(_, value)| crate::composition::AdmittedOpacityV1::new(value).is_err())
    {
        return Err(Error::Update);
    }
    Ok(sorted)
}

fn canonical_pigments(
    pigments: &[(u32, Srgb8)],
) -> Result<std::borrow::Cow<'_, [(u32, Srgb8)]>, Error> {
    use std::borrow::Cow;
    if pigments.windows(2).all(|pair| pair[0].0 < pair[1].0) {
        return Ok(Cow::Borrowed(pigments));
    }
    let mut sorted = Vec::new();
    sorted
        .try_reserve_exact(pigments.len())
        .map_err(|_| Error::ResourceExhausted)?;
    sorted.extend_from_slice(pigments);
    sorted.sort_unstable_by_key(|&(target, _)| target);
    sorted.dedup();
    if sorted.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(Error::Update);
    }
    Ok(Cow::Owned(sorted))
}

fn constraint_start((first, capacity): (Option<u32>, usize), count: usize) -> Option<u32> {
    if count == 0 {
        return Some(0);
    }
    let first = first?;
    (count <= capacity && first.checked_add(u32::try_from(count - 1).ok()?).is_some())
        .then_some(first)
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum RasterPin {
    Intrinsic(TargetIdV1, Srgb8),
    Visible(OccurrenceIdV1, Srgb8),
}

/// Scene specialization and rebranding read the source again; both replay these same conditions.
pub(super) struct RasterTrial {
    pins: Vec<(ConstraintIdV1, RasterPin)>,
    observe_opacities: bool,
}

impl RasterTrial {
    pub(super) fn apply(&self, draft: &mut crate::program::DraftV1) {
        if self.observe_opacities {
            draft.observe_selected_opacities();
        }
        for &(id, pin) in &self.pins {
            match pin {
                RasterPin::Intrinsic(target, rgb) => {
                    draft.require_raster_pigment(id, target, rgb);
                }
                RasterPin::Visible(occurrence, rgb) => {
                    draft.push_exact_visible_unary_hard(id, occurrence, rgb);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restoration_plan_belongs_to_the_accepted_graph_and_its_observed_materials()
    -> Result<(), Error> {
        let bytes = include_bytes!("../../tests/fixtures/visible-separation.lcpw");
        let mut session = compile_color_program(bytes)?.instantiate(8)?;
        let original = session.raster_definition()?;
        let backdrop = |value| [ProgramScenarioV1::new(9, vec![Srgb8::new([value; 3])])];
        let authored = session.update_observed(1, &backdrop(0))?;
        let ordinary = session.update_observed(2, &backdrop(20))?;
        let observations = [(7, 0.5), (2, 0.25)];
        let plan = original.raster_proposals(&authored, &ordinary, &observations)?;
        assert!(plan.applies_to(&session, &observations));
        assert!(plan.applies_to(&session, &[(2, 0.25), (7, 0.5)]));
        assert!(!plan.applies_to(&session, &[(2, 0.25), (7, 0.75)]));
        assert!(!plan.applies_to(&session, &[(7, 0.5), (7, 0.5)]));
        session.update_observed(3, &backdrop(40))?;
        assert!(plan.applies_to(&session, &observations));
        let inherited = original.composition_trial(&[])?.ok_or(Error::Update)?;
        assert!(!plan.applies_to(&inherited, &observations));
        let mut unrelated = compile_color_program(bytes)?.instantiate(17)?;
        let foreign = unrelated.update_observed(1, &backdrop(0))?;
        assert!(!plan.applies_to(&unrelated, &observations));
        assert!(
            original
                .raster_proposals(&authored, &foreign, &observations)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn authored_backtracking_reads_one_joint_path_at_most_seven_times() -> Result<(), Error> {
        let rgb = |v| Srgb8::new([v; 3]);
        // Two shared targets move in opposite directions. The external renderer
        // spills at the endpoint and at nearer inputs, or on every attempted step.
        let plan = ProgramRasterProposals {
            definition: compile_color_program(include_bytes!(
                "../../tests/fixtures/visible-separation.lcpw"
            ))?
            .instantiate(99)?
            .raster_definition()?,
            observed: vec![],
            paints: RasterPaintConditions {
                source_changes: vec![(4, rgb(0), rgb(255)), (7, rgb(255), rgb(0))],
                ..Default::default()
            },
        };
        let originals = [(4, rgb(255)), (7, rgb(0))];
        let mut pins = Vec::new();
        assert!(!plan.source_step(&[(4, rgb(240))], 1, &mut pins));
        assert!(!plan.source_step(&[(9, rgb(255))], 1, &mut pins));
        let ordinary = [0, 255];
        let make_image = |value| {
            SwatchRaster::new(2, 1, vec![value, 0, 4, 255, 7, 9, 8, 255]).ok_or(Error::Update)
        };
        let reference = make_image(180)?.into_reference().ok_or(Error::Update)?;
        let attempted = [255, 127, 63, 31, 15, 7, 3, 1];
        for (accept, count) in [(None, 8), (Some(63), 3), (Some(1), 8), (Some(255), 1)] {
            let mut reads = Vec::new();
            let selected = make_image(10)?.select_composition_with_restoration(
                MaterialFieldPreference::TowardReference(&reference),
                ordinary,
                RasterOpacityDomains::default(),
                RasterPigmentTrials {
                    reference_pigments: &originals,
                    ..Default::default()
                },
                Some(&plan),
                |_, proposal| {
                    let CompositionProposal::Pigments {
                        pins,
                        visible: None,
                    } = proposal
                    else {
                        return Err(Error::Update);
                    };
                    if pins.len() != 2 {
                        return Ok(RasterPreparation::NotReady);
                    }
                    let pair = [pins[0].1.bytes()[0], pins[1].1.bytes()[0]];
                    assert_eq!(u16::from(pair[0]) + u16::from(pair[1]), 255);
                    Ok(RasterPreparation::Ready(pair))
                },
                |pair, _| {
                    reads.push(pair[0]);
                    if Some(pair[0]) == accept {
                        return Ok(Some(make_image(70)?));
                    }
                    Ok(SwatchRaster::new(2, 1, vec![20, 0, 4, 255, 7, 9, 9, 255]))
                },
            )?;
            assert_eq!(reads, &attempted[..count]);
            let decision = accept.map_or(SwatchDecision::Incomparable, |_| {
                SwatchDecision::TowardReference
            });
            let frame = accept.map_or(ordinary, |v| [v, 255 - v]);
            assert_eq!((selected.decision, selected.frame), (decision, frame));
            assert_eq!(
                selected.field_relation(&reference, true),
                RasterFieldRelation::Incomparable
            );
        }
        Ok(())
    }

    #[test]
    fn inadmissible_authored_endpoint_can_have_an_admissible_partial_move() -> Result<(), Error> {
        let rgb = |value| Srgb8::new([value; 3]);
        let plan = ProgramRasterProposals {
            definition: compile_color_program(include_bytes!(
                "../../tests/fixtures/visible-separation.lcpw"
            ))?
            .instantiate(99)?
            .raster_definition()?,
            observed: vec![],
            paints: RasterPaintConditions {
                source_changes: vec![(4, rgb(60), rgb(72))],
                ..Default::default()
            },
        };
        let image = |value| {
            SwatchRaster::new(2, 1, vec![value, 0, 4, 255, 7, 9, 8, 255]).ok_or(Error::Update)
        };
        let goal = image(72)?.into_reference().ok_or(Error::Update)?;
        for (limited_at, decision) in [
            (None, SwatchDecision::TowardReference),
            (Some(72), SwatchDecision::SearchLimit),
            (Some(72), SwatchDecision::ProposalLimit),
            (Some(66), SwatchDecision::SearchLimit),
            (Some(66), SwatchDecision::ProposalLimit),
        ] {
            let mut prepared = Vec::new();
            let mut drawn = Vec::new();
            let selected = image(60)?.select_composition_with_restoration(
                MaterialFieldPreference::TowardReference(&goal),
                60,
                RasterOpacityDomains::default(),
                RasterPigmentTrials {
                    reference_pigments: &[(4, rgb(72))],
                    ..Default::default()
                },
                Some(&plan),
                |_, proposal| {
                    let CompositionProposal::Pigments {
                        pins: [(4, ink)],
                        visible: None,
                    } = proposal
                    else {
                        return Err(Error::Update);
                    };
                    let value = ink.bytes()[0];
                    prepared.push(value);
                    Ok(if Some(value) == limited_at {
                        match decision {
                            SwatchDecision::SearchLimit => RasterPreparation::SearchLimit,
                            _ => RasterPreparation::ProposalLimit,
                        }
                    } else if value > 63 {
                        RasterPreparation::NotReady
                    } else {
                        RasterPreparation::Ready(value)
                    })
                },
                |&value, _| {
                    drawn.push(value);
                    Ok(Some(image(value)?))
                },
            )?;
            let attempts: &[u8] = match limited_at {
                Some(72) => &[72],
                Some(66) => &[72, 66],
                _ => &[72, 66, 63],
            };
            assert_eq!(prepared, attempts);
            assert_eq!(
                drawn.as_slice(),
                if limited_at.is_some() { &[][..] } else { &[63] }
            );
            assert_eq!(selected.decision, decision);
            assert_eq!(selected.frame, drawn.first().copied().unwrap_or(60));
        }
        Ok(())
    }

    #[test]
    fn exact_joint_proposals_use_the_returned_complete_field_and_the_authored_material_rank()
    -> Result<(), Error> {
        let compiled = compile_color_program(include_bytes!(
            "../../tests/fixtures/visible-separation.lcpw"
        ))?;
        let plan = ProgramRasterProposals {
            definition: compiled.instantiate(1)?.raster_definition()?,
            observed: vec![],
            paints: RasterPaintConditions {
                inverse: vec![(10, Srgb8::new([48; 3]))],
                visible: vec![(9, Srgb8::new([24; 3]))],
                ..Default::default()
            },
        };
        let image = |left, right| {
            SwatchRaster::new(2, 1, vec![left, 17, 81, 255, right, 91, 25, 255])
                .ok_or(Error::Update)
        };
        let goal = image(42, 100)?.into_reference().ok_or(Error::Update)?;
        use crate::appearance::OpacityInputId;
        use crate::program_session::{OpacityAlternativesV1, OpacityInput};
        let run = |inverse: Option<u8>,
                   visible: Option<u8>,
                   regular: Option<u8>,
                   other: Option<u8>,
                   partial: u8| {
            let domains = RasterOpacityDomains::new(vec![OpacityInput::selected(
                OpacityInputId::new(15),
                0.0,
                OpacityAlternativesV1::Unorm8 {
                    from: 0,
                    through: u8::MAX,
                },
            )]);
            image(0, 100)?.select_composition_with_restoration(
                MaterialFieldPreference::TowardReference(&goal),
                0,
                domains,
                RasterPigmentTrials::default(),
                Some(&plan),
                |choice, proposal| {
                    let (_, alpha) = choice.ports().next().ok_or(Error::Update)?;
                    let id = match proposal {
                        CompositionProposal::Restore(RasterAction::TryInverse) => {
                            assert_eq!(alpha, 0.);
                            inverse
                        }
                        CompositionProposal::Restore(RasterAction::TryVisible) => {
                            assert_eq!(alpha, 0.);
                            visible
                        }
                        CompositionProposal::Pigments { .. } => {
                            if alpha == 0. {
                                regular
                            } else {
                                other
                            }
                        }
                        _ => return Err(Error::Update),
                    };
                    Ok(match id {
                        None => RasterPreparation::NotReady,
                        Some(5) => RasterPreparation::SearchLimit,
                        Some(6) => RasterPreparation::ProposalLimit,
                        Some(value) => RasterPreparation::Ready(value),
                    })
                },
                |&id, _| match id {
                    1 | 2 => Ok(Some(image(42, 100)?)),
                    3 => Ok(Some(image(42, 99)?)), // spill at the second position
                    4 => Ok(Some(image(partial, 100)?)),
                    _ => Err(Error::Update),
                },
            )
        };
        // Identical physical frames from independent proposals need no tie-break.
        let restored = run(Some(1), Some(1), Some(1), Some(2), 20)?;
        assert_eq!(
            (restored.decision, restored.frame),
            (SwatchDecision::Restored, 1)
        );
        assert_eq!(
            restored.field_relation(&goal, true),
            RasterFieldRelation::NotDirtier
        );
        assert_eq!(
            restored.field_relation(&goal, false),
            RasterFieldRelation::Unavailable
        );
        // One visible restoration request has two ways to find its witness.
        // The inverse is consulted only when the authored graph did not restore the field.
        for (inverse, visible, selected) in [(1, 2, 2), (2, 1, 1), (1, 3, 1)] {
            let chosen = run(Some(inverse), Some(visible), None, None, 20)?;
            assert_eq!(
                (chosen.decision, chosen.frame),
                (SwatchDecision::Restored, selected)
            );
        }
        for input in [5, 6] {
            for (inverse, visible) in [(input, 1), (1, input)] {
                let chosen = run(Some(inverse), Some(visible), None, None, 20)?;
                assert_eq!(
                    (chosen.decision, chosen.frame),
                    (SwatchDecision::Restored, 1)
                );
            }
            let partial = run(Some(input), Some(3), None, Some(4), 20)?;
            assert_eq!(
                (partial.decision, partial.frame),
                (SwatchDecision::TowardReference, 4)
            );
        }
        // An independently admitted assignment at the same best material ranks
        // still competes, even when it renders the same registered field.
        for (selected, regular) in [(1, 2), (2, 1)] {
            let ambiguous = run(None, Some(selected), Some(regular), None, 20)?;
            assert_eq!(
                (ambiguous.decision, ambiguous.frame),
                (SwatchDecision::AmbiguousComposition, 0)
            );
        }
        for (limited, decision) in [
            (5, SwatchDecision::SearchLimit),
            (6, SwatchDecision::ProposalLimit),
        ] {
            let pending = run(None, Some(1), Some(limited), None, 20)?;
            assert_eq!((pending.decision, pending.frame), (decision, 0));
        }
        // One-pixel spill cannot win. Preserve the ordinary partial and exact
        // material-only search, even when both extra hints were admitted.
        let partial = run(Some(3), Some(3), None, Some(4), 20)?;
        assert_eq!(
            (partial.decision, partial.frame),
            (SwatchDecision::TowardReference, 4)
        );
        assert_eq!(
            partial.field_relation(&goal, true),
            RasterFieldRelation::Incomparable
        );
        let later = run(Some(3), None, None, Some(2), 20)?;
        assert_eq!((later.decision, later.frame), (SwatchDecision::Restored, 2));
        Ok(())
    }

    #[test]
    fn partial_restorations_compete_with_actual_registered_material_and_backtracking_fields()
    -> Result<(), Error> {
        use crate::appearance::OpacityInputId;
        use crate::program_session::{OpacityAlternativesV1, OpacityInput};
        use SwatchDecision::*;
        let rgb = |v| Srgb8::new([v; 3]);
        let plan = ProgramRasterProposals {
            definition: compile_color_program(include_bytes!(
                "../../tests/fixtures/visible-separation.lcpw"
            ))?
            .instantiate(9)?
            .raster_definition()?,
            paints: RasterPaintConditions {
                visible: vec![(9, rgb(100))],
                inverse: vec![(4, rgb(100))],
                source_changes: vec![(4, rgb(90), rgb(100))],
                ..Default::default()
            },
            observed: vec![],
        };
        // Two different colours. Only their red channels vary.
        let image = |a, b, alpha| {
            SwatchRaster::new(2, 1, vec![a, 17, 24, 255, b, 124, 118, alpha]).ok_or(Error::Update)
        };
        let goal = image(100, 150, 255)?
            .into_reference()
            .ok_or(Error::Update)?;
        let run = |first: u8, second: u8, material: Option<(u8, u8)>, refine: bool| {
            let mut ordinary_attempts = 0;
            let mut read = Vec::new();
            let domains = if material.is_some() {
                RasterOpacityDomains::new(vec![OpacityInput::selected(
                    OpacityInputId::new(1),
                    0.,
                    OpacityAlternativesV1::Unorm8 {
                        from: 0,
                        through: 255,
                    },
                )])
            } else {
                RasterOpacityDomains::default()
            };
            let originals = [(4, rgb(100))];
            let selected = image(90, 140, 255)?.select_composition_with_restoration(
                MaterialFieldPreference::TowardReference(&goal),
                0,
                domains,
                RasterPigmentTrials {
                    reference_pigments: if refine { &originals } else { &[] },
                    ..Default::default()
                },
                Some(&plan),
                |ports, trial| {
                    Ok(match trial {
                        CompositionProposal::Restore(RasterAction::TryVisible) => {
                            RasterPreparation::Ready(first)
                        }
                        CompositionProposal::Restore(RasterAction::TryInverse) => {
                            RasterPreparation::Ready(second)
                        }
                        CompositionProposal::Pigments {
                            pins: [(4, color)], ..
                        } if color.bytes()[0] == 95 => RasterPreparation::Ready(9),
                        CompositionProposal::Pigments { pins: [], .. } if material.is_some() => {
                            let (_, alpha) = ports.ports().next().ok_or(Error::Update)?;
                            let (at, frame) = material.ok_or(Error::Update)?;
                            ordinary_attempts += 1;
                            if alpha == f64::from(at) / 255. {
                                RasterPreparation::Ready(frame)
                            } else {
                                RasterPreparation::NotReady
                            }
                        }
                        _ => RasterPreparation::NotReady,
                    })
                },
                |&id, _| {
                    read.push(id);
                    Ok(Some(match id {
                        1 | 4 => image(100, 149, 255)?,
                        2 => image(99, 149, 255)?,
                        3 => image(99, 150, 255)?,
                        5 => image(100, 150, 254)?,
                        6 => return Ok(None),
                        7 => image(100, 150, 255)?,
                        8 => image(91, 141, 255)?,
                        9 => image(95, 145, 255)?,
                        _ => return Err(Error::Update),
                    }))
                },
            )?;
            if selected.decision == TowardReference {
                assert_eq!(
                    selected.field_relation(&goal, true),
                    RasterFieldRelation::Incomparable
                );
            }
            Ok::<_, Error>((selected.decision, selected.frame, ordinary_attempts, read))
        };
        for (a, b, expected, id) in [
            (1, 2, TowardReference, 1),
            (2, 1, TowardReference, 1),
            (1, 3, AmbiguousComposition, 0),
            (3, 1, AmbiguousComposition, 0),
            (1, 4, TowardReference, 1),
            (4, 1, TowardReference, 4),
            (5, 2, TowardReference, 2),
            (6, 2, TowardReference, 2),
        ] {
            assert_eq!(run(a, b, None, false)?, (expected, id, 0, vec![a, b]));
        }
        // At the same best rank, an independent equal rendering with different
        // physical paints remains ambiguous; an exact readback wins outright.
        assert_eq!(
            run(1, 2, Some((0, 4)), false)?,
            (AmbiguousComposition, 0, 1, vec![1, 2, 4])
        );
        assert_eq!(
            run(1, 3, Some((0, 7)), false)?,
            (Restored, 7, 1, vec![1, 3, 7])
        );
        // Reach the last physical byte; a rank-zero partial dominates this lesser field.
        assert_eq!(
            run(1, 2, Some((255, 8)), false)?,
            (TowardReference, 1, 256, vec![1, 2, 8])
        );
        assert_eq!(
            run(8, 6, None, true)?,
            (TowardReference, 9, 0, vec![8, 6, 9])
        );
        Ok(())
    }

    #[test]
    fn placed_trials_keep_the_source_emission_and_observed_material_after_rebranding()
    -> Result<(), Error> {
        let black = Srgb8::new([0; 3]);
        let source = Srgb8::new([80; 3]);
        let visible = Srgb8::new([40; 3]);
        let graph = AuthoredColorGraph {
            roles: vec![AuthoredColorRole {
                name: "stroke".into(),
                anchor: Srgb8::new([160; 3]),
                fixed: false,
                neutral: true,
            }],
            nodes: vec![
                AuthoredColorNode::Input {
                    name: "canvas".into(),
                    reference: Some(black),
                },
                AuthoredColorNode::Use {
                    role: 0,
                    backdrop: 0,
                    opacity: 0.5,
                    contrast: None,
                    tone: None,
                },
            ],
            relations: vec![],
        };
        let mut options = AuthoredColorOptions::default();
        options.opacity_ports.insert(1, 0);
        options
            .selected_opacities
            .insert(0, AuthoredOpacityChoice::values(0.5, vec![1.0])?);
        let encoded = graph.encode_with_options(&[1], true, &options)?;
        let occurrence = encoded.occurrences[0].1;
        let target = encoded.anchor_targets[0].1;
        let opacity = encoded.selected_opacity_ports[0].1;
        let definition = compile_color_program(&encoded.composition.bytes)?
            .instantiate(3)?
            .raster_definition()?;
        let mut trial = definition
            .composition_trial_with_visible(&[(target, source)], Some((occurrence, visible)))?
            .ok_or(Error::Compile)?;
        let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 2, 1)?);
        let pixels = grid.own_rgba8(vec![0, 0, 0, 255, 255, 255, 255, 255])?;
        let left = grid.rectangle(0, 0, 1, 1)?;
        let right = grid.rectangle(1, 0, 1, 1)?;
        let check = |session: &mut ProgramSessionV1,
                     rev,
                     area: &ProgramPixelAreaV1,
                     alpha,
                     expected|
         -> Result<(), Error> {
            let frame = session.prepare_placed_pixels_with_opacities(
                rev,
                &grid,
                &[pixels.input()],
                &[(occurrence, area)],
                &[(opacity, alpha)],
            )?;
            assert_eq!(frame.snapshot().state(), expected);
            if expected == ProgramSnapshotStateV1::Ready {
                assert_eq!(frame.snapshot().outputs()[0].source(), source);
                assert_eq!(frame.snapshot().outputs()[0].opacity(), alpha);
            }
            frame.commit();
            Ok(())
        };
        check(&mut trial, 1, &left, 0.5, ProgramSnapshotStateV1::Ready)?;
        check(
            &mut trial,
            2,
            &right,
            0.5,
            ProgramSnapshotStateV1::Unsatisfied,
        )?;
        check(
            &mut trial,
            3,
            &left,
            1.0,
            ProgramSnapshotStateV1::Unsatisfied,
        )?;
        let mut edited = trial
            .with_anchors(&[(target, black)])?
            .ok_or(Error::Update)?;
        check(&mut edited, 1, &left, 0.5, ProgramSnapshotStateV1::Ready)?;
        let retained = edited.raster_definition()?;
        let mut derived = retained
            .open_trial(
                (None, 0),
                &[(target, source)],
                &[(occurrence, visible)],
                true,
            )?
            .ok_or(Error::Compile)?;
        for (source, visible) in [(black, visible), (source, black)] {
            assert!(
                retained
                    .open_trial(
                        (None, 0),
                        &[(target, source)],
                        &[(occurrence, visible)],
                        true
                    )?
                    .is_none()
            );
        }
        check(
            &mut derived,
            1,
            &right,
            0.5,
            ProgramSnapshotStateV1::Unsatisfied,
        )?;
        Ok(())
    }

    #[test]
    fn authored_ready_pigments_address_physical_targets_once_across_nested_uses()
    -> Result<(), Error> {
        let charcoal = Srgb8::new([40; 3]);
        let gray = Srgb8::new([80; 3]);
        let role = |name: &str, fixed| AuthoredColorRole {
            name: name.into(),
            anchor: charcoal,
            fixed,
            neutral: false,
        };
        let paint = |role, backdrop, opacity| AuthoredColorNode::Use {
            role,
            backdrop,
            opacity,
            contrast: None,
            tone: None,
        };
        let graph = AuthoredColorGraph {
            roles: vec![
                role("shared", false),
                role("brand", true),
                role("menu", false),
            ],
            nodes: vec![
                AuthoredColorNode::Input {
                    name: "canvas".into(),
                    reference: Some(gray),
                },
                paint(0, 0, 1.0),
                paint(0, 1, 1.0),
                paint(1, 0, 1.0),
                paint(2, 0, 1.0),
            ],
            relations: vec![],
        };
        let mut options = AuthoredColorOptions::default();
        options.shared_paints.insert(2, 1);
        options
            .role_palettes
            .insert(2, AuthoredPigmentPalette::new(vec![charcoal, gray])?);
        let wire = graph.encode_with_options(&[2, 3, 4], true, &options)?;
        let session = compile_color_program(&wire.composition.bytes)?.instantiate(1)?;
        let shared: Vec<_> = wire
            .occurrences
            .iter()
            .filter_map(|&(node, id)| (node == 1 || node == 2).then_some(id))
            .collect();
        let mut uses = session.raster_visible_occurrences();
        uses.sort();
        let mut expected = shared.clone();
        expected.sort();
        assert_eq!(uses, expected);
        let target = wire
            .anchor_targets
            .iter()
            .find(|(role, _)| *role == 0)
            .ok_or(Error::Compile)?
            .1;
        let mut reads = 0;
        let nominations = session.raster_reference_pigments(|id| {
            assert!(shared.contains(&id));
            reads += 1;
            Some((charcoal, gray))
        });
        assert_eq!(nominations, [(target, charcoal)]);
        assert_eq!(reads, 1);
        assert!(
            session
                .raster_reference_pigments(|_| Some((charcoal, charcoal)))
                .is_empty()
        );
        assert!(session.raster_reference_pigments(|_| None).is_empty());
        Ok(())
    }

    #[test]
    fn a_pinned_pigment_preserves_the_authored_source_set_and_recourse() -> Result<(), Error> {
        let anchor = Srgb8::new([80; 3]);
        let near = Srgb8::new([82; 3]);
        let far = Srgb8::new([240; 3]);
        let graph = AuthoredColorGraph {
            roles: vec![AuthoredColorRole {
                name: "ink".into(),
                anchor,
                fixed: false,
                neutral: false,
            }],
            nodes: vec![
                AuthoredColorNode::Input {
                    name: "paper".into(),
                    reference: Some(anchor),
                },
                AuthoredColorNode::Use {
                    role: 0,
                    backdrop: 0,
                    opacity: 0.5,
                    contrast: None,
                    tone: None,
                },
            ],
            relations: vec![],
        };
        let mut options = AuthoredColorOptions::default();
        options
            .role_palettes
            .insert(0, AuthoredPigmentPalette::new(vec![anchor, near, far])?);
        options.role_limits.insert(
            0,
            AuthoredRoleLimits {
                max_change: Some(0.1),
                ..Default::default()
            },
        );
        let encoded = graph.encode_with_options(&[1], true, &options)?;
        let target = encoded.anchor_targets[0].1;
        let source = compile_color_program(&encoded.composition.bytes)?
            .instantiate(5)?
            .raster_definition()?;
        let observed = [ProgramScenarioV1::new(4, vec![anchor])];
        for (rgb, state) in [
            (near, ProgramSnapshotStateV1::Ready),
            (Srgb8::new([81; 3]), ProgramSnapshotStateV1::Unsatisfied),
            (far, ProgramSnapshotStateV1::Unsatisfied),
        ] {
            let mut trial = source
                .composition_trial(&[(target, rgb)])?
                .ok_or(Error::Compile)?;
            let frame = trial.update_observed(1, &observed)?;
            assert_eq!(frame.state(), state);
            if state == ProgramSnapshotStateV1::Ready {
                assert_eq!(frame.outputs()[0].source(), near);
            }
        }
        Ok(())
    }

    #[test]
    fn composition_trial_preserves_original_constraints_and_shared_target_ids() -> Result<(), Error>
    {
        let definition = compile_color_program(include_bytes!(
            "../../tests/fixtures/visible-separation.lcpw"
        ))?
        .instantiate(8)?
        .raster_definition()?;
        let black = Srgb8::new([0; 3]);
        let gray = Srgb8::new([48; 3]);
        let scene = [ProgramScenarioV1::new(9, vec![black])];
        let mut trial = definition
            .composition_trial(&[(10, gray), (10, gray)])?
            .expect("capacity for one pigment");
        let frame = trial.update_observed(1, &scene)?;
        assert_eq!(frame.state(), ProgramSnapshotStateV1::Ready);
        assert_eq!(frame.outputs()[0].slot(), 7);
        assert_eq!(frame.outputs()[0].source(), gray);
        assert_eq!(frame.outputs()[0].opacity(), 0.5);

        let mut unreadable = definition
            .composition_trial(&[(10, black)])?
            .expect("capacity for one pigment");
        assert_eq!(
            unreadable.update_observed(1, &scene)?.state(),
            ProgramSnapshotStateV1::Unsatisfied
        );
        assert!(matches!(
            definition.composition_trial(&[(10, black), (10, gray)]),
            Err(Error::Update)
        ));
        Ok(())
    }
}
