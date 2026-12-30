//! Зарегистрированные наблюдения экрана и их конечная проекция для решателя.
use super::{ScenarioId, SchemaOrderedScenarioSourceV1};
use crate::Srgb8;
use crate::field_effect::FieldExtentV1;
use crate::program_wire::ProgramRuntimeErrorV1;
use crate::shared::Shared;
mod index;
use index::TupleIndex;
mod storage;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use storage::{PAGE_PIXELS, PixelRect, PixelStorage};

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
    bytes: Arc<PixelStorage>,
}

impl ProgramPixelPlaneV1 {
    pub fn grid(&self) -> &ProgramPixelGridV1 {
        &self.grid
    }

    /// Копирует текущее наблюдение целиком в построчный непрозрачный RGBA8 sRGB.
    pub fn copy_rgba8(&self) -> Result<Vec<u8>, ProgramRuntimeErrorV1> {
        self.bytes.copy_bytes()
    }

    /// Создаёт новую плоскость, заменяя только прямоугольник в абсолютных координатах этой сетки.
    pub fn patch_rgba8(
        &self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<Self, ProgramRuntimeErrorV1> {
        let region = self.grid.region();
        let rect = PixelRect::within(region, x, y, width, height, rgba.len(), 4)?;
        if rgba.chunks_exact(4).any(|pixel| pixel[3] != 255) {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        Ok(Self {
            grid: self.grid.clone(),
            bytes: self.bytes.patch(region.width() as usize, rect, rgba)?,
        })
    }

    pub fn input(&self) -> ProgramPixelInputV1<'_> {
        ProgramPixelInputV1(Input::Registered(self))
    }
}

/// Registered straight material coverage. Zero keeps the physical backdrop visible.
#[derive(Clone)]
pub struct ProgramPixelCoverageV1 {
    plane: ProgramPixelPlaneV1,
}
impl std::fmt::Debug for ProgramPixelCoverageV1 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProgramPixelCoverageV1")
            .field("region", &self.grid().region())
            .finish_non_exhaustive()
    }
}
impl PartialEq for ProgramPixelCoverageV1 {
    fn eq(&self, other: &Self) -> bool {
        self.shares_capture(other)
            || (std::ptr::eq(self.grid(), other.grid()) && self.plane.bytes == other.plane.bytes)
    }
}
impl Eq for ProgramPixelCoverageV1 {}
impl ProgramPixelCoverageV1 {
    pub(crate) fn shares_capture(&self, other: &Self) -> bool {
        std::ptr::eq(self.grid(), other.grid())
            && Arc::ptr_eq(&self.plane.bytes, &other.plane.bytes)
    }
    pub fn grid(&self) -> &ProgramPixelGridV1 {
        self.plane.grid()
    }
    /// Straight UNORM8 coverage at this absolute device coordinate.
    pub fn alpha8_at(&self, x: i32, y: i32) -> Option<u8> {
        let region = self.grid().region();
        let col = u32::try_from(i64::from(x) - i64::from(region.origin().x)).ok()?;
        let row = u32::try_from(i64::from(y) - i64::from(region.origin().y)).ok()?;
        (col < region.width() && row < region.height())
            .then(|| self.plane.bytes.at(row * region.width() + col).bytes()[0])
    }
    pub fn copy_alpha8(&self) -> Result<Vec<u8>, ProgramRuntimeErrorV1> {
        self.plane.bytes.copy_bytes()
    }
    pub fn patch_alpha8(
        &self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        bytes: &[u8],
    ) -> Result<Self, ProgramRuntimeErrorV1> {
        let region = self.grid().region();
        let rect = PixelRect::within(region, x, y, width, height, bytes.len(), 1)?;
        Ok(Self {
            plane: ProgramPixelPlaneV1 {
                grid: self.plane.grid.clone(),
                bytes: self
                    .plane
                    .bytes
                    .patch(region.width() as usize, rect, bytes)?,
            },
        })
    }
    pub(crate) fn input(&self) -> ProgramPixelInputV1<'_> {
        self.plane.input()
    }
}
impl ProgramPixelGridV1 {
    pub fn own_alpha8(
        self: &Arc<Self>,
        bytes: Vec<u8>,
    ) -> Result<ProgramPixelCoverageV1, ProgramRuntimeErrorV1> {
        if bytes.len() != self.region.pixel_count() as usize {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        Ok(ProgramPixelCoverageV1 {
            plane: ProgramPixelPlaneV1 {
                grid: self.clone(),
                bytes: Arc::new(PixelStorage::new(bytes, 1)),
            },
        })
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

    pub(crate) fn grid(self) -> Option<&'a ProgramPixelGridV1> {
        match self.0 {
            Input::Solid(_) => None,
            Input::Rgba8(grid, _) => Some(grid),
            Input::Registered(plane) => Some(&plane.grid),
        }
    }

    pub(crate) fn at(self, ordinal: u32) -> Srgb8 {
        match self.0 {
            Input::Solid(value) => value,
            Input::Rgba8(_, bytes) => color_at(bytes, ordinal),
            Input::Registered(plane) => plane.bytes.at(ordinal),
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

    /// Compare only the occupied source samples. Shared pages rule out entire
    /// ranges; independently supplied pixels are compared byte for byte.
    pub(crate) fn matches_spans(
        self,
        accepted: &CapturedInput,
        spans: &[std::ops::Range<u32>],
    ) -> bool {
        if self.shares_storage(accepted) {
            return true;
        }
        match (self.0, accepted) {
            (Input::Registered(plane), CapturedInput::Plane(old)) => spans
                .iter()
                .all(|span| plane.bytes.matches_span(old, span.clone())),
            _ => false,
        }
    }

    pub(crate) fn matches(self, accepted: &CapturedInput) -> bool {
        match (self.0, accepted) {
            (Input::Solid(value), CapturedInput::Solid(previous)) => value == *previous,
            (Input::Registered(plane), CapturedInput::Plane(bytes)) => {
                Arc::ptr_eq(&plane.bytes, bytes) || *plane.bytes == **bytes
            }
            (Input::Rgba8(_, input), CapturedInput::Plane(bytes)) => bytes.matches_bytes(input),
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
                CapturedInput::Plane(Arc::new(PixelStorage::new(copy, 4)))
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
            bytes: Arc::new(PixelStorage::new(bytes, 4)),
        })
    }
}

/// Ключ заимствует все плоскости. Коллизия хеша сравнивается по точным RGB.
#[derive(Clone, Copy)]
struct PixelTuple<'a> {
    inputs: &'a [CapturedInput],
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
    Plane(Arc<PixelStorage>),
}

impl CapturedInput {
    pub(crate) fn at(&self, ordinal: u32) -> Srgb8 {
        match self {
            Self::Solid(value) => *value,
            Self::Plane(plane) => plane.at(ordinal),
        }
    }

