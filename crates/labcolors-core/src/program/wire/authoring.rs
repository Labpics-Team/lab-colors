//! Канонический V3 для семантической декларации. Адреса назначаются только
//! достижимым применениям, после выбора экспортов и замыкания отношений.
use super::{
    KIND_TONAL_HIERARCHY, KIND_VISIBLE_PAIR_SEPARATION, MAX_SECTION_ENTRIES_V1,
    PROGRAM_WIRE_VERSION_V3, ProgramWireBuilderV1, push_f64_bits, push_u32,
};
use crate::Srgb8;
use crate::program_wire::ProgramRuntimeErrorV1 as Error;
use crate::wcag22::Wcag22CriterionV1;

#[derive(Debug, Clone, Copy)]
/// Исходный характер, общий для локальных применений одной роли.
pub struct AuthoredColorRole {
    /// Опорный цвет в encoded sRGB8.
    pub anchor: Srgb8,
    /// Закрепляет физическую краску роли.
    pub fixed: bool,
    /// Ограничивает адаптивную краску серой осью.
    pub neutral: bool,
}

#[derive(Debug, Clone, Copy)]
/// Координата тональной кривой в Oklab L.
pub enum ColorToneCoordinate {
    /// Нормированная светлота в диапазоне [0, 1].
    Lightness(f64),
    /// Цветовой образец, чью светлоту вычисляет Core.
    Swatch(Srgb8),
}

#[derive(Debug, Clone)]
/// Предпочтительная светлота в зависимости от подложки или явного входа.
pub struct AuthoredToneCurve {
    /// None reads the actual visible backdrop of this use.
    pub input: Option<usize>,
    /// Упорядоченные пары входной и желаемой светлоты.
    pub stops: Vec<[ColorToneCoordinate; 2]>,
}

#[derive(Debug)]
/// Реальная поверхность или применение роли к уже объявленной поверхности.
pub enum AuthoredColorNode {
    /// Внешняя наблюдаемая поверхность.
    Input {
        /// Имя поверхности в приложении.
        name: String,
        /// Исходное значение для reference-композиции.
        reference: Option<Srgb8>,
    },
    /// Одно физическое применение роли на собственной подложке.
    Use {
        /// Индекс записи в графе ролей.
        role: usize,
        /// Индекс предшествующего входа или видимого применения.
        backdrop: usize,
        /// Непрозрачность материала от нуля до единицы.
        opacity: f64,
        /// Обязательная проверка читаемости этого применения.
        contrast: Option<Wcag22CriterionV1>,
        /// Предпочтительная светлота этого применения.
        tone: Option<AuthoredToneCurve>,
    },
}

#[derive(Debug)]
/// Условие над видимыми цветами нескольких применений.
pub enum AuthoredColorRelation {
    /// Включённый диапазон расстояния в Oklab.
    Separate {
        /// Два различных применения.
        members: [usize; 2],
        /// Нижняя граница расстояния.
        minimum: f64,
        /// Верхняя граница расстояния.
        maximum: f64,
    },
    /// Порядок исходной тональной силы применений на общей подложке.
    Hierarchy(Vec<usize>),
}

impl AuthoredColorRelation {
    fn members(&self) -> &[usize] {
        match self {
            Self::Separate { members, .. } => members,
            Self::Hierarchy(members) => members,
        }
    }
}

#[derive(Debug, Default)]
/// Декларация композиции до назначения wire-адресов.
pub struct AuthoredColorGraph {
    /// Исходные цветовые роли.
    pub roles: Vec<AuthoredColorRole>,
    /// Входы и локальные применения в порядке объявления.
    pub nodes: Vec<AuthoredColorNode>,
    /// Связи между применениями.
    pub relations: Vec<AuthoredColorRelation>,
}

