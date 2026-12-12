use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Opaque node index into compiled plan arrays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeIndexV1(u32);

impl NodeIndexV1 {
    pub(crate) fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub fn raw(self) -> u32 {
        self.0
    }
}

/// A single node in the compiled dependency graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledNodeV1 {
    /// Number of direct dependencies represented by the node's outgoing forward-CSR edges.
    pub dependency_count: u32,
}

/// Maximum number of nodes allowed in a single compiled plan.
const MAX_NODES: usize = 1_000_000;
/// Maximum number of edges allowed in a single compiled plan.
const MAX_EDGES: usize = 10_000_000;

/// Errors produced during compilation of a dependency plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompileErrorV1 {
    /// An edge references a node ID not present in the declared node set.
    UnknownNode(u32),
    /// The same directed edge appears more than once.
    DuplicateEdge { from: u32, to: u32 },
    /// The graph contains at least one cycle.
    CycleDetected,
    /// Input exceeds safety bounds (node or edge count).
    InputTooLarge { nodes: usize, edges: usize },
    /// Arithmetic overflow during offset computation.
    OffsetOverflow,
    /// The allocator could not reserve space for the graph.
    ResourceExhausted,
    /// Duplicate node ID in input.
    DuplicateNode(u32),
    /// Canonical indexed edges were supplied out of order.
    NonCanonicalEdges,
    /// Scratch buffer provided to `affected_nodes_with_scratch` is too small.
    ScratchBufferTooSmall { needed: usize, got: usize },
    /// Reverse edge index points outside the node array (data corruption).
    CorruptReverseEdge { index: usize, node_count: usize },
}

/// Validate that node and edge counts are within safety bounds before allocation.
pub fn check_compile_bounds(node_count: usize, edge_count: usize) -> Result<(), CompileErrorV1> {
    if node_count > MAX_NODES || edge_count > MAX_EDGES {
        return Err(CompileErrorV1::InputTooLarge {
            nodes: node_count,
            edges: edge_count,
        });
    }
    Ok(())
}

/// Immutable compiled dependency plan with CSR forward edges and packed reverse cone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledDependencyPlanV1 {
    forward_offsets: Vec<usize>,
    forward_edges: Vec<NodeIndexV1>,
    reverse_offsets: Vec<usize>,
    reverse_edges: Vec<NodeIndexV1>,
    terminal_outputs: Vec<NodeIndexV1>,
    execution_order: Vec<NodeIndexV1>,
}

fn graph_buffer<T>(capacity: usize) -> Result<Vec<T>, CompileErrorV1> {
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(capacity)
        .map_err(|_| CompileErrorV1::ResourceExhausted)?;
    Ok(buffer)
}

impl CompiledDependencyPlanV1 {
    /// Total number of nodes in the plan.
    pub fn node_count(&self) -> usize {
        self.forward_offsets.len() - 1
    }

    /// Canonical dependency-first order. Among ready nodes, the lowest
    /// canonical index executes first.
    pub fn execution_order(&self) -> &[NodeIndexV1] {
        &self.execution_order
    }

    /// Terminal output nodes: nodes with zero in-degree (no dependents).
    pub fn terminal_outputs(&self) -> &[NodeIndexV1] {
        &self.terminal_outputs
    }

    /// Forward dependencies of a node (what it depends on).
    /// Returns `None` for out-of-bounds index, `Some(slice)` for valid.
    pub fn dependencies_of(&self, node: NodeIndexV1) -> Option<&[NodeIndexV1]> {
        let i = node.raw() as usize;
        if i + 1 >= self.forward_offsets.len() {
            return None;
        }
        let start = self.forward_offsets[i];
        let end = self.forward_offsets[i + 1];
        Some(&self.forward_edges[start..end])
    }

    /// Reverse dependents of a node (what depends on it).
    /// Returns `None` for out-of-bounds index, `Some(slice)` for valid.
    pub fn dependents_of(&self, node: NodeIndexV1) -> Option<&[NodeIndexV1]> {
        let i = node.raw() as usize;
        if i + 1 >= self.reverse_offsets.len() {
            return None;
        }
        let start = self.reverse_offsets[i];
        let end = self.reverse_offsets[i + 1];
        Some(&self.reverse_edges[start..end])
    }

