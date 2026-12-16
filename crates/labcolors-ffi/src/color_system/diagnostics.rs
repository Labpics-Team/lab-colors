//! Поиск исходных применений по свидетельству одного вычисленного кадра.
use super::{ColorUse, Result};
use crate::{LabColorsError, ProgramDiagnostic};
use labcolors_core::program_wire::{self as core, AuthoredColorOrigin as Origin};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ColorRequirement {
    Contrast,
    PairSeparation,
    TonalHierarchy,
    TargetDomain,
    Identity,
    MaxChange,
    LightnessOrder,
    BackdropSeparation,
    ContrastOrder,
}

#[derive(uniffi::Record)]
pub struct ColorViolationUse {
    pub application: Arc<ColorUse>,
    pub role: String,
    /// От внешнего входа до непосредственной видимой подложки.
    pub backdrop: Vec<String>,
}

#[derive(uniffi::Record)]
pub struct ColorViolation {
    pub requirement: ColorRequirement,
    pub participants: Vec<ColorViolationUse>,
    pub detail: ProgramDiagnostic,
}

struct Description {
    name: String,
    backdrop: Option<usize>,
}

pub(super) struct CompiledApplications {
    pub(super) inputs: Vec<String>,
    pub(super) ordered_slots: Vec<u32>,
    pub(super) material_coordinate: Option<String>,
    pub(super) identity: Arc<()>,
    pub(super) anchor_targets: HashMap<String, Vec<u32>>,
    pub(super) slots: HashMap<usize, u32>,
    pub(super) opacity_ports: HashMap<usize, u32>,
    occurrences: HashMap<usize, u32>,
    origins: HashMap<u32, Origin>,
    descriptions: HashMap<usize, Description>,
}

fn invariant() -> LabColorsError {
    LabColorsError::new("program_internal_invariant", "colorOrigins")
}

impl CompiledApplications {
    pub(super) fn new(
        identity: Arc<()>,
        graph: &core::AuthoredColorGraph,
        graph_encoding: core::EncodedColorGraph,
        material_coordinate: Option<String>,
        inputs: Vec<String>,
        output_nodes: &[usize],
    ) -> Result<Self> {
        let encoded = graph_encoding.composition;
        let mut descriptions = HashMap::new();
        for node in encoded
            .inputs
            .into_iter()
            .chain(encoded.origins.iter().filter_map(|(_, origin)| {
                if let Origin::Use(node) = origin {
                    Some(*node)
                } else {
                    None
                }
            }))
        {
            if let std::collections::hash_map::Entry::Vacant(entry) = descriptions.entry(node) {
                let description = match graph.nodes.get(node).ok_or_else(invariant)? {
                    core::AuthoredColorNode::Input { name, .. } => Description {
                        name: name.clone(),
                        backdrop: None,
                    },
                    core::AuthoredColorNode::Use { role, backdrop, .. } => Description {
                        name: graph.roles.get(*role).ok_or_else(invariant)?.name.clone(),
                        backdrop: Some(*backdrop),
                    },
                };
                entry.insert(description);
            }
        }
        let mut anchor_targets = HashMap::<String, Vec<u32>>::new();
        for (role, target) in graph_encoding.anchor_targets {
            anchor_targets
                .entry(graph.roles[role].name.clone())
                .or_default()
                .push(target);
        }
        let slots: HashMap<_, _> = encoded.outputs.into_iter().collect();
        let mut ordered_slots = crate::program::storage(output_nodes.len(), "compileColors")?;
        for node in output_nodes {
            ordered_slots.push(*slots.get(node).ok_or_else(invariant)?);
        }
        Ok(Self {
            inputs,
            ordered_slots,
            opacity_ports: graph_encoding
                .opacity_ports
                .into_iter()
                .chain(graph_encoding.selected_opacity_ports)
                .collect(),
            material_coordinate,
            identity,
            anchor_targets,
            slots,
            occurrences: graph_encoding.occurrences.into_iter().collect(),
            origins: encoded.origins.into_iter().collect(),
            descriptions,
        })
    }

    pub(super) fn occurrence(&self, application: &ColorUse, op: &str) -> Result<u32> {
        if !Arc::ptr_eq(&self.identity, &application.identity) {
            return Err(LabColorsError::new("color_foreign_reference", op));
        }
        self.occurrences
            .get(&application.node)
            .copied()
            .ok_or_else(|| LabColorsError::new("color_unreachable_use", op))
    }

