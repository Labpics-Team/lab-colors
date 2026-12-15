//! Compiler-owned roots share the physical graph; one reusable workspace
//! expands their dependency closure without retaining duplicate prefixes.

use super::*;
use std::sync::Weak;

#[derive(Debug)]
pub(crate) struct CompiledAppearanceConeV1 {
    pub(super) graph_instance: Arc<()>,
    roots: Arc<Vec<CompiledOccurrenceSlotV1>>,
}

impl CompiledAppearanceConeV1 {
    #[cfg(test)]
    pub(crate) fn retained_root_count(&self) -> usize {
        self.roots.len()
    }
}

/// A visible unary predicate can read the final pixel and its immediate ground.
#[derive(Clone, Copy, Default)]
struct ChangedOccurrence {
    visible: bool,
    backdrop: bool,
}

pub(crate) struct ChangedAppearanceInputsV1(Vec<ChangedOccurrence>);

impl ChangedAppearanceInputsV1 {
    pub(crate) fn new(
        graph: &CompiledAppearanceGraph,
        before: &AdmittedAppearanceBindings,
        after: &AdmittedAppearanceBindings,
        layers: impl Fn(usize) -> (OccurrenceId, bool, bool),
    ) -> Result<Self, BindingError> {
        let mut changed = slots(graph.occurrences.len(), ChangedOccurrence::default())?;
        for node in &graph.render_topo {
            let RenderNode::Occurrence(index) = *node else {
                continue;
            };
            let point = &graph.occurrences[index];
            let source = graph
                .bind_paint_input(point.source_input)
                .ok_or(BindingError::IncompatibleEvaluationCone)?;
            let (occurrence, reads_source, transmits_backdrop) = layers(index);
            if occurrence != point.id {
                return Err(BindingError::IncompatibleEvaluationCone);
            }
            let backdrop = match graph.surfaces[point.against] {
                CompiledSurfaceSpec::Input { .. } => false,
                CompiledSurfaceSpec::FromOccurrence { occurrence, .. } => {
                    changed[occurrence].visible
                }
            };
            changed[index] = ChangedOccurrence {
                visible: reads_source
                    && before.paint_input_at(source) != after.paint_input_at(source)
                    || transmits_backdrop && backdrop,
                backdrop,
            };
        }
        Ok(Self(changed))
    }

    pub(crate) fn affects(&self, cone: &CompiledAppearanceConeV1) -> bool {
        cone.roots.iter().any(|slot| {
            let point = self.0[slot.index];
            point.visible || point.backdrop
        })
    }
}

pub(crate) struct AppearanceConeCompilerV1<'graph> {
    graph: &'graph CompiledAppearanceGraph,
    seen: Vec<bool>,
    roots: Vec<CompiledOccurrenceSlotV1>,
}

fn slots<T: Clone>(len: usize, value: T) -> Result<Vec<T>, BindingError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(len)
        .map_err(|_| BindingError::ResourceExhausted)?;
    result.resize(len, value);
    Ok(result)
}

fn reserved<T>(len: usize) -> Result<Vec<T>, BindingError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(len)
        .map_err(|_| BindingError::ResourceExhausted)?;
    Ok(result)
}

impl<'graph> AppearanceConeCompilerV1<'graph> {
    pub(crate) fn new(graph: &'graph CompiledAppearanceGraph) -> Result<Self, BindingError> {
        Ok(Self {
            graph,
            seen: slots(graph.occurrences.len(), false)?,
            roots: reserved(graph.occurrences.len())?,
        })
    }

    pub(crate) fn occurrence(&mut self, id: OccurrenceId) -> Result<(), BindingError> {
        let slot = self
            .graph
            .bind_occurrence(id)
            .ok_or(BindingError::IncompatibleEvaluationCone)?;
        if !self.seen[slot.index] {
            self.seen[slot.index] = true;
            self.roots.push(slot);
        }
        Ok(())
    }

    pub(crate) fn finish(&mut self) -> Result<CompiledAppearanceConeV1, BindingError> {
        let mut roots = reserved(self.roots.len())?;
        roots.extend_from_slice(&self.roots);
        for slot in self.roots.drain(..) {
            self.seen[slot.index] = false;
        }
        Ok(CompiledAppearanceConeV1 {
            graph_instance: self.graph.instance.clone(),
            roots: Arc::new(roots),
        })
    }
}

