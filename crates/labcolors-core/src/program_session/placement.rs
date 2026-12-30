//! Один авторский Paint может находиться на нескольких участках исходной поверхности.
//! Компилируем видимое появление предка в месте его потомка, сохраняя один Target.
//! Точечный решатель и все численные условия получают обычный граф композиции.
use super::*;
use crate::color_intent::ToneSourceV1;
use crate::program_wire::{ProgramPlacementInputV1, ProgramRuntimeErrorV1 as Error};
use std::collections::HashMap;

struct Projection<'a> {
    declarations: &'a [Occurrence],
    backgrounds: &'a [Surface],
    sites: HashMap<u32, u32>,
    appearances: HashMap<(u32, u32), OccurrenceId>,
    occurrence_sites: Vec<u32>,
    surfaces: HashMap<(u32, u32), SurfaceId>,
    ports: HashMap<(u32, u32), SurfaceInputPortId>,
    next_occurrence: u32,
    occurrences: Vec<Occurrence>,
    edges: Vec<Surface>,
    authored_surfaces: Vec<SurfaceId>,
}

fn surface_id(surface: Surface) -> SurfaceId {
    match surface {
        Surface::Input { id, .. } | Surface::FromOccurrence { id, .. } => id,
    }
}

// Apply the same bounded public graph size to the compiled projection.
fn checked_index(len: usize) -> Result<u32, Error> {
    if len >= crate::program::wire::MAX_SECTION_ENTRIES_V1 as usize {
        return Err(Error::ResourceExhausted);
    }
    Ok(len as u32)
}

struct PlacedOpacity {
    input: OpacityInputId,
    declared_index: usize,
    site: u32,
}

/// Only opacity applications are specialized per sampled site. Solid pigments,
/// selected opacities and all unaffected paint chains retain their original identity.
fn place_pixel_materials(
    paints: &mut Vec<Paint>,
    opacities: &mut Vec<OpacityInput>,
    projection: &mut Projection<'_>,
    registered: &[u32],
) -> Result<Vec<PlacedOpacity>, Error> {
    if registered.is_empty() {
        return Ok(Default::default());
    }
    let id_of = |paint: &Paint| match *paint {
        Paint::Solid { id, .. } | Paint::Opacity { id, .. } => id,
    };
    let mut next_paint = paints.iter().map(|p| id_of(p).value()).max().unwrap_or(0);
    let mut next_port = opacities.iter().map(|p| p.id.value()).max().unwrap_or(0);
    let definitions: HashMap<_, _> = paints.iter().map(|p| (id_of(p).value(), *p)).collect();
    let original: Vec<_> = registered
        .iter()
        .map(|&id| {
            opacities
                .iter()
                .find(|p| p.id.value() == id && p.source == OpacitySourceV1::Observed)
                .map(|p| p.value)
                .ok_or(Error::Update)
        })
        .collect::<Result<_, _>>()?;
    let mut specialized = HashMap::<(u32, u32), PaintId>::new();
    let mut ports = std::collections::BTreeMap::<(OpacityInputId, u32), OpacityInputId>::new();
    let mut columns = Vec::new();
    let mut chain = Vec::new();
    for (occurrence, &site) in projection
        .occurrences
        .iter_mut()
        .zip(&projection.occurrence_sites)
    {
        chain.clear();
        let mut current = occurrence.subject;
        let mut source = loop {
            if let Some(&found) = specialized.get(&(current.value(), site)) {
                break found;
            }
            match definitions
                .get(&current.value())
                .ok_or(Error::InternalInvariant)?
            {
                Paint::Solid { .. } => break current,
                &Paint::Opacity {
                    id,
                    source,
                    opacity,
                } => {
                    chain.push((id, source, opacity));
                    current = source;
                }
            }
        };
        for &(id, old_source, port) in chain.iter().rev() {
            let mut bound = port;
            if let Ok(index) = registered.binary_search(&port.value()) {
                bound = match ports.entry((port, site)) {
                    std::collections::btree_map::Entry::Occupied(entry) => *entry.get(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        checked_index(opacities.len())?;
                        next_port = next_port.checked_add(1).ok_or(Error::ResourceExhausted)?;
                        let bound = OpacityInputId::new(next_port);
                        opacities.push(OpacityInput::observed(bound, original[index]));
                        columns.push(PlacedOpacity {
                            input: bound,
                            declared_index: index,
                            site,
                        });
                        *entry.insert(bound)
                    }
                };
            }
            source = if old_source == source && port == bound {
                id
            } else {
                checked_index(paints.len())?;
                next_paint = next_paint.checked_add(1).ok_or(Error::ResourceExhausted)?;
                let id = PaintId::new(next_paint);
                paints.push(Paint::Opacity {
                    id,
                    source,
                    opacity: bound,
                });
                id
            };
            specialized.insert((id.value(), site), source);
        }
        occurrence.subject = source;
    }
    Ok(columns)
}

