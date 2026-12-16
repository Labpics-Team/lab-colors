//! Совмещённые пиксельные наблюдения и их координаты в нативных SDK.
use super::{
    ColorFrame, ColorObservation, ColorProgram, ColorUpdate, ColorUpdateHost, ColorUse,
    ColorViolation, CompiledApplications, Result,
};
use crate::{LabColorsError, ProgramRgb8};
use labcolors_core::program_wire as core;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(uniffi::Object)]
pub struct ColorPixelGrid {
    grid: Arc<core::ProgramPixelGridV1>,
}

#[uniffi::export]
impl ColorPixelGrid {
    #[uniffi::constructor]
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Result<Arc<Self>> {
        let grid = core::ProgramPixelGridV1::new(x, y, width, height)
            .map_err(|_| LabColorsError::new("color_invalid_context", "ColorPixelGrid"))?;
        Ok(Arc::new(Self {
            grid: Arc::new(grid),
        }))
    }

    /// Открывает набор входов схемы для низкоуровневого ProgramRuntime.
    pub fn observation(&self, solids: Vec<u8>) -> Result<Arc<crate::RegisteredPixelInputs>> {
        let bindings = core::ProgramPixelBindingsV1::new(self.grid.clone(), &solids)
            .map_err(|error| crate::program::runtime_error(error, "updateObservedPixels"))?;
        Ok(Arc::new(crate::RegisteredPixelInputs::new(bindings)))
    }

    /// One row-major byte of physical opacity per registered device pixel.
    pub fn alpha8(&self, bytes: Vec<u8>) -> Result<Arc<ColorPixelCoverage>> {
        self.grid
            .own_alpha8(bytes)
            .map(|plane| Arc::new(ColorPixelCoverage { plane }))
            .map_err(|e| area_error(e, "alpha8"))
    }

    /// Построчные, уже совмещённые пиксели завершённой непрозрачной подложки в sRGB.
    pub fn rgba8(&self, bytes: Vec<u8>) -> Result<Arc<ColorPixelPlane>> {
        let plane = self
            .grid
            .own_rgba8(bytes)
            .map_err(|_| LabColorsError::new("color_invalid_context", "rgba8"))?;
        Ok(Arc::new(ColorPixelPlane { plane }))
    }
}

#[derive(uniffi::Object)]
pub struct ColorPixelCoverage {
    pub(crate) plane: core::ProgramPixelCoverageV1,
}
#[uniffi::export]
impl ColorPixelCoverage {
    pub fn alpha_at(&self, x: i32, y: i32) -> Option<u8> {
        self.plane.alpha8_at(x, y)
    }
    pub fn copy_alpha8(&self) -> Result<Vec<u8>> {
        self.plane
            .copy_alpha8()
            .map_err(|e| crate::program::runtime_error(e, "copyAlpha8"))
    }
    pub fn patch_alpha8(
        &self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        bytes: Vec<u8>,
    ) -> Result<Arc<Self>> {
        self.plane
            .patch_alpha8(x, y, width, height, &bytes)
            .map(|plane| Arc::new(Self { plane }))
            .map_err(|e| crate::program::runtime_error(e, "patchAlpha8"))
    }
}
#[derive(uniffi::Object)]
pub struct ColorPixelPlane {
    pub(crate) plane: core::ProgramPixelPlaneV1,
}

/// Registered samples occupied by one use in the renderer.
#[derive(uniffi::Object)]
pub struct ColorPixelArea {
    pub(crate) area: core::ProgramPixelAreaV1,
}

#[derive(uniffi::Object)]
pub struct ColorPixelAxis {
    axis: Arc<core::ProgramPixelAxisV1>,
}

#[derive(uniffi::Record)]
pub struct ColorPixelPlacement {
    pub application: Arc<ColorUse>,
    pub area: Arc<ColorPixelArea>,
}

#[derive(uniffi::Object)]
pub struct ColorPixelScene {
    grid: Arc<core::ProgramPixelGridV1>,
    placements: Vec<ColorPixelPlacement>,
    planes: Planes,
    pub(super) opacities: HashMap<String, Arc<ColorPixelCoverage>>,
    pub(super) surfaces: HashMap<String, ProgramRgb8>,
}

