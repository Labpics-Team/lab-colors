use super::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Head {
    active: Option<usize>,
    revision: Option<u64>,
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
    pub(super) fn publish(&mut self, revision: u64, active: Option<usize>) {
        self.revision = Some(revision);
        self.active = active;
    }
    pub(super) fn active(&self) -> Option<usize> {
        self.active
    }
}

pub(super) struct ScenePrograms {
    pub(super) bytes: Arc<[u8]>,
    pub(super) stream_id: u32,
    pub(super) sessions: [Option<(Vec<(u32, u32)>, Box<ProgramSessionV1>)>; 2],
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
        let mut placed = placed.to_vec();
        placed.sort_unstable_by_key(|&(occurrence, _)| occurrence);
        if placed.is_empty() || placed.windows(2).any(|a| a[0].0 == a[1].0) {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let mut sites = HashMap::new();
        let mut shape = Vec::with_capacity(placed.len());
        let mut areas = Vec::new();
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
        if found.is_none() {
            let owner = compile_program_at_sites(&programs.bytes, &shape)?;
            programs.sessions[slot] =
                Some((shape, Box::new(owner.instantiate(programs.stream_id)?)));
        }
        let (_, session) = programs.sessions[slot]
            .as_mut()
            .ok_or(ProgramRuntimeErrorV1::InternalInvariant)?;
        let mut update = session.prepare_located_pixels(revision, grid, inputs, &areas)?;
        update.scene_head = Some((&mut self.scene_head, Some(slot)));
        Ok(update)
    }
}
