//! Одновременно измеренные непрозрачные подложки на одной сетке устройства.
use super::{
    PreparedProgramUpdateV1, ProgramDiagnosticV1, ProgramResolutionGoalV1, ProgramRuntimeErrorV1,
    ProgramSessionV1, ProgramSnapshotV1,
};
use crate::Srgb8;
use crate::observation::pixels::{PixelCapture, PixelCases};
pub use crate::observation::pixels::{
    ProgramObservedPixelRegionV1, ProgramPixelCoverageV1, ProgramPixelGridV1, ProgramPixelInputV1,
    ProgramPixelPlaneV1, ProgramPixelV1,
};

/// Входы схемы на одной зарегистрированной сетке. После привязки текстуры
/// объект хранит только ссылку на её неизменяемые пиксели.
pub struct ProgramPixelBindingsV1 {
    grid: std::sync::Arc<ProgramPixelGridV1>,
    values: Vec<BoundPixelInput>,
    areas: Vec<(u32, super::ProgramPixelAreaV1)>,
    coverage: Vec<(u32, ProgramPixelCoverageV1)>,
}

enum BoundPixelInput {
    Solid(Srgb8),
    Plane(ProgramPixelPlaneV1),
}

impl ProgramPixelBindingsV1 {
    pub fn new(
        grid: std::sync::Arc<ProgramPixelGridV1>,
        solids: &[u8],
    ) -> Result<Self, ProgramRuntimeErrorV1> {
        let colors = solids.chunks_exact(3);
        if !colors.remainder().is_empty() {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(colors.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        values
            .extend(colors.map(|rgb| BoundPixelInput::Solid(Srgb8::new([rgb[0], rgb[1], rgb[2]]))));
        Ok(Self {
            grid,
            values,
            areas: Vec::new(),
            coverage: Vec::new(),
        })
    }

    pub fn bind(
        &mut self,
        slot: u32,
        plane: &ProgramPixelPlaneV1,
    ) -> Result<(), ProgramRuntimeErrorV1> {
        let value = self
            .values
            .get_mut(slot as usize)
            .ok_or(ProgramRuntimeErrorV1::Update)?;
        if !std::ptr::eq(&*self.grid, plane.grid()) {
            return Err(ProgramRuntimeErrorV1::FieldCorrelationRequired);
        }
        *value = BoundPixelInput::Plane(plane.clone());
        Ok(())
    }

    /// Binds a registered byte plane to an observed opacity port for this frame.
    pub fn bind_opacity(
        &mut self,
        port: u32,
        plane: &ProgramPixelCoverageV1,
    ) -> Result<(), ProgramRuntimeErrorV1> {
        if !std::ptr::eq(&*self.grid, plane.grid()) {
            return Err(ProgramRuntimeErrorV1::FieldCorrelationRequired);
        }
        let Err(index) = self.coverage.binary_search_by_key(&port, |v| v.0) else {
            return Err(ProgramRuntimeErrorV1::Update);
        };
        self.coverage
            .try_reserve(1)
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        self.coverage.insert(index, (port, plane.clone()));
        Ok(())
    }

    pub fn bind_area(
        &mut self,
        occurrence: u32,
        area: &super::ProgramPixelAreaV1,
    ) -> Result<(), ProgramRuntimeErrorV1> {
        if !std::ptr::eq(&*self.grid, area.grid()) {
            return Err(ProgramRuntimeErrorV1::FieldCorrelationRequired);
        }
        if self.areas.iter().any(|(id, _)| *id == occurrence) {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        self.areas
            .try_reserve(1)
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        self.areas.push((occurrence, area.clone()));
        Ok(())
    }

    pub fn prepare<'s>(
        &self,
        session: &'s mut ProgramSessionV1,
        revision: u64,
    ) -> Result<PreparedProgramUpdateV1<'s>, ProgramRuntimeErrorV1> {
        self.prepare_with_opacities(session, revision, &[])
    }

    /// Includes the material values observed with this registered grid.
    pub fn prepare_with_opacities<'s>(
        &self,
        session: &'s mut ProgramSessionV1,
        revision: u64,
        opacities: &[(u32, f64)],
    ) -> Result<PreparedProgramUpdateV1<'s>, ProgramRuntimeErrorV1> {
        self.prepare_with_goal(
            session,
            revision,
            opacities,
            ProgramResolutionGoalV1::Quality,
        )
    }

    /// Apply one search priority to the physical frame, whether placed or full-grid.
    pub fn prepare_with_goal<'s>(
        &self,
        session: &'s mut ProgramSessionV1,
        revision: u64,
        opacities: &[(u32, f64)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'s>, ProgramRuntimeErrorV1> {
        let mut inputs = Vec::new();
        inputs
            .try_reserve_exact(self.values.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        inputs.extend(self.values.iter().map(|value| match value {
            BoundPixelInput::Solid(rgb) => ProgramPixelInputV1::solid(*rgb),
            BoundPixelInput::Plane(plane) => plane.input(),
        }));
        if self.areas.is_empty() && self.coverage.is_empty() {
            session
                .prepare_observed_pixels_with_goal(revision, &self.grid, &inputs, opacities, goal)
        } else {
            let areas: Vec<_> = self.areas.iter().map(|(id, area)| (*id, area)).collect();
            session.prepare_registered_material_pixels(
                revision,
                &self.grid,
                &inputs,
                &areas,
                &self.coverage,
                opacities,
                goal,
            )
        }
    }
}

