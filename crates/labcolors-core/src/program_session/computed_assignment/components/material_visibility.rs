//! Material reads of a visible result follow its unique backdrop chain.
//! Static layers have already been folded by the visibility compiler.

use super::*;

pub(in crate::program_session::computed_assignment) struct MaterialLayerV1 {
    pub(super) paint: CompiledPaintSlotV1,
    backdrop: Option<usize>,
}

pub(in crate::program_session::computed_assignment) struct VisibleMaterialsV1 {
    roots: Box<[usize]>,
    direct: Box<[usize]>,
}

pub(super) struct MaterialRootsV1 {
    pub(super) layers: Vec<MaterialLayerV1>,
    ordinals: Vec<Option<usize>>,
    marked: Vec<bool>,
    roots: Vec<usize>,
}

impl MaterialRootsV1 {
    pub(super) fn compile(
        graph: &CompiledAppearanceGraph,
        layers: &[LayerDependencies],
        occurrences: &[Occurrence],
    ) -> Result<Self, ProgramCompileError> {
        let count = layers
            .iter()
            .filter(|layer| layer.fixed_opacity.is_none())
            .count();
        let mut result = Self {
            layers: Vec::new(),
            ordinals: Vec::new(),
            marked: false_slots(count)?,
            roots: Vec::new(),
        };
        if count == 0 {
            return Ok(result);
        }
        let allocation = |_| ProgramCompileError::ResourceExhausted;
        result
            .ordinals
            .try_reserve_exact(layers.len())
            .map_err(allocation)?;
        result.layers.try_reserve_exact(count).map_err(allocation)?;
        result.roots.try_reserve_exact(count).map_err(allocation)?;
        for (layer, occurrence) in layers.iter().zip(occurrences) {
            result.ordinals.push(if layer.fixed_opacity.is_none() {
                let ordinal = result.layers.len();
                let paint = graph
                    .bind_paint(occurrence.subject)
                    .ok_or(ProgramCompileError::InternalInvariant)?;
                result.layers.push(MaterialLayerV1 {
                    paint,
                    backdrop: None,
                });
                Some(ordinal)
            } else {
                None
            });
        }
        Ok(result)
    }

    pub(super) fn clear(&mut self) {
        for root in self.roots.drain(..) {
            self.marked[root] = false;
        }
    }

    pub(super) fn visit(&mut self, occurrence: usize, preceding: &mut Option<usize>) {
        let layer = self.ordinals[occurrence].expect("compiled dynamic occurrence");
        if let Some(previous) = preceding.replace(layer) {
            self.layers[previous].backdrop = Some(layer);
        } else if !self.marked[layer] {
            self.marked[layer] = true;
            self.roots.push(layer);
        }
    }

    pub(super) fn reads(
        &self,
        materials: &[usize],
        directly_read: &[bool],
    ) -> Result<Option<Arc<VisibleMaterialsV1>>, ProgramCompileError> {
        // Flat materials have no lower opacity to hide and use the ordinary local key.
        if !self
            .roots
            .iter()
            .any(|&root| self.layers[root].backdrop.is_some())
        {
            return Ok(None);
        }
        let mut roots = Vec::new();
        roots
            .try_reserve_exact(self.roots.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        roots.extend_from_slice(&self.roots);
        let mut direct = Vec::new();
        direct
            .try_reserve_exact(
                materials
                    .iter()
                    .filter(|&&port| directly_read[port])
                    .count(),
            )
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        direct.extend(
            materials
                .iter()
                .copied()
                .filter(|&port| directly_read[port]),
        );
        Ok(Some(Arc::new(VisibleMaterialsV1 {
            roots: roots.into_boxed_slice(),
            direct: direct.into_boxed_slice(),
        })))
    }
}

pub(super) struct MaterialProjectionV1 {
    visited: Vec<usize>,
    values: Vec<AdmittedOpacityV1>,
}

impl MaterialProjectionV1 {
    pub(super) fn new(layers: usize) -> Result<Self, ()> {
        Ok(Self {
            visited: buffer(layers, usize::MAX)?,
            values: Vec::new(),
        })
    }

    pub(super) fn for_component(
        &mut self,
        ordinal: usize,
        component: &ComputedComponentV1,
        observed: &[AdmittedOpacityV1],
        layers: &[MaterialLayerV1],
        opacities: &[AdmittedOpacityV1],
        varies: bool,
    ) -> Result<&[AdmittedOpacityV1], ()> {
        self.values.clear();
        if varies {
            // Every reachable layer can become visible at another byte. The
            // representative alpha at byte zero cannot prove occlusion here.
            self.values
                .try_reserve(component.material_inputs.len())
                .map_err(|_| ())?;
            self.values
                .extend(component.material_inputs.iter().map(|&slot| observed[slot]));
            return Ok(&self.values);
        }
        let direct = component
            .visible_materials
            .as_ref()
            .map_or(component.material_inputs.as_ref(), |reads| &reads.direct);
        self.values.try_reserve(direct.len()).map_err(|_| ())?;
        self.values
            .extend(direct.iter().map(|&port| observed[port]));
        if let Some(reads) = &component.visible_materials {
            // Equal sequences take identical edges: each next edge is determined
            // solely by the preceding exact alpha and the immutable graph.
            for &root in &reads.roots {
                let mut next = Some(root);
                while let Some(layer) = next {
                    if self.visited[layer] == ordinal {
                        break;
                    }
                    self.visited[layer] = ordinal;
                    let opacity = opacities[layer];
                    self.values.try_reserve(1).map_err(|_| ())?;
                    self.values.push(opacity);
                    if opacity == AdmittedOpacityV1::OPAQUE {
                        break;
                    }
                    next = layers[layer].backdrop;
                }
            }
        }
        Ok(&self.values)
    }
}
