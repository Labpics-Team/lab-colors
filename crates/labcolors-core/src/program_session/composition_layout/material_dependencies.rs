use super::{Alpha, Base, Error, Factor, ProgramCompositionLayout, Subject};
use crate::program_session::{component_root, join_component_members};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub(super) enum Opacity {
    Known(Alpha),
    Port(usize),
    Product,
}

impl Opacity {
    fn multiply(self, rhs: Self) -> Self {
        match (self, rhs) {
            (Self::Known(Alpha::TRANSPARENT), _) | (_, Self::Known(Alpha::TRANSPARENT)) => {
                Self::Known(Alpha::TRANSPARENT)
            }
            (Self::Known(Alpha::OPAQUE), a) | (a, Self::Known(Alpha::OPAQUE)) => a,
            (Self::Known(a), Self::Known(b)) => Self::Known(a.multiply(b)),
            (Self::Port(p), Self::Known(_)) | (Self::Known(_), Self::Port(p)) => Self::Port(p),
            (Self::Port(a), Self::Port(b)) if a == b => Self::Port(a),
            _ => Self::Product,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct PaintPattern {
    pub(super) opacity: Opacity,
    pub(super) fixed: Option<crate::Srgb8>,
    // The local coat in declared multiplication order, when observed or fixed.
    pub(super) local: Option<Alpha>,
}

pub(crate) struct MaterialGroups {
    pub(crate) ports: Vec<usize>,
    pub(crate) roots: Vec<Option<usize>>,
    pub(super) paints: Vec<PaintPattern>,
}

fn connect(parents: &mut [usize], a: Option<usize>, b: Option<usize>) -> Option<usize> {
    if let (Some(a), Some(b)) = (a, b) {
        join_component_members(parents, &[a, b]);
    }
    a.or(b)
}

impl ProgramCompositionLayout {
    /// Partition selectable ports by the drawing instructions they can affect.
    /// Fixed pigments and shared observed substrates create no choice dependency.
    /// V3 still checks the complete assignment, including relations outside these paths.
    pub(crate) fn material_groups(&self, observed: &[(u32, f64)]) -> Result<MaterialGroups, Error> {
        let variables: HashMap<_, _> = self
            .domains
            .inputs()
            .iter()
            .enumerate()
            .map(|(index, port)| (port.id().value(), index))
            .collect();
        // Structural deductions use the same admitted binding as an actual
        // trial. A duplicate or missing observation cannot become proof of
        // an impossible stack before the first V3 preparation.
        let bound = self
            .domains
            .physical_trials()
            .0
            .next()
            .expect("the preferred material exists even for an empty domain list")
            .bind_observed(observed.to_vec())?;
        let mut parents: Vec<_> = (0..variables.len()).collect();
        let mut paints: Vec<PaintPattern> = Vec::with_capacity(self.subjects.len());
        for subject in &self.subjects {
            let pattern = match *subject {
                Subject::Pigment(_, fixed) => PaintPattern {
                    fixed,
                    opacity: Opacity::Known(Alpha::OPAQUE),
                    local: Some(Alpha::OPAQUE),
                },
                Subject::Coated { parent, local } => {
                    let local = match local {
                        Factor::Fixed(alpha) => Opacity::Known(alpha),
                        Factor::Port(port) => match variables.get(&port) {
                            Some(&index) => Opacity::Port(index),
                            None => {
                                let index = bound
                                    .binary_search_by_key(&port, |entry| entry.0)
                                    .map_err(|_| Error::Update)?;
                                Opacity::Known(
                                    Alpha::new(bound[index].1).map_err(|_| Error::Update)?,
                                )
                            }
                        },
                    };
                    PaintPattern {
                        fixed: paints[parent].fixed,
                        opacity: paints[parent].opacity.multiply(local),
                        local: match local {
                            Opacity::Known(a) => Some(a),
                            _ => None,
                        },
                    }
                }
            };
            paints.push(pattern);
        }

        // Only reachable factors are joined. A layer behind a permanently
        // opaque coat must not tie choices elsewhere. Each common prefix is
        // visited once, even when every layer is also an exported root.
        let mut layer_group = vec![None; self.layers.len()];
        let mut paint_group = vec![None; self.subjects.len()];
        let mut layer_path = Vec::new();
        let mut paint_path = Vec::new();
        let mut roots = Vec::with_capacity(self.roots.len());
        for &root in &self.roots {
            let mut at = root;
            let mut group = loop {
                if let Some(cached) = layer_group[at] {
                    break cached;
                }
                layer_path.push(at);
                let layer = &self.layers[at];
                if matches!(paints[layer.paint].opacity, Opacity::Known(Alpha::OPAQUE)) {
                    break None;
                }
                match layer.backdrop {
                    Base::Input(_) => break None,
                    Base::Layer(parent) => at = parent,
                }
            };
            while let Some(at) = layer_path.pop() {
                let mut index = self.layers[at].paint;
                let mut dependency = loop {
                    if matches!(paints[index].opacity, Opacity::Known(_)) {
                        break None;
                    }
                    if let Some(cached) = paint_group[index] {
                        break cached;
                    }
                    let Subject::Coated { parent, local } = self.subjects[index] else {
                        unreachable!("a solid pigment has a known opacity")
                    };
                    paint_path.push((index, local));
                    index = parent;
                };
                while let Some((index, local)) = paint_path.pop() {
                    if let Factor::Port(port) = local {
                        dependency =
                            connect(&mut parents, dependency, variables.get(&port).copied());
                    }
                    paint_group[index] = Some(dependency);
                }
                group = connect(&mut parents, group, dependency);
                layer_group[at] = Some(group);
            }
            roots.push(group);
        }
        // A shared selectable port can connect roots visited far apart.
        for g in roots.iter_mut().flatten() {
            *g = component_root(&mut parents, *g);
        }
        for i in 0..parents.len() {
            parents[i] = component_root(&mut parents, i);
        }
        Ok(MaterialGroups {
            ports: parents,
            roots,
            paints,
        })
    }
}