#[derive(Debug)]
pub(super) struct AppearanceExecutionOrderV1 {
    paint_rank: Vec<usize>,
    surface_rank: Vec<usize>,
    occurrence_rank: Vec<usize>,
    occurrence_depth: Vec<usize>,
}

impl CompiledAppearanceGraph {
    /// Bound a physical pass before preparing paints. The active immutable
    /// cone has exact node counts; a cold one is bounded by its whole graph.
    pub(crate) fn case_node_bound(
        &self,
        cone: Option<&CompiledAppearanceConeV1>,
        workspace: &AppearanceWorkspace,
    ) -> usize {
        if cone.is_some_and(|cone| workspace.cone.has_roots(cone)) {
            workspace
                .cone
                .paints
                .len()
                .saturating_add(workspace.cone.render.len())
        } else {
            self.paints.len().saturating_add(self.render_topo.len())
        }
    }

    // Dependency depth excludes the arbitrary sibling order of the executor.
    // It is computed once in the existing topological pass, not by walking
    // backdrop chains again during every search.
    pub(crate) fn occurrence_dependency_depth(
        &self,
        slot: CompiledOccurrenceSlotV1,
    ) -> Option<usize> {
        self.execution_order
            .occurrence_depth
            .get(slot.index)
            .copied()
    }
}

impl AppearanceExecutionOrderV1 {
    pub(super) fn new(
        paints: &[usize],
        render: &[RenderNode],
        shape: AppearanceWorkspaceShape,
        surfaces: &[CompiledSurfaceSpec],
        occurrences: &[CompiledOccurrenceSpec],
    ) -> Result<Self, BindingError> {
        let mut paint_rank = slots(shape.paints, 0)?;
        let mut surface_rank = slots(shape.surfaces, 0)?;
        let mut occurrence_rank = slots(shape.occurrences, 0)?;
        let mut occurrence_depth = slots(shape.occurrences, 0_usize)?;
        for (rank, &paint) in paints.iter().enumerate() {
            paint_rank[paint] = rank;
        }
        for (rank, node) in render.iter().enumerate() {
            match *node {
                RenderNode::Surface(index) => surface_rank[index] = rank,
                RenderNode::Occurrence(index) => {
                    occurrence_rank[index] = rank;
                    occurrence_depth[index] = match surfaces[occurrences[index].against] {
                        CompiledSurfaceSpec::Input { .. } => 0,
                        CompiledSurfaceSpec::FromOccurrence { occurrence, .. } => occurrence_depth
                            [occurrence]
                            .checked_add(1)
                            .ok_or(BindingError::ResourceExhausted)?,
                    };
                }
            }
        }
        Ok(Self {
            paint_rank,
            surface_rank,
            occurrence_rank,
            occurrence_depth,
        })
    }
}

#[derive(Debug)]
pub(super) struct AppearanceConeWorkspaceV1 {
    prepared_roots: Weak<Vec<CompiledOccurrenceSlotV1>>,
    pub(super) paint_seen: Vec<bool>,
    pub(super) surface_seen: Vec<bool>,
    pub(super) occurrence_seen: Vec<bool>,
    pub(super) paints: Vec<usize>,
    pub(super) render: Vec<RenderNode>,
    pub(super) occurrences: Vec<usize>,
}

impl AppearanceConeWorkspaceV1 {
    pub(super) fn new(shape: AppearanceWorkspaceShape) -> Result<Self, BindingError> {
        Ok(Self {
            prepared_roots: Weak::new(),
            paint_seen: slots(shape.paints, false)?,
            surface_seen: slots(shape.surfaces, false)?,
            occurrence_seen: slots(shape.occurrences, false)?,
            paints: reserved(shape.paints)?,
            render: reserved(
                shape
                    .surfaces
                    .checked_add(shape.occurrences)
                    .ok_or(BindingError::ResourceExhausted)?,
            )?,
            occurrences: reserved(shape.occurrences)?,
        })
    }

    fn clear(&mut self) {
        for index in self.paints.drain(..) {
            self.paint_seen[index] = false;
        }
        for node in self.render.drain(..) {
            match node {
                RenderNode::Surface(index) => self.surface_seen[index] = false,
                RenderNode::Occurrence(index) => self.occurrence_seen[index] = false,
            }
        }
        self.occurrences.clear();
    }

