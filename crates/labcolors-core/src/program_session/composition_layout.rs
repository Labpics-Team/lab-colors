//! The same accepted V3 paint and backdrop graph supplies every adapter's
//! source-over pass. Only registered surface identities belong to the caller.

use super::{CoreProgramDraftV1, OpacitySourceV1, Paint, Surface, TargetIntentV1};
use crate::Srgb8;
use crate::composition::AdmittedOpacityV1 as Alpha;
use crate::program_wire::{
    CompositionCoat, ProgramRuntimeErrorV1 as Error, RasterOpacityDomains, SourceOverStack,
};
use std::collections::HashMap;

mod material_dependencies;
mod stack_alignment;
pub(crate) use material_dependencies::MaterialGroups;

#[derive(Clone, Copy)]
enum Base {
    Input(u32),
    Layer(usize),
}

#[derive(Clone, Copy)]
enum Factor {
    Fixed(Alpha),
    Port(u32),
}
struct Layer {
    id: u32,
    backdrop: Base,
    paint: usize,
}
enum Subject {
    Pigment(u32, Option<Srgb8>),
    Coated { parent: usize, local: Factor },
}

/// Reachable source-over applications with immutable V3 identities. Roots are
/// exported occurrences, chosen in consumer output order.
pub struct ProgramCompositionLayout {
    pub(crate) domains: RasterOpacityDomains,
    roots: Vec<usize>,
    surface_ports: Vec<u32>,
    layers: Vec<Layer>,
    subjects: Vec<Subject>,
}

impl CoreProgramDraftV1 {
    pub(crate) fn composition_layout(
        &self,
        outputs: &[u32],
    ) -> Result<ProgramCompositionLayout, Error> {
        let graph = &self.program;
        // Physical readouts and material trials use computed V3 assignments.
        // Legacy finite targets select RGB and intrinsic alpha as one candidate.
        if graph.assignment.is_none() {
            return Err(Error::UnsupportedMaterialField);
        }
        if outputs.is_empty()
            || outputs.len() > crate::program::wire::MAX_SECTION_ENTRIES_V1 as usize
        {
            return Err(Error::Update);
        }
        let indices: HashMap<_, _> = graph
            .occurrences
            .iter()
            .enumerate()
            .map(|(i, o)| (o.id.value(), i))
            .collect();
        let paints: HashMap<_, _> = graph
            .paints
            .iter()
            .copied()
            .map(|p| match p {
                Paint::Solid { id, .. } | Paint::Opacity { id, .. } => (id.value(), p),
            })
            .collect();
        let opacities: HashMap<_, _> = graph
            .opacities
            .iter()
            .map(|input| (input.id.value(), input))
            .collect();
        let sources: HashMap<_, _> = graph
            .sources
            .iter()
            .map(|s| (s.id, s.signal.srgb8()))
            .collect();
        let fixed_pigments: HashMap<_, _> = graph
            .targets
            .iter()
            .filter_map(|target| {
                let TargetIntentV1::FixedSource(id) = target.intent else {
                    return None;
                };
                sources.get(&id).map(|rgb| (target.id, *rgb))
            })
            .collect();
        let mut surfaces = HashMap::new();
        for surface in &graph.surfaces {
            let (id, base) = match *surface {
                Surface::Input { id, input } => (id, Base::Input(input.value())),
                Surface::FromOccurrence { id, occurrence } => (
                    id,
                    Base::Layer(*indices.get(&occurrence.value()).ok_or(Error::Update)?),
                ),
            };
            surfaces.insert(id.value(), base);
        }
        let mut subjects = Vec::new();
        let mut by_paint = HashMap::new();
        let mut path = Vec::new();
        let mut layers = Vec::with_capacity(graph.occurrences.len());
        for layer in &graph.occurrences {
            // Every admitted paint gets one topological slot, including a prefix
            // reused by many output occurrences or by nested opacity paints.
            let mut next = layer.subject.value();
            let mut paint = loop {
                if let Some(&prior) = by_paint.get(&next) {
                    break prior;
                }
                match *paints.get(&next).ok_or(Error::Update)? {
                    Paint::Solid { target, .. } => {
                        let i = subjects.len();
                        subjects.push(Subject::Pigment(
                            target.value(),
                            fixed_pigments.get(&target).copied(),
                        ));
                        by_paint.insert(next, i);
                        break i;
                    }
                    Paint::Opacity {
                        source, opacity, ..
                    } => {
                        let input = opacities.get(&opacity.value()).ok_or(Error::Update)?;
                        let factor = match input.source {
                            OpacitySourceV1::Fixed => {
                                Factor::Fixed(Alpha::new(input.value).map_err(|_| Error::Update)?)
                            }
                            _ => Factor::Port(opacity.value()),
                        };
                        path.push((next, factor));
                        next = source.value();
                    }
                }
            };
            while let Some((id, local)) = path.pop() {
                subjects.push(Subject::Coated {
                    parent: paint,
                    local,
                });
                paint = subjects.len() - 1;
                by_paint.insert(id, paint);
            }
            layers.push(Layer {
                id: layer.id.value(),
                paint,
                backdrop: *surfaces.get(&layer.against.value()).ok_or(Error::Update)?,
            });
        }
        let roots = outputs
            .iter()
            .map(|id| indices.get(id).copied().ok_or(Error::Update))
            .collect::<Result<_, _>>()?;
        let mut surface_ports: Vec<_> = graph
            .observation_group
            .surface_input_ports()
            .iter()
            .map(|id| id.value())
            .collect();
        surface_ports.sort_unstable();
        Ok(ProgramCompositionLayout {
            domains: RasterOpacityDomains::new(
                graph
                    .opacities
                    .iter()
                    .filter(|input| matches!(input.source, OpacitySourceV1::Selected(_)))
                    .cloned()
                    .collect(),
            ),
            roots,
            surface_ports,
            layers,
            subjects,
        })
    }
}

