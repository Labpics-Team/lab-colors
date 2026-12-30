//! The renderer reads the physical source and straight opacity of every admitted occurrence.
use super::*;
use crate::composition::AdmittedOpacityV1 as Alpha;
use crate::observation::ProgramByteOpacityV1;
use crate::observation::pixels::ProgramPixelCoverageV1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Port {
    Constant(Alpha),
    Byte(ProgramByteOpacityV1),
    Pixels(usize),
}

impl Port {
    fn at(
        self,
        byte: u8,
        coverage: &[(u32, ProgramPixelCoverageV1)],
        pixel: Option<(i32, i32)>,
    ) -> Option<Alpha> {
        match self {
            Self::Constant(alpha) => Some(alpha),
            Self::Byte(direction) => Some(direction.value(byte)),
            Self::Pixels(index) => {
                let (x, y) = pixel?;
                Some(ProgramByteOpacityV1::Direct.value(coverage[index].1.alpha8_at(x, y)?))
            }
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
    original_ports: usize,
    coverage: Vec<(u32, ProgramPixelCoverageV1)>,
}

impl ProgramRasterPaints {
    /// All material values at this byte for scalar and byte-coordinate frames. A spatial
    /// frame has no scalar tuple; use `material_samples` or read a particular device site.
    pub fn opacities_at(&self, byte: u8) -> impl ExactSizeIterator<Item = f64> + '_ {
        self.material_samples(byte)
            .take(if self.coverage.is_empty() {
                self.original_ports
            } else {
                0
            })
            .map(|alpha| alpha.expect("scalar frame"))
    }

    /// Public wire ports in their original order, independent of internal site specializations.
    pub fn material_samples(&self, byte: u8) -> impl ExactSizeIterator<Item = Option<f64>> + '_ {
        self.ports[..self.original_ports]
            .iter()
            .map(move |(_, port)| port.at(byte, &self.coverage, None).map(Alpha::value))
    }

    fn occurrence(&self, id: u32) -> Option<(Srgb8, Opacity)> {
        let row = self.occurrences.binary_search_by_key(&id, |r| r.0).ok()?;
        Some(self.paints[self.occurrences[row].1])
    }

    /// Intrinsic pigment is available independently of its coverage at any site.
    pub fn source(&self, occurrence: u32) -> Option<Srgb8> {
        Some(self.occurrence(occurrence)?.0)
    }

    /// Read the actual pigment and local straight opacity at one registered phase.
    pub fn paint(&self, occurrence: u32, byte: u8) -> Option<(Srgb8, f64)> {
        self.sample(occurrence, byte, None)
    }

    /// Physical paint at an absolute registered device coordinate.
    pub fn paint_at(&self, occurrence: u32, byte: u8, x: i32, y: i32) -> Option<(Srgb8, f64)> {
        self.sample(occurrence, byte, Some((x, y)))
    }

    fn sample(&self, occurrence: u32, byte: u8, pixel: Option<(i32, i32)>) -> Option<(Srgb8, f64)> {
        let (rgb, mut opacity) = self.occurrence(occurrence)?;
        let mut factors = Vec::new();
        // Authored uses normally have one factor. For layered wire paints keep the
        // original multiplication order, including binary64 rounding and underflow.
        let base = loop {
            match opacity {
                Opacity::Single(port) => break port.at(byte, &self.coverage, pixel)?,
                Opacity::Product { parent, local } => {
                    factors.push(local.at(byte, &self.coverage, pixel)?);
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
        self.sample_opacity(port, byte, None)
    }

    pub fn opacity_at(&self, port: u32, byte: u8, x: i32, y: i32) -> Option<f64> {
        self.sample_opacity(port, byte, Some((x, y)))
    }

    fn sample_opacity(&self, port: u32, byte: u8, pixel: Option<(i32, i32)>) -> Option<f64> {
        let i = self.ports[..self.original_ports]
            .binary_search_by_key(&port, |r| r.0)
            .ok()?;
        Some(self.ports[i].1.at(byte, &self.coverage, pixel)?.value())
    }
}

impl CompiledAppearanceGraph {
    pub(crate) fn raster_paints(
        &self,
        bindings: &AdmittedAppearanceBindings,
        phases: &[(OpacityInputId, ProgramByteOpacityV1)],
        source_ports: &[(OpacityInputId, OpacityInputId)],
        coverage: &[(u32, ProgramPixelCoverageV1)],
    ) -> Result<ProgramRasterPaints, BindingError> {
        let mut ports = Vec::new();
        ports
            .try_reserve_exact(bindings.opacities.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        let mut original_ports = bindings.opacities.len();
        for &(id, alpha) in &bindings.opacities {
            let port = if let Ok(i) = source_ports.binary_search_by_key(&id, |r| r.0) {
                let source = source_ports[i].1;
                // Placement appends private opacity IDs after the entire original wire schema.
                if id != source {
                    original_ports = original_ports.min(ports.len());
                }
                let index = coverage
                    .binary_search_by_key(&source.value(), |r| r.0)
                    .map_err(|_| BindingError::MissingOpacityBinding { input: source })?;
                Port::Pixels(index)
            } else {
                phases
                    .binary_search_by_key(&id, |&(p, _)| p)
                    .map_or(Port::Constant(alpha), |i| Port::Byte(phases[i].1))
            };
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
            original_ports,
            coverage: coverage.to_vec(),
        })
    }
}
