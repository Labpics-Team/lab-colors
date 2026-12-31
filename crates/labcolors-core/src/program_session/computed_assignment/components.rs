//! Независимые задачи получают собственный поиск, но публикуются одним кадром.
//! Общий неизменяемый фон не создаёт связь между вычисляемыми цветами.

use super::*;
use crate::program_session::{component_root as root, join_component_members as join};
use crate::program_wire::ProgramReferenceSelectionV1;
use std::collections::VecDeque;

mod anchor_reuse;
mod material_visibility;
mod point_equivalence;
pub(super) use anchor_reuse::unchanged_anchors;
pub(super) use material_visibility::{MaterialLayerV1, VisibleMaterialsV1};
use material_visibility::{MaterialProjectionV1, MaterialRootsV1};

fn physical_cone<Invocation>(
    selection: &ComputedSelectionV1,
    targets: &[usize],
    constraints: &[CompiledPointConstraint<Invocation>],
    indices: &[usize],
    compiler: &mut AppearanceConeCompilerV1<'_>,
) -> Result<CompiledAppearanceConeV1, BindingError> {
    for &target in targets {
        if let Some(appearance) = selection.targets[target]
            .declaration
            .intent
            .as_ref()
            .and_then(|intent| intent.appearance)
        {
            compiler.occurrence(appearance)?;
        }
    }
    for &index in indices {
        match &constraints[index].body {
            CompiledProgramConstraintBodyV1::ComputedVisibleRelation { occurrences, .. } => {
                for endpoint in occurrences {
                    compiler.occurrence(endpoint.occurrence)?;
                }
            }
            CompiledProgramConstraintBodyV1::VisibleUnary { occurrence, .. } => {
                compiler.occurrence(*occurrence)?;
            }
            CompiledProgramConstraintBodyV1::VisibleRelation {
                reference,
                candidates,
                ..
            } => {
                compiler.occurrence(reference.occurrence)?;
                for candidate in candidates {
                    compiler.occurrence(candidate.occurrence)?;
                }
            }
            CompiledProgramConstraintBodyV1::PointPresentation { terminal, .. } => {
                compiler.occurrence(*terminal)?;
            }
            // Intrinsic checks read admitted target bindings directly.
            CompiledProgramConstraintBodyV1::IntrinsicUnary { .. }
            | CompiledProgramConstraintBodyV1::IntrinsicRelation { .. } => {}
        }
    }
    compiler.finish()
}

#[derive(Clone, Copy)]
struct LayerDependencies {
    source: bool,
    backdrop: bool,
    fixed_opacity: Option<AdmittedOpacityV1>,
}

struct VisibleDependenciesV1 {
    layers: Vec<LayerDependencies>,
    seen: Vec<bool>,
    queue: Vec<usize>,
    surface_inputs: Vec<Option<usize>>,
    input_seen: Vec<bool>,
    inputs: Vec<usize>,
    choice_by_paint: Vec<Option<usize>>,
    choices: Vec<usize>,
    choice_seen: Vec<bool>,
    material_by_paint: Vec<Option<usize>>,
    material_seen: Vec<bool>,
    pixel_material_inputs: Vec<(usize, usize)>,
    materials: Vec<usize>,
    directly_read: Vec<bool>,
    material_roots: MaterialRootsV1,
}

