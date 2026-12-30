use super::{ColorRolePreference, LabColorsError, Result};
use labcolors_core::program_wire::{AuthoredChroma, AuthoredColorIdentity, AuthoredRoleLimits};

/// Обе границы включены.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct ColorRange {
    pub minimum: f64,
    pub maximum: f64,
}

impl From<ColorRange> for [f64; 2] {
    fn from(range: ColorRange) -> Self {
        [range.minimum, range.maximum]
    }
}

/// Характер краски, общий для всех применений адаптивной роли.
#[derive(Debug, Default, Clone, Copy, uniffi::Record)]
pub struct ColorRoleOptions {
    #[uniffi(default = false)]
    pub neutral: bool,
    #[uniffi(default = None)]
    pub max_hue_deviation: Option<f64>,
    #[uniffi(default = None)]
    pub chroma: Option<ColorRange>,
    #[uniffi(default = None)]
    pub lightness: Option<ColorRange>,
    #[uniffi(default = None)]
    pub max_change: Option<f64>,
    #[uniffi(default = None)]
    pub prefer: Option<ColorRolePreference>,
}

impl ColorRoleOptions {
    pub(super) fn limits(self, relative: Option<ColorRange>) -> Result<Option<AuthoredRoleLimits>> {
        let chroma = match (self.chroma, relative) {
            (Some(_), Some(_)) => {
                return Err(LabColorsError::new("color_invalid_definition", "role"));
            }
            (Some(range), None) => Some(AuthoredChroma::Absolute(range.into())),
            (None, Some(range)) => Some(AuthoredChroma::Relative(range.into())),
            (None, None) => None,
        };
        let limits = AuthoredRoleLimits {
            identity: AuthoredColorIdentity {
                hue_deviation: self.max_hue_deviation,
                chroma,
                lightness: self.lightness.map(Into::into),
            },
            max_change: self.max_change,
        };
        Ok((limits != AuthoredRoleLimits::default()).then_some(limits))
    }
}

pub(super) enum RoleKind {
    Fixed,
    Adaptive(ColorRoleOptions, Option<ColorRange>),
}
