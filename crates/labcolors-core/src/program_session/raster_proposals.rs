//! Derive additional conditions from the admitted graph and its two ready reports.
use super::*;
use crate::program_wire::{
    ProgramReferenceSelectionV1, ProgramRuntimeErrorV1 as Error, ProgramSnapshotV1,
    raster_paint_proposal,
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct RasterPaintConditions {
    pub(crate) inverse: Vec<(u32, Srgb8)>,
    pub(crate) visible: Vec<(u32, Srgb8)>,
    /// Physical targets admitting both approaches and their designated visible occurrences.
    pub(crate) mixable: Vec<(u32, u32)>,
    /// Changes in the physical source of registered terminal paints, ordered by target.
    pub(crate) source_changes: Vec<(u32, Srgb8, Srgb8)>,
    pub(crate) first_constraint: Option<u32>,
    pub(crate) capacity: usize,
}

impl CoreProgramDraftV1 {
    // The retained trial still verifies its hard intrinsic constraint. When its
    // pigment is in the original source domain, only that one value needs a search.
    pub(crate) fn restrict_raster_pigment(&mut self, target: TargetId, rgb: Srgb8) {
        if let Some(Target {
            intent: TargetIntentV1::Computed(declaration),
            ..
        }) = self
            .program
            .targets
            .iter_mut()
            .find(|entry| entry.id == target)
        {
            declaration.restrict_to_authored_source(rgb);
        }
    }

    pub(crate) fn raster_conditions(
        &self,
        reference: &ProgramSnapshotV1,
        ordinary: &ProgramSnapshotV1,
        observed: &[(u32, f64)],
    ) -> Result<RasterPaintConditions, Error> {
        let program = &self.program;
        fn selections(snapshot: &ProgramSnapshotV1) -> &[ProgramReferenceSelectionV1] {
            snapshot
                .assessment_report()
                .map(|report| report.reference_selections())
                .unwrap_or_default()
        }
        let expected: HashMap<_, _> = selections(reference)
            .iter()
            .filter_map(|s| {
                Some((
                    (s.target_id(), s.occurrence_id()),
                    s.cases().first()?.actual_visible(),
                ))
            })
            .collect();
        let occurrences: HashMap<_, _> = program
            .occurrences
            .iter()
            .map(|o| (o.id.value(), o))
            .collect();
        let nested: HashSet<_> = program
            .surfaces
            .iter()
            .filter_map(|s| match s {
                Surface::FromOccurrence { id, .. } => Some(id.value()),
                Surface::Input { .. } => None,
            })
            .collect();
        let inputs: HashMap<_, _> = program
            .opacities
            .iter()
            .map(|p| (p.id.value(), p))
            .collect();
        let paints: HashMap<_, _> = program
            .paints
            .iter()
            .map(|&p| match p {
                Paint::Solid { id, .. } | Paint::Opacity { id, .. } => (id.value(), p),
            })
            .collect();
        let mut constraints = RasterPaintConditions::default();
        // Terminal paints expose their straight source independently of their alpha.
        // Follow the same local paint through its opacity wrappers to the owning target.
        for output in &program.outputs {
            let mut paint = output.paint;
            while let Some(Paint::Opacity { source, .. }) = paints.get(&paint.value()) {
                paint = *source;
            }
            let Some(Paint::Solid { target, .. }) = paints.get(&paint.value()) else {
                continue;
            };
            let source = |snapshot: &ProgramSnapshotV1| {
                let outputs = snapshot.outputs();
                let index = outputs
                    .binary_search_by_key(&output.output.value(), |row| row.slot())
                    .ok()?;
                Some(outputs[index].source())
            };
            if let (Some(before), Some(goal)) = (source(ordinary), source(reference)) {
                if before != goal {
                    constraints
                        .source_changes
                        .push((target.value(), before, goal));
                }
            }
        }
        constraints.source_changes.sort_unstable_by_key(|row| row.0);
        constraints.source_changes.dedup();
        for selection in selections(ordinary) {
            let Some(&desired) = expected.get(&(selection.target_id(), selection.occurrence_id()))
            else {
                continue;
            };
            let occurrence = occurrences
                .get(&selection.occurrence_id())
                .ok_or(Error::InternalInvariant)?;
            let mut paint = occurrence.subject;
            let mut alpha = Some(1.0);
            while let Paint::Opacity {
                source, opacity, ..
            } = paints.get(&paint.value()).ok_or(Error::InternalInvariant)?
            {
                let port = inputs
                    .get(&opacity.value())
                    .ok_or(Error::InternalInvariant)?;
                let scalar = match port.source {
                    OpacitySourceV1::Fixed => Some(port.value),
                    OpacitySourceV1::Selected(_) => None,
                    OpacitySourceV1::Observed => observed
                        .iter()
                        .find(|(id, _)| *id == opacity.value())
                        .map(|&(_, value)| value),
                };
                alpha = alpha.zip(scalar).map(|(a, b)| a * b);
                paint = *source;
            }
            let cases = selection.cases();
            let inverse = |case: &crate::program_wire::ProgramReferenceCaseV1| {
                raster_paint_proposal(desired.bytes(), case.actual_backdrop().bytes(), alpha?)
            };
            let source = cases.first().and_then(inverse);
            if let Some(source) = source {
                constraints
                    .inverse
                    .push((selection.target_id(), Srgb8::new(source)));
            }
            if alpha.is_none()
                || nested.contains(&occurrence.against.value())
                || (!cases.is_empty() && cases.iter().all(|case| inverse(case).is_some()))
            {
                constraints
                    .visible
                    .push((selection.occurrence_id(), desired));
                if source.is_some() {
                    constraints
                        .mixable
                        .push((selection.target_id(), selection.occurrence_id()));
                }
            }
        }
        (constraints.first_constraint, constraints.capacity) = self.raster_constraint_space();
        Ok(constraints)
    }

    pub(crate) fn observe_selected_opacities(&mut self) {
        for input in &mut self.program.opacities {
            if matches!(input.source, OpacitySourceV1::Selected(_)) {
                input.source = OpacitySourceV1::Observed;
            }
        }
    }

    pub(crate) fn raster_constraint_space(&self) -> (Option<u32>, usize) {
        let constraints = &self.program.constraints;
        let start = constraints
            .hard
            .iter()
            .map(|c| c.id.value())
            .chain(constraints.report_only.iter().map(|c| c.id.value()))
            .max()
            .unwrap_or(0)
            .checked_add(1);
        (
            start,
            crate::program::wire::MAX_SECTION_ENTRIES_V1 as usize - constraints.hard.len(),
        )
    }
}