impl ProgramSessionV1 {
    /// Принимает транспорт SDK: RGB-точки в порядке схемы и последовательные
    /// RGBA8-изображения для перечисленных по возрастанию номеров входов.
    pub fn prepare_packed_observed_pixels(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        solids: &[u8],
        plane_slots: &[u32],
        rgba: &[u8],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_packed_observed_pixels_with_opacities(
            revision,
            grid,
            solids,
            plane_slots,
            rgba,
            &[],
        )
    }

    /// Принимает RGBA8-плоскости и фактические доли материалов в одной ревизии.
    pub fn prepare_packed_observed_pixels_with_opacities(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        solids: &[u8],
        plane_slots: &[u32],
        rgba: &[u8],
        opacities: &[(u32, f64)],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        let plane_bytes = (grid.region().pixel_count() as usize)
            .checked_mul(4)
            .ok_or(ProgramRuntimeErrorV1::Update)?;
        if plane_slots.len().checked_mul(plane_bytes) != Some(rgba.len()) {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        self.prepare_schema_pixels(
            revision,
            grid,
            solids,
            plane_slots,
            opacities,
            rgba.chunks_exact(plane_bytes)
                .map(|bytes| grid.rgba8(bytes)),
        )
    }

    /// Принимает уже проверенные плоскости транспорта. Полным описанием
    /// регистрации в этом формате служит переданный прямоугольник.
    pub fn prepare_observed_pixel_planes(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        solids: &[u8],
        plane_slots: &[u32],
        planes: &[ProgramPixelPlaneV1],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_observed_pixel_planes_with_opacities(
            revision,
            grid,
            solids,
            plane_slots,
            planes,
            &[],
        )
    }

    pub fn prepare_observed_pixel_planes_with_opacities(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        solids: &[u8],
        plane_slots: &[u32],
        planes: &[ProgramPixelPlaneV1],
        opacities: &[(u32, f64)],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_schema_pixels(
            revision,
            grid,
            solids,
            plane_slots,
            opacities,
            planes.iter().map(|plane| Ok(plane.input())),
        )
    }

    fn prepare_schema_pixels<'a>(
        &mut self,
        revision: u64,
        grid: &'a ProgramPixelGridV1,
        solids: &[u8],
        plane_slots: &[u32],
        opacities: &[(u32, f64)],
        planes: impl ExactSizeIterator<Item = Result<ProgramPixelInputV1<'a>, ProgramRuntimeErrorV1>>,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        let invalid = ProgramRuntimeErrorV1::Update;
        let expected_inputs = self.owner.surface_input_port_count();
        if expected_inputs.checked_mul(3) != Some(solids.len())
            || plane_slots.is_empty()
            || plane_slots.len() != planes.len()
        {
            return Err(invalid);
        }
        let mut inputs = Vec::new();
        inputs
            .try_reserve_exact(expected_inputs)
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        let mut planes = plane_slots.iter().copied().zip(planes).peekable();
        for (index, color) in solids.chunks_exact(3).enumerate() {
            inputs.push(
                if let Some((_, plane)) = planes.next_if(|(slot, _)| *slot as usize == index) {
                    plane?
                } else {
                    ProgramPixelInputV1::solid(Srgb8::new([color[0], color[1], color[2]]))
                },
            );
        }
        if planes.next().is_some() {
            return Err(invalid);
        }
        self.prepare_pixels(
            revision,
            grid,
            &inputs,
            false,
            opacities,
            ProgramResolutionGoalV1::Quality,
        )
    }