impl Projection<'_> {
    fn source(
        &mut self,
        input: SurfaceInputPortId,
        site: u32,
    ) -> Result<SurfaceInputPortId, Error> {
        let index = self.ports.len();
        match self.ports.entry((input.value(), site)) {
            std::collections::hash_map::Entry::Occupied(entry) => Ok(*entry.get()),
            std::collections::hash_map::Entry::Vacant(entry) => {
                Ok(*entry.insert(SurfaceInputPortId::new(checked_index(index)?)))
            }
        }
    }

    fn occurrence(
        &mut self,
        id: OccurrenceId,
        site: u32,
        path: &mut Vec<Occurrence>,
    ) -> Result<(), Error> {
        path.clear();
        let mut current = id;
        while !self.appearances.contains_key(&(current.value(), site)) {
            // The original graph was compiled before specialization, including cycle detection.
            let occurrence = self
                .declarations
                .binary_search_by_key(&current, |o| o.id)
                .map(|i| self.declarations[i])
                .map_err(|_| Error::Compile)?;
            path.push(occurrence);
            let background = self
                .backgrounds
                .binary_search_by_key(&occurrence.against, |&s| surface_id(s))
                .map(|i| self.backgrounds[i])
                .map_err(|_| Error::Compile)?;
            match background {
                Surface::Input { .. } => break,
                Surface::FromOccurrence { occurrence, .. } => current = occurrence,
            }
        }
        for &declared in path.iter().rev() {
            let surface_key = (declared.against.value(), site);
            let against = if let Some(&id) = self.surfaces.get(&surface_key) {
                id
            } else {
                let index = self
                    .backgrounds
                    .binary_search_by_key(&declared.against, |&s| surface_id(s))
                    .map_err(|_| Error::Compile)?;
                let id = SurfaceId::new(checked_index(self.edges.len())?);
                let edge = match self.backgrounds[index] {
                    Surface::Input { input, .. } => Surface::Input {
                        id,
                        input: self.source(input, site)?,
                    },
                    Surface::FromOccurrence { occurrence, .. } => Surface::FromOccurrence {
                        id,
                        occurrence: *self
                            .appearances
                            .get(&(occurrence.value(), site))
                            .ok_or(Error::InternalInvariant)?,
                    },
                };
                self.surfaces.insert(surface_key, id);
                self.authored_surfaces.push(declared.against);
                self.edges.push(edge);
                id
            };
            checked_index(self.occurrences.len())?;
            let id = if self.sites.get(&declared.id.value()).copied().unwrap_or(0) == site {
                declared.id
            } else {
                self.next_occurrence = self
                    .next_occurrence
                    .checked_add(1)
                    .ok_or(Error::ResourceExhausted)?;
                OccurrenceId::new(self.next_occurrence)
            };
            self.appearances.insert((declared.id.value(), site), id);
            self.occurrence_sites.push(site);
            self.occurrences.push(Occurrence {
                id,
                against,
                ..declared
            });
        }
        Ok(())
    }
}