    /// Check whether a node index is a terminal output.
    fn is_terminal(&self, idx: NodeIndexV1) -> bool {
        self.terminal_outputs.binary_search(&idx).is_ok()
    }

    /// Compile a dependency graph from raw node IDs and directed edges.
    ///
    /// Nodes are sorted canonically by ID (not declaration order).
    /// Rejects duplicate edges, duplicate nodes, and cycles. Builds CSR forward adjacency
    /// and packed reverse adjacency for efficient cone traversal.
    pub fn compile(node_ids: &[u32], edges: &[(u32, u32)]) -> Result<Self, CompileErrorV1> {
        // Defense-in-depth: reject oversized inputs before any allocation.
        check_compile_bounds(node_ids.len(), edges.len())?;

        // Canonical sort: unique, ascending by ID. Detect duplicates.
        let mut sorted_ids = graph_buffer(node_ids.len())?;
        sorted_ids.extend_from_slice(node_ids);
        sorted_ids.sort_unstable();
        // Check for duplicates before dedup.
        for w in sorted_ids.windows(2) {
            if w[0] == w[1] {
                return Err(CompileErrorV1::DuplicateNode(w[0]));
            }
        }

        // Map external IDs to canonical indices.
        let id_to_index = |id: u32| -> Option<usize> { sorted_ids.binary_search(&id).ok() };

        // Validate edges and check for duplicates.
        let mut edge_pairs = graph_buffer(edges.len())?;
        for &(from, to) in edges {
            let fi = id_to_index(from).ok_or(CompileErrorV1::UnknownNode(from))?;
            let ti = id_to_index(to).ok_or(CompileErrorV1::UnknownNode(to))?;
            edge_pairs.push((fi as u32, ti as u32));
        }
        edge_pairs.sort_unstable();
        for w in edge_pairs.windows(2) {
            if w[0] == w[1] {
                return Err(CompileErrorV1::DuplicateEdge {
                    from: sorted_ids[w[0].0 as usize],
                    to: sorted_ids[w[0].1 as usize],
                });
            }
        }

        Self::compile_canonical(sorted_ids.len(), &edge_pairs)
    }

