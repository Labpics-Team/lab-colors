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
    first_constraint: Option<u32>,
    capacity: usize,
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
            draft
                .inner
                .raster_conditions(selections(reference), selections(ordinary), observed)?;
        let (first_constraint, capacity) = draft.inner.raster_constraint_space();
        Ok(ProgramRasterProposals {
            definition: self,
            first_constraint,
            capacity,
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
        let constraints: &[(u32, Srgb8)] = match action {
            RasterAction::TryInverse => &self.paints.inverse,
            RasterAction::TryVisible => &self.paints.visible,
            RasterAction::TryOpacity => &[],
            _ => return Err(Error::Update),
        };
        if action != RasterAction::TryOpacity && constraints.is_empty() {
            return Ok(RasterPreparation::NotReady);
        }
        let start = self.first_constraint.unwrap_or(0);
        if !constraints.is_empty()
            && (self.first_constraint.is_none()
                || start.checked_add(constraints.len() as u32).is_none()
                || constraints.len() > self.capacity)
        {
            return Ok(RasterPreparation::ProposalLimit);
        }
        let compiled = compile_document(&self.definition.bytes, |mut draft| {
            if action == RasterAction::TryOpacity {
                draft.inner.observe_selected_materials();
            }
            for (index, &(subject, expected)) in constraints.iter().enumerate() {
                let id = ConstraintIdV1::new(start + index as u32);
                if action == RasterAction::TryInverse {
                    draft.push_exact_intrinsic_unary_hard(id, TargetIdV1::new(subject), expected);
                } else {
                    draft.push_exact_visible_unary_hard(id, OccurrenceIdV1::new(subject), expected);
                }
            }
            compile_draft(draft)
        })?;
        Ok(RasterPreparation::Ready(
            compiled.instantiate(self.definition.stream_id)?,
        ))
    }
}
