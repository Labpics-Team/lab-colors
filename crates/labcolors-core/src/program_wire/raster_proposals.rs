//! Private V3 trials retain the accepted definition, including edited anchors.
use super::*;
use crate::program::{ConstraintIdV1, OccurrenceIdV1, TargetIdV1};
use crate::program_session::raster_proposals::RasterPaintConditions;
use ProgramRuntimeErrorV1 as Error;
use std::sync::Arc;

/// Programs for one comparison. Only the selected opacity ports change authority
/// during a physical trial. Every trial preserves the complete original hard graph.
pub struct ProgramRasterProposals<'a> {
    definition: &'a ProgramRasterDefinition,
    paints: RasterPaintConditions,
}

/// Immutable accepted declaration. It can outlive the source revision during a renderer callback.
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
    pub fn raster_proposals<'a>(
        &'a self,
        reference: &ProgramSnapshotV1,
        ordinary: &ProgramSnapshotV1,
        observed: &[(u32, f64)],
    ) -> Result<ProgramRasterProposals<'a>, Error> {
        let draft = self.draft()?;
        fn selections(snapshot: &ProgramSnapshotV1) -> &[ProgramReferenceSelectionV1] {
            snapshot
                .assessment_report()
                .map(|report| report.reference_selections())
                .unwrap_or_default()
        }
        let paints =
            draft.raster_conditions(selections(reference), selections(ordinary), observed)?;
        Ok(ProgramRasterProposals {
            definition: self,
            paints,
        })
    }
}

impl ProgramRasterProposals<'_> {
    /// Construct an independent evaluation session only when the renderer requires this alternative.
    pub fn program(
        &self,
        action: RasterAction,
    ) -> Result<RasterPreparation<ProgramSessionV1>, Error> {
        let (pigments, visible, observe): (&[_], &[_], _) = match action {
            RasterAction::TryInverse => (&self.paints.inverse, &[], false),
            RasterAction::TryVisible => (&[], &self.paints.visible, false),
            RasterAction::TryOpacity => (&[], &[], true),
            _ => return Err(Error::Update),
        };
        if !observe && pigments.is_empty() && visible.is_empty() {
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
                    draft.push_exact_intrinsic_unary_hard(id, target, rgb);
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