impl CompiledCoreProgramV1 {
    /// Transparency can make different uses observe a single underlying material.
    /// A transparent material inherits the emission of its current backdrop.
    pub(crate) fn shared_emission_relations(
        &self,
        materials: Option<&crate::observation::ObservedOpacitiesV1>,
    ) -> Result<Vec<(u32, u32, u32)>, Error> {
        let epoch = &self.owner_generation;
        let mut pairs = Vec::new();
        let correlated_pair = |invocation: &CompiledCoreRelationInvocationV1| match invocation {
            CompiledCoreRelationInvocationV1::PairSeparation(bounds) => bounds.minimum() == 0.0,
            CompiledCoreRelationInvocationV1::VisibleLightnessOrder { .. } => true,
            _ => false,
        };
        // Two different uses of one composed backing can read the very same
        // physical pixel. A registered RGB input already has exact luminance.
        for constraint in &epoch.constraints {
            let CompiledProgramConstraintBodyV1::VisibleRelation {
                reference,
                candidates,
                invocation: CompiledCoreRelationInvocationV1::VisibleContrastOrder { .. },
            } = &constraint.body
            else {
                continue;
            };
            let [candidate] = candidates.as_ref() else {
                return Err(Error::InternalInvariant);
            };
            if epoch.graph.share_backdrop(reference.slot, candidate.slot)
                && epoch.graph.has_composed_backdrop(reference.slot)
            {
                pairs.try_reserve(1).map_err(|_| Error::ResourceExhausted)?;
                pairs.push((
                    constraint.id.value(),
                    reference.occurrence.value(),
                    candidate.occurrence.value(),
                ));
            }
        }
        if !epoch.constraints.iter().any(|constraint| matches!(&constraint.body,
            CompiledProgramConstraintBodyV1::VisibleRelation { invocation, .. } if correlated_pair(invocation))) {
            return Ok(pairs);
        }
        let mut workspace = epoch
            .graph
            .new_workspace()
            .map_err(|_| Error::ResourceExhausted)?;
        let choices = match &epoch.target_selection {
            CompiledTargetSelectionV1::Computed(selection) if selection.has_material_choices() => {
                Some(selection)
            }
            _ => None,
        };
        let mut observed;
        let bindings = if materials.is_some() || choices.is_some() {
            observed = epoch
                .binding_template
                .try_clone_v1()
                .map_err(|_| Error::ResourceExhausted)?;
            // Decreasing alpha can only make an occurrence inherit a deeper
            // ancestor. Origins that meet at any allowed assignment still meet
            // when every selectable opacity takes its minimum.
            if let Some(selection) = choices {
                selection
                    .bind_minimum_materials(&mut observed)
                    .map_err(|_| Error::InternalInvariant)?;
            }
            for (&id, &value) in epoch
                .material_ports
                .iter()
                .zip(materials.into_iter().flat_map(|v| v.as_ref().iter()))
            {
                observed
                    .set_opacity(id, value)
                    .map_err(|_| Error::InternalInvariant)?;
            }
            &observed
        } else {
            &epoch.binding_template
        };
        let evaluated = epoch
            .graph
            .evaluate_admitted_into(bindings, &mut workspace)
            .map_err(|_| Error::InternalInvariant)?;
        for constraint in &epoch.constraints {
            let CompiledProgramConstraintBodyV1::VisibleRelation {
                reference,
                candidates,
                invocation,
            } = &constraint.body
            else {
                continue;
            };
            if !correlated_pair(invocation) {
                continue;
            }
            let [candidate] = candidates.as_ref() else {
                return Err(Error::InternalInvariant);
            };
            let left = evaluated
                .occurrence(reference.occurrence)
                .ok_or(Error::InternalInvariant)?;
            let right = evaluated
                .occurrence(candidate.occurrence)
                .ok_or(Error::InternalInvariant)?;
            if left.same_emission(right) {
                pairs.try_reserve(1).map_err(|_| Error::ResourceExhausted)?;
                pairs.push((
                    constraint.id.value(),
                    reference.occurrence.value(),
                    candidate.occurrence.value(),
                ));
            }
        }
        Ok(pairs)
    }
}