    /// Lower already canonical physical slots without remapping or sorting.
    /// Validate the complete edge sequence before using it as CSR.
    pub(crate) fn compile_canonical(
        n: usize,
        edge_pairs: &[(u32, u32)],
    ) -> Result<Self, CompileErrorV1> {
        check_compile_bounds(n, edge_pairs.len())?;

        // Build forward CSR: for each node, list of dependencies (successors in edge direction).
        let mut fwd_offsets = graph_buffer(n + 1)?;
        fwd_offsets.resize(n + 1, 0_usize);
        let mut previous = None;
        for &(fi, ti) in edge_pairs {
            if fi as usize >= n {
                return Err(CompileErrorV1::UnknownNode(fi));
            }
            if ti as usize >= n {
                return Err(CompileErrorV1::UnknownNode(ti));
            }
            match previous {
                Some(pair) if pair == (fi, ti) => {
                    return Err(CompileErrorV1::DuplicateEdge { from: fi, to: ti });
                }
                Some(pair) if pair > (fi, ti) => return Err(CompileErrorV1::NonCanonicalEdges),
                _ => {}
            }
            previous = Some((fi, ti));
            fwd_offsets[fi as usize + 1] += 1;
        }
        for i in 1..=n {
            fwd_offsets[i] = fwd_offsets[i]
                .checked_add(fwd_offsets[i - 1])
                .ok_or(CompileErrorV1::OffsetOverflow)?;
        }
        let mut forward_edges = graph_buffer(edge_pairs.len())?;
        let mut in_degree = graph_buffer(n)?;
        in_degree.resize(n, 0_u32);
        // The pairs are already ordered by source and target. CSR needs no cursor.
        for &(_, ti) in edge_pairs {
            forward_edges.push(NodeIndexV1::new(ti));
            in_degree[ti as usize] += 1;
        }

        // Preserve the reverse counts in the final CSR offsets before Kahn mutates them.
        let mut reverse_offsets = graph_buffer(n + 1)?;
        reverse_offsets.push(0_usize);
        for &degree in &in_degree {
            let offset = reverse_offsets[reverse_offsets.len() - 1]
                .checked_add(degree as usize)
                .ok_or(CompileErrorV1::OffsetOverflow)?;
            reverse_offsets.push(offset);
        }
        // Scatter in reverse source order using the counts as cursors. Within
        // each reverse CSR slice, dependents are in canonical index order.
        let mut reverse_edges = graph_buffer(edge_pairs.len())?;
        reverse_edges.resize(edge_pairs.len(), NodeIndexV1::new(0));
        for &(fi, ti) in edge_pairs.iter().rev() {
            let target = ti as usize;
            in_degree[target] -= 1;
            reverse_edges[reverse_offsets[target] + in_degree[target] as usize] =
                NodeIndexV1::new(fi);
        }

        let terminal_count = reverse_offsets
            .windows(2)
            .filter(|pair| pair[0] == pair[1])
            .count();
        let mut terminal_outputs = graph_buffer(terminal_count)?;
        let mut ready = BinaryHeap::new();
        ready
            .try_reserve_exact(n)
            .map_err(|_| CompileErrorV1::ResourceExhausted)?;
        for i in 0..n {
            if reverse_offsets[i] == reverse_offsets[i + 1] {
                terminal_outputs.push(NodeIndexV1::new(i as u32));
            }
            in_degree[i] = (fwd_offsets[i + 1] - fwd_offsets[i]) as u32;
            if in_degree[i] == 0 {
                ready.push(Reverse(NodeIndexV1::new(i as u32)));
            }
        }
        let mut execution_order = graph_buffer(n)?;
        while let Some(Reverse(node)) = ready.pop() {
            execution_order.push(node);
            let i = node.raw() as usize;
            for dependent in &reverse_edges[reverse_offsets[i]..reverse_offsets[i + 1]] {
                let count = &mut in_degree[dependent.raw() as usize];
                *count -= 1;
                if *count == 0 {
                    ready.push(Reverse(*dependent));
                }
            }
        }
        if execution_order.len() != n {
            return Err(CompileErrorV1::CycleDetected);
        }

        // Keep reserved vectors private and immutable. into_boxed_slice could
        // perform an additional infallible allocation to shrink excess capacity.
        Ok(Self {
            forward_offsets: fwd_offsets,
            forward_edges,
            reverse_offsets,
            reverse_edges,
            terminal_outputs,
            execution_order,
        })
    }

    /// Return all nodes transitively affected when `changed` nodes are modified.
    /// Uses precompiled reverse adjacency for O(V+E) traversal.
    /// Result is in ascending canonical-index order.
    ///
    /// Allocates internal scratch buffers. For hot-path reuse, see
    /// [`affected_nodes_with_scratch`](Self::affected_nodes_with_scratch).
    ///
    /// # Panics
    /// Panics only if internal data is corrupt (reverse edge index out of range),
    /// which indicates a bug in plan compilation.
    pub fn affected_nodes(&self, changed: &[NodeIndexV1]) -> Vec<NodeIndexV1> {
        let n = self.node_count();
        let mut visited = vec![false; n];
        let mut stack: Vec<NodeIndexV1> = Vec::new();
        self.affected_nodes_with_scratch(changed, &mut visited, &mut stack)
            .expect("affected_nodes: scratch buffer allocated to exact size; corruption indicates a bug in plan compilation")
    }

    /// Return all nodes transitively affected when `changed` nodes are modified,
    /// using caller-provided scratch buffers to avoid repeated allocation.
    ///
    /// `visited` must have length >= `self.node_count()` and will be used as a
    /// bitset (values are reset internally before each call).
    /// `stack` is reused as the DFS work stack and cleared internally.
    ///
    /// Returns `Err` if the scratch buffer is too small or if reverse edge data
    /// is corrupt (index out of range). Both conditions indicate a caller error
    /// or data corruption respectively — never silently ignored.
    ///
    /// Callers can reuse both buffers across multiple calls.
    pub fn affected_nodes_with_scratch(
        &self,
        changed: &[NodeIndexV1],
        visited: &mut [bool],
        stack: &mut Vec<NodeIndexV1>,
    ) -> Result<Vec<NodeIndexV1>, CompileErrorV1> {
        let n = self.node_count();
        if visited.len() < n {
            return Err(CompileErrorV1::ScratchBufferTooSmall {
                needed: n,
                got: visited.len(),
            });
        }
        // Reset visited bitset.
        for v in visited.iter_mut().take(n) {
            *v = false;
        }
        stack.clear();

        for &idx in changed {
            let i = idx.raw() as usize;
            if i < n && !visited[i] {
                visited[i] = true;
                stack.push(idx);
            }
        }

        let mut result_indices: Vec<usize> = Vec::new();
        while let Some(node) = stack.pop() {
            let ni = node.raw() as usize;
            result_indices.push(ni);
            let start = self.reverse_offsets[ni];
            let end = self.reverse_offsets[ni + 1];
            for &dep in &self.reverse_edges[start..end] {
                let di = dep.raw() as usize;
                if di >= n {
                    return Err(CompileErrorV1::CorruptReverseEdge {
                        index: di,
                        node_count: n,
                    });
                }
                if !visited[di] {
                    visited[di] = true;
                    stack.push(dep);
                }
            }
        }

        // Sort by index for deterministic output.
        result_indices.sort_unstable();
        Ok(result_indices
            .into_iter()
            .map(|i| NodeIndexV1::new(i as u32))
            .collect())
    }