impl ProgramCompositionLayout {
    /// Surface ports in canonical ProgramObservationV1 column order.
    pub fn surface_ports(&self) -> &[u32] {
        &self.surface_ports
    }

    fn project<Ground, Pigment: Copy>(
        &self,
        surface: impl Fn(u32) -> Option<Ground>,
        paint: impl Fn(&Layer) -> Option<CompositionCoat<Pigment>>,
    ) -> Result<Vec<SourceOverStack<Ground, Pigment>>, Error> {
        let mut result = Vec::with_capacity(self.roots.len());
        let mut path = Vec::new();
        for &root in &self.roots {
            let mut index = root;
            let mut stack = loop {
                let layer = &self.layers[index];
                let coat = paint(layer).ok_or(Error::Update)?;
                if coat.opaque() {
                    break SourceOverStack::from_opaque(coat.paint());
                }
                path.push(coat);
                match layer.backdrop {
                    Base::Input(port) => {
                        break SourceOverStack::new(surface(port).ok_or(Error::Update)?);
                    }
                    Base::Layer(parent) => index = parent,
                }
            };
            while let Some(coat) = path.pop() {
                stack.push(coat);
            }
            result.push(stack);
        }
        Ok(result)
    }

    /// Read physical paints from a verified frame. Each surface token must
    /// identify the full registered descriptor, including its coordinate.
    pub fn resolved<Ground>(
        &self,
        surface: impl Fn(u32) -> Option<Ground>,
        paint: impl Fn(u32) -> Option<(Srgb8, f64)>,
    ) -> Result<Vec<SourceOverStack<Ground>>, Error> {
        self.project(surface, |layer| {
            let (source, alpha) = paint(layer.id)?;
            CompositionCoat::new(source, alpha)
        })
    }