impl CoreProgramDraftV1 {
    pub(crate) fn place(
        &mut self,
        placements: &[(u32, u32)],
        shared_emissions: &[(u32, u32, u32)],
        pixel_ports: &[u32],
    ) -> Result<crate::program_wire::ProgramPlacementV1, Error> {
        let program = &mut self.program;
        let syntax = Error::Compile;
        if (placements.is_empty() && pixel_ports.is_empty())
            || !program
                .assignment
                .as_ref()
                .is_some_and(|p| p.authored_composition())
            || !program.presentation_roots.is_empty()
            || !program.field_outputs.is_empty()
        {
            return Err(syntax);
        }
        program.occurrences.sort_unstable_by_key(|occ| occ.id);
        program
            .surfaces
            .sort_unstable_by_key(|&surface| surface_id(surface));
        let mut sites = HashMap::new();
        for &(id, site) in placements {
            if site == 0
                || sites.insert(id, site).is_some()
                || program
                    .occurrences
                    .binary_search_by_key(&id, |o| o.id.value())
                    .is_err()
            {
                return Err(syntax);
            }
        }
        let mut projection = Projection {
            next_occurrence: program.occurrences.last().ok_or(syntax)?.id.value(),
            declarations: &program.occurrences,
            backgrounds: &program.surfaces,
            sites,
            appearances: HashMap::new(),
            occurrence_sites: Vec::new(),
            surfaces: HashMap::new(),
            ports: HashMap::new(),
            occurrences: Vec::new(),
            edges: Vec::new(),
            authored_surfaces: Vec::new(),
        };
        let mut path = Vec::new();
        for &occurrence in &program.occurrences {
            let site = projection
                .sites
                .get(&occurrence.id.value())
                .copied()
                .unwrap_or(0);
            projection.occurrence(occurrence.id, site, &mut path)?;
        }
        for target in &mut program.targets {
            let TargetIntentV1::Computed(target) = &mut target.intent else {
                continue;
            };
            let Some(intent) = target.color_intent_mut() else {
                continue;
            };
            let Some(crate::color_intent::ToneIntentV1::Curve(tone)) = &mut intent.tone else {
                continue;
            };
            if let ToneSourceV1::Input(source) = tone.source() {
                let site = intent
                    .appearance
                    .and_then(|o| projection.sites.get(&o.value()))
                    .copied()
                    .unwrap_or(0);
                let id = projection.source(SurfaceInputPortId::new(source), site)?;
                tone.replace_input(id.value());
            }
        }
        // A curve may sample an external port other than its visible backdrop.
        // Every declared port needs one actual input surface in the normal point graph.
        let mut bound = vec![false; projection.ports.len()];
        for edge in &projection.edges {
            if let Surface::Input { input, .. } = edge {
                bound[input.value() as usize] = true;
            }
        }
        for (index, &bound) in bound.iter().enumerate() {
            if !bound {
                projection.edges.push(Surface::Input {
                    id: SurfaceId::new(checked_index(projection.edges.len())?),
                    input: SurfaceInputPortId::new(index as u32),
                });
            }
        }
        let mut ports = std::mem::take(&mut projection.ports)
            .into_iter()
            .collect::<Vec<_>>();
        ports.sort_unstable_by_key(|&(_, port)| port);
        let mut original = program.observation_group.surface_input_ports.clone();
        original.sort_unstable();
        let mut bindings = Vec::with_capacity(ports.len());
        for &((source, site), _) in &ports {
            let source_index = original
                .binary_search(&SurfaceInputPortId::new(source))
                .map_err(|_| syntax)?;
            bindings.push(ProgramPlacementInputV1::Surface { source_index, site });
        }
        if let Some(reference) = &mut program.reference_inputs {
            reference.sort_unstable_by_key(|&(id, _)| id);
            let mut expanded = Vec::with_capacity(ports.len());
            for &((source, _), port) in &ports {
                let i = reference
                    .binary_search_by_key(&source, |&(id, _)| id.value())
                    .map_err(|_| syntax)?;
                expanded.push((port, reference[i].1));
            }
            *reference = expanded;
        }
        program.observation_group.surface_input_ports =
            ports.into_iter().map(|(_, id)| id).collect();
        for &(constraint, left, right) in shared_emissions {
            let left = projection.sites.get(&left).copied().unwrap_or(0);
            let right = projection.sites.get(&right).copied().unwrap_or(0);
            if left == right {
                continue;
            }
            let same_pixel = ProgramPlacementInputV1::SamePixel {
                left: left.min(right),
                right: left.max(right),
            };
            let slot = if let Some(slot) = bindings.iter().position(|&input| input == same_pixel) {
                slot
            } else {
                let slot = bindings.len();
                let port = SurfaceInputPortId::new(checked_index(slot)?);
                bindings.push(same_pixel);
                program.observation_group.surface_input_ports.push(port);
                if let Some(reference) = &mut program.reference_inputs {
                    reference.push((port, Srgb8::new([1; 3])));
                }
                projection.edges.push(Surface::Input {
                    id: SurfaceId::new(checked_index(projection.edges.len())?),
                    input: port,
                });
                slot
            };
            program
                .placed_coincidences
                .push((ConstraintId::new(constraint), slot));
        }
        let columns = place_pixel_materials(
            &mut program.paints,
            &mut program.opacities,
            &mut projection,
            pixel_ports,
        )?;
        let mut pixel_materials = Vec::with_capacity(columns.len());
        let mut material_sources: Vec<_> = pixel_ports
            .iter()
            .map(|&p| (OpacityInputId::new(p), OpacityInputId::new(p)))
            .collect();
        for column in columns {
            pixel_materials.push((column.input, bindings.len()));
            material_sources.push((
                column.input,
                OpacityInputId::new(pixel_ports[column.declared_index]),
            ));
            let slot = SurfaceInputPortId::new(checked_index(bindings.len())?);
            program.observation_group.surface_input_ports.push(slot);
            if let Some(reference) = &mut program.reference_inputs {
                reference.push((slot, Srgb8::new([0; 3])));
            }
            projection.edges.push(Surface::Input {
                id: SurfaceId::new(checked_index(projection.edges.len())?),
                input: slot,
            });
            bindings.push(ProgramPlacementInputV1::Surface {
                source_index: original.len() + column.declared_index,
                site: column.site,
            });
        }
        program.pixel_material_columns = pixel_materials.clone();
        let authored: Vec<_> = program
            .occurrences
            .iter()
            .map(|o| {
                let id = o.id.value();
                (id, projection.sites.get(&id).copied().unwrap_or(0))
            })
            .collect();
        if !program.placed_coincidences.is_empty()
            && (!pixel_ports.is_empty()
                || program
                    .opacities
                    .iter()
                    .any(|input| matches!(input.source, OpacitySourceV1::Selected(_))))
        {
            // At identical sampled coordinates, only layers emitted by the
            // same authored occurrence share their raster uncertainty.
            program.projected_origins = projection
                .appearances
                .iter()
                .map(|(&(authored, _), &placed)| (placed, OccurrenceId::new(authored)))
                .collect();
            program
                .projected_origins
                .sort_unstable_by_key(|entry| entry.0);
        }
        let (occurrences, surfaces) = (projection.occurrences, projection.edges);
        program.authored_surfaces = projection.authored_surfaces;
        program.occurrences = occurrences;
        program.surfaces = surfaces;
        Ok(crate::program_wire::ProgramPlacementV1 {
            inputs: bindings,
            source_count: original.len() + pixel_ports.len(),
            pixel_materials: pixel_materials.into(),
            material_sources: material_sources.into(),
            occurrences: authored.into(),
            groups: Vec::new(),
        })
    }
}
