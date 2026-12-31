//! Канонический V3 для семантической декларации. Адреса назначаются только
//! достижимым применениям, после выбора экспортов и замыкания отношений.
use super::{
    KIND_REFERENCE_BACKDROP_SEPARATION, KIND_REFERENCE_PAIR_SEPARATION, KIND_TONAL_HIERARCHY,
    KIND_VISIBLE_CONTRAST_ORDER, KIND_VISIBLE_LIGHTNESS_ORDER, KIND_VISIBLE_PAIR_SEPARATION,
    MAX_SECTION_ENTRIES_V1, PROGRAM_WIRE_VERSION_V3, ProgramWireBuilderV1,
    RELATION_REFERENCE_FLAG_V3, push_f64_bits, push_u32,
};
use crate::Srgb8;
use crate::program_session::computed_assignment::ColorAppearanceV1;
use crate::program_session::{OpacityAlternativesV1, ReferenceSeparationFactorsV1};
use crate::program_wire::ProgramRuntimeErrorV1 as Error;
use crate::program_wire::{
    AuthoredCharacterKind, AuthoredColorCharacter, AuthoredColorGraph, AuthoredColorNode,
    AuthoredColorOptions, AuthoredColorOrigin, AuthoredColorRelation, AuthoredColorRole,
    AuthoredRoleLimits, AuthoredToneCurve, ColorMatch, ColorRolePreference, ColorToneCoordinate,
    EncodedColorComposition, EncodedColorGraph,
};
use crate::wcag22::Wcag22CriterionV1;
use std::collections::HashMap;

enum ApplicationTone<'a> {
    Automatic,
    Curve(&'a AuthoredToneCurve),
    Reference,
}

struct ApplicationAppearance<'a> {
    palette: Option<&'a [Srgb8]>,
    clean_radius: Option<f64>,
    occurrence: u32,
    kind: ColorAppearanceV1,
    tone: ApplicationTone<'a>,
    character: Option<AuthoredColorCharacter>,
}

