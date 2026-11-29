use super::*;
use std::collections::HashMap;
use std::sync::Arc;

use crate::observation::pixels::CapturedInput;

// Keep immutable planes and occupied footprints for idempotency on the current
// revision. The solver can deduplicate colors, but two physical frames with the
// same representatives can have different geometry.
pub(super) struct PhysicalFrame {
    coverage: Arc<located_pixels::LocatedPixels>,
    inputs: Vec<CapturedInput>,
    areas: Vec<(u32, ProgramPixelAreaV1)>,
}
impl PhysicalFrame {
    fn capture(
        coverage: Arc<located_pixels::LocatedPixels>,
        inputs: &[ProgramPixelInputV1<'_>],
        areas: &[(u32, &ProgramPixelAreaV1)],
    ) -> Result<Self, ProgramRuntimeErrorV1> {
        let mut recorded = Vec::new();
        let mut placed = Vec::new();
        recorded
            .try_reserve_exact(inputs.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        placed
            .try_reserve_exact(areas.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        for input in inputs {
            recorded.push(input.capture()?);
        }
        placed.extend(areas.iter().map(|&(id, area)| (id, area.clone())));
        Ok(Self {
            coverage,
            inputs: recorded,
            areas: placed,
        })
    }

    fn matches(
        &self,
        exact: bool,
        inputs: &[ProgramPixelInputV1<'_>],
        areas: &[(u32, &ProgramPixelAreaV1)],
    ) -> bool {
        inputs.len() == self.inputs.len()
            && areas.len() == self.areas.len()
            && self
                .inputs
                .iter()
                .zip(inputs)
                .all(|(old, new)| new.shares_storage(old) || exact && new.matches(old))
            && self
                .areas
                .iter()
                .zip(areas)
                .all(|((id, old), (key, new))| id == key && old.identity() == new.identity())
    }
}

#[derive(Default)]
pub(super) struct Head {
    active: Option<usize>,
    revision: Option<u64>,
    frame: Option<Arc<PhysicalFrame>>,
}
impl Head {
    pub(super) fn check(
        &self,
        revision: u64,
        slot: Option<usize>,
    ) -> Result<(), ProgramRuntimeErrorV1> {
        if self
            .revision
            .is_some_and(|r| revision < r || revision == r && self.active != slot)
        {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        Ok(())
    }
    pub(super) fn publish(
        &mut self,
        revision: u64,
        active: Option<usize>,
        frame: Option<Arc<PhysicalFrame>>,
    ) {
        self.frame = frame;
        self.revision = Some(revision);
        self.active = active;
    }
    pub(super) fn active(&self) -> Option<usize> {
        self.active
    }
}

pub(super) type PendingFrame<'s> = (&'s mut Head, Option<usize>, Option<Arc<PhysicalFrame>>);
type SceneSession = (Vec<(u32, u32)>, Box<ProgramSessionV1>);

pub(super) struct ScenePrograms {
    pub(super) bytes: Arc<[u8]>,
    pub(super) stream_id: u32,
    pub(super) sessions: [Option<SceneSession>; 2],
}

impl ProgramSessionV1 {
    /// Place each authored occurrence at its renderer-provided footprint. Passing
    /// the same footprint preserves one pixel coordinate throughout those uses.
    pub fn prepare_placed_pixels(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
        placed: &[(u32, &ProgramPixelAreaV1)],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        let programs = self.scenes.as_mut().ok_or(ProgramRuntimeErrorV1::Update)?;
        let exhausted = |_| ProgramRuntimeErrorV1::ResourceExhausted;
        let mut sorted = Vec::new();
        sorted.try_reserve_exact(placed.len()).map_err(exhausted)?;
        sorted.extend_from_slice(placed);
        let mut placed = sorted;
        placed.sort_unstable_by_key(|&(occurrence, _)| occurrence);
        if placed.is_empty() || placed.windows(2).any(|a| a[0].0 == a[1].0) {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let mut sites = HashMap::new();
        sites.try_reserve(placed.len()).map_err(exhausted)?;
        let mut shape = Vec::new();
        shape.try_reserve_exact(placed.len()).map_err(exhausted)?;
        let mut areas = Vec::new();
        areas.try_reserve_exact(placed.len()).map_err(exhausted)?;
        for &(occurrence, area) in &placed {
            let next = sites.len() as u32 + 1;
            let site = *sites.entry(area.identity()).or_insert_with(|| {
                areas.push((next, area));
                next
            });
            shape.push((occurrence, site));
        }
        let found = programs
            .sessions
            .iter()
            .position(|entry| entry.as_ref().is_some_and(|(key, _)| *key == shape));
        let slot = found.unwrap_or_else(|| {
            if self.scene_head.active() == Some(0) {
                1
            } else {
                0
            }
        });
        self.scene_head.check(revision, Some(slot))?;
        let repeated = self.scene_head.revision == Some(revision);
        let previous = self
            .scene_head
            .frame
            .as_ref()
            .filter(|frame| frame.matches(repeated, inputs, &placed))
            .cloned();
        if repeated && previous.is_none() {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        if found.is_none() {
            let owner = compile_program_at_sites(&programs.bytes, &self.owner, &shape)?;
            programs.sessions[slot] =
                Some((shape, Box::new(owner.instantiate(programs.stream_id)?)));
        }
        let (_, session) = programs.sessions[slot]
            .as_mut()
            .ok_or(ProgramRuntimeErrorV1::InternalInvariant)?;
        let (mut update, frame) = if let Some(previous) = previous {
            if !std::ptr::eq(grid, placed[0].1.grid())
                || inputs
                    .iter()
                    .any(|&input| input.plane().is_some_and(|(g, _)| !std::ptr::eq(grid, g)))
            {
                return Err(ProgramRuntimeErrorV1::FieldCorrelationRequired);
            }
            let update =
                session.prepare_pixel_coverage(revision, inputs, previous.coverage.clone())?;
            (update, previous)
        } else {
            let update = session.prepare_located_pixels(revision, grid, inputs, &areas)?;
            let coverage = update
                .snapshot
                .located_pixels
                .clone()
                .ok_or(ProgramRuntimeErrorV1::InternalInvariant)?;
            (
                update,
                Arc::new(PhysicalFrame::capture(coverage, inputs, &placed)?),
            )
        };
        update.scene_head = Some((&mut self.scene_head, Some(slot), Some(frame)));
        Ok(update)
    }
}