impl ColorPixelScene {
    pub(super) fn occurrences<'a>(
        &'a self,
        applications: &CompiledApplications,
        op: &str,
    ) -> Result<Vec<(u32, &'a core::ProgramPixelAreaV1)>> {
        self.placements
            .iter()
            .map(|p| Ok((applications.occurrence(&p.application, op)?, &p.area.area)))
            .collect()
    }
}

fn area_error(error: core::ProgramRuntimeErrorV1, op: &str) -> LabColorsError {
    if matches!(error, core::ProgramRuntimeErrorV1::Update) {
        LabColorsError::new("color_invalid_context", op)
    } else {
        crate::program::runtime_error(error, op)
    }
}

impl ColorPixelArea {
    fn wrap(
        area: std::result::Result<core::ProgramPixelAreaV1, core::ProgramRuntimeErrorV1>,
        op: &str,
    ) -> Result<Arc<ColorPixelArea>> {
        Ok(Arc::new(Self {
            area: area.map_err(|e| area_error(e, op))?,
        }))
    }
}

#[uniffi::export]
impl ColorPixelGrid {
    pub fn rectangle(
        &self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> Result<Arc<ColorPixelArea>> {
        ColorPixelArea::wrap(self.grid.rectangle(x, y, width, height), "rectangle")
    }
    /// One byte per device pixel. Nonzero samples belong to the footprint.
    pub fn mask(&self, bytes: Vec<u8>) -> Result<Arc<ColorPixelArea>> {
        ColorPixelArea::wrap(self.grid.mask(&bytes), "mask")
    }
    pub fn points(&self, points: Vec<ColorDevicePixel>) -> Result<Arc<ColorPixelArea>> {
        let mut xy = Vec::new();
        let size = points
            .len()
            .checked_mul(2)
            .ok_or_else(|| LabColorsError::new("program_resource_exhausted", "points"))?;
        xy.try_reserve_exact(size)
            .map_err(|_| LabColorsError::new("program_resource_exhausted", "points"))?;
        xy.extend(points.into_iter().flat_map(|p| [p.x, p.y]));
        ColorPixelArea::wrap(self.grid.points(&xy), "points")
    }
    #[uniffi::method(default(surfaces = None))]
    pub fn scene(
        &self,
        planes: HashMap<String, Arc<ColorPixelPlane>>,
        placements: Vec<ColorPixelPlacement>,
        surfaces: Option<HashMap<String, ProgramRgb8>>,
    ) -> Result<Arc<ColorPixelScene>> {
        self.scene_with_opacities(planes, placements, HashMap::new(), surfaces)
    }

    /// Each opacity plane describes the straight material fraction at the same device sites.
    #[uniffi::method(default(surfaces = None))]
    pub fn scene_with_opacities(
        &self,
        planes: HashMap<String, Arc<ColorPixelPlane>>,
        placements: Vec<ColorPixelPlacement>,
        opacities: HashMap<String, Arc<ColorPixelCoverage>>,
        surfaces: Option<HashMap<String, ProgramRgb8>>,
    ) -> Result<Arc<ColorPixelScene>> {
        let mut seen = HashSet::new();
        if placements.is_empty() && planes.is_empty() && opacities.is_empty()
            || placements.iter().any(|p| {
                !std::ptr::eq(p.area.area.grid(), self.grid.as_ref())
                    || !seen.insert((Arc::as_ptr(&p.application.identity), p.application.node))
            })
            || planes
                .values()
                .any(|p| !std::ptr::eq(p.plane.grid(), self.grid.as_ref()))
            || opacities
                .values()
                .any(|p| !std::ptr::eq(p.plane.grid(), self.grid.as_ref()))
        {
            return Err(LabColorsError::new("color_invalid_context", "scene"));
        }
        Ok(Arc::new(ColorPixelScene {
            grid: self.grid.clone(),
            planes,
            placements,
            opacities,
            surfaces: surfaces.unwrap_or_default(),
        }))
    }
}

#[uniffi::export]
impl ColorPixelArea {
    pub fn correspondence(&self) -> Arc<ColorPixelAxis> {
        Arc::new(ColorPixelAxis {
            axis: self.area.correspondence(),
        })
    }
    pub fn on_axis(&self, axis: Arc<ColorPixelAxis>) -> Result<Arc<Self>> {
        Self::wrap(self.area.on_axis(&axis.axis), "onAxis")
    }
}

#[uniffi::export]
impl ColorUse {
    pub fn at(self: Arc<Self>, area: Arc<ColorPixelArea>) -> ColorPixelPlacement {
        ColorPixelPlacement {
            application: self,
            area,
        }
    }
}

#[uniffi::export]
impl ColorPixelPlane {
    /// Независимая построчная копия текущей плоскости, включая все прямоугольные правки.
    pub fn copy_rgba8(&self) -> Result<Vec<u8>> {
        self.plane
            .copy_rgba8()
            .map_err(|error| crate::program::runtime_error(error, "copyRgba8"))
    }