impl AuthoredColorRelation {
    fn members(&self) -> &[usize] {
        match self {
            Self::Separate { members, .. } | Self::SeparateFromReference { members } => members,
            Self::BackdropSeparationFromReference { application, .. } => {
                std::slice::from_ref(application)
            }
            Self::Hierarchy(members)
            | Self::LightnessOrder { members, .. }
            | Self::ContrastOrder { members, .. } => members,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Addresses {
    surface: Option<u32>,
    port: Option<u32>,
    occurrence: Option<u32>,
    base_paint: Option<u32>,
    paint: Option<u32>,
}

struct Reachable {
    nodes: Vec<bool>,
    relations: Vec<bool>,
    exported: Vec<bool>,
}

impl AuthoredColorGraph {
    fn reachable(
        &self,
        outputs: &[usize],
        shared_paints: Option<&HashMap<usize, usize>>,
    ) -> Result<Reachable, Error> {
        let limit = MAX_SECTION_ENTRIES_V1 as usize;
        if outputs.is_empty() {
            return Err(Error::Compile);
        }
        if let Some(shared_paints) = shared_paints {
            for (&use_node, &original) in shared_paints {
                match (self.nodes.get(use_node), self.nodes.get(original)) {
                    (
                        Some(AuthoredColorNode::Use {
                            role: local,
                            tone: None,
                            ..
                        }),
                        Some(AuthoredColorNode::Use { role: source, .. }),
                    ) if original < use_node && local == source => {}
                    _ => return Err(Error::Compile),
                }
            }
        }
        let mut exported = vec![false; self.nodes.len()];
        for &node in outputs {
            if !matches!(self.nodes.get(node), Some(AuthoredColorNode::Use { .. })) {
                return Err(Error::Compile);
            }
            exported[node] = true;
        }
        let mut incident = vec![Vec::new(); self.nodes.len()];
        for (i, relation) in self.relations.iter().enumerate() {
            if let AuthoredColorRelation::LightnessOrder { members, .. }
            | AuthoredColorRelation::ContrastOrder { members, .. } = relation
            {
                if members.len() > limit {
                    return Err(Error::ResourceExhausted);
                }
                if members.len() < 2
                    || members
                        .iter()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        != members.len()
                {
                    return Err(Error::Compile);
                }
            }
            for &member in relation.members() {
                if !matches!(self.nodes.get(member), Some(AuthoredColorNode::Use { .. })) {
                    return Err(Error::Compile);
                }
                incident[member].push(i);
            }
        }
        let mut reachable = vec![false; self.nodes.len()];
        let mut relations = vec![false; self.relations.len()];
        let mut pending = outputs.to_vec();
        while let Some(node) = pending.pop() {
            if reachable[node] {
                continue;
            }
            reachable[node] = true;
            if let AuthoredColorNode::Use { backdrop, tone, .. } = &self.nodes[node] {
                if *backdrop >= node {
                    return Err(Error::Compile);
                }
                pending.push(*backdrop);
                if let Some(original) = shared_paints.and_then(|paints| paints.get(&node)) {
                    pending.push(*original);
                }
                if let Some(input) = tone.as_ref().and_then(|curve| curve.input) {
                    if input >= node
                        || !matches!(self.nodes[input], AuthoredColorNode::Input { .. })
                    {
                        return Err(Error::Compile);
                    }
                    pending.push(input);
                }
                for &relation in &incident[node] {
                    if !relations[relation] {
                        relations[relation] = true;
                        pending.extend_from_slice(self.relations[relation].members());
                    }
                }
            }
        }
        // Both input ports and occurrences have their own bounded wire section.
        if reachable.iter().filter(|&&yes| yes).count() > limit * 2
            || relations.iter().filter(|&&yes| yes).count() > limit
        {
            return Err(Error::ResourceExhausted);
        }
        Ok(Reachable {
            nodes: reachable,
            relations,
            exported,
        })
    }

    pub(crate) fn encode_reachable(
        &self,
        outputs: &[usize],
        reference: bool,
        preferences: Option<&HashMap<usize, ColorRolePreference>>,
        options: Option<&AuthoredColorOptions>,
        include_occurrences: bool,
    ) -> Result<EncodedColorGraph, Error> {
        let shared_paints = options.map(|options| &options.shared_paints);
        let preference = |node, role, derived: bool| match options
            .and_then(|o| o.application_matches.get(&node))
        {
            Some(ColorMatch::Visible) => None,
            Some(ColorMatch::Pigment) => Some(ColorRolePreference::Pigment),
            None => preferences
                .and_then(|p| p.get(&role))
                .copied()
                .or(derived.then_some(ColorRolePreference::HueAndChroma)),
        };
        if let Some(options) = options {
            for &index in options.role_palettes.keys() {
                if !self
                    .roles
                    .get(index)
                    .is_some_and(|r| !r.fixed && !r.neutral)
                {
                    return Err(Error::Compile);
                }
            }
            for (&index, limits) in &options.role_limits {
                let role = self
                    .roles
                    .get(index)
                    .filter(|r| !r.fixed)
                    .ok_or(Error::Compile)?;
                limits.validate_for_domain(
                    role.anchor,
                    role.neutral,
                    options.role_palettes.contains_key(&index),
                )?;
            }
            for node in options.characters.keys() {
                if !matches!(self.nodes.get(*node), Some(AuthoredColorNode::Use { .. }))
                    || options.shared_paints.contains_key(node)
                {
                    return Err(Error::Compile);
                }
            }
            for (&node, &radius) in &options.clean_radii {
                let Some(AuthoredColorNode::Use { role, .. }) = self.nodes.get(node) else {
                    return Err(Error::Compile);
                };
                if !(radius > 0.0 && radius <= 2.0)
                    || options.shared_paints.contains_key(&node)
                    || self
                        .roles
                        .get(*role)
                        .is_none_or(|role| role.fixed && !options.characters.contains_key(&node))
                {
                    return Err(Error::Compile);
                }
            }
            for (node, target) in &options.application_matches {
                let Some(AuthoredColorNode::Use { role, .. }) = self.nodes.get(*node) else {
                    return Err(Error::Compile);
                };
                if options.shared_paints.contains_key(node)
                    || (*target == ColorMatch::Visible
                        && self
                            .roles
                            .get(*role)
                            .is_none_or(|r| r.fixed && !options.characters.contains_key(node)))
                {
                    return Err(Error::Compile);
                }
            }
            for node in &options.reference_tones {
                let Some(AuthoredColorNode::Use {
                    role, tone: None, ..
                }) = self.nodes.get(*node)
                else {
                    return Err(Error::Compile);
                };
                if !reference
                    || matches!(
                        preference(*node, *role, false),
                        Some(ColorRolePreference::Pigment)
                    )
                    || self
                        .roles
                        .get(*role)
                        .is_none_or(|role| role.fixed && !options.characters.contains_key(node))
                    || options.shared_paints.contains_key(node)
                {
                    return Err(Error::Compile);
                }
            }
        }
        if options.is_some_and(|o| {
            o.opacity_ports
                .keys()
                .chain(o.opacity_factors.keys())
                .any(|&n| !matches!(self.nodes.get(n), Some(AuthoredColorNode::Use { .. })))
        }) {
            return Err(Error::Compile);
        }
        if preferences.is_some_and(|map| {
            map.keys()
                .any(|&index| self.roles.get(index).is_none_or(|role| role.fixed))
        }) {
            return Err(Error::Compile);
        }
        let reachable = self.reachable(outputs, shared_paints)?;
        let mut relation_reference = (reference
            && options.is_some_and(|o| o.stable_relations)
            && self
                .relations
                .iter()
                .zip(&reachable.relations)
                .any(|(relation, &used)| {
                    used && matches!(
                        relation,
                        AuthoredColorRelation::BackdropSeparationFromReference { .. }
                            | AuthoredColorRelation::SeparateFromReference { .. }
                            | AuthoredColorRelation::Hierarchy(_)
                    )
                }))
        .then(Vec::new);
        let mut next_id = 0u32;
        let mut id = || {
            next_id += 1;
            next_id
        };
        let mut wire = ProgramWireBuilderV1::new();
        let mut addresses = vec![Addresses::default(); self.nodes.len()];
        let mut sources = vec![None; self.roles.len()];
        let mut inputs = Vec::new();
        let mut references = Vec::new();
        let mut targets = Vec::new();
        let mut origins = Vec::new();
        let mut anchor_targets = Vec::new();
        let mut managed_alpha = HashMap::<usize, (u32, f64)>::new();
        let mut opacity_ports = Vec::new();
        let mut selected_opacities = Vec::new();
        let mut selected_opacity_ports = Vec::new();
        for (node, declaration) in self
            .nodes
            .iter()
            .enumerate()
            .filter(|(i, _)| reachable.nodes[*i])
        {
            match declaration {
                AuthoredColorNode::Input {
                    reference: value, ..
                } => {
                    let port = id();
                    let surface = id();
                    wire.surface_input_port(port).input_surface(surface, port);
                    addresses[node].port = Some(port);
                    addresses[node].surface = Some(surface);
                    inputs.push(node);
                    if reference {
                        references.push((port, value.ok_or(Error::Compile)?));
                    }
                }
                AuthoredColorNode::Use {
                    role,
                    backdrop,
                    opacity,
                    contrast,
                    tone,
                } => {
                    let source = self.roles.get(*role).ok_or(Error::Compile)?;
                    let character = options.and_then(|o| o.characters.get(&node)).copied();
                    let fixed = source.fixed && character.is_none();
                    if !(0.0..=1.0).contains(opacity) || (fixed && tone.is_some()) {
                        return Err(Error::Compile);
                    }
                    let (base, occurrence) = if let Some(original) =
                        shared_paints.and_then(|paints| paints.get(&node))
                    {
                        (addresses[*original].base_paint.ok_or(Error::Compile)?, id())
                    } else {
                        let target = id();
                        let base = id();
                        let occurrence = id();
                        origins.push((target, AuthoredColorOrigin::Use(node)));
                        anchor_targets.push((*role, target));
                        if let Some(paints) = &mut relation_reference {
                            if paints.len() == MAX_SECTION_ENTRIES_V1 as usize {
                                return Err(Error::ResourceExhausted);
                            }
                            paints.push((target, source.anchor));
                        }
                        if fixed {
                            let anchor = *sources[*role].get_or_insert_with(|| {
                                let anchor = id();
                                wire.source(anchor, source.anchor);
                                anchor
                            });
                            wire.fixed_target(target, anchor);
                        } else {
                            wire.authored_target(
                                target,
                                source,
                                options
                                    .and_then(|o| o.role_limits.get(role))
                                    .copied()
                                    .unwrap_or_default(),
                                ApplicationAppearance {
                                    clean_radius: options
                                        .and_then(|o| o.clean_radii.get(&node))
                                        .copied(),
                                    palette: options
                                        .and_then(|o| o.role_palettes.get(role))
                                        .map(|palette| palette.as_slice()),
                                    occurrence,
                                    kind: ColorAppearanceV1::new(
                                        reference,
                                        preference(node, *role, character.is_some()),
                                    ),
                                    character,
                                    tone: if options.is_some_and(|o| {
                                        o.reference_tones.contains(&node)
                                            || (reference
                                                && tone.is_none()
                                                && o.application_matches.get(&node)
                                                    == Some(&ColorMatch::Visible))
                                    }) {
                                        ApplicationTone::Reference
                                    } else {
                                        tone.as_ref().map_or(
                                            ApplicationTone::Automatic,
                                            ApplicationTone::Curve,
                                        )
                                    },
                                },
                                &addresses,
                            )?;
                            targets.push(target);
                        }
                        wire.solid_paint(base, target);
                        (base, occurrence)
                    };
                    addresses[node].base_paint = Some(base);
                    origins.push((occurrence, AuthoredColorOrigin::Use(node)));
                    let mut paint = base;
                    let first_port = options.and_then(|o| o.opacity_ports.get(&node)).copied();
                    let factors = options.and_then(|o| o.opacity_factors.get(&node));
                    for (port, reference) in std::iter::once((first_port, *opacity)).chain(
                        factors
                            .into_iter()
                            .flatten()
                            .map(|&(port, value)| (Some(port), value)),
                    ) {
                        let alpha = if let Some(port) = port {
                            let (alpha, original) =
                                *managed_alpha.entry(port).or_insert_with(|| {
                                    let alpha = id();
                                    wire.opacity_input(alpha, reference);
                                    if let Some(choice) =
                                        options.and_then(|o| o.selected_opacities.get(&port))
                                    {
                                        selected_opacities.push((alpha, choice));
                                        selected_opacity_ports.push((port, alpha));
                                        return (alpha, choice.preferred());
                                    }
                                    opacity_ports.push((port, alpha));
                                    (alpha, reference)
                                });
                            if !(0.0..=1.0).contains(&reference) || original != reference {
                                return Err(Error::Compile);
                            }
                            alpha
                        } else if reference < 1.0 {
                            let alpha = id();
                            wire.opacity_input(alpha, reference);
                            alpha
                        } else {
                            continue;
                        };
                        let outer = id();
                        wire.opacity_paint(outer, paint, alpha);
                        paint = outer;
                    }
                    let parent = &mut addresses[*backdrop];
                    let surface = if let Some(surface) = parent.surface {
                        surface
                    } else {
                        let surface = id();
                        wire.occurrence_surface(surface, parent.occurrence.ok_or(Error::Compile)?);
                        parent.surface = Some(surface);
                        surface
                    };
                    wire.source_over_occurrence(occurrence, paint, surface, 0.0, 0.0, 0);
                    addresses[node].paint = Some(paint);
                    addresses[node].occurrence = Some(occurrence);
                    if let Some(criterion) = contrast {
                        let tag = Wcag22CriterionV1::ALL
                            .iter()
                            .position(|c| c == criterion)
                            .ok_or(Error::Compile)? as u8
                            + 1;
                        let constraint = id();
                        wire.wcag22_visible_unary(true, constraint, occurrence, tag);
                        origins.push((constraint, AuthoredColorOrigin::Contrast(node)));
                    }
                }
            }
        }
        for (_, relation) in self
            .relations
            .iter()
            .enumerate()
            .filter(|(i, _)| reachable.relations[*i])
        {
            let (tag, origin) = match relation {
                AuthoredColorRelation::LightnessOrder {
                    members,
                    allow_ties,
                }
                | AuthoredColorRelation::ContrastOrder {
                    members,
                    allow_ties,
                } => {
                    let (tag, origin): (_, fn([usize; 2]) -> AuthoredColorOrigin) = match relation {
                        AuthoredColorRelation::ContrastOrder { .. } => (
                            KIND_VISIBLE_CONTRAST_ORDER,
                            AuthoredColorOrigin::ContrastOrder,
                        ),
                        _ => (
                            KIND_VISIBLE_LIGHTNESS_ORDER,
                            AuthoredColorOrigin::LightnessOrder,
                        ),
                    };
                    if members.len() - 1
                        > (MAX_SECTION_ENTRIES_V1 as usize)
                            .saturating_sub(wire.hard_constraints_count)
                    {
                        return Err(Error::ResourceExhausted);
                    }
                    for pair in members.windows(2) {
                        let constraint = id();
                        let entry = wire.authored_relation(constraint, tag, pair, &addresses)?;
                        entry.push(u8::from(*allow_ties));
                        origins.push((constraint, origin([pair[0], pair[1]])));
                    }
                    continue;
                }
                AuthoredColorRelation::BackdropSeparationFromReference { application, .. } => {
                    if !reference {
                        return Err(Error::Compile);
                    }
                    (
                        KIND_REFERENCE_BACKDROP_SEPARATION,
                        AuthoredColorOrigin::BackdropSeparation(*application),
                    )
                }
                AuthoredColorRelation::Separate { members, .. } => (
                    KIND_VISIBLE_PAIR_SEPARATION,
                    AuthoredColorOrigin::Separation(*members),
                ),
                AuthoredColorRelation::SeparateFromReference { members } => {
                    if !reference {
                        return Err(Error::Compile);
                    }
                    (
                        KIND_REFERENCE_PAIR_SEPARATION,
                        AuthoredColorOrigin::Separation(*members),
                    )
                }
                AuthoredColorRelation::Hierarchy(members) => {
                    if members.len() > MAX_SECTION_ENTRIES_V1 as usize {
                        return Err(Error::ResourceExhausted);
                    }
                    (
                        KIND_TONAL_HIERARCHY,
                        AuthoredColorOrigin::Hierarchy(members.clone()),
                    )
                }
            };
            let constraint = id();
            let entry = wire.authored_relation(constraint, tag, relation.members(), &addresses)?;
            match relation {
                AuthoredColorRelation::Separate {
                    minimum, maximum, ..
                } => {
                    push_f64_bits(entry, *minimum);
                    push_f64_bits(entry, *maximum);
                }
                AuthoredColorRelation::BackdropSeparationFromReference {
                    minimum_factor,
                    maximum_factor,
                    ..
                } => {
                    let factors =
                        ReferenceSeparationFactorsV1::new(*minimum_factor, *maximum_factor)
                            .ok_or(Error::Compile)?;
                    for factor in factors.values() {
                        push_f64_bits(entry, factor);
                    }
                }
                _ => {}
            }
            origins.push((constraint, origin));
        }
        let mut selection_tag = if reference { 7_u16 } else { 5_u16 };
        if !opacity_ports.is_empty() {
            selection_tag |= super::MATERIAL_PORTS_FLAG_V3;
        }
        if !selected_opacities.is_empty() {
            selection_tag |= super::MATERIAL_CHOICES_FLAG_V3;
        }
        if relation_reference.is_some() {
            selection_tag |= RELATION_REFERENCE_FLAG_V3;
        }
        let mut selection = selection_tag.to_le_bytes().to_vec();
        push_u32(&mut selection, targets.len() as u32);
        for target in targets {
            push_u32(&mut selection, target);
        }
        if reference {
            push_u32(&mut selection, references.len() as u32);
            for (port, value) in references {
                push_u32(&mut selection, port);
                selection.extend_from_slice(&value.bytes());
            }
        }
        if let Some(paints) = relation_reference {
            push_u32(&mut selection, paints.len() as u32);
            for (target, pigment) in paints {
                push_u32(&mut selection, target);
                selection.extend_from_slice(&pigment.bytes());
            }
        }
        if !opacity_ports.is_empty() {
            push_u32(&mut selection, opacity_ports.len() as u32);
            for &(_, port) in &opacity_ports {
                push_u32(&mut selection, port);
            }
        }
        if !selected_opacities.is_empty() {
            push_u32(&mut selection, selected_opacities.len() as u32);
            let mut remaining = MAX_SECTION_ENTRIES_V1 as usize;
            for (port, choice) in selected_opacities {
                push_u32(&mut selection, port);
                match &choice.alternatives {
                    OpacityAlternativesV1::Values(values) => {
                        remaining = remaining.checked_sub(values.len()).ok_or(Error::Compile)?;
                        selection.push(1);
                        push_u32(&mut selection, values.len() as u32);
                        for value in values.iter() {
                            push_f64_bits(&mut selection, value.value());
                        }
                    }
                    OpacityAlternativesV1::Unorm8 { through, .. } => {
                        selection.extend([2, *through])
                    }
                }
            }
        }
        let mut output_slots = Vec::new();
        for (node, &is_output) in reachable.exported.iter().enumerate() {
            if is_output {
                let slot = id();
                wire.output(slot, addresses[node].paint.ok_or(Error::Compile)?);
                output_slots.push((node, slot));
            }
        }
        let bytes = wire
            .finish_with_selection(PROGRAM_WIRE_VERSION_V3, 1, &selection)
            .map_err(|_| Error::ResourceExhausted)?;
        let occurrences = if include_occurrences {
            addresses
                .into_iter()
                .enumerate()
                .filter_map(|(node, address)| address.occurrence.map(|id| (node, id)))
                .collect()
        } else {
            Vec::new()
        };
        Ok(EncodedColorGraph {
            composition: EncodedColorComposition {
                bytes,
                inputs,
                outputs: output_slots,
                origins,
            },
            occurrences,
            anchor_targets,
            opacity_ports,
            selected_opacity_ports,
        })
    }
}

impl ProgramWireBuilderV1 {
    fn authored_relation(
        &mut self,
        constraint: u32,
        tag: u8,
        members: &[usize],
        addresses: &[Addresses],
    ) -> Result<&mut Vec<u8>, Error> {
        let entry = self.constraint_section(true);
        push_u32(entry, constraint);
        entry.push(tag);
        if tag == KIND_TONAL_HIERARCHY {
            push_u32(entry, members.len() as u32);
        }
        for &member in members {
            push_u32(entry, addresses[member].occurrence.ok_or(Error::Compile)?);
        }
        Ok(entry)
    }

    fn authored_target(
        &mut self,
        target: u32,
        role: &AuthoredColorRole,
        limits: AuthoredRoleLimits,
        appearance: ApplicationAppearance<'_>,
        addresses: &[Addresses],
    ) -> Result<(), Error> {
        let out = &mut self.targets;
        push_u32(out, target);
        let kind = appearance.character.map(|character| character.0);
        out.push(match kind {
            None => 4,
            Some(AuthoredCharacterKind::Fraction { .. }) => 5,
            Some(AuthoredCharacterKind::Sample { .. }) => 6,
        });
        out.extend_from_slice(&role.anchor.bytes());
        match kind {
            Some(AuthoredCharacterKind::Fraction { strength, at }) => {
                push_f64_bits(out, strength);
                out.push(u8::from(at.is_some()));
                if let Some(at) = at {
                    out.extend_from_slice(&at.bytes());
                }
            }
            Some(AuthoredCharacterKind::Sample { sample, from }) => {
                let reference = from.unwrap_or(role.anchor);
                crate::color_intent::DerivedCharacterV1::from_sample(
                    role.anchor,
                    reference,
                    sample,
                )
                .map_err(|_| Error::Compile)?;
                out.extend_from_slice(&reference.bytes());
                out.extend_from_slice(&sample.bytes());
            }
            None => {}
        }
        if let Some(colors) = appearance.palette {
            out.push(2);
            push_u32(out, colors.len() as u32);
            for color in colors {
                out.extend_from_slice(&color.bytes());
            }
        } else {
            out.push(u8::from(role.neutral));
        }
        let identity = limits.identity;
        let clean = u8::from(appearance.clean_radius.is_some()) * 16;
        let full_change = u8::from(limits.max_change == Some(AuthoredRoleLimits::MAX_CHANGE)) * 64;
        out.push(identity.mask() | clean | full_change);
        if let Some(hue) = identity.hue_deviation {
            push_f64_bits(out, hue);
        }
        for [low, high] in [identity.chroma.map(|c| c.bounds()), identity.lightness]
            .into_iter()
            .flatten()
        {
            push_f64_bits(out, low);
            push_f64_bits(out, high);
        }
        if let Some(radius) = appearance.clean_radius {
            push_f64_bits(out, radius);
        }
        push_f64_bits(
            out,
            limits.max_change.unwrap_or(AuthoredRoleLimits::MAX_CHANGE),
        );
        out.push(appearance.kind as u8);
        push_u32(out, appearance.occurrence);
        if let ApplicationTone::Curve(curve) = appearance.tone {
            if curve.stops.len() > MAX_SECTION_ENTRIES_V1 as usize {
                return Err(Error::ResourceExhausted);
            }
            let sampled = curve
                .stops
                .iter()
                .flatten()
                .any(|v| matches!(v, ColorToneCoordinate::Swatch(_)));
            out.push(if curve.input.is_some() { 1 } else { 2 } + if sampled { 2 } else { 0 });
            if let Some(input) = curve.input {
                push_u32(out, addresses[input].port.ok_or(Error::Compile)?);
            }
            push_u32(out, curve.stops.len() as u32);
            for point in &curve.stops {
                if sampled {
                    let swatch = |v| u8::from(matches!(v, ColorToneCoordinate::Swatch(_)));
                    out.push(swatch(point[0]) | (swatch(point[1]) << 1));
                }
                for &value in point {
                    match value {
                        ColorToneCoordinate::Lightness(l) => push_f64_bits(out, l),
                        ColorToneCoordinate::Swatch(rgb) => out.extend_from_slice(&rgb.bytes()),
                    }
                }
            }
        } else {
            out.push(if matches!(appearance.tone, ApplicationTone::Reference) {
                5
            } else {
                0
            });
        }
        self.targets_count += 1;
        Ok(())
    }
}
