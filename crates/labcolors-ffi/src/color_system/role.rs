use super::ColorRolePreference;
use labcolors_core::program_wire::{AuthoredColorIdentity, AuthoredRoleLimits};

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
    pub(super) fn limits(self) -> Option<AuthoredRoleLimits> {
        let limits = AuthoredRoleLimits {
            identity: AuthoredColorIdentity {
                hue_deviation: self.max_hue_deviation,
                chroma: self.chroma.map(Into::into),
                lightness: self.lightness.map(Into::into),
            },
            max_change: self.max_change,
        };
        (limits != AuthoredRoleLimits::default()).then_some(limits)
    }
}

pub(super) enum RoleKind {
    Fixed,
    Adaptive(ColorRoleOptions),
}