    fn equal_pages(&self, a: usize, b: usize) -> bool {
        match self {
            Self::Solid(_) => true,
            Self::Plane(plane) => plane.page(a) == plane.page(b),
        }
    }
}

/// Исходные пиксели и регистрация определяют наблюдение. Первые представители
/// служат проверке ограничений и не устанавливают равенство физических кадров.
#[derive(Debug)]
pub(crate) struct PixelCapture {
    region: ProgramObservedPixelRegionV1,
    registration: Option<Arc<()>>,
    inputs: Vec<CapturedInput>,
    index: TupleIndex,
    previous: crate::shared::Weak<Self>,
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
    pub(crate) fn added_since<'a>(&'a self, previous: &Shared<Self>) -> Option<&'a [usize]> {
        std::ptr::eq(self.previous.as_ptr(), Shared::as_ptr(previous))
            .then_some(self.index.added.as_deref())
            .flatten()
    }

    pub(super) fn columns(&self) -> usize {
        self.inputs.len()
    }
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
        for registration in inputs.iter().filter_map(|input| input.grid()) {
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
        let mut captured = Vec::new();
        captured
            .try_reserve_exact(inputs.len())
            .map_err(exhausted)?;
        for input in inputs {
            captured.push(input.capture()?);
        }
        let parent =
            previous.filter(|old| {
                old.region == grid.region
                    && old.same_registration(registration)
                    && old.inputs.len() == captured.len()
                    && old.inputs.iter().zip(&captured).all(|(before, after)| {
                        match (before, after) {
                            (CapturedInput::Solid(a), CapturedInput::Solid(b)) => a == b,
                            (CapturedInput::Plane(a), CapturedInput::Plane(b)) => a.shares_base(b),
                            _ => false,
                        }
                    })
            });
        let index = match parent {
            Some(parent) => TupleIndex::patch(parent, &captured)?,
            None => TupleIndex::build(&captured, grid.region.pixel_count() as usize)?,
        };
        Ok(Shared::new(Self {
            region: grid.region,
            registration: registration.cloned(),
            inputs: captured,
            index,
            previous: parent.map_or_else(crate::shared::Weak::new, Shared::downgrade),
        }))
    }
}

pub(crate) struct PixelCases {
    pub(crate) capture: Shared<PixelCapture>,
    pub(crate) verified: Option<super::RevisionBoundObservationV1>,
}

impl SchemaOrderedScenarioSourceV1 for PixelCases {
    fn pixel_capture(&self) -> Option<&Shared<PixelCapture>> {
        Some(&self.capture)
    }
    fn verified_observation(&self) -> Option<&super::RevisionBoundObservationV1> {
        self.verified.as_ref()
    }
    fn scenario_count(&self) -> usize {
        self.capture.index.first.len()
    }
    fn scenario_id(&self, index: usize) -> ScenarioId {
        ScenarioId::new(self.capture.index.first[index] + 1)
    }
    fn value_count(&self, _: usize) -> usize {
        self.capture.inputs.len()
    }
    fn value(&self, row: usize, column: usize) -> Srgb8 {
        self.capture.inputs[column].at(self.capture.index.first[row])
    }
}