    /// Derive the physical structure at actual observed and selected opacities.
    /// Target IDs refer to the accepted V3 graph, including a reapplied pigment.
    pub fn structure<Ground>(
        &self,
        surface: impl Fn(u32) -> Option<Ground>,
        ports: &[(u32, f64)],
    ) -> Result<Vec<SourceOverStack<Ground, u32>>, Error> {
        if ports.windows(2).any(|p| p[0].0 >= p[1].0) {
            return Err(Error::Update);
        }
        let mut subjects: Vec<(u32, Alpha)> = Vec::with_capacity(self.subjects.len());
        for subject in &self.subjects {
            let pair = match *subject {
                Subject::Pigment(target, _) => (target, Alpha::OPAQUE),
                Subject::Coated { parent, local } => {
                    let local = match local {
                        Factor::Fixed(value) => value,
                        Factor::Port(port) => Alpha::new(
                            ports[ports
                                .binary_search_by_key(&port, |p| p.0)
                                .map_err(|_| Error::Update)?]
                            .1,
                        )
                        .map_err(|_| Error::Update)?,
                    };
                    let (target, alpha) = subjects[parent];
                    (target, alpha.multiply(local))
                }
            };
            subjects.push(pair);
        }
        self.project(surface, |layer| {
            let (target, alpha) = subjects[layer.paint];
            Some(CompositionCoat::from_admitted(target, alpha))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::wire::ProgramWireBuilderV1;
    use crate::program_wire::compile_color_program_owned;

    #[test]
    fn shared_nested_paints_keep_the_original_binary64_multiplication_order() {
        let mut wire = ProgramWireBuilderV1::new();
        wire.source(41, Srgb8::new([20, 80, 160]))
            .fixed_target(2, 41)
            .solid_paint(35, 2)
            .opacity_input(7, 0.1)
            .opacity_paint(55, 35, 7)
            .opacity_input(19, 0.2)
            .opacity_paint(28, 55, 19)
            .opacity_input(11, 0.3)
            .opacity_paint(3, 28, 11)
            .surface_input_port(10)
            .input_surface(5, 10)
            .source_over_occurrence(42, 3, 5, 0.0, 0.0, 0)
            .output(18, 3);
        let program =
            compile_color_program_owned(wire.finish_assignment(&[]).expect("fixture wire"))
                .expect("valid graph");
        let session = program.instantiate(1).expect("compiled session");
        let layout = session
            .raster_definition()
            .expect("retained graph")
            .composition_layout(&[42])
            .expect("registered root");
        let passes = layout.structure(Some, &[]).expect("all factors are fixed");
        assert_eq!(layout.surface_ports(), &[10]);
        assert_eq!(passes[0].surface(), Some(&10));
        assert_eq!(passes[0].coats()[0].paint(), 2);
        assert_eq!(
            passes[0].coats()[0].opacity().to_bits(),
            0x3f78_9374_bc6a_7efb
        );
    }

    #[test]
    fn interleaved_material_choices_reach_joint_validation_in_original_port_order() {
        use crate::appearance::OpacityInputId;
        use crate::program_session::{OpacityAlternativesV1, OpacityInput};
        use crate::program_wire::{CompositionMatch, RasterPreparation};

        // The two paints depend on alternating bits. Each is transparent
        // unless all three of its factors are opaque.
        let domains = RasterOpacityDomains::new(
            (0..6)
                .map(|port| {
                    OpacityInput::selected(
                        OpacityInputId::new(port),
                        0.0,
                        OpacityAlternativesV1::Values([Alpha::OPAQUE].into()),
                    )
                })
                .collect(),
        );
        let mut subjects = vec![Subject::Pigment(9, None)];
        let mut layers = Vec::new();
        for first in 0..2 {
            let mut paint = 0;
            for port in (first..6).step_by(2) {
                subjects.push(Subject::Coated {
                    parent: paint,
                    local: Factor::Port(port),
                });
                paint = subjects.len() - 1;
            }
            layers.push(Layer {
                id: first,
                paint,
                backdrop: Base::Input(10),
            });
        }
        let layout = ProgramCompositionLayout {
            domains,
            roots: vec![0, 1],
            surface_ports: vec![10],
            layers,
            subjects,
        };
        let reference = vec![SourceOverStack::new(10u32); 2];
        let mut visited = Vec::new();
        let (status, _) =
            layout
                .match_source_over(
                    Some(&reference),
                    None,
                    &[],
                    Some,
                    |e| e,
                    |trial, pins| {
                        assert!(pins.is_empty());
                        let mask = trial.ports().fold(0, |mask, (port, alpha)| {
                            mask | (u32::from(alpha == 1.0) << port)
                        });
                        visited.push(mask);
                        Ok(RasterPreparation::NotReady::<
                            crate::program_wire::CompositionFrame<(), u32>,
                        >)
                    },
                )
                .expect("valid material graph");
        let first_compatible: Vec<_> = (0..64)
            .filter(|bits| bits & 0b010101 != 0b010101 && bits & 0b101010 != 0b101010)
            .take(32)
            .collect();
        assert_eq!(visited, first_compatible);
        assert_eq!(status, CompositionMatch::ProposalLimit);
    }
}
