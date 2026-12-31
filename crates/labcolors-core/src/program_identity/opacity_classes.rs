//! Which opacity choices are interchangeable, judged by the compiler's own graph.
use super::*;
use crate::colored_graph::ColoredGraph;
use std::collections::HashMap;

fn bindings<K: Ord + Copy>(
    items: impl ExactSizeIterator<Item = (usize, K)>,
    vertices: &[(K, usize)],
) -> Result<Vec<(usize, usize)>, ProgramCompileError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(items.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for (slot, key) in items {
        let i = vertices
            .binary_search_by_key(&key, |entry| entry.0)
            .map_err(|_| ProgramCompileError::InternalInvariant)?;
        result.push((slot, vertices[i].1));
    }
    Ok(result)
}

impl ProgramIdentityGraphV1 {
    /// Outgoing dependencies of the active objectives and hard conditions.
    /// Output routing and report-only consumers cannot give a port priority.
    fn dependency_graph<'a>(
        &self,
        roots: impl Iterator<Item = &'a mut (usize, usize)>,
    ) -> Result<(Vec<usize>, Vec<EdgeV1>), ProgramCompileError> {
        let mut local = HashMap::new();
        let mut members = Vec::new();
        fn include(
            local: &mut HashMap<usize, usize>,
            members: &mut Vec<usize>,
            vertex: usize,
        ) -> Result<usize, ProgramCompileError> {
            if let Some(&index) = local.get(&vertex) {
                return Ok(index);
            }
            local
                .try_reserve(1)
                .map_err(|_| ProgramCompileError::ResourceExhausted)?;
            members
                .try_reserve(1)
                .map_err(|_| ProgramCompileError::ResourceExhausted)?;
            let index = members.len();
            local.insert(vertex, index);
            members.push(vertex);
            Ok(index)
        }
        for (_, v) in roots {
            *v = include(&mut local, &mut members, *v)?;
        }
        let mut edges = Vec::new();
        let mut from = 0;
        while from < members.len() {
            for (role, vertex) in self.graph.outgoing(members[from]) {
                // Every constraint refers to the observation group, whose port
                // list also contains unrelated components. Only physical input
                // dependencies below the uses and relations belong here.
                if role == EdgeRoleV1::ObservationGroup as u8 {
                    continue;
                }
                let to = include(&mut local, &mut members, vertex)?;
                edges
                    .try_reserve(1)
                    .map_err(|_| ProgramCompileError::ResourceExhausted)?;
                edges.push(EdgeV1 { from, to, role });
            }
            from += 1;
        }
        Ok((members, edges))
    }

    pub(crate) fn opacity_classes(
        &self,
        ports: &[OpacityInput],
        targets: impl ExactSizeIterator<Item = (usize, TargetId)>,
        constraints: impl ExactSizeIterator<Item = (usize, ConstraintId)>,
    ) -> Result<Vec<(OpacityInputId, usize)>, ProgramCompileError> {
        let mut selected = bindings(
            ports.iter().enumerate().map(|(i, p)| (i, p.id)),
            &self.opacities,
        )?;
        let mut targets = bindings(targets, &self.computed_targets)?;
        let mut constraints = bindings(constraints, &self.hard)?;
        let (members, edges) = self.dependency_graph(
            selected
                .iter_mut()
                .chain(&mut targets)
                .chain(&mut constraints),
        )?;
        let colors = try_collect_program(
            members.len(),
            members.iter().map(|&v| self.graph.colors()[v]),
        )?;
        let graph = ColoredGraph::new(colors, edges).map_err(canonical_graph_error)?;
        let classes =
            crate::colored_graph::structural_classes(&graph).map_err(canonical_graph_error)?;
        let mut ports = try_collect_program(
            selected.len(),
            selected.iter().map(|&(i, v)| (ports[i].id, classes[v])),
        )?;
        ordering::sort_by_key(&mut ports, |p| p.0);
        Ok(ports)
    }
}
