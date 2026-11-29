//! Совмещённые пиксельные наблюдения и их координаты в нативных SDK.
use super::{
    ColorFrame, ColorProgram, ColorUpdate, ColorUpdateHost, ColorUse, ColorViolation, Result,
};
use crate::{LabColorsError, ProgramRgb8};
use labcolors_core::program_wire as core;
use std::collections::HashMap;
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
pub struct ColorPixelPlane {
    pub(crate) plane: core::ProgramPixelPlaneV1,
}

#[uniffi::export]
impl ColorPixelPlane {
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

#[uniffi::export]
impl ColorFrame {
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
            |index, violation| ColorPixelViolation {
                violation,
                pixel: self
                    .snapshot
                    .inner
                    .observed_pixel_witness(index)
                    .map(Into::into),
            },
        )
    }
}

pub(super) type Planes = HashMap<String, Arc<ColorPixelPlane>>;

#[uniffi::export]
impl ColorProgram {
    #[uniffi::method(default(surfaces = None))]
    pub fn resolve_pixels(
        &self,
        planes: HashMap<String, Arc<ColorPixelPlane>>,
        surfaces: Option<HashMap<String, ProgramRgb8>>,
    ) -> Result<Arc<ColorFrame>> {
        self.resolve_context(surfaces.unwrap_or_default(), Some(planes), "resolvePixels")
    }

    #[uniffi::method(default(surfaces = None))]
    pub fn resolve_pixels_with(
        &self,
        planes: HashMap<String, Arc<ColorPixelPlane>>,
        host: Box<dyn ColorUpdateHost>,
        surfaces: Option<HashMap<String, ProgramRgb8>>,
    ) -> Result<ColorUpdate> {
        self.resolve_context_with(
            surfaces.unwrap_or_default(),
            Some(planes),
            host,
            "resolvePixelsWith",
        )
    }
}