    fn paint(&mut self, program: CompiledAppearanceProgram<'_>, mut index: usize) {
        while !self.paint_seen[index] {
            self.paint_seen[index] = true;
            self.paints.push(index);
            match program.paints[index] {
                CompiledPaintSpec::Input { .. } => break,
                CompiledPaintSpec::Opacity { source, .. } => index = source,
            }
        }
    }

    fn has_roots(&self, cone: &CompiledAppearanceConeV1) -> bool {
        self.prepared_roots.as_ptr() == Arc::as_ptr(&cone.roots)
    }

    pub(super) fn prepare(
        &mut self,
        graph: &CompiledAppearanceGraph,
        cone: &CompiledAppearanceConeV1,
    ) {
        // The immutable root allocation identifies this cone and its graph.
        // A weak reference prevents address reuse without keeping the graph alive.
        if self.has_roots(cone) {
            return;
        }
        self.clear();
        let program = graph.program();
        for root in cone.roots.iter() {
            let mut node = RenderNode::Occurrence(root.index);
            loop {
                node = match node {
                    RenderNode::Occurrence(index) => {
                        if self.occurrence_seen[index] {
                            break;
                        }
                        self.occurrence_seen[index] = true;
                        self.occurrences.push(index);
                        self.render.push(node);
                        let subject = program.occurrences[index].subject;
                        self.paint(program, subject);
                        RenderNode::Surface(program.occurrences[index].against)
                    }
                    RenderNode::Surface(index) => {
                        if self.surface_seen[index] {
                            break;
                        }
                        self.surface_seen[index] = true;
                        self.render.push(node);
                        match program.surfaces[index] {
                            CompiledSurfaceSpec::Input { .. } => break,
                            CompiledSurfaceSpec::FromOccurrence { occurrence, .. } => {
                                RenderNode::Occurrence(occurrence)
                            }
                        }
                    }
                };
            }
        }
        // Sorting only visited nodes preserves the original physical order;
        // no pass through the unrelated global topology is required.
        self.paints
            .sort_unstable_by_key(|&index| graph.execution_order.paint_rank[index]);
        self.render.sort_unstable_by_key(|node| match *node {
            RenderNode::Surface(index) => graph.execution_order.surface_rank[index],
            RenderNode::Occurrence(index) => graph.execution_order.occurrence_rank[index],
        });
        self.occurrences.sort_unstable();
        self.prepared_roots = Arc::downgrade(&cone.roots);
    }
}

impl CompiledAppearanceGraph {
    /// Cone identity precedes binding schema and workspace shape. Bindings admitted
    /// by this graph already have its schema; another graph can share that schema.
    pub(super) fn validate_preparation<K: AppearanceNumericKernel>(
        &self,
        scope: Option<&CompiledAppearanceConeV1>,
        bindings: &AdmittedAppearanceBindings,
        workspace: &AppearanceWorkspace<K>,
    ) -> Result<(), BindingError> {
        if scope.is_some_and(|cone| !Arc::ptr_eq(&self.instance, &cone.graph_instance)) {
            return Err(BindingError::IncompatibleEvaluationCone);
        }
        let program = self.program();
        if bindings
            .graph_instance
            .as_ref()
            .is_some_and(|instance| Arc::ptr_eq(instance, &self.instance))
        {
            workspace.validate_shape(program)
        } else {
            program.validate_admitted_workspace(bindings, workspace)
        }
    }

    /// Only graph topology can be reused. Every pass reads the current paints
    /// and opacity bindings, and exposes just this cone's occurrences.
    pub(crate) fn prepare_scoped_surface_cases<'program, 'bindings, 'workspace>(
        &'program self,
        cone: &'program CompiledAppearanceConeV1,
        bindings: &'bindings AdmittedAppearanceBindings,
        workspace: &'workspace mut AppearanceWorkspace,
    ) -> Result<PreparedAppearancePaints<'program, 'bindings, 'workspace>, BindingError> {
        self.validate_preparation(Some(cone), bindings, workspace)?;
        let program = self.program();
        workspace.cone.prepare(self, cone);
        program.execute_paints_in_order::<ByteAppearanceKernel, _, _>(
            &workspace.cone.paints,
            |index| bindings.paint_inputs[index].1,
            |index| bindings.opacities[index].1,
            &mut workspace.paints,
        );
        Ok(PreparedAppearancePaints {
            graph_instance: &self.instance,
            program,
            _bindings: bindings,
            workspace,
            scope: Some(cone),
        })
    }
}
