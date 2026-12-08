//! Portable LCS values; generated Swift/Kotlin bindings own no Rust handle.

use labcolors_core::lcs::{LcsCoordinateError, LcsPoint as CorePoint, LcsViewing as CoreViewing};

use crate::{LabColorsError, ProgramRgb8};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LcsViewing {
    Average,
    Dim,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct LcsPoint {
    pub jp: f64,
    pub u: f64,
    pub v: f64,
    pub viewing: LcsViewing,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct LcsXyz {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl From<LcsViewing> for CoreViewing {
    fn from(value: LcsViewing) -> Self {
        match value {
            LcsViewing::Average => Self::Average,
            LcsViewing::Dim => Self::Dim,
        }
    }
}

impl From<LcsPoint> for CorePoint {
    fn from(value: LcsPoint) -> Self {
        Self {
            jp: value.jp,
            u: value.u,
            v: value.v,
            viewing: value.viewing.into(),
        }
    }
}

fn point(value: CorePoint) -> LcsPoint {
    let viewing = match value.viewing {
        CoreViewing::Average => LcsViewing::Average,
        CoreViewing::Dim => LcsViewing::Dim,
    };
    LcsPoint {
        jp: value.jp,
        u: value.u,
        v: value.v,
        viewing,
    }
}

fn error(reason: LcsCoordinateError, operation: &str) -> LabColorsError {
    LabColorsError::new(reason.sdk_code(), operation)
}

#[uniffi::export]
pub fn lcs_from_srgb(color: ProgramRgb8, viewing: LcsViewing) -> LcsPoint {
    point(CorePoint::from_srgb(color.into(), viewing.into()))
}

#[uniffi::export]
pub fn lcs_interpolate(
    start: LcsPoint,
    end: LcsPoint,
    fraction: f64,
) -> Result<LcsPoint, LabColorsError> {
    CorePoint::from(start)
        .interpolate(end.into(), fraction)
        .map(point)
        .map_err(|reason| error(reason, "lcsInterpolate"))
}

#[uniffi::export]
pub fn lcs_to_xyz(value: LcsPoint) -> Result<Option<LcsXyz>, LabColorsError> {
    CorePoint::from(value)
        .to_xyz()
        .map(|xyz| xyz.map(|[x, y, z]| LcsXyz { x, y, z }))
        .map_err(|reason| error(reason, "lcsToXyz"))
}

#[uniffi::export]
pub fn lcs_project_srgb(value: LcsPoint) -> Result<ProgramRgb8, LabColorsError> {
    CorePoint::from(value)
        .project_srgb()
        .map(Into::into)
        .map_err(|reason| error(reason, "lcsProjectSrgb"))
}