    /// Compute the diff between a full resolve and the current state.
    /// `affected` is the output of `affected_nodes`.
    pub fn compute_snapshot_diff(&self, affected: &[NodeIndexV1]) -> ResolvedSnapshotDiffV1 {
        let total_outputs = self.terminal_outputs.len();
        let changed: Vec<NodeIndexV1> = affected
            .iter()
            .copied()
            .filter(|&idx| self.is_terminal(idx))
            .collect();
        debug_assert!(
            total_outputs >= changed.len(),
            "total_outputs ({total_outputs}) < changed terminal count ({})",
            changed.len()
        );
        let unchanged_count = total_outputs.saturating_sub(changed.len());
        ResolvedSnapshotDiffV1 {
            changed_outputs: changed.into_boxed_slice(),
            unchanged_count,
            recheck_passed: Box::new([]),
        }
    }
}

/// Typed diff produced by selective update. Records which outputs changed
/// and how many were unchanged, enabling proof-bound evidence reuse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSnapshotDiffV1 {
    /// Indices of outputs whose values changed in this update.
    changed_outputs: Box<[NodeIndexV1]>,
    /// Count of outputs that remained unchanged and can reuse prior evidence.
    unchanged_count: usize,
    /// Outputs whose retained evidence passed cheap recheck and need no re-resolve.
    /// Capability marker — actual recheck logic belongs to Session/runtime, not the plan.
    recheck_passed: Box<[NodeIndexV1]>,
}

impl ResolvedSnapshotDiffV1 {
    /// Indices of terminal outputs whose values changed in this update.
    pub fn changed_outputs(&self) -> &[NodeIndexV1] {
        &self.changed_outputs
    }

    /// Count of terminal outputs that remained unchanged and can reuse prior evidence.
    pub fn unchanged_count(&self) -> usize {
        self.unchanged_count
    }

    /// Outputs whose retained evidence passed cheap recheck and need no re-resolve.
    /// Empty by default — actual recheck logic belongs to Session/runtime.
    pub fn recheck_passed(&self) -> &[NodeIndexV1] {
        &self.recheck_passed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impossible_graph_buffer_capacity_returns_resource_error() {
        assert!(matches!(
            graph_buffer::<u32>(usize::MAX),
            Err(CompileErrorV1::ResourceExhausted)
        ));
    }

    #[test]
    fn compile_rejects_oversized_node_input() {
        let over_max_nodes = MAX_NODES + 1;
        assert_eq!(
            check_compile_bounds(over_max_nodes, 0),
            Err(CompileErrorV1::InputTooLarge {
                nodes: over_max_nodes,
                edges: 0,
            })
        );
    }

    #[test]
    fn compile_rejects_oversized_edge_input() {
        let over_max_edges = MAX_EDGES + 1;
        assert_eq!(
            check_compile_bounds(2, over_max_edges),
            Err(CompileErrorV1::InputTooLarge {
                nodes: 2,
                edges: over_max_edges,
            })
        );
    }

    #[test]
    fn compile_accepts_valid_small_graph() {
        let node_ids = [1u32, 2, 3];
        let edges = [(1, 2), (2, 3)];
        let plan = CompiledDependencyPlanV1::compile(&node_ids, &edges).unwrap();
        assert_eq!(plan.node_count(), 3);
    }
}