    fn participant(&self, node: usize) -> Result<ColorViolationUse> {
        let declaration = self.descriptions.get(&node).ok_or_else(invariant)?;
        let mut surface = declaration.backdrop.ok_or_else(invariant)?;
        let mut backdrop = Vec::new();
        loop {
            let parent = self.descriptions.get(&surface).ok_or_else(invariant)?;
            backdrop.push(parent.name.clone());
            let Some(next) = parent.backdrop else { break };
            surface = next;
        }
        backdrop.reverse();
        Ok(ColorViolationUse {
            application: Arc::new(ColorUse {
                identity: self.identity.clone(),
                node,
            }),
            role: declaration.name.clone(),
            backdrop,
        })
    }

    fn original_use(&self, id: u32) -> Result<&usize> {
        match self.origins.get(&id) {
            Some(Origin::Use(node)) => Ok(node),
            _ => Err(invariant()),
        }
    }

    fn describe(
        &self,
        detail: core::ProgramDiagnosticV1,
        filter: Option<usize>,
    ) -> Result<Option<ColorViolation>> {
        use ColorRequirement as R;
        use core::ProgramDiagnosticV1 as D;
        let pair;
        let (requirement, nodes): (_, &[usize]) = match detail {
            D::HardConstraint { constraint_id, .. } => match self.origins.get(&constraint_id) {
                Some(Origin::Contrast(node)) => (R::Contrast, std::slice::from_ref(node)),
                Some(Origin::Separation(nodes)) => (R::PairSeparation, nodes),
                Some(Origin::BackdropSeparation(node)) => {
                    (R::BackdropSeparation, std::slice::from_ref(node))
                }
                Some(Origin::Hierarchy(nodes)) => (R::TonalHierarchy, nodes),
                Some(Origin::ContrastOrder(nodes)) => (R::ContrastOrder, nodes),
                Some(Origin::LightnessOrder(nodes)) => (R::LightnessOrder, nodes),
                _ => return Err(invariant()),
            },
            D::TonalHierarchy {
                stronger_occurrence_id,
                weaker_occurrence_id,
                ..
            } => {
                pair = [
                    *self.original_use(stronger_occurrence_id)?,
                    *self.original_use(weaker_occurrence_id)?,
                ];
                (R::TonalHierarchy, &pair)
            }
            D::TargetDomain { target_id, .. } => (
                R::TargetDomain,
                std::slice::from_ref(self.original_use(target_id)?),
            ),
            D::ColorIdentity { target_id, .. } => (
                R::Identity,
                std::slice::from_ref(self.original_use(target_id)?),
            ),
            D::MaxChange { target_id, .. } => (
                R::MaxChange,
                std::slice::from_ref(self.original_use(target_id)?),
            ),
        };
        if filter.is_some_and(|node| !nodes.contains(&node)) {
            return Ok(None);
        }
        let participants = nodes
            .iter()
            .map(|&node| self.participant(node))
            .collect::<Result<_>>()?;
        Ok(Some(ColorViolation {
            requirement,
            participants,
            detail: detail.into(),
        }))
    }

    pub(super) fn violations<T>(
        &self,
        diagnostics: Option<&core::ProgramDiagnosticsV1>,
        application: Option<&ColorUse>,
        map: impl Fn(usize, ColorViolation) -> Result<T>,
    ) -> Result<Vec<T>> {
        if let Some(application) = application {
            if !Arc::ptr_eq(&self.identity, &application.identity) {
                return Err(LabColorsError::new("color_foreign_reference", "violations"));
            }
            if !self.descriptions.contains_key(&application.node) {
                return Err(LabColorsError::new("color_unreachable_use", "violations"));
            }
        }
        let filter = application.map(|application| application.node);
        diagnostics
            .and_then(|d| d.witness())
            .into_iter()
            .flat_map(|w| w.violations())
            .enumerate()
            .filter_map(|(index, &violation)| {
                self.describe(violation, filter)
                    .transpose()
                    .map(|result| result.and_then(|v| map(index, v)))
            })
            .collect()
    }
}
