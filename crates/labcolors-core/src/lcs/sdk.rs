//! Value boundary shared by the generated SDK bindings. No renderer state.

use super::{LcsCoordinateError, LcsCoordinates};
use crate::{CurvePosition, Srgb8, ViewingConditions};

impl LcsCoordinateError {
    /// Stable reason shared by the SDK adapters.
    pub const fn sdk_code(self) -> &'static str {
        match self {
            Self::InvalidCoordinates | Self::InvalidLinearSrgb => "invalid_lcs_point",
            Self::OutsideModelDomain => "lcs_outside_model_domain",
            Self::DifferentViewingConditions => "lcs_viewing_mismatch",
            Self::InvalidInterpolationPosition => "invalid_lcs_fraction",
        }
    }
}

/// The named viewing conditions admitted by the SDK. Neither is a UI theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LcsViewing {
    Average,
    Dim,
}

impl LcsViewing {
    fn conditions(self) -> ViewingConditions {
        match self {
            Self::Average => ViewingConditions::srgb(),
            Self::Dim => ViewingConditions::dim_surround(),
        }
    }
}

/// A copyable coordinate request. Coordinates are admitted when used, so an
/// edit may move outside the invertible domain or the sRGB gamut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LcsPoint {
    pub jp: f64,
    pub u: f64,
    pub v: f64,
    pub viewing: LcsViewing,
}

impl LcsPoint {
    pub fn from_srgb(rgb: Srgb8, viewing: LcsViewing) -> Self {
        Self::from_coordinates(
            LcsCoordinates::from_srgb8(rgb, &viewing.conditions()),
            viewing,
        )
    }

    pub fn interpolate(self, end: Self, fraction: f64) -> Result<Self, LcsCoordinateError> {
        let position = CurvePosition::new(fraction)
            .map_err(|_| LcsCoordinateError::InvalidInterpolationPosition)?;
        let mixed = self
            .coordinates()?
            .interpolate(end.coordinates()?, position)?;
        Ok(Self::from_coordinates(mixed, self.viewing))
    }

    /// A valid request beyond the CAM16 inverse branch has no XYZ result.
    /// Malformed coordinate requests still return an error.
    pub fn to_xyz(self) -> Result<Option<[f64; 3]>, LcsCoordinateError> {
        match self.coordinates()?.to_xyz() {
            Ok(xyz) => Ok(Some(xyz)),
            Err(LcsCoordinateError::OutsideModelDomain) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn project_srgb(self) -> Result<Srgb8, LcsCoordinateError> {
        Ok(self.coordinates()?.project_srgb8())
    }

    fn coordinates(self) -> Result<LcsCoordinates, LcsCoordinateError> {
        LcsCoordinates::new(self.jp, [self.u, self.v], &self.viewing.conditions())
    }

    fn from_coordinates(value: LcsCoordinates, viewing: LcsViewing) -> Self {
        let [u, v] = value.uv();
        Self {
            jp: value.jp(),
            u,
            v,
            viewing,
        }
    }
}