/// Node indices refer to the author's declaration; slots belong to these bytes.
pub struct EncodedColorComposition {
    /// Полная программа LCPW V3.
    pub bytes: Vec<u8>,
    /// Индексы входных узлов в порядке схемы наблюдения.
    pub inputs: Vec<usize>,
    /// Пары из индекса применения и уникального слота программы.
    pub outputs: Vec<(usize, u32)>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Addresses {
    surface: Option<u32>,
    port: Option<u32>,
    occurrence: Option<u32>,
    paint: Option<u32>,
}

struct Reachable {
    nodes: Vec<bool>,
    relations: Vec<bool>,
    exported: Vec<bool>,
}

impl AuthoredColorGraph {
    fn reachable(&self, outputs: &[usize]) -> Result<Reachable, Error> {
        let limit = MAX_SECTION_ENTRIES_V1 as usize;
        if outputs.is_empty() {
            return Err(Error::Compile);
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

    /// Кодирует экспорты, их подложки, входы тональных кривых и связанные условия.
    pub fn encode(
        &self,
        outputs: &[usize],
        reference: bool,
    ) -> Result<EncodedColorComposition, Error> {
        let reachable = self.reachable(outputs)?;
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
                    if !(0.0..=1.0).contains(opacity) || (source.fixed && tone.is_some()) {
                        return Err(Error::Compile);
                    }
                    let target = id();
                    let base = id();
                    let occurrence = id();
                    if source.fixed {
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
                            occurrence,
                            reference,
                            tone.as_ref(),
                            &addresses,
                        )?;
                        targets.push(target);
                    }
                    wire.solid_paint(base, target);
                    let paint = if *opacity == 1.0 {
                        base
                    } else {
                        let alpha = id();
                        let paint = id();
                        wire.opacity_input(alpha, *opacity)
                            .opacity_paint(paint, base, alpha);
                        paint
                    };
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
                        wire.wcag22_visible_unary(true, id(), occurrence, tag);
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
            let section = wire.constraint_section(true);
            push_u32(section, id());
            match relation {
                AuthoredColorRelation::Separate {
                    members,
                    minimum,
                    maximum,
                } => {
                    section.push(KIND_VISIBLE_PAIR_SEPARATION);
                    for &member in members {
                        push_u32(section, addresses[member].occurrence.ok_or(Error::Compile)?);
                    }
                    push_f64_bits(section, *minimum);
                    push_f64_bits(section, *maximum);
                }
                AuthoredColorRelation::Hierarchy(members) => {
                    if members.len() > MAX_SECTION_ENTRIES_V1 as usize {
                        return Err(Error::ResourceExhausted);
                    }
                    section.push(KIND_TONAL_HIERARCHY);
                    push_u32(section, members.len() as u32);
                    for &member in members {
                        push_u32(section, addresses[member].occurrence.ok_or(Error::Compile)?);
                    }
                }
            }
        }
        let mut selection = (if reference { 7_u16 } else { 5_u16 })
            .to_le_bytes()
            .to_vec();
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
        Ok(EncodedColorComposition {
            bytes,
            inputs,
            outputs: output_slots,
        })
    }
}

impl ProgramWireBuilderV1 {
    fn authored_target(
        &mut self,
        target: u32,
        role: &AuthoredColorRole,
        occurrence: u32,
        reference: bool,
        tone: Option<&AuthoredToneCurve>,
        addresses: &[Addresses],
    ) -> Result<(), Error> {
        let out = &mut self.targets;
        push_u32(out, target);
        out.push(4);
        out.extend_from_slice(&role.anchor.bytes());
        out.extend_from_slice(&[u8::from(role.neutral), 0]); // identity is inferred by Core
        push_f64_bits(out, 2.0); // complete Oklab domain of the V3 colorTarget
        out.push(if reference { 2 } else { 1 });
        push_u32(out, occurrence);
        if let Some(curve) = tone {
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
            out.push(0);
        }
        self.targets_count += 1;
        Ok(())
    }
}
