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
    pub(super) material_coverage: Vec<(u32, ProgramPixelCoverageV1)>,
}
impl PhysicalFrame {
    fn capture(
        coverage: Arc<located_pixels::LocatedPixels>,
        inputs: &[ProgramPixelInputV1<'_>],
        areas: &[(u32, &ProgramPixelAreaV1)],
        material_coverage: &[(u32, ProgramPixelCoverageV1)],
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
            material_coverage: material_coverage.to_vec(),
        })
    }

    fn same_geometry(&self, areas: &[(u32, &ProgramPixelAreaV1)]) -> bool {
        areas.len() == self.areas.len()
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
pub(super) struct SceneShape {
    sites: Vec<(u32, u32)>,
    shared_emissions: Vec<(u32, u32, u32)>,
    pixel_ports: Vec<u32>,
}

type SceneSession = (SceneShape, Box<ProgramSessionV1>);

pub(super) struct ScenePrograms {
    pub(super) anchor_offsets: Arc<
        std::sync::OnceLock<Result<std::collections::BTreeMap<u32, usize>, ProgramRuntimeErrorV1>>,
    >,
    pub(super) bytes: Arc<Vec<u8>>,
    pub(super) trial: Option<Arc<raster_proposals::RasterTrial>>,
    pub(super) stream_id: u32,
    pub(super) sessions: [Option<SceneSession>; 2],
}

impl ScenePrograms {
    pub(super) fn new(
        bytes: Arc<Vec<u8>>,
        stream_id: u32,
        trial: Option<Arc<raster_proposals::RasterTrial>>,
    ) -> Self {
        Self {
            bytes,
            stream_id,
            trial,
            anchor_offsets: Default::default(),
            sessions: Default::default(),
        }
    }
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
        self.prepare_placed_pixels_with_opacities(revision, grid, inputs, placed, &[])
    }

    /// Resolves the same authored materials at the sites covered by this frame.
    pub fn prepare_placed_pixels_with_opacities(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
        placed: &[(u32, &ProgramPixelAreaV1)],
        opacities: &[(u32, f64)],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_placed_pixels_with_goal(
            revision,
            grid,
            inputs,
            placed,
            opacities,
            ProgramResolutionGoalV1::Quality,
        )
    }

    /// Every priority checks all occupied device sites before it can produce a frame.
    pub fn prepare_placed_pixels_with_goal(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
        placed: &[(u32, &ProgramPixelAreaV1)],
        opacities: &[(u32, f64)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_registered_material_pixels(
            revision,
            grid,
            inputs,
            placed,
            &[],
            opacities,
            goal,
        )
    }

    /// Sample each registered material at the same device site as its actual backdrop.
    /// An observed port has exactly one source, scalar or coverage, in this revision.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_registered_material_pixels(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
        placed: &[(u32, &ProgramPixelAreaV1)],
        material_coverage: &[(u32, ProgramPixelCoverageV1)],
        opacities: &[(u32, f64)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        let pixel_ports: Vec<_> = material_coverage.iter().map(|(id, _)| *id).collect();
        if pixel_ports.windows(2).any(|w| w[0] >= w[1]) {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let mut all_inputs = Vec::new();
        let mut all_scalars = Vec::new();
        let (inputs, opacities) = if pixel_ports.is_empty() {
            (inputs, opacities)
        } else {
            if !self
                .owner
                .accepts_registered_materials(|p| pixel_ports.binary_search(&p.value()).is_ok())
            {
                return Err(ProgramRuntimeErrorV1::UnsupportedMaterialField);
            }
            all_inputs.extend_from_slice(inputs);
            all_inputs.extend(material_coverage.iter().map(|v| v.1.input()));
            all_scalars.extend_from_slice(opacities);
            all_scalars.extend(pixel_ports.iter().map(|&id| (id, 0.0)));
            all_scalars.sort_unstable_by_key(|v| v.0);
            (all_inputs.as_slice(), all_scalars.as_slice())
        };
        let materials = self.admit_materials(opacities)?;
        let current_emissions = materials
            .as_ref()
            .map(|values| self.owner.shared_emission_relations(Some(values)))
            .transpose()?;
        let programs = self.scenes.as_mut().ok_or(ProgramRuntimeErrorV1::Update)?;
        let exhausted = |_| ProgramRuntimeErrorV1::ResourceExhausted;
        let mut sorted = Vec::new();
        sorted.try_reserve_exact(placed.len()).map_err(exhausted)?;
        sorted.extend_from_slice(placed);
        let mut placed = sorted;
        placed.sort_unstable_by_key(|&(occurrence, _)| occurrence);
        if (placed.is_empty() && pixel_ports.is_empty())
            || placed.windows(2).any(|a| a[0].0 == a[1].0)
        {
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
        let found = programs.sessions.iter().position(|entry| {
            entry.as_ref().is_some_and(|(key, _)| {
                key.sites == shape
                    && key.pixel_ports == pixel_ports
                    && current_emissions
                        .as_ref()
                        .is_none_or(|emissions| *emissions == key.shared_emissions)
            })
        });
        let slot = found.unwrap_or_else(|| {
            if self.scene_head.active() == Some(0) {
                1
            } else {
                0
            }
        });
        self.scene_head.check(revision, Some(slot))?;
        let repeated = self.scene_head.revision == Some(revision);
        if placed
            .first()
            .is_some_and(|p| !std::ptr::eq(grid, p.1.grid()))
            || inputs
                .iter()
                .any(|&input| input.grid().is_some_and(|g| !std::ptr::eq(grid, g)))
        {
            return Err(ProgramRuntimeErrorV1::FieldCorrelationRequired);
        }
        let previous = self.scene_head.frame.as_ref().filter(|f| {
            self.scene_head.active() == found
                && f.inputs.len() == inputs.len()
                && f.material_coverage
                    .first()
                    .is_none_or(|(_, plane)| std::ptr::eq(grid, plane.grid()))
                && f.same_geometry(&placed)
        });
        let identical = previous.is_some_and(|f| {
            inputs
                .iter()
                .zip(&f.inputs)
                .all(|(new, old)| new.shares_storage(old) || repeated && new.matches(old))
        });
        // A replay of the very same revision still requires the entire physical frame.
        if repeated && !identical {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let unchanged =
            previous.filter(|f| identical || f.coverage.matches_inputs(inputs, &f.inputs, &areas));
        if found.is_none() {
            let emissions = match current_emissions {
                Some(values) => values,
                None => self.owner.shared_emission_relations(None)?,
            };
            let owner = compile_program_at_sites(
                &programs.bytes,
                programs.trial.as_deref(),
                &emissions,
                &shape,
                &pixel_ports,
            )?;
            let key = SceneShape {
                sites: shape,
                pixel_ports,
                shared_emissions: emissions,
            };
            programs.sessions[slot] = Some((key, Box::new(owner.instantiate(programs.stream_id)?)));
        }
        let (_, session) = programs.sessions[slot]
            .as_mut()
            .ok_or(ProgramRuntimeErrorV1::InternalInvariant)?;
        let (coverage, verified) = if let Some(previous) = unchanged {
            let verified = session
                .session
                .evidence()
                .snapshot_evidence()
                .verified_pixel_observation(&session.owner, goal);
            (previous.coverage.clone(), verified)
        } else {
            let layout = session
                .placement
                .as_ref()
                .ok_or(ProgramRuntimeErrorV1::Update)?;
            (
                located_pixels::sample_coverage(layout, grid, inputs, &areas)?,
                None,
            )
        };
        let mut update = session.prepare_pixel_coverage(
            revision,
            inputs,
            coverage.clone(),
            verified,
            opacities,
            goal,
        )?;
        let frame = if let Some(previous) = previous.filter(|_| identical) {
            previous.clone()
        } else {
            Arc::new(PhysicalFrame::capture(
                coverage,
                inputs,
                &placed,
                material_coverage,
            )?)
        };
        update.scene_head = Some((&mut self.scene_head, Some(slot), Some(frame)));
        Ok(update)
    }
}
