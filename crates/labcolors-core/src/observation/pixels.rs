//! Зарегистрированные наблюдения экрана и их конечная проекция для решателя.
use super::{ScenarioId, SchemaOrderedScenarioSourceV1};
use crate::Srgb8;
use crate::field_effect::FieldExtentV1;
use crate::program_wire::ProgramRuntimeErrorV1;
use crate::shared::Shared;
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

    pub(crate) fn pixel_count(self) -> u32 {
        self.width() * self.height()
    }

    pub(crate) fn pixel(self, scenario_id: u32) -> Option<ProgramPixelV1> {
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
    registration: Arc<()>,
}

/// Неизменяемое наблюдение, которое можно повторно передать без копирования пикселей.
#[derive(Clone)]
pub struct ProgramPixelPlaneV1 {
    grid: Arc<ProgramPixelGridV1>,
    bytes: Arc<Vec<u8>>,
}

impl ProgramPixelPlaneV1 {
    pub fn grid(&self) -> &ProgramPixelGridV1 {
        &self.grid
    }

    pub fn input(&self) -> ProgramPixelInputV1<'_> {
        ProgramPixelInputV1(Input::Registered(self))
    }
}

/// Один вход схемы: постоянная краска или плоскость, зарегистрированная на своей сетке.
#[derive(Clone, Copy)]
pub struct ProgramPixelInputV1<'a>(Input<'a>);

#[derive(Clone, Copy)]
enum Input<'a> {
    Solid(Srgb8),
    Rgba8(&'a ProgramPixelGridV1, &'a [u8]),
    Registered(&'a ProgramPixelPlaneV1),
}

impl<'a> ProgramPixelInputV1<'a> {
    pub const fn solid(value: Srgb8) -> Self {
        Self(Input::Solid(value))
    }

    pub(crate) fn plane(self) -> Option<(&'a ProgramPixelGridV1, &'a [u8])> {
        match self.0 {
            Input::Solid(_) => None,
            Input::Rgba8(grid, bytes) => Some((grid, bytes)),
            Input::Registered(plane) => Some((&plane.grid, &plane.bytes)),
        }
    }

    pub(crate) fn at(self, ordinal: u32) -> Srgb8 {
        match self.0 {
            Input::Solid(value) => value,
            Input::Rgba8(_, bytes) => color_at(bytes, ordinal),
            Input::Registered(plane) => color_at(&plane.bytes, ordinal),
        }
    }

    pub(crate) fn shares_storage(self, accepted: &CapturedInput) -> bool {
        match (self.0, accepted) {
            (Input::Solid(value), CapturedInput::Solid(previous)) => value == *previous,
            (Input::Registered(plane), CapturedInput::Plane(bytes)) => {
                Arc::ptr_eq(&plane.bytes, bytes)
            }
            _ => false,
        }
    }

    pub(crate) fn matches(self, accepted: &CapturedInput) -> bool {
        match (self.0, accepted) {
            (Input::Solid(value), CapturedInput::Solid(previous)) => value == *previous,
            (Input::Registered(plane), CapturedInput::Plane(bytes)) => {
                Arc::ptr_eq(&plane.bytes, bytes) || plane.bytes.as_slice() == bytes.as_slice()
            }
            (Input::Rgba8(_, input), CapturedInput::Plane(bytes)) => input == bytes.as_slice(),
            _ => false,
        }
    }

