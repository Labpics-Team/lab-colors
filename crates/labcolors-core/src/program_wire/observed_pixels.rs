//! Одновременно измеренные непрозрачные подложки на одной сетке устройства.
use super::{
    PreparedProgramUpdateV1, ProgramDiagnosticV1, ProgramRuntimeErrorV1, ProgramSessionV1,
    ProgramSnapshotV1,
};
use crate::Srgb8;
use crate::field_effect::FieldExtentV1;
use crate::observation::{ScenarioId, SchemaOrderedScenarioSourceV1};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Целочисленный адрес пикселя в системе координат предоставленной сетки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramPixelV1 {
    pub x: i32,
    pub y: i32,
}

/// Полный дискретный прямоугольник предоставленных наблюдений одного кадра.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramObservedPixelRegionV1 {
    origin: ProgramPixelV1,
    extent: FieldExtentV1,
}

impl ProgramObservedPixelRegionV1 {
    pub const fn origin(self) -> ProgramPixelV1 {
        self.origin
    }

    pub const fn width(self) -> u32 {
        self.extent.width()
    }

    pub const fn height(self) -> u32 {
        self.extent.height()
    }

    fn pixel_count(self) -> u32 {
        self.width() * self.height()
    }

    fn pixel(self, scenario_id: u32) -> Option<ProgramPixelV1> {
        let ordinal = scenario_id.checked_sub(1)?;
        if ordinal >= self.pixel_count() {
            return None;
        }
        Some(ProgramPixelV1 {
            x: self.origin.x.checked_add_unsigned(ordinal % self.width())?,
            y: self.origin.y.checked_add_unsigned(ordinal / self.width())?,
        })
    }
}

/// Регистрация плоскостей в одном расположении и пиксельной фазе конкретного кадра.
/// Хост связывает с этой сеткой только одновременно совмещённые изображения.
#[derive(Debug)]
pub struct ProgramPixelGridV1 {
    region: ProgramObservedPixelRegionV1,
}

/// Неизменяемое наблюдение, которое можно повторно передать без копирования пикселей.
pub struct ProgramPixelPlaneV1 {
    grid: Arc<ProgramPixelGridV1>,
    bytes: Vec<u8>,
}

impl ProgramPixelPlaneV1 {
    pub fn grid(&self) -> &ProgramPixelGridV1 {
        &self.grid
    }

    pub fn input(&self) -> ProgramPixelInputV1<'_> {
        ProgramPixelInputV1(Input::Rgba8(&self.grid, &self.bytes))
    }
}

/// Один вход схемы: постоянная краска или плоскость, зарегистрированная на своей сетке.
#[derive(Clone, Copy)]
pub struct ProgramPixelInputV1<'a>(Input<'a>);

#[derive(Clone, Copy)]
enum Input<'a> {
    Solid(Srgb8),
    Rgba8(&'a ProgramPixelGridV1, &'a [u8]),
}

impl ProgramPixelInputV1<'_> {
    pub const fn solid(value: Srgb8) -> Self {
        Self(Input::Solid(value))
    }

    fn at(self, ordinal: u32) -> Srgb8 {
        match self.0 {
            Input::Solid(value) => value,
            Input::Rgba8(_, bytes) => {
                let offset = ordinal as usize * 4;
                Srgb8::new([bytes[offset], bytes[offset + 1], bytes[offset + 2]])
            }
        }
    }

    fn same_as_previous_row(self, start: usize, length: usize) -> bool {
        match self.0 {
            Input::Solid(_) => true,
            Input::Rgba8(_, bytes) => bytes[start..start + length] == bytes[start - length..start],
        }
    }
}

impl ProgramPixelGridV1 {
    /// Положительные размеры, знаковое начало и адресуемые 32-битные координаты и ID.
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Result<Self, ProgramRuntimeErrorV1> {
        let invalid = ProgramRuntimeErrorV1::Update;
        let extent = FieldExtentV1::try_new(width, height).map_err(|_| invalid)?;
        width.checked_mul(height).ok_or(invalid)?;
        x.checked_add_unsigned(width - 1).ok_or(invalid)?;
        y.checked_add_unsigned(height - 1).ok_or(invalid)?;
        Ok(Self {
            region: ProgramObservedPixelRegionV1 {
                origin: ProgramPixelV1 { x, y },
                extent,
            },
        })
    }

    pub const fn region(&self) -> ProgramObservedPixelRegionV1 {
        self.region
    }

    /// Одна завершённая плоскость straight RGBA8 sRGB в построчном порядке.
    /// Полупрозрачная подложка ещё зависит от нижележащего слоя.
    pub fn rgba8<'a>(
        &'a self,
        bytes: &'a [u8],
    ) -> Result<ProgramPixelInputV1<'a>, ProgramRuntimeErrorV1> {
        if (self.region.pixel_count() as usize).checked_mul(4) != Some(bytes.len())
            || bytes.chunks_exact(4).any(|pixel| pixel[3] != 255)
        {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        Ok(ProgramPixelInputV1(Input::Rgba8(self, bytes)))
    }

    /// Принимает хранилище в исходном виде и проверяет альфу один раз.
    pub fn own_rgba8(
        self: &Arc<Self>,
        bytes: Vec<u8>,
    ) -> Result<ProgramPixelPlaneV1, ProgramRuntimeErrorV1> {
        self.rgba8(&bytes)?;
        Ok(ProgramPixelPlaneV1 {
            grid: self.clone(),
            bytes,
        })
    }
}