    /// Заменяет прямоугольник в координатах регистрации, сохраняя прежнюю плоскость.
    pub fn patch_rgba8(
        &self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        bytes: Vec<u8>,
    ) -> Result<Arc<Self>> {
        let plane = self
            .plane
            .patch_rgba8(x, y, width, height, &bytes)
            .map_err(|error| crate::program::runtime_error(error, "patchRgba8"))?;
        Ok(Arc::new(Self { plane }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ColorDevicePixel {
    pub x: i32,
    pub y: i32,
}

impl From<core::ProgramPixelV1> for ColorDevicePixel {
    fn from(pixel: core::ProgramPixelV1) -> Self {
        Self {
            x: pixel.x,
            y: pixel.y,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ColorObservedPixelRegion {
    pub origin: ColorDevicePixel,
    pub width: u32,
    pub height: u32,
}

impl From<core::ProgramObservedPixelRegionV1> for ColorObservedPixelRegion {
    fn from(region: core::ProgramObservedPixelRegionV1) -> Self {
        Self {
            origin: region.origin().into(),
            width: region.width(),
            height: region.height(),
        }
    }
}

impl ColorObservedPixelRegion {
    pub(crate) fn grid(
        self,
    ) -> std::result::Result<core::ProgramPixelGridV1, core::ProgramRuntimeErrorV1> {
        core::ProgramPixelGridV1::new(self.origin.x, self.origin.y, self.width, self.height)
    }
}

#[derive(uniffi::Record)]
pub struct ColorPixelViolation {
    pub violation: ColorViolation,
    /// Первое наблюдавшееся место этого физического сочетания. У общего условия место отсутствует.
    pub pixel: Option<ColorDevicePixel>,
}

#[derive(uniffi::Record)]
pub struct ColorUsePixel {
    pub application: Arc<ColorUse>,
    pub pixel: ColorDevicePixel,
}

#[derive(uniffi::Record)]
pub struct ColorPlacedViolation {
    pub violation: ColorViolation,
    pub pixels: Vec<ColorUsePixel>,
}

#[uniffi::export]
impl ColorFrame {
    pub fn located_pixel_region(&self) -> Option<ColorObservedPixelRegion> {
        self.snapshot.located_pixel_region()
    }

    /// Each endpoint is reported at its own device address.
    #[uniffi::method(default(application = None))]
    pub fn placed_pixel_violations(
        &self,
        application: Option<Arc<ColorUse>>,
    ) -> Result<Vec<ColorPlacedViolation>> {
        self.applications.violations(
            self.snapshot.inner.diagnostics(),
            application.as_deref(),
            |index, violation| {
                let mut pixels = Vec::new();
                for participant in &violation.participants {
                    let id = self
                        .applications
                        .occurrence(&participant.application, "placedPixelViolations")?;
                    if let Some(pixel) = self.snapshot.inner.placed_pixel_witness(index, id) {
                        pixels.push(ColorUsePixel {
                            application: participant.application.clone(),
                            pixel: pixel.into(),
                        });
                    }
                }
                Ok(ColorPlacedViolation { violation, pixels })
            },
        )
    }
    pub fn observed_pixel_region(&self) -> Option<ColorObservedPixelRegion> {
        self.snapshot.observed_pixel_region()
    }

    #[uniffi::method(default(application = None))]
    pub fn pixel_violations(
        &self,
        application: Option<Arc<ColorUse>>,
    ) -> Result<Vec<ColorPixelViolation>> {
        self.applications.violations(
            self.snapshot.inner.diagnostics(),
            application.as_deref(),
            |index, violation| {
                Ok(ColorPixelViolation {
                    violation,
                    pixel: self
                        .snapshot
                        .inner
                        .observed_pixel_witness(index)
                        .map(Into::into),
                })
            },
        )
    }
}

pub(super) type Planes = HashMap<String, Arc<ColorPixelPlane>>;

#[derive(Clone, Copy)]
pub(super) enum PixelContext<'a> {
    Whole(&'a Planes),
    Scene(&'a ColorPixelScene),
}
impl<'a> PixelContext<'a> {
    pub(super) fn grid(self) -> Option<&'a core::ProgramPixelGridV1> {
        match self {
            Self::Whole(planes) => planes.values().next().map(|p| p.plane.grid()),
            Self::Scene(scene) => Some(&scene.grid),
        }
    }
    pub(super) fn planes(self) -> &'a Planes {
        match self {
            Self::Whole(p) => p,
            Self::Scene(s) => &s.planes,
        }
    }
    pub(super) fn placed_scene(self) -> Option<&'a ColorPixelScene> {
        match self {
            Self::Scene(s) if !s.placements.is_empty() => Some(s),
            _ => None,
        }
    }
    pub(super) fn opacity_planes(self) -> Option<&'a HashMap<String, Arc<ColorPixelCoverage>>> {
        match self {
            Self::Scene(scene) if !scene.opacities.is_empty() => Some(&scene.opacities),
            _ => None,
        }
    }
}

#[uniffi::export]
impl ColorProgram {
    #[uniffi::method(default(surfaces = None))]
    pub fn resolve_pixels(
        &self,
        planes: HashMap<String, Arc<ColorPixelPlane>>,
        surfaces: Option<HashMap<String, ProgramRgb8>>,
    ) -> Result<Arc<ColorFrame>> {
        self.resolve_context(
            &surfaces.unwrap_or_default(),
            ColorObservation::Pixels(
                crate::ColorResolutionPriority::Quality,
                PixelContext::Whole(&planes),
                None,
            ),
            None,
            "resolvePixels",
        )
    }

    #[uniffi::method(default(surfaces = None))]
    pub fn resolve_pixels_with(
        &self,
        planes: HashMap<String, Arc<ColorPixelPlane>>,
        host: Box<dyn ColorUpdateHost>,
        surfaces: Option<HashMap<String, ProgramRgb8>>,
    ) -> Result<ColorUpdate> {
        self.resolve_context_with(
            &surfaces.unwrap_or_default(),
            ColorObservation::Pixels(
                crate::ColorResolutionPriority::Quality,
                PixelContext::Whole(&planes),
                None,
            ),
            None,
            host,
            "resolvePixelsWith",
        )
    }

    pub fn resolve_scene(&self, scene: Arc<ColorPixelScene>) -> Result<Arc<ColorFrame>> {
        self.resolve_context(
            &scene.surfaces,
            ColorObservation::Pixels(
                crate::ColorResolutionPriority::Quality,
                PixelContext::Scene(&scene),
                None,
            ),
            None,
            "resolveScene",
        )
    }

    pub fn resolve_scene_with(
        &self,
        scene: Arc<ColorPixelScene>,
        host: Box<dyn ColorUpdateHost>,
    ) -> Result<ColorUpdate> {
        self.resolve_context_with(
            &scene.surfaces,
            ColorObservation::Pixels(
                crate::ColorResolutionPriority::Quality,
                PixelContext::Scene(&scene),
                None,
            ),
            None,
            host,
            "resolveSceneWith",
        )
    }
}

/// Resolve one registered frame, including any named pigment or material changes.
#[uniffi::export]
pub fn resolve_pixel_scene_with_priority(
    program: Arc<ColorProgram>,
    scene: Arc<ColorPixelScene>,
    anchors: HashMap<String, ProgramRgb8>,
    opacities: Option<HashMap<String, f64>>,
    priority: crate::ColorResolutionPriority,
) -> Result<Arc<ColorFrame>> {
    program.resolve_context(
        &scene.surfaces,
        ColorObservation::Pixels(priority, PixelContext::Scene(&scene), Some(&anchors)),
        opacities.as_ref(),
        "resolveScene",
    )
}

#[uniffi::export]
pub fn resolve_pixel_scene_with_host_and_priority(
    program: Arc<ColorProgram>,
    scene: Arc<ColorPixelScene>,
    anchors: HashMap<String, ProgramRgb8>,
    opacities: Option<HashMap<String, f64>>,
    priority: crate::ColorResolutionPriority,
    host: Box<dyn ColorUpdateHost>,
) -> Result<ColorUpdate> {
    program.resolve_context_with(
        &scene.surfaces,
        ColorObservation::Pixels(priority, PixelContext::Scene(&scene), Some(&anchors)),
        opacities.as_ref(),
        host,
        "resolveSceneWith",
    )
}