    pub(crate) fn capture(self) -> Result<CapturedInput, ProgramRuntimeErrorV1> {
        Ok(match self.0 {
            Input::Solid(value) => CapturedInput::Solid(value),
            Input::Registered(plane) => CapturedInput::Plane(plane.bytes.clone()),
            Input::Rgba8(_, bytes) => {
                let mut copy = Vec::new();
                copy.try_reserve_exact(bytes.len())
                    .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
                copy.extend_from_slice(bytes);
                CapturedInput::Plane(Arc::new(copy))
            }
        })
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
            registration: Arc::new(()),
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
            bytes: Arc::new(bytes),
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

fn color_at(bytes: &[u8], ordinal: u32) -> Srgb8 {
    let offset = ordinal as usize * 4;
    Srgb8::new([bytes[offset], bytes[offset + 1], bytes[offset + 2]])
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CapturedInput {
    Solid(Srgb8),
    Plane(Arc<Vec<u8>>),
}

/// Исходные пиксели и регистрация определяют наблюдение. Первые представители
/// служат проверке ограничений и не устанавливают равенство физических кадров.
#[derive(Debug)]
pub(crate) struct PixelCapture {
    region: ProgramObservedPixelRegionV1,
    registration: Option<Arc<()>>,
    inputs: Vec<CapturedInput>,
    first_pixels: Vec<u32>,
}

impl PartialEq for PixelCapture {
    fn eq(&self, other: &Self) -> bool {
        self.region == other.region
            && self.same_registration(other.registration.as_ref())
            && self.inputs == other.inputs
    }
}
impl Eq for PixelCapture {}

impl PixelCapture {
    pub(crate) fn region(&self) -> ProgramObservedPixelRegionV1 {
        self.region
    }

    fn same_registration(&self, other: Option<&Arc<()>>) -> bool {
        match (&self.registration, other) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    pub(crate) fn resolve(
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
        registered: bool,
        previous: Option<&Shared<Self>>,
    ) -> Result<Shared<Self>, ProgramRuntimeErrorV1> {
        let mut has_plane = false;
        for (registration, _) in inputs.iter().filter_map(|input| input.plane()) {
            if !std::ptr::eq(registration, grid) {
                return Err(ProgramRuntimeErrorV1::FieldCorrelationRequired);
            }
            has_plane = true;
        }
        if !has_plane {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let registration = registered.then_some(&grid.registration);
        if let Some(current) = previous.filter(|current| {
            current.region == grid.region
                && current.same_registration(registration)
                && current.inputs.len() == inputs.len()
                && inputs
                    .iter()
                    .zip(&current.inputs)
                    .all(|(input, accepted)| input.matches(accepted))
        }) {
            return Ok(current.clone());
        }
        let exhausted = |_| ProgramRuntimeErrorV1::ResourceExhausted;
        let mut tuples = HashSet::new();
        let width = grid.region.width();
        let row_bytes = width as usize * 4;
        for row in 0..grid.region.height() {
            let start = row * width;
            if row > 0
                && inputs
                    .iter()
                    .filter_map(|input| input.plane())
                    .all(|(_, bytes)| {
                        let offset = start as usize * 4;
                        bytes[offset..offset + row_bytes] == bytes[offset - row_bytes..offset]
                    })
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
        let mut captured = Vec::new();
        captured
            .try_reserve_exact(inputs.len())
            .map_err(exhausted)?;
        for input in inputs {
            captured.push(input.capture()?);
        }
        Ok(Shared::new(Self {
            region: grid.region,
            registration: registration.cloned(),
            inputs: captured,
            first_pixels,
        }))
    }
}

pub(crate) struct PixelCases {
    pub(crate) capture: Shared<PixelCapture>,
    pub(crate) share_verified: bool,
}

impl SchemaOrderedScenarioSourceV1 for PixelCases {
    fn pixel_capture(&self) -> Option<(&Shared<PixelCapture>, bool)> {
        Some((&self.capture, self.share_verified))
    }
    fn scenario_count(&self) -> usize {
        self.capture.first_pixels.len()
    }
    fn scenario_id(&self, index: usize) -> ScenarioId {
        ScenarioId::new(self.capture.first_pixels[index] + 1)
    }
    fn value_count(&self, _: usize) -> usize {
        self.capture.inputs.len()
    }
    fn value(&self, row: usize, column: usize) -> Srgb8 {
        match &self.capture.inputs[column] {
            CapturedInput::Solid(value) => *value,
            CapturedInput::Plane(bytes) => color_at(bytes, self.capture.first_pixels[row]),
        }
    }
}
