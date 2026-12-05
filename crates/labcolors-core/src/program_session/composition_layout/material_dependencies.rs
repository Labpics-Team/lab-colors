use super::{Alpha, Base, Factor, ProgramCompositionLayout, Subject};
use crate::program_session::{component_root, join_component_members};
use std::collections::HashMap;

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
    pub(crate) fn material_groups(
        &self,
        observed: &[(u32, f64)],
    ) -> (Vec<usize>, Vec<Option<usize>>) {
        let variables: HashMap<_, _> = self
            .domains
            .inputs()
            .iter()
            .enumerate()
            .map(|(index, port)| (port.id().value(), index))
            .collect();
        let observation: HashMap<_, _> = observed.iter().copied().collect();
        let mut parents: Vec<_> = (0..variables.len()).collect();
        let mut fixed: Vec<Option<Alpha>> = Vec::with_capacity(self.subjects.len());
        for subject in &self.subjects {
            let known = match *subject {
                Subject::Pigment(_) => Some(Alpha::OPAQUE),
                Subject::Coated { parent, local } => {
                    let local = match local {
                        Factor::Fixed(alpha) => Some(alpha),
                        Factor::Port(port) if variables.contains_key(&port) => None,
                        Factor::Port(port) => {
                            observation.get(&port).and_then(|&v| Alpha::new(v).ok())
                        }
                    };
                    if fixed[parent] == Some(Alpha::TRANSPARENT)
                        || local == Some(Alpha::TRANSPARENT)
                    {
                        Some(Alpha::TRANSPARENT)
                    } else {
                        fixed[parent].zip(local).map(|(a, b)| a.multiply(b))
                    }
                }
            };
            fixed.push(known);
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
                if fixed[layer.paint] == Some(Alpha::OPAQUE) {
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
                    if fixed[index].is_some() {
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
        (parents, roots)
    }
}
