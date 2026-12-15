use super::Shared;
use crate::appearance::OpacityInputId;
use crate::composition::AdmittedOpacityV1;

/// A port reads the same physical byte as every other member of its coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramByteOpacityV1 {
    /// k/255.
    Direct,
    /// (255-k)/255, taking the complement before normalization.
    Complement,
    /// Two admitted straight-opacity endpoints on the same UNORM8 coordinate.
    Range(ByteOpacityRange),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteOpacityRange {
    from: AdmittedOpacityV1,
    to: AdmittedOpacityV1,
}

impl ProgramByteOpacityV1 {
    /// Binds finite endpoints in `[0, 1]`. Full-range paths keep their existing representation.
    pub fn range(from: f64, to: f64) -> Option<Self> {
        let from = AdmittedOpacityV1::new(from).ok()?;
        let to = AdmittedOpacityV1::new(to).ok()?;
        Some(match (from, to) {
            (AdmittedOpacityV1::TRANSPARENT, AdmittedOpacityV1::OPAQUE) => Self::Direct,
            (AdmittedOpacityV1::OPAQUE, AdmittedOpacityV1::TRANSPARENT) => Self::Complement,
            _ => Self::Range(ByteOpacityRange { from, to }),
        })
    }

    /// Physical straight opacity at this registered renderer byte.
    pub fn opacity(self, byte: u8) -> f64 {
        let level = match self {
            Self::Direct => byte,
            Self::Complement => 255 - byte,
            Self::Range(range) => {
                let from = range.from.value();
                let to = range.to.value();
                let (low, high, phase) = if from <= to {
                    (from, to, byte)
                } else {
                    (to, from, 255 - byte)
                };
                return match phase {
                    0 => low,
                    255 => high,
                    _ => low + (high - low) * (f64::from(phase) / 255.0),
                };
            }
        };
        f64::from(level) / 255.0
    }

    pub(crate) fn varies(self) -> bool {
        !matches!(self, Self::Range(range) if range.from == range.to)
    }

    pub(crate) fn value(self, byte: u8) -> AdmittedOpacityV1 {
        AdmittedOpacityV1::new(self.opacity(byte)).expect("a UNORM8 level is in the unit interval")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ObservedOpacitiesV1 {
    Constant(Shared<[AdmittedOpacityV1]>),
    Pixels {
        initial: Shared<[AdmittedOpacityV1]>,
        columns: Shared<[(OpacityInputId, usize)]>,
        source_ports: Shared<[(OpacityInputId, OpacityInputId)]>,
    },
    Coordinate {
        separate_surfaces: bool,
        initial: Shared<[AdmittedOpacityV1]>,
        ports: Shared<[(OpacityInputId, ProgramByteOpacityV1)]>,
    },
}

impl From<Vec<AdmittedOpacityV1>> for ObservedOpacitiesV1 {
    fn from(values: Vec<AdmittedOpacityV1>) -> Self {
        Self::Constant(values.into())
    }
}

#[cfg(test)]
impl From<&[AdmittedOpacityV1]> for ObservedOpacitiesV1 {
    fn from(values: &[AdmittedOpacityV1]) -> Self {
        Self::Constant(values.into())
    }
}

impl AsRef<[AdmittedOpacityV1]> for ObservedOpacitiesV1 {
    fn as_ref(&self) -> &[AdmittedOpacityV1] {
        match self {
            Self::Constant(values) => values,
            Self::Coordinate { initial, .. } | Self::Pixels { initial, .. } => initial,
        }
    }
}

/// Spatial support is contiguous at byte zero. When no factor or joint
/// objective reads both axes, the 255 remaining bytes use their first spatial
/// representative; otherwise each byte receives the complete spatial support.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpacityByteCases {
    pub(crate) spatial: std::num::NonZeroUsize,
    pub(crate) separate: bool,
}
impl OpacityByteCases {
    pub(crate) fn len(self) -> Option<usize> {
        if self.separate {
            self.spatial.get().checked_add(255)
        } else {
            self.spatial.get().checked_mul(256)
        }
    }
    pub(crate) fn coordinates(self, row: usize) -> Option<(usize, u8)> {
        if self.separate {
            if row < self.spatial.get() {
                Some((row, 0))
            } else {
                Some((0, u8::try_from(row - self.spatial.get() + 1).ok()?))
            }
        } else {
            Some((row % self.spatial, u8::try_from(row / self.spatial).ok()?))
        }
    }
}
impl ObservedOpacitiesV1 {
    pub(crate) fn cases(&self, spatial: usize) -> Option<OpacityByteCases> {
        match self {
            Self::Coordinate {
                separate_surfaces, ..
            } => Some(OpacityByteCases {
                spatial: std::num::NonZeroUsize::new(spatial)?,
                separate: *separate_surfaces,
            }),
            Self::Constant(_) | Self::Pixels { .. } => None,
        }
    }

    pub(crate) fn byte_ports(&self) -> Option<&[(OpacityInputId, ProgramByteOpacityV1)]> {
        match self {
            Self::Constant(_) | Self::Pixels { .. } => None,
            Self::Coordinate { ports, .. } => Some(ports),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpacityCaseV1<'a> {
    Coordinate {
        byte: u8,
        ports: &'a [(OpacityInputId, ProgramByteOpacityV1)],
    },
    Pixels {
        values: &'a [crate::lcs_occurrence::ColorSignal],
        columns: &'a [(OpacityInputId, usize)],
    },
}

impl OpacityCaseV1<'_> {
    pub(crate) fn phase(self) -> Option<u8> {
        match self {
            Self::Coordinate { byte, .. } => Some(byte),
            Self::Pixels { .. } => None,
        }
    }

    pub(crate) fn opacity(
        self,
        port: OpacityInputId,
        fallback: AdmittedOpacityV1,
    ) -> AdmittedOpacityV1 {
        match self {
            Self::Coordinate { byte, ports } => ports
                .binary_search_by_key(&port, |entry| entry.0)
                .map_or(fallback, |index| ports[index].1.value(byte)),
            Self::Pixels { values, columns } => columns
                .binary_search_by_key(&port, |entry| entry.0)
                .map_or(fallback, |index| {
                    ProgramByteOpacityV1::Direct.value(values[columns[index].1].srgb8().bytes()[0])
                }),
        }
    }
}
