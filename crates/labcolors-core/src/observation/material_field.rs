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
}

impl ProgramByteOpacityV1 {
    pub(crate) fn value(self, byte: u8) -> AdmittedOpacityV1 {
        let level = match self {
            Self::Direct => byte,
            Self::Complement => 255 - byte,
        };
        AdmittedOpacityV1::new(f64::from(level) / 255.0)
            .expect("a UNORM8 level is in the unit interval")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ObservedOpacitiesV1 {
    Constant(Shared<[AdmittedOpacityV1]>),
    Coordinate {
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
            Self::Coordinate { initial, .. } => initial,
        }
    }
}

impl ObservedOpacitiesV1 {
    pub(crate) fn byte_ports(&self) -> Option<&[(OpacityInputId, ProgramByteOpacityV1)]> {
        match self {
            Self::Constant(_) => None,
            Self::Coordinate { ports, .. } => Some(ports),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MaterialCaseV1<'a> {
    pub(crate) byte: u8,
    pub(crate) ports: &'a [(OpacityInputId, ProgramByteOpacityV1)],
}

impl MaterialCaseV1<'_> {
    pub(crate) fn opacity(
        self,
        port: OpacityInputId,
        fallback: AdmittedOpacityV1,
    ) -> AdmittedOpacityV1 {
        self.ports
            .binary_search_by_key(&port, |entry| entry.0)
            .map_or(fallback, |index| self.ports[index].1.value(self.byte))
    }
}