    /// Все плоскости опрашиваются в одном пикселе. Одинаковые кортежи
    /// имеют один физический case и первое реально встреченное место.
    pub fn prepare_observed_pixels(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_observed_pixels_with_opacities(revision, grid, inputs, &[])
    }

    /// Registered pixels and their uniform material observations share a revision.
    pub fn prepare_observed_pixels_with_opacities(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
        opacities: &[(u32, f64)],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_observed_pixels_with_goal(
            revision,
            grid,
            inputs,
            opacities,
            ProgramResolutionGoalV1::Quality,
        )
    }

    pub fn prepare_observed_pixels_with_goal(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
        opacities: &[(u32, f64)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_pixels(revision, grid, inputs, true, opacities, goal)
    }

    fn prepare_pixels(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
        registered: bool,
        opacities: &[(u32, f64)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        if inputs.len() != self.owner.surface_input_port_count() {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let current = self.session.evidence().snapshot_evidence();
        let previous = current
            .observation()
            .and_then(|observed| observed.pixel_capture());
        let capture = PixelCapture::resolve(grid, inputs, registered, previous)?;
        let verified = if previous.is_some_and(|old| crate::shared::Shared::ptr_eq(old, &capture)) {
            current.verified_pixel_observation(&self.owner, goal)
        } else {
            None
        };
        self.prepare_material_source_for(
            revision,
            &PixelCases { capture, verified },
            opacities,
            goal,
        )
    }
}

impl ProgramSnapshotV1 {
    /// Область наблюдения на этой ревизии. Результат отрисовки остаётся непроверенным.
    pub const fn observed_pixel_region(&self) -> Option<ProgramObservedPixelRegionV1> {
        self.observed_pixel_region
    }

    /// Реальное место конкретного нарушения в массиве diagnostics.witness.violations.
    /// Условия без привязки к физическому case не имеют координатного свидетельства.
    pub fn observed_pixel_witness(&self, violation: usize) -> Option<ProgramPixelV1> {
        let region = self.observed_pixel_region?;
        if self.located_pixels.is_some() {
            return self.located_pixel_witness(violation, 0);
        }
        region.pixel(self.violation_scenario_id(violation)?)
    }

    pub(super) fn violation_scenario_id(&self, violation: usize) -> Option<u32> {
        let witness = self.diagnostics()?.witness()?;
        let case_index = match *witness.violations().get(violation)? {
            ProgramDiagnosticV1::HardConstraint { case_index, .. }
            | ProgramDiagnosticV1::TonalHierarchy { case_index, .. }
            | ProgramDiagnosticV1::ColorIdentity { case_index, .. }
            | ProgramDiagnosticV1::MaxChange { case_index, .. } => case_index,
            ProgramDiagnosticV1::TargetDomain { .. } => return None,
        };
        witness
            .case_scenario_ids()
            .get(case_index)?
            .first()
            .copied()
    }
}
