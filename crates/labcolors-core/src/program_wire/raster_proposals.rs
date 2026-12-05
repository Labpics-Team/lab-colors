//! Private V3 trials retain the accepted definition, including edited anchors.
use super::*;
use crate::program::{ConstraintIdV1, OccurrenceIdV1, TargetIdV1};
use crate::program_session::raster_proposals::RasterPaintConditions;
use ProgramRuntimeErrorV1 as Error;

/// Programs for one comparison. Only the selected opacity ports change authority
/// during a physical trial. Every trial preserves the complete original hard graph.
pub struct ProgramRasterProposals<'a> {
    definition: &'a ProgramRasterDefinition,
    paints: RasterPaintConditions,
}

/// Immutable accepted declaration. It can outlive the source revision during a renderer callback.
pub struct ProgramRasterDefinition {
    bytes: std::sync::Arc<Vec<u8>>,
    stream_id: u32,
    graph_start: usize,
}

impl ProgramSessionV1 {
    /// Pin the declaration without retaining the mutable session.
    pub fn raster_definition(&self) -> Result<ProgramRasterDefinition, Error> {
        let template = self.scenes.as_ref().ok_or(Error::Update)?;
        Ok(ProgramRasterDefinition {
            bytes: template.bytes.clone(),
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
        decode_program_wire(&self.bytes)
            .map_err(runtime_wire_error)?
            .composition_layout(roots)
    }
    /// Open the accepted program with every selectable opacity supplied through its
    /// original port and the given intrinsic target pigments fixed. Equal repeated
    /// pins on a shared target have one condition. None means the conditions exceed
    /// the hard-section or constraint-id space of the admitted definition.
    pub fn composition_trial(
        &self,
        pigments: &[(u32, Srgb8)],
    ) -> Result<Option<ProgramSessionV1>, Error> {
        let pigments = canonical_pigments(pigments)?;
        let draft =
            decode_program_wire(&self.bytes[self.graph_start..]).map_err(runtime_wire_error)?;
        let Some(first) = constraint_start(draft.raster_constraint_space(), pigments.len()) else {
            return Ok(None);
        };
        let compile = |draft| PaintPins::Intrinsic(&pigments).compile(draft, first, true);
        let compiled = if self.graph_start == 0 {
            compile(draft)?
        } else {
            // Preserve the declared coordinate binding around its graph.
            compile_document(&self.bytes, compile)?
        };
        compiled.instantiate(self.stream_id).map(Some)
    }

    /// Inspect the complete ready frames of the authored reference and current observation.
    pub fn raster_proposals<'a>(
        &'a self,
        reference: &ProgramSnapshotV1,
        ordinary: &ProgramSnapshotV1,
        observed: &[(u32, f64)],
    ) -> Result<ProgramRasterProposals<'a>, Error> {
        let draft =
            decode_program_wire(&self.bytes[self.graph_start..]).map_err(runtime_wire_error)?;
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
        let pins = match action {
            RasterAction::TryInverse => PaintPins::Intrinsic(&self.paints.inverse),
            RasterAction::TryVisible => PaintPins::Visible(&self.paints.visible),
            RasterAction::TryOpacity => PaintPins::Intrinsic(&[]),
            _ => return Err(Error::Update),
        };
        let observe = action == RasterAction::TryOpacity;
        if !observe && pins.values().is_empty() {
            return Ok(RasterPreparation::NotReady);
        }
        let space = (self.paints.first_constraint, self.paints.capacity);
        let Some(first) = constraint_start(space, pins.values().len()) else {
            return Ok(RasterPreparation::ProposalLimit);
        };
        let compiled = compile_document(&self.definition.bytes, |draft| {
            pins.compile(draft, first, observe)
        })?;
        Ok(RasterPreparation::Ready(
            compiled.instantiate(self.definition.stream_id)?,
        ))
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

enum PaintPins<'a> {
    Intrinsic(&'a [(u32, Srgb8)]),
    Visible(&'a [(u32, Srgb8)]),
}

impl PaintPins<'_> {
    fn values(&self) -> &[(u32, Srgb8)] {
        match self {
            Self::Intrinsic(values) | Self::Visible(values) => values,
        }
    }

    fn compile(
        &self,
        mut draft: crate::program::DraftV1,
        first: u32,
        observe_opacities: bool,
    ) -> Result<CompiledProgramV1, Error> {
        if observe_opacities {
            draft.observe_selected_opacities();
        }
        for (i, &(subject, rgb)) in self.values().iter().enumerate() {
            let id = ConstraintIdV1::new(first + i as u32);
            match self {
                Self::Intrinsic(_) => {
                    draft.push_exact_intrinsic_unary_hard(id, TargetIdV1::new(subject), rgb);
                }
                Self::Visible(_) => {
                    draft.push_exact_visible_unary_hard(id, OccurrenceIdV1::new(subject), rgb);
                }
            }
        }
        compile_draft(draft)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
