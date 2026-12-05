//! The renderer reads the physical source and straight opacity of every admitted occurrence.
use super::*;
use crate::composition::AdmittedOpacityV1 as Alpha;
use crate::observation::ProgramByteOpacityV1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Port {
    Constant(Alpha),
    Byte(ProgramByteOpacityV1),
}

impl Port {
    fn at(self, byte: u8) -> Alpha {
        match self {
            Self::Constant(alpha) => alpha,
            Self::Byte(direction) => direction.value(byte),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opacity {
    Single(Port),
    Product { parent: usize, local: Port },
}

impl Opacity {
    fn multiply(self, parent: usize, local: Port) -> Self {
        match (self, local) {
            (Self::Single(Port::Constant(Alpha::OPAQUE)), alpha) => Self::Single(alpha),
            (opacity, Port::Constant(Alpha::OPAQUE)) => opacity,
            (Self::Single(Port::Constant(a)), Port::Constant(b)) => {
                Self::Single(Port::Constant(a.multiply(b)))
            }
            (_, Port::Constant(Alpha::TRANSPARENT))
            | (Self::Single(Port::Constant(Alpha::TRANSPARENT)), _) => {
                Self::Single(Port::Constant(Alpha::TRANSPARENT))
            }
            _ => Self::Product { parent, local },
        }
    }
}

/// Immutable physical inputs of one ready computed frame. Occurrence and opacity
/// IDs refer to its wire graph. Equality covers hidden as well as exported paints.
#[derive(Debug, PartialEq, Eq)]
pub struct ProgramRasterPaints {
    occurrences: Vec<(u32, usize)>,
    paints: Vec<(Srgb8, Opacity)>,
    ports: Vec<(u32, Port)>,
}

impl ProgramRasterPaints {
    /// All lowered material inputs in wire order, including hidden applications.
    pub fn opacities_at(&self, byte: u8) -> impl ExactSizeIterator<Item = f64> + '_ {
        self.ports
            .iter()
            .map(move |(_, port)| port.at(byte).value())
    }

    /// Read the actual pigment and local straight opacity at one registered phase.
    pub fn paint(&self, occurrence: u32, byte: u8) -> Option<(Srgb8, f64)> {
        let i = self
            .occurrences
            .binary_search_by_key(&occurrence, |&(id, _)| id)
            .ok()?;
        let (rgb, mut opacity) = self.paints[self.occurrences[i].1];
        let mut factors = Vec::new();
        // Authored uses normally have one factor. For layered wire paints keep the
        // original multiplication order, including binary64 rounding and underflow.
        let base = loop {
            match opacity {
                Opacity::Single(port) => break port.at(byte),
                Opacity::Product { parent, local } => {
                    factors.push(local.at(byte));
                    opacity = self.paints[parent].1;
                }
            }
        };
        Some((
            rgb,
            factors
                .into_iter()
                .rev()
                .fold(base, Alpha::multiply)
                .value(),
        ))
    }

    /// Read a selected, observed, fixed or phase-bound wire opacity.
    pub fn opacity(&self, port: u32, byte: u8) -> Option<f64> {
        let i = self.ports.binary_search_by_key(&port, |&(id, _)| id).ok()?;
        Some(self.ports[i].1.at(byte).value())
    }
}

impl CompiledAppearanceGraph {
    pub(crate) fn raster_paints(
        &self,
        bindings: &AdmittedAppearanceBindings,
        phases: &[(OpacityInputId, ProgramByteOpacityV1)],
    ) -> Result<ProgramRasterPaints, BindingError> {
        let mut ports = Vec::new();
        ports
            .try_reserve_exact(bindings.opacities.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        for &(id, alpha) in &bindings.opacities {
            let port = phases
                .binary_search_by_key(&id, |&(p, _)| p)
                .map_or(Port::Constant(alpha), |i| Port::Byte(phases[i].1));
            ports.push((id.value(), port));
        }
        let mut paints = Vec::new();
        paints
            .try_reserve_exact(self.paints.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        paints.resize(
            self.paints.len(),
            (
                Srgb8::new([0; 3]),
                Opacity::Single(Port::Constant(Alpha::TRANSPARENT)),
            ),
        );
        for &i in &self.paint_topo {
            paints[i] = match self.paints[i] {
                CompiledPaintSpec::Input { input_index, .. } => {
                    let base = bindings.paint_inputs[input_index].1;
                    (
                        base.source(),
                        Opacity::Single(Port::Constant(base.opacity())),
                    )
                }
                CompiledPaintSpec::Opacity {
                    source,
                    opacity_index,
                    ..
                } => {
                    let (rgb, alpha) = paints[source];
                    (rgb, alpha.multiply(source, ports[opacity_index].1))
                }
            }
        }
        let mut occurrences = Vec::new();
        occurrences
            .try_reserve_exact(self.occurrences.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        occurrences.extend(self.occurrences.iter().map(|o| (o.id.value(), o.subject)));
        Ok(ProgramRasterPaints {
            occurrences,
            paints,
            ports,
        })
    }
}