/// Ключ заимствует все плоскости. Коллизия хеша сравнивается по точным RGB.
#[derive(Clone, Copy)]
struct PixelTuple<'a> {
    inputs: &'a [ProgramPixelInputV1<'a>],
    ordinal: u32,
}

impl PartialEq for PixelTuple<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.inputs.len() == other.inputs.len()
            && self
                .inputs
                .iter()
                .zip(other.inputs)
                .all(|(left, right)| left.at(self.ordinal) == right.at(other.ordinal))
    }
}

impl Eq for PixelTuple<'_> {}

impl Hash for PixelTuple<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for input in self.inputs {
            state.write(&input.at(self.ordinal).bytes());
        }
    }
}

struct PixelCases<'a> {
    inputs: &'a [ProgramPixelInputV1<'a>],
    first_pixels: Vec<u32>,
}

impl SchemaOrderedScenarioSourceV1 for PixelCases<'_> {
    fn scenario_count(&self) -> usize {
        self.first_pixels.len()
    }
    fn scenario_id(&self, index: usize) -> ScenarioId {
        ScenarioId::new(self.first_pixels[index] + 1)
    }
    fn value_count(&self, _: usize) -> usize {
        self.inputs.len()
    }
    fn value(&self, row: usize, column: usize) -> Srgb8 {
        self.inputs[column].at(self.first_pixels[row])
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
        let invalid = ProgramRuntimeErrorV1::Update;
        let expected_inputs = self.owner.surface_input_port_count();
        let plane_bytes = (grid.region.pixel_count() as usize)
            .checked_mul(4)
            .ok_or(invalid)?;
        if expected_inputs.checked_mul(3) != Some(solids.len())
            || plane_slots.is_empty()
            || plane_slots.len().checked_mul(plane_bytes) != Some(rgba.len())
        {
            return Err(invalid);
        }
        let mut inputs = Vec::new();
        inputs
            .try_reserve_exact(expected_inputs)
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        let mut planes = plane_slots
            .iter()
            .copied()
            .zip(rgba.chunks_exact(plane_bytes))
            .peekable();
        for (index, color) in solids.chunks_exact(3).enumerate() {
            inputs.push(
                if let Some((_, bytes)) = planes.next_if(|(slot, _)| *slot as usize == index) {
                    grid.rgba8(bytes)?
                } else {
                    ProgramPixelInputV1::solid(Srgb8::new([color[0], color[1], color[2]]))
                },
            );
        }
        if planes.next().is_some() {
            return Err(invalid);
        }
        self.prepare_observed_pixels(revision, grid, &inputs)
    }

    /// Все плоскости опрашиваются в одном пикселе. Одинаковые кортежи
    /// имеют один физический case и первое реально встреченное место.
    pub fn prepare_observed_pixels(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        if inputs.len() != self.owner.surface_input_port_count() {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let mut has_plane = false;
        for input in inputs {
            if let Input::Rgba8(registration, _) = input.0 {
                if !std::ptr::eq(registration, grid) {
                    return Err(ProgramRuntimeErrorV1::FieldCorrelationRequired);
                }
                has_plane = true;
            }
        }
        if !has_plane {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let exhausted = |_| ProgramRuntimeErrorV1::ResourceExhausted;
        let mut tuples = HashSet::new();
        let width = grid.region.width();
        let row_bytes = width as usize * 4;
        for row in 0..grid.region.height() {
            let start = row * width;
            // Совпавшая строка и соседний повтор уже покрыты прежним точным кортежем.
            if row > 0
                && inputs
                    .iter()
                    .all(|input| input.same_as_previous_row(start as usize * 4, row_bytes))
            {
                continue;
            }
            for ordinal in start..start + width {
                if ordinal > start
                    && inputs
                        .iter()
                        .all(|input| input.at(ordinal) == input.at(ordinal - 1))
                {
                    continue;
                }
                tuples.try_reserve(1).map_err(exhausted)?;
                tuples.insert(PixelTuple { inputs, ordinal });
            }
        }
        let mut first_pixels = Vec::new();
        first_pixels
            .try_reserve_exact(tuples.len())
            .map_err(exhausted)?;
        first_pixels.extend(tuples.into_iter().map(|tuple| tuple.ordinal));
        let cases = PixelCases {
            inputs,
            first_pixels,
        };
        let mut proposal = self.prepare_observed_source(revision, &cases)?;
        proposal.snapshot.observed_pixel_region = Some(grid.region);
        Ok(proposal)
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
        let witness = self.diagnostics()?.witness()?;
        let case_index = match *witness.violations().get(violation)? {
            ProgramDiagnosticV1::HardConstraint { case_index, .. }
            | ProgramDiagnosticV1::TonalHierarchy { case_index, .. }
            | ProgramDiagnosticV1::ColorIdentity { case_index, .. }
            | ProgramDiagnosticV1::MaxChange { case_index, .. } => case_index,
            ProgramDiagnosticV1::TargetDomain { .. } => return None,
        };
        region.pixel(*witness.case_scenario_ids().get(case_index)?.first()?)
    }
}