impl VisibleDependenciesV1 {
    fn new<E: ProgramConstraintEvaluatorSetV1>(
        program: &Program<E>,
        graph: &CompiledAppearanceGraph,
        bindings: &AdmittedAppearanceBindings,
        material_ports: &[OpacityInputId],
    ) -> Result<Self, ProgramCompileError> {
        // Alpha belongs to the existing physical graph. Evaluating its admitted
        // bindings also handles nested opacity and underflow by the same law.
        let mut workspace = graph.new_workspace().map_err(map_binding_compile_error)?;
        let mut collect = |bound: &AdmittedAppearanceBindings| -> Result<Vec<LayerDependencies>, ProgramCompileError> {
            let evaluation = graph.evaluate_admitted_into(bound, &mut workspace).map_err(map_binding_compile_error)?;
            let mut values = Vec::new();
            values.try_reserve_exact(program.occurrences.len()).map_err(|_| ProgramCompileError::ResourceExhausted)?;
            for occurrence in &program.occurrences {
                let alpha = evaluation.paint(occurrence.subject).ok_or(ProgramCompileError::InternalInvariant)?.opacity();
                values.push(LayerDependencies { source: alpha != AdmittedOpacityV1::TRANSPARENT, backdrop: alpha != AdmittedOpacityV1::OPAQUE, fixed_opacity: Some(alpha) });
            }
            Ok(values)
        };
        let layers = if program
            .opacities
            .iter()
            .any(|input| input.source != OpacitySourceV1::Fixed)
        {
            // Opacity products are monotone throughout [0,1]. Only a layer that
            // never contributes, or never transmits, removes the corresponding edge.
            let mut bound = bindings.try_clone_v1().map_err(map_binding_compile_error)?;
            let mut at = |alpha| {
                for input in program
                    .opacities
                    .iter()
                    .filter(|input| input.source != OpacitySourceV1::Fixed)
                {
                    bound
                        .set_opacity(input.id, alpha)
                        .map_err(map_binding_compile_error)?;
                }
                collect(&bound)
            };
            let mut minimum = at(crate::composition::AdmittedOpacityV1::TRANSPARENT)?;
            let maximum = at(crate::composition::AdmittedOpacityV1::OPAQUE)?;
            for (lo, hi) in minimum.iter_mut().zip(maximum) {
                lo.source = hi.source;
                if lo.fixed_opacity != hi.fixed_opacity {
                    lo.fixed_opacity = None;
                }
            }
            minimum
        } else {
            collect(bindings)?
        };
        let mut queue = Vec::new();
        queue
            .try_reserve_exact(program.occurrences.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        let input_count = graph.surface_input_ports().len();
        let mut surface_inputs = Vec::new();
        surface_inputs
            .try_reserve_exact(program.surfaces.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        for surface in &program.surfaces {
            surface_inputs.push(match surface {
                Surface::Input { input, .. } => Some(
                    graph
                        .surface_input_index(*input)
                        .ok_or(ProgramCompileError::InternalInvariant)?,
                ),
                Surface::FromOccurrence { .. } => None,
            });
        }
        let mut inputs = Vec::new();
        inputs
            .try_reserve_exact(input_count)
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        let ports_by_paint =
            |ports: &[OpacityInputId]| -> Result<Vec<Option<usize>>, ProgramCompileError> {
                let mut indices = Vec::new();
                if !ports.is_empty() {
                    indices
                        .try_reserve_exact(program.paints.len())
                        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
                    indices.extend(program.paints.iter().map(|paint| match paint {
                        Paint::Opacity { opacity, .. } => ports.binary_search(opacity).ok(),
                        Paint::Solid { .. } => None,
                    }));
                }
                Ok(indices)
            };
        let material_by_paint = ports_by_paint(material_ports)?;
        let mut materials = Vec::new();
        materials
            .try_reserve_exact(material_ports.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        let selected = program
            .opacities
            .iter()
            .filter(|input| matches!(input.source, OpacitySourceV1::Selected(_)))
            .map(|input| input.id);
        let mut chosen = Vec::new();
        chosen
            .try_reserve_exact(selected.clone().count())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        chosen.extend(selected);
        let choice_by_paint = ports_by_paint(&chosen)?;
        let mut choices = Vec::new();
        choices
            .try_reserve_exact(chosen.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        let material_roots = MaterialRootsV1::compile(graph, &layers, &program.occurrences)?;
        Ok(Self {
            choice_by_paint,
            choices,
            choice_seen: false_slots(chosen.len())?,
            directly_read: false_slots(material_ports.len())?,
            material_roots,
            material_by_paint,
            material_seen: false_slots(material_ports.len())?,
            pixel_material_inputs: program
                .pixel_material_columns
                .iter()
                .map(|&(port, slot)| {
                    material_ports
                        .binary_search(&port)
                        .map(|index| (index, slot))
                        .map_err(|_| ProgramCompileError::InternalInvariant)
                })
                .collect::<Result<_, _>>()?,
            materials,
            layers,
            seen: false_slots(program.occurrences.len())?,
            queue,
            surface_inputs,
            input_seen: false_slots(input_count)?,
            inputs,
        })
    }

    fn clear_inputs(&mut self) {
        for index in self.choices.drain(..) {
            self.choice_seen[index] = false;
        }
        self.material_roots.clear();
        for material in self.materials.drain(..) {
            self.material_seen[material] = false;
            self.directly_read[material] = false;
        }
        for input in self.inputs.drain(..) {
            self.input_seen[input] = false;
        }
    }

    fn input(&mut self, input: usize) {
        if !self.input_seen[input] {
            self.input_seen[input] = true;
            self.inputs.push(input);
        }
    }

    fn material(&mut self, paint: usize, direct: bool) {
        if let Some(&Some(input)) = self.choice_by_paint.get(paint) {
            if !self.choice_seen[input] {
                self.choice_seen[input] = true;
                self.choices.push(input);
            }
        }
        if let Some(&Some(input)) = self.material_by_paint.get(paint) {
            if let Ok(i) = self
                .pixel_material_inputs
                .binary_search_by_key(&input, |v| v.0)
            {
                self.input(self.pixel_material_inputs[i].1);
            }
            self.directly_read[input] |= direct;
            if !self.material_seen[input] {
                self.material_seen[input] = true;
                self.materials.push(input);
            }
        }
    }

    fn paint_materials(
        &mut self,
        index: &IndexedProgramDependenciesV1,
        mut paint: usize,
        direct: bool,
    ) {
        while let IndexedPaintDependencyV1::Paint(source) = index.paint_dependencies[paint] {
            self.material(paint, direct);
            paint = source;
        }
    }

    fn declared_inputs(&mut self, scratch: &ProgramDependencyScratchV1) {
        for node in &scratch.queue {
            if let IndexedDependencyNodeV1::Paint(paint) = node {
                self.material(*paint, true);
            }
            if let IndexedDependencyNodeV1::Surface(surface) = node {
                if let Some(input) = self.surface_inputs[*surface] {
                    self.input(input);
                }
            }
        }
    }

    fn visit(
        &mut self,
        index: &IndexedProgramDependenciesV1,
        root: usize,
        mark_target: &mut impl FnMut(usize),
    ) {
        for occurrence in self.queue.drain(..) {
            self.seen[occurrence] = false;
        }
        self.seen[root] = true;
        self.queue.push(root);
        let mut cursor = 0;
        let mut preceding_layer = None;
        while let Some(&occurrence) = self.queue.get(cursor) {
            cursor += 1;
            let layer = self.layers[occurrence];
            if layer.fixed_opacity.is_none() {
                self.material_roots.visit(occurrence, &mut preceding_layer);
                self.paint_materials(index, index.occurrence_paints[occurrence], false);
            }
            if layer.source {
                mark_target(index.occurrence_target(occurrence));
            }
            if layer.backdrop {
                let surface = index.occurrence_surfaces[occurrence];
                if let Some(parent) = index.surface_occurrences[surface] {
                    if !self.seen[parent] {
                        self.seen[parent] = true;
                        self.queue.push(parent);
                    }
                } else if let Some(input) = self.surface_inputs[surface] {
                    self.input(input);
                }
            }
        }
    }

    fn visible(
        &mut self,
        index: &IndexedProgramDependenciesV1,
        occurrence: OccurrenceId,
        mark_target: &mut impl FnMut(usize),
    ) -> Result<(), ProgramCompileError> {
        let root = index
            .occurrence(occurrence)
            .ok_or(ProgramCompileError::InternalInvariant)?;
        self.visit(index, root, mark_target);
        Ok(())
    }

    fn backdrop(
        &mut self,
        index: &IndexedProgramDependenciesV1,
        occurrence: OccurrenceId,
        mark_target: &mut impl FnMut(usize),
    ) -> Result<(), ProgramCompileError> {
        let root = index
            .occurrence(occurrence)
            .ok_or(ProgramCompileError::InternalInvariant)?;
        let surface = index.occurrence_surfaces[root];
        if let Some(parent) = index.surface_occurrences[surface] {
            self.visit(index, parent, mark_target);
        } else if let Some(input) = self.surface_inputs[surface] {
            self.input(input);
        }
        Ok(())
    }

    fn constraint<E: ProgramConstraintEvaluatorSetV1>(
        &mut self,
        program: &Program<E>,
        index: &IndexedProgramDependenciesV1,
        scratch: &mut ProgramDependencyScratchV1,
        constraint: &CompiledPointConstraint<ProgramConstraintInvocationOf<E>>,
        mark_target: &mut impl FnMut(usize),
    ) -> Result<(), ProgramCompileError> {
        if let Some(slot) = constraint.same_pixel_input {
            self.input(slot);
        }
        match &constraint.body {
            CompiledProgramConstraintBodyV1::ComputedVisibleRelation { occurrences, .. } => {
                for endpoint in occurrences {
                    self.visible(index, endpoint.occurrence, mark_target)?;
                    self.backdrop(index, endpoint.occurrence, mark_target)?;
                }
            }
            CompiledProgramConstraintBodyV1::VisibleUnary {
                occurrence,
                invocation,
                ..
            } => {
                match program.evaluator.constraint_content(*invocation) {
                    ProgramConstraintContentV1::ExactSrgb8 { .. }
                    | ProgramConstraintContentV1::NominalSrgb8Visible { .. } => {
                        self.visible(index, *occurrence, mark_target)?;
                    }
                    ProgramConstraintContentV1::Wcag22Srgb8 { .. }
                    | ProgramConstraintContentV1::VisibleLpc { .. }
                    | ProgramConstraintContentV1::VisibleSeparation { .. } => {
                        self.visible(index, *occurrence, mark_target)?;
                        self.backdrop(index, *occurrence, mark_target)?;
                    }
                    // An unrecognised evaluator keeps the complete declared
                    // physical dependency cone. It is never dropped or guessed.
                    _ => {
                        mark_constraint_coverage(
                            program,
                            index,
                            scratch,
                            constraint,
                            mark_target,
                            None,
                        )?;
                        self.declared_inputs(scratch);
                    }
                }
            }
            CompiledProgramConstraintBodyV1::VisibleRelation {
                reference,
                candidates,
                invocation,
            } => {
                for endpoint in std::iter::once(reference).chain(candidates) {
                    self.visible(index, endpoint.occurrence, mark_target)?;
                    if matches!(
                        invocation,
                        CompiledCoreRelationInvocationV1::VisibleContrastOrder { .. }
                    ) {
                        self.backdrop(index, endpoint.occurrence, mark_target)?;
                    }
                }
            }
            CompiledProgramConstraintBodyV1::PointPresentation { .. } => {
                mark_constraint_coverage(program, index, scratch, constraint, mark_target, None)?;
                self.declared_inputs(scratch);
            }
            CompiledProgramConstraintBodyV1::IntrinsicUnary { .. }
            | CompiledProgramConstraintBodyV1::IntrinsicRelation { .. } => {
                mark_constraint_coverage(program, index, scratch, constraint, mark_target, None)?;
            }
        }
        Ok(())
    }
}

fn copy_indices(source: &[usize]) -> Result<Box<[usize]>, ProgramCompileError> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(source.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    result.extend_from_slice(source);
    Ok(result.into_boxed_slice())
}

fn copy_factor(
    targets: &[usize],
    inputs: &[usize],
    material_inputs: &[usize],
    kind: ComputedFactorKindV1,
) -> Result<ComputedFactorV1, ProgramCompileError> {
    Ok(ComputedFactorV1 {
        material_inputs: copy_indices(material_inputs)?,
        targets: copy_indices(targets)?,
        inputs: copy_indices(inputs)?,
        kind,
        subjects: Box::default(),
    })
}

/// The selected paint shown by every visible use a constraint compares.
fn constraint_subjects<Invocation>(
    body: &CompiledProgramConstraintBodyV1<Invocation>,
    index: &IndexedProgramDependenciesV1,
    layers: &[LayerDependencies],
    selected: &[Option<usize>],
) -> Box<[Option<usize>]> {
    let subject = |id: OccurrenceId| {
        let occurrence = index.occurrence(id)?;
        layers[occurrence]
            .source
            .then(|| selected[index.occurrence_target(occurrence)])
            .flatten()
    };
    match body {
        CompiledProgramConstraintBodyV1::VisibleUnary { occurrence, .. } => {
            Box::new([subject(*occurrence)])
        }
        CompiledProgramConstraintBodyV1::ComputedVisibleRelation { occurrences, .. } => {
            occurrences.iter().map(|use_| subject(use_.occurrence)).collect()
        }
        _ => Box::default(),
    }
}

/// Sparse program-target incidences of one factor. Preserve the previous
/// canonical ID order while resetting only the targets this factor visited.
struct FactorTargetsV1 {
    seen: Vec<bool>,
    touched: Vec<usize>,
}

impl FactorTargetsV1 {
    fn new(count: usize) -> Result<Self, ProgramCompileError> {
        let mut touched = Vec::new();
        touched
            .try_reserve_exact(count)
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        Ok(Self {
            seen: false_slots(count)?,
            touched,
        })
    }

    fn mark(&mut self, target: usize) {
        if !self.seen[target] {
            self.seen[target] = true;
            self.touched.push(target);
        }
    }

    fn collect(&mut self, selected: &[Option<usize>], members: &mut Vec<usize>) {
        self.touched.sort_unstable();
        members.clear();
        members.extend(self.touched.drain(..).filter_map(|target| {
            self.seen[target] = false;
            selected[target]
        }));
    }
}

pub(super) struct ComponentGroupV1 {
    choices: Vec<OpacityInput>,
    pub(super) targets: Vec<usize>,
    constraints: Vec<usize>,
    pub(super) mode: ProgramSelectionModeV1,
}

pub(in crate::program_session) struct ComponentPartitionV1 {
    pub(super) groups: Vec<ComponentGroupV1>,
    pub(super) factors: Vec<ComputedFactorV1>,
    pub(super) report_only_factors: Vec<ComputedFactorV1>,
    report_choices: Vec<Vec<usize>>,
    constant_sources: bool,
    fixed: Vec<usize>,
    visible: VisibleDependenciesV1,
}

impl ComponentPartitionV1 {
    pub(in crate::program_session) fn changed_appearance_inputs(
        &self,
        graph: &CompiledAppearanceGraph,
        index: &IndexedProgramDependenciesV1,
        before: &AdmittedAppearanceBindings,
        after: &AdmittedAppearanceBindings,
    ) -> Result<crate::appearance::ChangedAppearanceInputsV1, ProgramCompileError> {
        crate::appearance::ChangedAppearanceInputsV1::new(graph, before, after, |slot| {
            // Appearance slots and the dependency index are both ordered by OccurrenceId.
            let (id, authored) = index.occurrence_ids[slot];
            let layer = self.visible.layers[authored];
            (id, layer.source, layer.backdrop)
        })
        .map_err(map_binding_compile_error)
    }

    pub(in crate::program_session) fn has_joint_opacities(&self) -> bool {
        self.groups.iter().any(|group| group.choices.len() > 1)
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::program_session) fn partition_components<E: ProgramConstraintEvaluatorSetV1>(
    selection: &mut ComputedSelectionV1,
    program: &Program<E>,
    graph: &CompiledAppearanceGraph,
    bindings: &AdmittedAppearanceBindings,
    material_ports: &[OpacityInputId],
    constraints: &[CompiledPointConstraint<ProgramConstraintInvocationOf<E>>],
    index: &IndexedProgramDependenciesV1,
    scratch: &mut ProgramDependencyScratchV1,
) -> Result<ComponentPartitionV1, ProgramCompileError> {
    let count = selection.targets.len();
    let choices: Vec<_> = program
        .opacities
        .iter()
        .filter(|input| matches!(input.source, OpacitySourceV1::Selected(_)))
        .collect();
    let variables = count + choices.len();
    let mut parents = buffer(variables, 0).map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for (ordinal, parent) in parents.iter_mut().enumerate() {
        *parent = ordinal;
    }
    let mut selected =
        buffer(program.targets.len(), None).map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for (ordinal, target) in selection.targets.iter().enumerate() {
        let index = program
            .targets
            .binary_search_by_key(&target.id, |value| value.id)
            .map_err(|_| ProgramCompileError::InternalInvariant)?;
        selected[index] = Some(ordinal);
    }
    let mut marked = FactorTargetsV1::new(program.targets.len())?;
    let mut visible = VisibleDependenciesV1::new(program, graph, bindings, material_ports)?;
    let mut supports = Vec::new();
    for occurrence in 0..visible.layers.len() {
        let layer = visible.layers[occurrence];
        if !layer.source {
            continue;
        }
        let source = index.occurrence_target(occurrence);
        let Some(local) = selected[source] else {
            continue;
        };
        visible.backdrop(index, program.occurrences[occurrence].id, &mut |other| {
            supports.extend(selected[other].map(|ground| (ground, local)));
        })?;
        let target = &mut selection.targets[local];
        let Some(own) = target
            .declaration
            .intent
            .as_ref()
            .and_then(|v| v.appearance)
            .and_then(|id| index.occurrence(id))
        else {
            continue;
        };
        if own == occurrence
            || !visible.layers[own].backdrop
            || target.shared_paint == SharedPaintExposureV1::Always
            || target.declaration.reference_appearance()
            || target.declaration.prefer_hue_chroma()
        {
            continue;
        }
        if !layer.backdrop {
            target.shared_paint = SharedPaintExposureV1::Always;
            continue;
        }
        // A wire program may designate an appearance above another use of
        // this target. Its own opacity alone cannot bound its total response.
        let mut depends_on_source = false;
        visible.backdrop(index, program.occurrences[own].id, &mut |other| {
            depends_on_source |= other == source;
        })?;
        let opacity = |i: usize| match visible.layers[i].fixed_opacity {
            Some(a) => Ok(ExposureOpacityV1::Fixed(a)),
            None => graph
                .bind_paint(program.occurrences[i].subject)
                .map(|slot| ExposureOpacityV1::Bound(slot, program.occurrences[i].id))
                .ok_or(ProgramCompileError::InternalInvariant),
        };
        let primary = (!depends_on_source).then(|| opacity(own)).transpose()?;
        let repeat = opacity(occurrence)?;
        if let (Some(ExposureOpacityV1::Fixed(p)), ExposureOpacityV1::Fixed(r)) = (primary, repeat)
        {
            if reveals_pigment(target.declaration.source_domain(), Some(p), r) {
                target.shared_paint = SharedPaintExposureV1::Always;
            }
        } else if primary.is_none() && matches!(repeat, ExposureOpacityV1::Fixed(_)) {
            continue;
        } else if let SharedPaintExposureV1::Observed(pairs) = &mut target.shared_paint {
            let comparison = PaintExposureComparisonV1 {
                independent_primary: primary,
                repeat,
            };
            if !pairs.contains(&comparison) {
                pairs
                    .try_reserve(1)
                    .map_err(|_| ProgramCompileError::ResourceExhausted)?;
                pairs.push(comparison);
            }
        }
    }
    compile_depths(&mut selection.targets, &supports);
    for target in &mut selection.targets {
        if let Some(appearance) = target
            .declaration
            .intent
            .as_ref()
            .and_then(|intent| intent.appearance)
        {
            let occurrence = index
                .occurrence(appearance)
                .ok_or(ProgramCompileError::InternalInvariant)?;
            target.opaque = !visible.layers[occurrence].backdrop;
        }
    }
    // The binding template already holds each authored anchor. If this is the
    // only searchable source, other factors read a constant, not a variable.
    // Keep its own objective (including variable backdrops and opacity choices).
    // Ordered selection retains its legacy prefix and budget accounting.
    let joint = program
        .assignment
        .as_ref()
        .is_some_and(ComputedSelectionPolicyV1::authored_composition);
    let mut constant_sources = false;
    if joint {
        for slot in &mut selected {
            let Some(local) = *slot else { continue };
            let target = &selection.targets[local];
            let domain = target.search_domain();
            if domain.cardinality() == Some(1) && domain.value(0) == target.declaration.anchor {
                *slot = None;
                constant_sources = true;
            }
        }
    }
    let mut members = Vec::new();
    members
        .try_reserve_exact(count)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    let mut constraint_members = Vec::new();
    constraint_members
        .try_reserve_exact(constraints.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    let mut factors = Vec::new();
    let mut single_state = false_slots(material_ports.len())?;
    let mut report_choices = Vec::new();
    let mut report_only_factors = Vec::new();
    factors
        .try_reserve_exact(
            constraints
                .len()
                .checked_add(count)
                .ok_or(ProgramCompileError::ResourceExhausted)?,
        )
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    report_only_factors
        .try_reserve_exact(constraints.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for (ordinal, constraint) in constraints.iter().enumerate() {
        visible.clear_inputs();
        visible.constraint(program, index, scratch, constraint, &mut |target| {
            marked.mark(target)
        })?;
        if constraint.derived_from_reference {
            for &slot in &visible.materials {
                single_state[slot] = true;
            }
        }
        marked.collect(&selected, &mut members);
        if !constraint.mode.rejects_candidate() {
            report_choices.push(visible.choices.clone());
            report_only_factors.push(copy_factor(
                &members,
                &visible.inputs,
                &visible.materials,
                ComputedFactorKindV1::Constraint(ordinal),
            )?);
            continue;
        }
        factors.push(copy_factor(
            &members,
            &visible.inputs,
            &visible.materials,
            ComputedFactorKindV1::Constraint(ordinal),
        )?);
        if let Some(factor) = factors.last_mut() {
            factor.subjects =
                constraint_subjects(&constraint.body, index, &visible.layers, &selected);
        }
        members.extend(visible.choices.iter().map(|i| count + *i));
        join(&mut parents, &members);
        constraint_members.push((ordinal, members.first().copied()));
    }
    // A visible identity/recourse can couple sources even without a separate
    // contrast constraint. Its own variable remains in the same task.
    let first_objective = factors.len();
    for (ordinal, target) in selection.targets.iter_mut().enumerate() {
        let appearance = target
            .declaration
            .intent
            .as_ref()
            .and_then(|intent| intent.appearance);
        visible.clear_inputs();
        if let Some(appearance) = appearance {
            visible.visible(index, appearance, &mut |target| marked.mark(target))?;
            target.appearance_inputs = copy_indices(&visible.inputs)?;
            target.appearance_materials = copy_indices(&visible.materials)?;
            let observes_backdrop = target.observes_backdrop();
            if observes_backdrop || !target.opaque {
                let mut independent = true;
                visible.backdrop(index, appearance, &mut |source| {
                    independent &= selected[source].is_none();
                    if selected[source] == Some(ordinal) {
                        target.backdrop_level = None;
                    }
                    if observes_backdrop {
                        marked.mark(source);
                    }
                })?;
                target.independent_backdrop = independent;
            }
        }
        if let Some(ToneSourceV1::Input(input)) = target.tone_input {
            visible.input(input);
        }
        marked.collect(&selected, &mut members);
        if !members.contains(&ordinal) {
            members.push(ordinal);
        }
        factors.push(copy_factor(
            &members,
            &visible.inputs,
            &[], // Adaptive objectives and shared exposures are covered by their full component.
            ComputedFactorKindV1::Objective(ordinal),
        )?);
        // Exposure on another use can change the pigment objective.
        for comparison in target.shared_paint.observed() {
            for opacity in comparison
                .independent_primary
                .into_iter()
                .chain([comparison.repeat])
            {
                if let ExposureOpacityV1::Bound(slot, _) = opacity {
                    visible.paint_materials(
                        index,
                        index
                            .paint(slot.id())
                            .ok_or(ProgramCompileError::InternalInvariant)?,
                        true,
                    );
                }
            }
        }
        if !target.has_fixed_source_preference() || !target.shared_paint.observed().is_empty() {
            for &slot in &visible.materials {
                single_state[slot] = true;
            }
        }
        members.extend(visible.choices.iter().map(|i| count + *i));
        join(&mut parents, &members);
    }
    compile_backdrop_levels(&mut selection.targets, &factors[first_objective..])?;
    let mut single_state_materials = Vec::new();
    single_state_materials
        .try_reserve_exact(single_state.iter().filter(|&&used| used).count())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    single_state_materials.extend(
        material_ports
            .iter()
            .zip(single_state)
            .filter_map(|(&port, used)| used.then_some(port)),
    );
    selection.single_state_materials = single_state_materials.into_boxed_slice();
    let mut component_of =
        buffer(variables, usize::MAX).map_err(|_| ProgramCompileError::ResourceExhausted)?;
    let initial_mode = if joint {
        ProgramSelectionModeV1::JointPointV1
    } else {
        ProgramSelectionModeV1::OrderedV1
    };
    let mut groups = Vec::new();
    groups
        .try_reserve_exact(count)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for target in 0..variables {
        let representative = root(&mut parents, target);
        if component_of[representative] == usize::MAX {
            component_of[representative] = groups.len();
            groups.push(ComponentGroupV1 {
                targets: Vec::new(),
                choices: Vec::new(),
                constraints: Vec::new(),
                mode: initial_mode,
            });
        }
        let component = component_of[representative];
        component_of[target] = component;
        let group = &mut groups[component];
        if target >= count {
            group.choices.push(choices[target - count].clone());
            continue;
        }
        group
            .targets
            .try_reserve(1)
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        group.targets.push(target);
        if group.mode == ProgramSelectionModeV1::JointPointV1
            && matches!(
                selection.targets[target].preferred_intent(),
                CompiledPreferredIntentV1::ImplicitReference
            )
        {
            group.mode = ProgramSelectionModeV1::OrderedReferenceV1;
        }
    }
    if matches!(
        program.assignment,
        Some(ComputedSelectionPolicyV1::ReferenceComposition(_))
    ) {
        for group in &mut groups {
            if group.mode == ProgramSelectionModeV1::OrderedReferenceV1 {
                group.mode = ProgramSelectionModeV1::JointReferencePeersV1;
            }
        }
    }
    // Admit a component only when its selector implements every declared
    // preference. Compatibility modes retain their original RGB8 objectives.
    for group in &groups {
        if !matches!(
            group.mode,
            ProgramSelectionModeV1::JointPointV1 | ProgramSelectionModeV1::JointReferencePeersV1
        ) && group.targets.iter().any(|&index| {
            let target = &selection.targets[index].declaration;
            target.prefer_hue_chroma()
                || target.clean_radius.is_some()
                || target
                    .intent
                    .as_ref()
                    .and_then(|intent| intent.tone.as_ref())
                    .is_some_and(ToneIntentV1::requires_joint_selection)
        }) {
            return Err(ProgramCompileError::InvalidComputedAssignment(
                ComputedAdmissionErrorV1::InvalidColorIntent,
            ));
        }
    }
    let mut fixed = Vec::new();
    fixed
        .try_reserve_exact(constraint_members.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for (constraint, member) in constraint_members {
        if let Some(target) = member {
            let constraints = &mut groups[component_of[target]].constraints;
            constraints
                .try_reserve(1)
                .map_err(|_| ProgramCompileError::ResourceExhausted)?;
            constraints.push(constraint);
        } else {
            fixed.push(constraint);
        }
    }
    Ok(ComponentPartitionV1 {
        groups,
        factors,
        report_only_factors,
        report_choices,
        constant_sources,
        fixed,
        visible,
    })
}

/// Longest chain of grounds below every paint.
fn compile_depths(targets: &mut [CompiledComputedTargetV1], supports: &[(usize, usize)]) {
    let mut depths = vec![0; targets.len()];
    let mut settled = false;
    // Without a cycle no chain is longer than the number of paints.
    for _ in 0..=targets.len() {
        settled = true;
        for &(ground, content) in supports {
            if depths[content] <= depths[ground] {
                depths[content] = depths[ground] + 1;
                settled = false;
            }
        }
        if settled {
            break;
        }
    }
    for (index, (target, depth)) in targets.iter_mut().zip(depths).enumerate() {
        target.depth = settled.then_some(depth);
        let mut grounds: Vec<usize> = supports
            .iter()
            .filter(|&&(_, content)| content == index)
            .map(|&(ground, _)| ground)
            .collect();
        grounds.sort_unstable();
        grounds.dedup();
        target.grounds = grounds.into();
    }
}

// Objective factors already name the selected paints that can change each
// visible preference. A paint can appear on many surfaces, so the depth of
// its primary occurrence does not order these dependencies.
fn compile_backdrop_levels(
    targets: &mut [CompiledComputedTargetV1],
    objectives: &[ComputedFactorV1],
) -> Result<(), ProgramCompileError> {
    if objectives
        .iter()
        .all(|objective| objective.targets.len() == 1)
    {
        return Ok(());
    }
    let mut entered = false_slots(targets.len())?;
    let mut stack = Vec::new();
    stack
        .try_reserve_exact(targets.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for start in 0..targets.len() {
        if entered[start] {
            continue;
        }
        entered[start] = true;
        // The level stays unavailable while visiting a node. A back edge
        // therefore leaves that cycle and its dependents without an order.
        let level = targets[start].backdrop_level.take();
        stack.push((start, objectives[start].targets.as_ref(), level));
        while let Some((target, sources, level)) = stack.last_mut() {
            let Some((&source, rest)) = sources.split_first() else {
                targets[*target].backdrop_level = *level;
                // Curves above an ordinary paint adapt to its selected color.
                // Keep stacked curves together; a cycle has no upstream side.
                targets[*target].dependent_tone = level.is_some()
                    && targets[*target].backdrop_curve().is_some()
                    && objectives[*target].targets.iter().any(|&source| {
                        source != *target
                            && (!targets[source].has_explicit_tone()
                                || targets[source].dependent_tone)
                    });
                stack.pop();
                continue;
            };
            if source != *target {
                if !entered[source] {
                    entered[source] = true;
                    let level = targets[source].backdrop_level.take();
                    stack.push((source, &objectives[source].targets, level));
                    continue;
                }
                *level = level
                    .zip(targets[source].backdrop_level)
                    .map(|(depth, parent)| depth.max(parent + 1));
            }
            *sources = rest;
        }
    }
    Ok(())
}

fn point_backdrop_order(
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
) -> Result<Option<PointBackdropOrderV1>, ProgramCompileError> {
    let mut dependent_tone = false;
    for &index in &component.targets {
        let target = &selection.targets[index];
        // Distinct source bytes can have indistinguishable visible profiles
        // through a material. Preserve which witness its bounded search finds.
        if !target.opaque || target.backdrop_level.is_none() {
            return Ok(None);
        }
        dependent_tone |= target.backdrop_curve().is_some() && !target.independent_backdrop;
    }
    if !dependent_tone {
        return Ok(None);
    }

    let variables = component.point_variable_count();
    let leaves = (0..variables).try_fold(1_u64, |product, ordinal| {
        let local = component.point_variable(ordinal);
        product.checked_mul(
            selection.targets[component.targets[local]]
                .search_domain()
                .cardinality()?,
        )
    });
    let requires_single_context = leaves.is_none_or(|leaves| leaves > selection.budget);
    if requires_single_context {
        // Once the parent is fixed, every tone on the full gray axis has an
        // admissible neighbor. Restricted sources or coupled conditions can
        // need a coordinated move away from that hint: keep their sweep starts.
        if !component.point_constraints().is_empty()
            || !component
                .targets
                .iter()
                .all(|&index| selection.targets[index].has_unrestricted_gray_tone())
        {
            return Ok(None);
        }
    }
    let mut locals = Vec::new();
    locals
        .try_reserve_exact(variables)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    locals.extend((0..variables).map(|ordinal| component.point_variable(ordinal)));
    locals.sort_unstable_by_key(|&local| {
        let target = &selection.targets[component.targets[local]];
        (target.backdrop_level, local)
    });

    let mut ranks =
        buffer(component.targets.len(), 0).map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for (rank, &local) in locals.iter().enumerate() {
        ranks[local] = rank;
    }
    for local in 0..ranks.len() {
        ranks[local] = ranks[component.point_representative(local)];
    }
    Ok(Some(PointBackdropOrderV1 {
        locals: locals.into_boxed_slice(),
        ranks: ranks.into_boxed_slice(),
        requires_single_context,
    }))
}

#[allow(clippy::too_many_arguments)]
pub(in crate::program_session) fn compile_components<E: ProgramConstraintEvaluatorSetV1>(
    selection: &mut ComputedSelectionV1,
    partition: ComponentPartitionV1,
    topology: Option<&identity::ProgramIdentityGraphV1>,
    program: &Program<E>,
    graph: &CompiledAppearanceGraph,
    constraints: &[CompiledPointConstraint<ProgramConstraintInvocationOf<E>>],
    index: &IndexedProgramDependenciesV1,
    scratch: &mut ProgramDependencyScratchV1,
) -> Result<(), ProgramCompileError> {
    let ComponentPartitionV1 {
        mut groups,
        factors,
        mut report_only_factors,
        report_choices,
        constant_sources,
        fixed,
        mut visible,
    } = partition;
    // RGB target order already binds the declared objectives. The remaining
    // fixed-RGB groups cost exactly one physical probe per opacity tuple.
    // Schedule their smallest decidable domain first, once at compile time.
    let rgb = groups.partition_point(|group| !group.targets.is_empty());
    let fixed_rgb = &mut groups[rgb..];
    if fixed_rgb.len() > 1 {
        fixed_rgb.sort_by_cached_key(|group| {
            group.choices.iter().fold(1u64, |size, port| {
                let OpacitySourceV1::Selected(domain) = &port.source else {
                    unreachable!("compiled opacity domain")
                };
                size.saturating_mul(1 + domain.len() as u64)
                    .min(selection.budget)
            })
        });
    }
    let mut components = Vec::new();
    components
        .try_reserve_exact(groups.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    let mut required_inputs = false_slots(visible.input_seen.len())?;
    let mut physical = AppearanceConeCompilerV1::new(graph).map_err(map_binding_compile_error)?;
    for ComponentGroupV1 {
        mut choices,
        targets,
        constraints: constraint_indices,
        mode,
    } in groups
    {
        let mut choice_classes = Vec::new();
        if choices.len() > 1 {
            let classes = topology
                .ok_or(ProgramCompileError::InternalInvariant)?
                .opacity_classes(
                    &choices,
                    targets.iter().map(|&i| (i, selection.targets[i].id)),
                    constraint_indices.iter().map(|&i| (i, constraints[i].id)),
                )?;
            let class = |port: &OpacityInput| {
                let slot = classes
                    .binary_search_by_key(&port.id, |entry| entry.0)
                    .expect("compiled opacity port");
                classes[slot].1
            };
            choices.sort_unstable_by_key(class);
            for (i, port) in choices.iter().enumerate() {
                if i + 1 == choices.len() || class(port) != class(&choices[i + 1]) {
                    choice_classes
                        .try_reserve(1)
                        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
                    choice_classes.push(i + 1);
                }
            }
        }
        visible.clear_inputs();
        for &target in &targets {
            let target = &selection.targets[target];
            if let Some(appearance) = target
                .declaration
                .intent
                .as_ref()
                .and_then(|v| v.appearance)
            {
                visible.visible(index, appearance, &mut |_| {})?;
                if target.observes_backdrop() {
                    visible.backdrop(index, appearance, &mut |_| {})?;
                }
            }
            // An unconstrained repeat can expose the pigment and select its
            // chromatic objective even outside the primary appearance.
            for comparison in target.shared_paint.observed() {
                for opacity in comparison
                    .independent_primary
                    .into_iter()
                    .chain([comparison.repeat])
                {
                    if let ExposureOpacityV1::Bound(slot, occurrence) = opacity {
                        if !choices.is_empty() {
                            physical
                                .occurrence(occurrence)
                                .map_err(map_binding_compile_error)?;
                        }
                        let paint = index
                            .paint(slot.id())
                            .ok_or(ProgramCompileError::InternalInvariant)?;
                        visible.paint_materials(index, paint, true);
                    }
                }
            }
            if let Some(ToneSourceV1::Input(input)) = target.tone_input {
                visible.input(input);
            }
        }
        for &constraint in &constraint_indices {
            visible.constraint(
                program,
                index,
                scratch,
                &constraints[constraint],
                &mut |_| {},
            )?;
        }
        // A preferred opaque layer may open during selection. All external
        // materials in the static cone can then affect a preferred feasible choice.
        let visible_materials = if choices.is_empty() {
            visible
                .material_roots
                .reads(&visible.materials, &visible.directly_read)?
        } else {
            None
        };
        let material_inputs = Arc::from(visible.materials.as_slice());
        for &input in &visible.inputs {
            required_inputs[input] = true;
        }
        // Rank relevant ports by authored target/context traversal, never by
        // their numeric schema names. Extra declared ancestry is filtered out
        // by the precise cone above, including behind opaque barriers.
        visible.clear_inputs();
        for &target in &targets {
            let target = &selection.targets[target];
            if let Some(appearance) = target
                .declaration
                .intent
                .as_ref()
                .and_then(|v| v.appearance)
            {
                scratch.scan(index, [appearance])?;
                visible.declared_inputs(scratch);
            }
            if let Some(ToneSourceV1::Input(input)) = target.tone_input {
                visible.input(input);
            }
        }
        for &constraint in &constraint_indices {
            visible.constraint(
                program,
                index,
                scratch,
                &constraints[constraint],
                &mut |_| {},
            )?;
        }
        let mut inputs = Vec::new();
        inputs
            .try_reserve_exact(visible.inputs.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        for &input in &visible.inputs {
            if required_inputs[input] {
                inputs.push(input);
                required_inputs[input] = false;
            }
        }
        components.push(ComputedComponentV1 {
            choices: choices.into(),
            choice_classes: choice_classes.into_boxed_slice(),
            visible_materials,
            material_inputs,
            peer_graph: None,
            point_equivalence: None,
            backdrop_order: None,
            mode,
            physical: physical_cone(
                selection,
                &targets,
                constraints,
                &constraint_indices,
                &mut physical,
            )
            .map_err(map_binding_compile_error)?,
            targets: targets.into_boxed_slice(),
            constraints: constraint_indices.into_boxed_slice(),
            inputs: inputs.into_boxed_slice(),
        });
    }
    let constant_check = u64::from(!fixed.is_empty() || components.is_empty());
    // Reference point/capacity jobs share one budget. A legacy contextual task
    // may run one local prefix search and at most n-1
    // residual searches. Its original budget still covers the full fallback
    // and whole checks. Singleton tasks need no conditional search.
    let search_units = components
        .iter()
        .try_fold(0_u64, |total, component| {
            let contextual = component
                .targets
                .iter()
                .any(|&target| selection.targets[target].declaration.intent.is_some());
            let reference = component
                .targets
                .iter()
                .any(|&target| selection.targets[target].declaration.reference_appearance());
            let units = if component.mode != ProgramSelectionModeV1::JointPointV1
                && !reference
                && contextual
                && component.targets.len() > 1
            {
                component.targets.len().checked_add(1)?
            } else {
                1
            };
            total.checked_add(u64::try_from(units).ok()?)
        })
        .ok_or(ProgramCompileError::ResourceExhausted)?;
    selection.total_budget = selection
        .budget
        .checked_mul(search_units)
        .and_then(|budget| budget.checked_add(constant_check))
        .ok_or(ProgramCompileError::ResourceExhausted)?;
    for component in &mut components {
        if component.targets.is_empty() {
            continue;
        }
        if matches!(
            component.mode,
            ProgramSelectionModeV1::JointPointV1 | ProgramSelectionModeV1::JointReferencePeersV1
        ) {
            component.point_equivalence = point_equivalence::compile(
                selection,
                component,
                program,
                constraints,
                &factors,
                index,
            )?;
        }
        if component.mode == ProgramSelectionModeV1::JointPointV1 {
            component.backdrop_order = point_backdrop_order(selection, component)?;
        }
    }
    let mut component_of = buffer(selection.targets.len(), usize::MAX)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for (component_index, component) in components.iter().enumerate() {
        for &target in &component.targets {
            component_of[target] = component_index;
        }
    }
    let mut seen_components = false_slots(components.len())?;
    let mut related = Vec::new();
    related
        .try_reserve_exact(components.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    let choice_groups: std::collections::HashMap<_, _> = components
        .iter()
        .enumerate()
        .flat_map(|(index, group)| {
            group
                .choices
                .iter()
                .map(move |input| (input.id.value(), index))
        })
        .collect();
    let choice_ports: Vec<_> = program
        .opacities
        .iter()
        .filter(|input| matches!(input.source, OpacitySourceV1::Selected(_)))
        .map(|input| input.id)
        .collect();
    for (factor, choices) in report_only_factors.iter_mut().zip(report_choices) {
        related.clear();
        for choice in choices {
            let component = choice_groups[&choice_ports[choice].value()];
            if !seen_components[component] {
                seen_components[component] = true;
                related.push(component);
            }
        }
        for &target in &factor.targets {
            let component = *component_of
                .get(target)
                .ok_or(ProgramCompileError::InternalInvariant)?;
            if component != usize::MAX && !seen_components[component] {
                seen_components[component] = true;
                related.push(component);
            }
        }
        let additional = related
            .iter()
            .try_fold(0_usize, |total, &component| {
                total.checked_add(components[component].inputs.len())
            })
            .ok_or(ProgramCompileError::ResourceExhausted)?;
        let mut inputs = Vec::new();
        inputs
            .try_reserve_exact(
                factor
                    .inputs
                    .len()
                    .checked_add(additional)
                    .ok_or(ProgramCompileError::ResourceExhausted)?,
            )
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        inputs.extend_from_slice(&factor.inputs);
        for &component in &related {
            inputs.extend_from_slice(&components[component].inputs);
            seen_components[component] = false;
        }
        inputs.sort_unstable();
        inputs.dedup();
        factor.inputs = inputs.into_boxed_slice();
    }
    if components
        .iter()
        .any(|component| component.visible_materials.is_some())
    {
        selection.material_layers = visible.material_roots.layers.into_boxed_slice();
    }
    selection.material_components = components
        .iter()
        .enumerate()
        .filter_map(|(index, group)| (!group.choices.is_empty()).then_some(index))
        .collect();
    selection.components = components.into_boxed_slice();
    selection.factors = factors.into_boxed_slice();
    selection.report_only_factors = report_only_factors.into_boxed_slice();
    selection.fixed_constraints = fixed.into_boxed_slice();
    let mut descriptions = Vec::new();
    descriptions
        .try_reserve_exact(selection.components.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for component in &selection.components {
        let mut targets = Vec::new();
        targets
            .try_reserve_exact(component.targets.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        targets.extend(
            component
                .targets
                .iter()
                .map(|&index| selection.targets[index].id.value()),
        );
        descriptions.push(ProgramSelectionComponentV1 {
            targets: targets.into_boxed_slice(),
            mode: component.mode,
        });
    }
    selection.selection_components = descriptions.into();
    if selection
        .components
        .iter()
        .any(|component| component.mode == ProgramSelectionModeV1::JointPointV1)
    {
        selection.execution_profile =
            contextual::point_search::execution_profile_identity(selection.budget);
    }
    if selection
        .components
        .iter()
        .any(|c| c.mode == ProgramSelectionModeV1::JointReferencePeersV1)
    {
        selection.execution_profile =
            contextual::reference_peer_profile_identity(selection.execution_profile);
    }
    if constant_sources {
        selection.execution_profile = contextual::profile_with_policy(
            selection.execution_profile,
            b"labcolors.composition.constant-source-components.v1\0",
        );
    }
    if selection
        .targets
        .iter()
        .any(|target| target.declaration.prefer_hue_chroma())
    {
        selection.execution_profile = contextual::profile_with_policy(
            selection.execution_profile,
            b"labcolors.role-preference.hue-and-chroma.v2.first-frame-refinement.v3.exact-source-boxes.v2\0",
        );
    }
    if selection
        .targets
        .iter()
        .any(|target| target.declaration.clean_radius.is_some())
    {
        selection.execution_profile = contextual::profile_with_policy(
            selection.execution_profile,
            &crate::clean_set::EXACT_NOMINAL_SRGB8_CLEAN_SET_RELEASE_SHA256_V2,
        );
    }
    if selection.components.iter().any(|component| {
        matches!(
            component.mode,
            ProgramSelectionModeV1::JointPointV1 | ProgramSelectionModeV1::JointReferencePeersV1
        ) && component
            .targets
            .iter()
            .any(|&local| selection.targets[local].shared_chromatic_family().is_some())
    }) {
        selection.execution_profile = contextual::profile_with_policy(
            selection.execution_profile,
            b"labcolors.shared-paint.encoded-response-span.v1\0",
        );
    }
    if constraints
        .iter()
        .any(contextual::reference_search::has_separation_start)
    {
        selection.execution_profile = contextual::profile_with_policy(
            selection.execution_profile,
            b"labcolors.visible-pair-separation.project-before-conditioned-start.v5\0",
        );
    }
    if constraints.iter().any(|constraint| {
        constraint.derived_from_reference
            && matches!(
                constraint.body,
                CompiledProgramConstraintBodyV1::VisibleUnary { .. }
            )
    }) {
        selection.execution_profile = contextual::profile_with_policy(
            selection.execution_profile,
            b"labcolors.reference-backdrop-separation.composed-local-repair.v1\0",
        );
    }
    if selection
        .components
        .iter()
        .any(|component| component.uses_reference_search(selection))
    {
        selection.execution_profile = contextual::profile_with_policy(
            selection.execution_profile,
            b"labcolors.reference.physical-start-without-incumbent.v2.projected-neighbors\0",
        );
    }
    if selection.has_material_choices() {
        selection.execution_profile = contextual::profile_with_policy(
            selection.execution_profile,
            if selection.components.iter().any(|g| g.choices.len() > 1) {
                b"labcolors.material.joint-physical-alpha.v3\0"
            } else {
                b"labcolors.material.ordered-physical-alpha.v2\0"
            },
        );
        if selection
            .components
            .iter()
            .any(|component| component.choices.len() == 1 && !component.targets.is_empty())
        {
            selection.execution_profile = contextual::profile_with_policy(
                selection.execution_profile,
                b"labcolors.material.fallback-rgb-bounds.v1\0",
            );
        }
        if selection.components.iter().any(|component| {
            component.mode == ProgramSelectionModeV1::JointPointV1
                && !component.choices.is_empty()
                && component
                    .targets
                    .iter()
                    .any(|&i| selection.targets[i].exact_visible_goal())
        }) {
            selection.execution_profile = contextual::profile_with_policy(
                selection.execution_profile,
                b"labcolors.material.exact-visible-rgb-bounds.v1\0",
            );
        }
    }
    Ok(())
}

pub(super) struct ConditionalComponentsV1 {
    pub(super) components: Vec<ComputedComponentV1>,
    pub(super) fixed_constraints: Vec<usize>,
}

/// Fixing a candidate prefix changes factor connectivity, not any law.
pub(super) fn conditioned<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
    prefix: usize,
    epoch: &ProgramEpochV1<E>,
) -> Result<ConditionalComponentsV1, ()> {
    let input_count = epoch.observation_group.schema.as_slice().len();
    let count = selection.targets.len();
    let mut active = buffer(count, false)?;
    for &target in &component.targets[prefix..] {
        active[target] = true;
    }
    let mut parents = buffer(count, 0)?;
    for (index, parent) in parents.iter_mut().enumerate() {
        *parent = index;
    }
    let mut members = Vec::new();
    members
        .try_reserve_exact(component.targets.len())
        .map_err(|_| ())?;
    for factor in &selection.factors {
        members.clear();
        members.extend(
            factor
                .targets
                .iter()
                .copied()
                .filter(|&target| active[target]),
        );
        join(&mut parents, &members);
    }
    let mut component_of = buffer(count, usize::MAX)?;
    let mut grouped_targets: Vec<Vec<usize>> = Vec::new();
    grouped_targets
        .try_reserve_exact(component.targets.len() - prefix)
        .map_err(|_| ())?;
    for &target in &component.targets[prefix..] {
        let representative = root(&mut parents, target);
        if component_of[representative] == usize::MAX {
            component_of[representative] = grouped_targets.len();
            grouped_targets.push(Vec::new());
        }
        let group = component_of[representative];
        component_of[target] = group;
        grouped_targets[group].try_reserve(1).map_err(|_| ())?;
        grouped_targets[group].push(target);
    }
    let mut grouped_constraints = buffer(grouped_targets.len(), Vec::new())?;
    let mut grouped_factors = buffer(grouped_targets.len(), Vec::new())?;
    let mut fixed_constraints = Vec::new();
    fixed_constraints
        .try_reserve_exact(component.constraints.len())
        .map_err(|_| ())?;
    for (index, factor) in selection.factors.iter().enumerate() {
        if factor
            .constraint()
            .is_some_and(|constraint| component.constraints.binary_search(&constraint).is_err())
        {
            continue;
        }
        if let Some(&target) = factor.targets.iter().find(|&&target| active[target]) {
            let group = component_of[target];
            grouped_factors[group].try_reserve(1).map_err(|_| ())?;
            grouped_factors[group].push(index);
            if let Some(constraint) = factor.constraint() {
                grouped_constraints[group].try_reserve(1).map_err(|_| ())?;
                grouped_constraints[group].push(constraint);
            }
        } else if let Some(constraint) = factor.constraint() {
            fixed_constraints.push(constraint);
        }
    }
    let mut seen_inputs = buffer(input_count, false)?;
    let mut physical = AppearanceConeCompilerV1::new(&epoch.graph).map_err(|_| ())?;
    let mut components = Vec::new();
    components
        .try_reserve_exact(grouped_targets.len())
        .map_err(|_| ())?;
    for ((targets, constraints), factors) in grouped_targets
        .into_iter()
        .zip(grouped_constraints)
        .zip(grouped_factors)
    {
        let mut inputs = Vec::new();
        let capacity = factors.iter().fold(0_usize, |total, &index| {
            total
                .saturating_add(selection.factors[index].inputs.len())
                .min(input_count)
        });
        inputs.try_reserve_exact(capacity).map_err(|_| ())?;
        // Target contexts precede conditions, retaining authored local order.
        for &index in factors
            .iter()
            .filter(|&&index| selection.factors[index].constraint().is_none())
            .chain(
                factors
                    .iter()
                    .filter(|&&index| selection.factors[index].constraint().is_some()),
            )
        {
            for &input in &selection.factors[index].inputs {
                if !seen_inputs[input] {
                    seen_inputs[input] = true;
                    inputs.push(input);
                }
            }
        }
        for &input in &inputs {
            seen_inputs[input] = false;
        }
        components.push(ComputedComponentV1 {
            choice_classes: Box::default(),
            choices: Arc::from([]),
            visible_materials: component.visible_materials.clone(),
            material_inputs: component.material_inputs.clone(),
            peer_graph: None,
            point_equivalence: None,
            backdrop_order: None,
            mode: component.mode,
            physical: physical_cone(
                selection,
                &targets,
                &epoch.constraints,
                &constraints,
                &mut physical,
            )
            .map_err(|_| ())?,
            targets: targets.into_boxed_slice(),
            constraints: constraints.into_boxed_slice(),
            inputs: inputs.into_boxed_slice(),
        });
    }
    Ok(ConditionalComponentsV1 {
        components,
        fixed_constraints,
    })
}

/// The first objective may be solved locally only when its physical context
/// does not depend on the remaining variables. Hard factors follow the same
/// dependency boundary, irrespective of which occurrence declared them.
pub(super) fn leading<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
    epoch: &ProgramEpochV1<E>,
) -> Result<Option<ComputedComponentV1>, ()> {
    let input_count = epoch.observation_group.schema.as_slice().len();
    let &first = component.targets.first().ok_or(())?;
    let objective = &selection.factors[selection.objective_factor(first).ok_or(())?];
    if objective.targets.iter().any(|&target| target != first) {
        return Ok(None);
    }
    let mut inputs = Vec::new();
    inputs.try_reserve_exact(input_count).map_err(|_| ())?;
    let mut seen = buffer(input_count, false)?;
    let mut collect_inputs = |factor: &ComputedFactorV1| {
        for &input in &factor.inputs {
            if !seen[input] {
                seen[input] = true;
                inputs.push(input);
            }
        }
    };
    collect_inputs(objective);
    let mut constraints = Vec::new();
    constraints
        .try_reserve_exact(component.constraints.len())
        .map_err(|_| ())?;
    for factor in &selection.factors {
        if factor.targets.as_ref() != [first] {
            continue;
        }
        if let Some(constraint) = factor.constraint() {
            if component.constraints.binary_search(&constraint).is_ok() {
                constraints.push(constraint);
                collect_inputs(factor);
            }
        }
    }
    Ok(Some(ComputedComponentV1 {
        choice_classes: Box::default(),
        choices: Arc::from([]),
        visible_materials: component.visible_materials.clone(),
        material_inputs: component.material_inputs.clone(),
        peer_graph: None,
        point_equivalence: None,
        backdrop_order: None,
        mode: component.mode,
        physical: physical_cone(
            selection,
            &[first],
            &epoch.constraints,
            &constraints,
            &mut AppearanceConeCompilerV1::new(&epoch.graph).map_err(|_| ())?,
        )
        .map_err(|_| ())?,
        targets: buffer(1, first)?.into_boxed_slice(),
        constraints: constraints.into_boxed_slice(),
        inputs: inputs.into_boxed_slice(),
    }))
}

pub(super) fn merge_evidence(
    left: &mut SearchEvidenceV1,
    right: SearchEvidenceV1,
) -> Result<(), ()> {
    for (left, right) in [
        (&mut left.visited, right.visited),
        (&mut left.regions, right.regions),
        (&mut left.points, right.points),
        (&mut left.endpoint_evaluations, right.endpoint_evaluations),
        (&mut left.examined, right.examined),
        (&mut left.open_regions, right.open_regions),
    ] {
        *left = left.checked_add(right).ok_or(())?;
    }
    left.completion = match (left.completion, right.completion) {
        (CompletionV1::BudgetExhausted, _) | (_, CompletionV1::BudgetExhausted) => {
            CompletionV1::BudgetExhausted
        }
        (CompletionV1::AmbiguousPreference, _) | (_, CompletionV1::AmbiguousPreference) => {
            CompletionV1::AmbiguousPreference
        }
        (CompletionV1::AuthoredExact, CompletionV1::AuthoredExact) => CompletionV1::AuthoredExact,
        _ => CompletionV1::Complete,
    };
    left.numerical_order_unresolved |= right.numerical_order_unresolved;
    Ok(())
}

#[derive(Clone, PartialEq, Eq)]
struct ComponentSupportV1 {
    colors: Arc<[ColorSignal]>,
    materials: Arc<[AdmittedOpacityV1]>,
    coordinate: Arc<[(usize, crate::observation::ProgramByteOpacityV1)]>,
}

pub(super) struct VerifiedComponentV1 {
    pub(super) ranks: Option<Arc<[usize]>>,
    support: ComponentSupportV1,
    search: SearchEvidenceV1,
    reports: std::ops::Range<usize>,
}

// Historical selection evidence is only a seed for the mandatory final
// physical recheck. The exact local input vector, not a revision or a digest,
// decides whether a component's solved tuple still describes this problem.
const COMPONENT_REUSE_HISTORY_CAPACITY: usize = 16;

pub(in crate::program_session) struct ComponentReuseHistoryV1 {
    committed: VecDeque<ComponentReuseEntryV1>,
    pending: VecDeque<ComponentReuseEntryV1>,
    retired: Vec<ComponentReuseEntryV1>,
}

pub(super) struct ComponentReuseEntryV1 {
    ranks: Option<Arc<[usize]>>,
    component: usize,
    support: ComponentSupportV1,
    values: Vec<Srgb8>,
    search: SearchEvidenceV1,
    reports: Option<Arc<[ProgramReferenceSelectionV1]>>,
}

#[cfg(test)]
std::thread_local! {
    static COMPONENT_SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static COMPONENT_HITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl ComponentReuseHistoryV1 {
    pub(in crate::program_session) fn new() -> Result<Self, ()> {
        let mut committed = VecDeque::new();
        committed
            .try_reserve_exact(COMPONENT_REUSE_HISTORY_CAPACITY)
            .map_err(|_| ())?;
        let mut pending = VecDeque::new();
        pending
            .try_reserve_exact(COMPONENT_REUSE_HISTORY_CAPACITY)
            .map_err(|_| ())?;
        let mut retired = Vec::new();
        retired
            .try_reserve_exact(COMPONENT_REUSE_HISTORY_CAPACITY)
            .map_err(|_| ())?;
        Ok(Self {
            committed,
            pending,
            retired,
        })
    }

    pub(in crate::program_session) fn begin_update(&mut self) {
        self.pending.clear();
        self.retired.clear();
    }

    pub(in crate::program_session) fn commit_update(&mut self) {
        // One update can retire at most one committed entry per pending entry.
        // The next pre-install begin_update owns their deallocation.
        debug_assert!(self.retired.is_empty());
        while let Some(entry) = self.pending.pop_front() {
            if let Some(index) = self.committed.iter().position(|committed| {
                committed.component == entry.component && committed.support == entry.support
            }) {
                if let Some(retired) = self.committed.remove(index) {
                    self.retire(retired);
                }
            }
            if self.committed.len() == COMPONENT_REUSE_HISTORY_CAPACITY {
                if let Some(retired) = self.committed.pop_front() {
                    self.retire(retired);
                }
            }
            self.committed.push_back(entry);
        }
    }

    fn retire(&mut self, entry: ComponentReuseEntryV1) {
        debug_assert!(self.retired.len() < self.retired.capacity());
        self.retired.push(entry);
    }

    pub(in crate::program_session) fn abort_update(&mut self) {
        self.pending.clear();
    }

    fn lookup(
        &mut self,
        component: usize,
        support: &ComponentSupportV1,
    ) -> Option<&ComponentReuseEntryV1> {
        let index = self
            .committed
            .iter()
            .position(|entry| entry.component == component && &entry.support == support)?;
        let entry = self.committed.remove(index)?;
        self.committed.push_back(entry);
        self.committed.back()
    }

    fn record(
        &mut self,
        component: usize,
        support: ComponentSupportV1,
        values: &[Srgb8],
        ranks: Option<Arc<[usize]>>,
        search: SearchEvidenceV1,
        reports: Option<Arc<[ProgramReferenceSelectionV1]>>,
    ) {
        let mut stored = Vec::new();
        if stored.try_reserve_exact(values.len()).is_err() {
            return;
        }
        stored.extend_from_slice(values);
        if self.pending.len() == COMPONENT_REUSE_HISTORY_CAPACITY {
            self.pending.pop_front();
        }
        self.pending.push_back(ComponentReuseEntryV1 {
            ranks,
            component,
            support,
            values: stored,
            search,
            reports,
        });
    }
}

impl VerifiedComponentV1 {
    pub(super) fn proves_optimum(&self, mode: ProgramSelectionModeV1) -> bool {
        match self.search.completion {
            CompletionV1::AuthoredExact => true,
            CompletionV1::Complete => !mode.symmetric() && !self.search.numerical_order_unresolved,
            CompletionV1::BudgetExhausted | CompletionV1::AmbiguousPreference => false,
        }
    }
}

/// With other paints held fixed, vary one source channel across its declared
/// byte domain. If the repeat spans more visible codes for every possible
/// backdrop than the primary can span for any backdrop, it exposes variation
/// in this pigment that the primary can hide. A backdrop including the same
/// pigment is monotone in it and can only increase the repeat's endpoint span.
fn reveals_pigment(
    domain: AssignmentDomainV1,
    independent_primary: Option<AdmittedOpacityV1>,
    repeat: AdmittedOpacityV1,
) -> bool {
    use crate::composition::source_over_channel_srgb8;
    if repeat == AdmittedOpacityV1::OPAQUE {
        return true;
    }
    let Some(primary) = independent_primary else {
        return false;
    };
    if repeat.value() <= primary.value() {
        return false;
    }
    let (lo, hi) = domain.bounds();
    for axis in 0..3 {
        if lo[axis] == hi[axis] || (0..axis).any(|i| lo[i] == lo[axis] && hi[i] == hi[axis]) {
            continue;
        }
        let span = |alpha: AdmittedOpacityV1, bg| {
            source_over_channel_srgb8(hi[axis], alpha.value(), bg)
                - source_over_channel_srgb8(lo[axis], alpha.value(), bg)
        };
        let mut primary_max = 0;
        let mut repeat_min = u8::MAX;
        for bg in 0..=u8::MAX {
            primary_max = primary_max.max(span(primary, bg));
            repeat_min = repeat_min.min(span(repeat, bg));
            if repeat_min <= primary_max {
                break;
            }
        }
        if repeat_min > primary_max {
            return true;
        }
    }
    false
}

#[derive(Default)]
struct ObservedPaintStateV1 {
    exposed: Vec<bool>,
    opacities: Vec<AdmittedOpacityV1>,
}

fn paint_exposed<E: ProgramConstraintEvaluatorSetV1>(
    target: &CompiledComputedTargetV1,
    paints: &PreparedAppearancePaints<'_, '_, '_>,
) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    for comparison in target.shared_paint.observed() {
        let read = |opacity: ExposureOpacityV1| {
            opacity
                .read(paints)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)
        };
        let primary = comparison.independent_primary.map(read).transpose()?;
        if reveals_pigment(
            target.declaration.source_domain(),
            primary,
            read(comparison.repeat)?,
        ) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn bind_ranks<E: ProgramConstraintEvaluatorSetV1>(
    ranks: &[usize],
    component: &ComputedComponentV1,
    selection: &ComputedSelectionV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    exposed: &mut [bool],
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    if ranks.is_empty() {
        return Ok(());
    }
    component
        .bind_choice(runtime.bindings, ranks)
        .map_err(map_program_execution_binding_error)?;
    if component
        .targets
        .iter()
        .any(|&i| !selection.targets[i].shared_paint.observed().is_empty())
    {
        let paints = prepare_candidate_paints(
            &epoch.graph,
            Some(&component.physical),
            runtime.bindings,
            epoch.observation_group.schema.as_slice(),
            runtime.workspace,
        )
        .map_err(map_program_execution_binding_error)?;
        for &i in &component.targets {
            exposed[i] = paint_exposed::<E>(&selection.targets[i], &paints)?;
        }
    }
    Ok(())
}

fn observed_paints<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
) -> Result<ObservedPaintStateV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    let has_exposure = selection
        .targets
        .iter()
        .any(|target| !target.shared_paint.observed().is_empty());
    if !has_exposure && selection.material_layers.is_empty() {
        return Ok(ObservedPaintStateV1::default());
    }
    // Each material's opacity is independent of the chosen RGB and surface
    // cases. Evaluate the physical paint graph once for the whole observation.
    let paints = prepare_candidate_paints(
        &epoch.graph,
        None,
        runtime.bindings,
        epoch.observation_group.schema.as_slice(),
        runtime.workspace,
    )
    .map_err(map_program_execution_binding_error)?;
    let mut opacities = Vec::new();
    opacities
        .try_reserve_exact(selection.material_layers.len())
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    for layer in &selection.material_layers {
        opacities.push(
            paints
                .paint_opacity(layer.paint)
                .ok_or(ProgramSessionEvaluationError::InternalInvariant)?,
        );
    }
    let count = if has_exposure {
        selection.targets.len()
    } else {
        0
    };
    let mut exposed =
        buffer(count, false).map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    for (active, target) in exposed.iter_mut().zip(&selection.targets) {
        *active = paint_exposed::<E>(target, &paints)?;
    }
    Ok(ObservedPaintStateV1 { exposed, opacities })
}

mod opacity_product;
use opacity_product::search_product;

#[allow(clippy::too_many_arguments)]
fn search_colors<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    component: &ComputedComponentV1,
    mut local_observation: contextual::LocalObservationV1<'_, '_>,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    arena: &mut ProgramEvaluationArenaV1<E>,
    point_scratch: &mut ReferenceCompletionScratchV1<E>,
    observation: &RevisionBoundObservationV1,
    ranks: &[usize],
    budget: u64,
) -> Result<SearchResultV1, ProgramSessionEvaluationError<ProgramEvaluatorError<E>>> {
    local_observation.work_limit = budget;
    if component.targets.is_empty() {
        if budget == 0 {
            return Ok(SearchResultV1 {
                values: None,
                reference_selections: None,
                evidence: SearchEvidenceV1 {
                    completion: CompletionV1::BudgetExhausted,
                    visited: 0,
                    examined: 0,
                    points: 0,
                    regions: 0,
                    open_regions: 0,
                    endpoint_evaluations: 0,
                    numerical_order_unresolved: false,
                },
            });
        }
        let failed = scan_program_candidate_scoped(
            runtime,
            epoch,
            scenarios,
            0,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1::none(),
            ProgramCandidateScanV1::Constraints {
                indices: &component.constraints,
                physical: Some(&component.physical),
            },
        )?;
        return Ok(SearchResultV1 {
            values: (!failed).then(Vec::new),
            reference_selections: None,
            evidence: SearchEvidenceV1 {
                completion: if failed {
                    CompletionV1::Complete
                } else {
                    CompletionV1::AuthoredExact
                },
                visited: 1,
                examined: 1,
                points: 1,
                regions: 0,
                open_regions: 0,
                endpoint_evaluations: 0,
                numerical_order_unresolved: false,
            },
        });
    }
    if fit::applies(selection, component) {
        return fit::select(
            selection,
            component,
            local_observation,
            runtime,
            epoch,
            scenarios,
            budget,
        );
    }
    let result = if matches!(
        component.mode,
        ProgramSelectionModeV1::JointPointV1 | ProgramSelectionModeV1::JointReferencePeersV1
    ) {
        let mut prepared =
            contextual::reference_completion::prepare_selection(epoch, observation, point_scratch)
                .map_err(|error| {
                    match error {
                contextual::reference_completion::ReferenceCompletionErrorV1::ResourceExhausted => {
                    ProgramSessionEvaluationError::ResourceExhausted
                }
                _ => ProgramSessionEvaluationError::InternalInvariant,
            }
                })?;
        prepared
            .bind_choice(component, ranks)
            .map_err(|_| ProgramSessionEvaluationError::InternalInvariant)?;
        if component.uses_reference_search(selection) {
            contextual::reference_search::select_component(
                selection,
                local_observation,
                runtime,
                epoch,
                arena,
                Some(&mut prepared),
            )?
        } else {
            contextual::point_search::select_component(
                selection,
                local_observation,
                runtime,
                epoch,
                arena,
                &mut prepared,
            )?
        }
    } else if component
        .targets
        .iter()
        .any(|&index| selection.targets[index].declaration.intent.is_some())
    {
        contextual::select_component(selection, local_observation, runtime, epoch, arena)?
    } else {
        select_component(
            selection,
            component,
            runtime,
            epoch,
            scenarios,
            budget,
            local_observation.retained,
        )?
    };
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn select<E: ProgramConstraintEvaluatorSetV1>(
    selection: &ComputedSelectionV1,
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<E>,
    scenarios: NonEmptyScenarioSetV1<'_>,
    arena: &mut ProgramEvaluationArenaV1<E>,
    previous: Option<&ComputedVerifiedV1<E>>,
    reuse_history: &mut ComponentReuseHistoryV1,
    point_scratch: &mut ReferenceCompletionScratchV1<E>,
    observation: &RevisionBoundObservationV1,
) -> Result<
    (SearchResultV1, Vec<VerifiedComponentV1>),
    ProgramSessionEvaluationError<ProgramEvaluatorError<E>>,
> {
    let mut reference_selections = Vec::new();
    let mut components = Vec::new();
    components
        .try_reserve_exact(selection.components.len())
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    let mut evidence = SearchEvidenceV1 {
        completion: CompletionV1::AuthoredExact,
        numerical_order_unresolved: false,
        visited: 0,
        regions: 0,
        points: 0,
        endpoint_evaluations: 0,
        examined: 0,
        open_regions: 0,
    };
    let mut values = buffer(selection.targets.len(), Srgb8::new([0; 3]))
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    for (value, target) in values.iter_mut().zip(selection.targets.iter()) {
        *value = target.declaration.anchor;
    }
    apply::<E>(selection, runtime, &values)?;
    if !selection.fixed_constraints.is_empty() || selection.components.is_empty() {
        // No adjustable source can repair these conditions. Check once before
        // search instead of spending each component's budget on the same refusal.
        let scope = match previous
            .and_then(|accepted| observation.added_pixel_cases_since(&accepted.observation))
        {
            Some(cases) => ProgramCandidateScanV1::Cases {
                indices: Some(&selection.fixed_constraints),
                physical: None,
                cases,
            },
            None => ProgramCandidateScanV1::Constraints {
                indices: &selection.fixed_constraints,
                physical: None,
            },
        };
        let failed = scan_program_candidate_scoped(
            runtime,
            epoch,
            scenarios,
            0,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1::none(),
            scope,
        )?;
        evidence.visited = 1;
        evidence.points = 1;
        evidence.examined = 1;
        if failed {
            evidence.completion = CompletionV1::Complete;
            return Ok((
                SearchResultV1 {
                    reference_selections: None,
                    evidence,
                    values: None,
                },
                components,
            ));
        }
    }
    let mut paints = observed_paints(selection, runtime, epoch)?;
    let mut projection = MaterialProjectionV1::new(selection.material_layers.len())
        .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
    let observed = observation
        .materials()
        .map(AsRef::as_ref)
        .unwrap_or_default();
    // On a changed field, earlier paints are a proposal. Only the same
    // epoch supplies target indices, and the accepted material ranks
    // identify the physical tuple to try at this priority.
    let retained = previous.filter(|_| {
        runtime.goal == ProgramResolutionGoalV1::FirstFrame
            && observation.declared_field().is_some()
    });
    let mut stopped = None;
    for (index, component) in selection.components.iter().enumerate() {
        let mut coordinate = Vec::new();
        if let Some(ports) = observation.materials().and_then(|m| m.byte_ports()) {
            coordinate
                .try_reserve(component.material_inputs.len())
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            for &input in component.material_inputs.iter() {
                if let Ok(index) =
                    ports.binary_search_by_key(&epoch.material_ports[input], |entry| entry.0)
                {
                    coordinate.push((input, ports[index].1));
                }
            }
        }
        let mut local_observation = contextual::LocalObservationV1::prepare_for_materials::<E>(
            component,
            scenarios,
            !coordinate.is_empty(),
        )?;
        let colors = local_observation.support::<E>()?;
        let materials = projection
            .for_component(
                index,
                component,
                observed,
                &selection.material_layers,
                &paints.opacities,
                !coordinate.is_empty()
                    || matches!(
                        observation.materials(),
                        Some(crate::observation::ObservedOpacitiesV1::Pixels { .. })
                    ),
            )
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let reusable = previous.filter(|previous| {
            let support = &previous.components[index].support;
            support.colors.as_ref() == colors
                && support.materials.as_ref() == materials
                && support.coordinate.as_ref() == coordinate
        });
        let support = if let Some(previous) = reusable {
            previous.components[index].support.clone()
        } else {
            ComponentSupportV1 {
                colors: colors.into(),
                materials: materials.into(),
                coordinate: coordinate.into(),
            }
        };
        let retained_for = |ranks: &[usize]| {
            retained
                .filter(|p| p.components[index].ranks.as_deref().unwrap_or_default() == ranks)
                .map(|p| p.values.as_ref())
        };
        let mut searched = false;
        let mut chosen_ranks = None;
        let selected = if let Some(previous) = reusable {
            let cached = &previous.components[index];
            chosen_ranks = cached.ranks.clone();
            bind_ranks(
                chosen_ranks.as_deref().unwrap_or_default(),
                component,
                selection,
                runtime,
                epoch,
                &mut paints.exposed,
            )?;
            local_observation.shared_paints = &paints.exposed;
            let mut local = Vec::new();
            local
                .try_reserve_exact(component.targets.len())
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            local.extend(
                component
                    .targets
                    .iter()
                    .map(|&target| previous.values[target]),
            );
            let reference_selections = if cached.reports.is_empty() {
                None
            } else {
                let reports = previous
                    .reference_selections
                    .as_ref()
                    .and_then(|reports| reports.get(cached.reports.clone()))
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                Some(contextual::refresh_reports(
                    selection,
                    local_observation,
                    runtime,
                    epoch,
                    &local,
                    reports,
                )?)
            };
            SearchResultV1 {
                values: Some(local),
                evidence: cached.search,
                reference_selections,
            }
        } else if let Some(cached) = reuse_history.lookup(index, &support).or_else(|| {
            (runtime.goal == ProgramResolutionGoalV1::Quality)
                .then(|| selection.prior_components.get(&index))
                .flatten()
                .filter(|entry| entry.support == support)
        }) {
            #[cfg(test)]
            COMPONENT_HITS.with(|hits| hits.set(hits.get() + 1));
            chosen_ranks = cached.ranks.clone();
            bind_ranks(
                chosen_ranks.as_deref().unwrap_or_default(),
                component,
                selection,
                runtime,
                epoch,
                &mut paints.exposed,
            )?;
            local_observation.shared_paints = &paints.exposed;
            let mut local = Vec::new();
            local
                .try_reserve_exact(cached.values.len())
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            local.extend_from_slice(&cached.values);
            let reference_selections = if let Some(reports) = cached.reports.as_deref() {
                Some(contextual::refresh_reports(
                    selection,
                    local_observation,
                    runtime,
                    epoch,
                    &local,
                    reports,
                )?)
            } else {
                None
            };
            SearchResultV1 {
                values: Some(local),
                evidence: cached.search,
                reference_selections,
            }
        } else {
            searched = true;
            let (rejected, visits, endpoints) =
                opacity_product::reject_fallbacks(selection, component, runtime, epoch, scenarios)?;
            let choices = if rejected {
                &[][..]
            } else {
                &component.choices[..]
            };
            let mut proposal_work = selection.budget.min(EXECUTION_NODE_LIMIT_V1);
            let mut available = opacity_product::allowance(choices, &[], proposal_work);
            proposal_work -= available;
            local_observation.proposal_work = Some(&mut available);
            local_observation.shared_paints = &paints.exposed;
            local_observation.retained = retained_for(&[]);
            #[cfg(test)]
            COMPONENT_SEARCHES.with(|calls| calls.set(calls.get() + 1));
            let mut result = search_colors(
                selection,
                component,
                local_observation,
                runtime,
                epoch,
                scenarios,
                arena,
                point_scratch,
                observation,
                &[],
                opacity_product::allowance(choices, &[], selection.budget - visits),
            )?;
            result.evidence.visited += visits;
            result.evidence.regions += visits;
            result.evidence.endpoint_evaluations += endpoints;
            if result.values.is_none() && !choices.is_empty() {
                chosen_ranks = search_product(
                    &component.choices,
                    &component.choice_classes,
                    selection.budget,
                    runtime.goal,
                    retained.and_then(|prior| prior.components[index].ranks.as_deref()),
                    &mut result,
                    |ranks, remaining| {
                        bind_ranks(
                            ranks,
                            component,
                            selection,
                            runtime,
                            epoch,
                            &mut paints.exposed,
                        )?;
                        let mut local = contextual::LocalObservationV1::prepare::<E>(
                            component,
                            scenarios,
                            &epoch.material_ports,
                        )?;
                        proposal_work += available;
                        available =
                            opacity_product::allowance(&component.choices, ranks, proposal_work);
                        proposal_work -= available;
                        local.proposal_work = Some(&mut available);
                        local.shared_paints = &paints.exposed;
                        local.retained = retained_for(ranks);
                        search_colors(
                            selection,
                            component,
                            local,
                            runtime,
                            epoch,
                            scenarios,
                            arena,
                            point_scratch,
                            observation,
                            ranks,
                            opacity_product::allowance(choices, ranks, remaining),
                        )
                    },
                )?;
                if let Some(ranks) = &chosen_ranks {
                    component
                        .bind_choice(runtime.bindings, ranks)
                        .map_err(map_program_execution_binding_error)?;
                }
            }
            result
        };
        merge_evidence(&mut evidence, selected.evidence)
            .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
        let Some(local) = selected.values else {
            // An independent component can still prove this whole observation
            // impossible. A work limit prevents claiming global ambiguity.
            if selected.evidence.completion != CompletionV1::Complete {
                if stopped.is_none()
                    || selected.evidence.completion == CompletionV1::BudgetExhausted
                {
                    stopped = Some(selected.evidence.completion);
                }
                continue;
            }
            // One impossible factor makes the full product impossible.
            evidence.completion = CompletionV1::Complete;
            evidence.open_regions = 0;
            return Ok((
                SearchResultV1 {
                    reference_selections: None,
                    evidence,
                    values: None,
                },
                components,
            ));
        };
        if local.len() != component.targets.len() {
            return Err(ProgramSessionEvaluationError::InternalInvariant);
        }
        // Unchanged components already live in the current frame. Recording
        // them again would evict searches for surfaces that actually changed.
        if searched && runtime.goal == ProgramResolutionGoalV1::Quality {
            reuse_history.record(
                index,
                support.clone(),
                &local,
                chosen_ranks.clone(),
                selected.evidence,
                selected.reference_selections.clone(),
            );
        }
        for (&index, value) in component.targets.iter().zip(local) {
            values[index] = value;
        }
        let report_start = reference_selections.len();
        if let Some(reports) = selected.reference_selections {
            reference_selections
                .try_reserve(reports.len())
                .map_err(|_| ProgramSessionEvaluationError::ResourceExhausted)?;
            reference_selections.extend(reports.iter().cloned());
        }
        components.push(VerifiedComponentV1 {
            ranks: chosen_ranks,
            support,
            search: selected.evidence,
            reports: report_start..reference_selections.len(),
        });
    }
    if let Some(completion) = stopped {
        evidence.completion = completion;
        return Ok((
            SearchResultV1 {
                reference_selections: None,
                evidence,
                values: None,
            },
            components,
        ));
    }
    Ok((
        SearchResultV1 {
            reference_selections: (!reference_selections.is_empty())
                .then(|| reference_selections.into()),
            evidence,
            values: Some(values),
        },
        components,
    ))
}

#[cfg(test)]
mod reuse_history_tests {
    use super::*;
    use crate::program_wire::*;

    #[test]
    fn unchanged_surfaces_preserve_search_history_for_the_one_that_changes()
    -> Result<(), ProgramRuntimeErrorV1> {
        let count = 32;
        let mut graph = AuthoredColorGraph::default();
        graph.roles.push(AuthoredColorRole {
            name: "ink".into(),
            anchor: Srgb8::new([42, 49, 59]),
            fixed: false,
            neutral: false,
        });
        let mut outputs = Vec::new();
        for i in 0..count {
            let backdrop = graph.nodes.len();
            graph.nodes.push(AuthoredColorNode::Input {
                name: format!("panel{i}"),
                reference: None,
            });
            outputs.push(graph.nodes.len());
            graph.nodes.push(AuthoredColorNode::Use {
                role: 0,
                backdrop,
                opacity: 1.0,
                contrast: Some(crate::wcag22::Wcag22CriterionV1::Sc143TextDefault),
                tone: None,
            });
        }
        let graph = graph.encode(&outputs, false)?;
        let fresh_session = || compile_color_program(&graph.bytes)?.instantiate(1);
        let mut session = fresh_session()?;
        let observe = |session: &mut ProgramSessionV1, revision, dark| {
            let mut surfaces = [248, 246, 240].repeat(count);
            if dark {
                surfaces[..3].copy_from_slice(&[31, 38, 48]);
            }
            let observation = ProgramObservationV1::from_rgb8(&[1], &surfaces, count)
                .expect("one color per panel");
            session.update_observed_view(revision, observation)
        };
        let light = observe(&mut session, 1, false)?;
        let dark = observe(&mut session, 2, true)?;
        assert_eq!(dark.state(), ProgramSnapshotStateV1::Ready);
        assert_ne!(dark.outputs()[0], light.outputs()[0]);
        assert_eq!(dark.outputs()[1..], light.outputs()[1..]);
        assert_eq!(observe(&mut session, 3, false)?.outputs(), light.outputs());
        let fresh = observe(&mut fresh_session()?, 4, true)?;
        COMPONENT_SEARCHES.set(0);
        let restored = observe(&mut session, 4, true)?;
        assert_eq!(restored.outputs(), fresh.outputs());
        assert_eq!(restored.assessment_report(), fresh.assessment_report());
        assert_eq!(restored.optimality(), fresh.optimality());
        assert_eq!(
            COMPONENT_SEARCHES.get(),
            0,
            "the dark panel was already solved"
        );
        Ok(())
    }

    fn entry(component: usize, value: u8) -> ComponentReuseEntryV1 {
        entry_with_support(component, value, value)
    }

    fn entry_with_support(component: usize, support_value: u8, value: u8) -> ComponentReuseEntryV1 {
        let support = Srgb8::new([support_value; 3]);
        let color = Srgb8::new([value; 3]);
        ComponentReuseEntryV1 {
            ranks: None,
            component,
            support: ComponentSupportV1 {
                colors: Arc::from(vec![ColorSignal::from_srgb8(support)]),
                materials: Arc::default(),
                coordinate: Arc::default(),
            },
            values: vec![color],
            search: SearchEvidenceV1 {
                completion: CompletionV1::Complete,
                numerical_order_unresolved: false,
                visited: 0,
                regions: 0,
                points: 0,
                endpoint_evaluations: 0,
                examined: 0,
                open_regions: 0,
            },
            reports: None,
        }
    }

    #[test]
    fn commit_retires_displaced_entries_until_the_next_pre_install() {
        let mut history = ComponentReuseHistoryV1::new().expect("history allocation");
        history.begin_update();
        for component in 0..COMPONENT_REUSE_HISTORY_CAPACITY {
            history.pending.push_back(entry(component, component as u8));
        }
        history.commit_update();
        assert_eq!(history.committed.len(), COMPONENT_REUSE_HISTORY_CAPACITY);
        assert!(history.retired.is_empty());
        assert!(history.retired.capacity() >= COMPONENT_REUSE_HISTORY_CAPACITY);

        // A full queue evicts its oldest entry without dropping it during commit.
        history.begin_update();
        history
            .pending
            .push_back(entry(COMPONENT_REUSE_HISTORY_CAPACITY, 99));
        history.commit_update();
        assert_eq!(history.committed.len(), COMPONENT_REUSE_HISTORY_CAPACITY);
        assert_eq!(history.retired.len(), 1);
        assert_eq!(history.retired[0].component, 0);
        assert!(history.committed.iter().all(|entry| entry.component != 0));

        // Deduplication replaces the exact support and retires exactly that entry.
        history.begin_update();
        assert!(history.retired.is_empty());
        history.pending.push_back(entry_with_support(5, 5, 7));
        history.commit_update();
        assert_eq!(history.committed.len(), COMPONENT_REUSE_HISTORY_CAPACITY);
        assert_eq!(history.retired.len(), 1);
        assert_eq!(history.retired[0].component, 5);
        assert_eq!(history.retired[0].values[0].bytes(), [5; 3]);
        assert_eq!(history.committed.back().unwrap().values[0].bytes(), [7; 3]);

        history.begin_update();
        assert!(history.retired.is_empty());
    }
}
