//! Author handles and revision-bound readout for the native SDKs.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::program::{enter, runtime_error, storage};
use crate::{LabColorsError, ProgramRgb8, ProgramSnapshot, Wcag22Criterion};
use labcolors_core::{Srgb8, program_wire as core};
mod cleanliness;
mod composition;
mod diagnostics;
mod gradients;
mod opacity;
mod pixels;
mod raster;
mod role;
pub use cleanliness::*;
pub use composition::*;
use diagnostics::CompiledApplications;
pub use diagnostics::{ColorRequirement, ColorViolation, ColorViolationUse};
pub use gradients::*;
pub use opacity::*;
pub use pixels::{
    ColorDevicePixel, ColorObservedPixelRegion, ColorPixelArea, ColorPixelAxis, ColorPixelCoverage,
    ColorPixelGrid, ColorPixelPlacement, ColorPixelPlane, ColorPixelScene, ColorPixelViolation,
    ColorPlacedViolation, ColorUsePixel, resolve_pixel_scene_with_host_and_priority,
    resolve_pixel_scene_with_priority,
};
pub use raster::*;
use role::RoleKind;
pub use role::{ColorRange, ColorRoleOptions};

type Result<T> = std::result::Result<T, LabColorsError>;

impl From<ProgramRgb8> for Srgb8 {
    fn from(rgb: ProgramRgb8) -> Self {
        Self::new([rgb.red, rgb.green, rgb.blue])
    }
}

#[derive(Default)]
struct Declaration {
    graph: core::AuthoredColorGraph,
    options: core::AuthoredColorOptions,
    roles: HashSet<String>,
    inputs: HashSet<String>,
    opacity_names: HashMap<usize, (String, f64)>,
    next_material: usize,
}

#[derive(uniffi::Object)]
pub struct ColorSystem {
    declaration: Mutex<Declaration>,
    reference: Option<HashMap<String, ProgramRgb8>>,
    identity: Arc<()>,
}

#[uniffi::export(default(reference = None))]
pub fn colors(reference: Option<HashMap<String, ProgramRgb8>>) -> Arc<ColorSystem> {
    ColorSystem::new(reference, false)
}

/// Keep reference-derived separation and tonal hierarchy tied to the original palette.
#[uniffi::export]
pub fn colors_with_stable_relations(reference: HashMap<String, ProgramRgb8>) -> Arc<ColorSystem> {
    ColorSystem::new(Some(reference), true)
}

impl ColorSystem {
    fn new(reference: Option<HashMap<String, ProgramRgb8>>, stable_relations: bool) -> Arc<Self> {
        let mut draft = Declaration::default();
        draft.options.stable_relations = stable_relations;
        Arc::new(Self {
            declaration: Mutex::new(draft),
            reference,
            identity: Arc::new(()),
        })
    }
}

#[derive(uniffi::Object)]
pub struct ColorSurface {
    identity: Arc<()>,
    node: usize,
}

#[derive(Clone, uniffi::Object)]
pub struct ColorRole {
    clean_radius: Option<f64>,
    system: Arc<ColorSystem>,
    role: usize,
    character: Option<core::AuthoredColorCharacter>,
    target: Option<ColorMatch>,
}

pub use core::ColorMatch;

#[uniffi::remote(Enum)]
pub enum ColorMatch {
    Visible,
    Pigment,
}

/// Selects what this role will match on its next original applications.
#[uniffi::export]
pub fn matching_color(role: Arc<ColorRole>, target: ColorMatch) -> Arc<ColorRole> {
    Arc::new(ColorRole {
        target: Some(target),
        ..(*role).clone()
    })
}

#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum ColorRolePreference {
    HueAndChroma,
    Pigment,
}

/// The Swift and Kotlin role overloads forward here. The earlier exported role
/// method keeps its exact UniFFI signature for existing SDK consumers.
#[uniffi::export]
pub fn role_with_preference(
    system: Arc<ColorSystem>,
    name: String,
    anchor: ProgramRgb8,
    neutral: bool,
    prefer: ColorRolePreference,
) -> Result<Arc<ColorRole>> {
    system.role_with_options(
        name,
        anchor,
        ColorRoleOptions {
            neutral,
            prefer: Some(prefer),
            ..Default::default()
        },
    )
}

/// Limits Oklch chroma as a fraction of this role's current authored character.
#[uniffi::export(default(palette = None))]
pub fn role_with_relative_chroma(
    system: Arc<ColorSystem>,
    name: String,
    anchor: ProgramRgb8,
    chroma_relative: ColorRange,
    options: ColorRoleOptions,
    palette: Option<Vec<ProgramRgb8>>,
) -> Result<Arc<ColorRole>> {
    system.declare_role(
        name,
        anchor,
        RoleKind::Adaptive(options, Some(chroma_relative)),
        palette,
    )
}

/// Preserves the separation certified for these applications in the reference composition.
#[uniffi::export]
pub fn separate_reference_colors(
    system: Arc<ColorSystem>,
    left: Arc<ColorUse>,
    right: Arc<ColorUse>,
) -> Result<()> {
    let members = system.separation_members(&left, &right)?;
    if system.reference.is_none() {
        return Err(LabColorsError::new("color_invalid_definition", "separate"));
    }
    system
        .edit("separate")?
        .graph
        .relations
        .push(core::AuthoredColorRelation::SeparateFromReference { members });
    Ok(())
}

impl ColorSystem {
    fn separation_members(&self, left: &ColorUse, right: &ColorUse) -> Result<[usize; 2]> {
        self.local(&left.identity, "separate")?;
        self.local(&right.identity, "separate")?;
        if left.node == right.node {
            return Err(LabColorsError::new("color_invalid_definition", "separate"));
        }
        Ok([left.node, right.node])
    }
}

#[derive(uniffi::Object)]
pub struct ColorUse {
    identity: Arc<()>,
    node: usize,
}

/// Повторяет выбранные RGB на новой подложке. Явная opacity заменяет исходную.
#[uniffi::export(default(opacity = None, contrast = None))]
pub fn reapply_color(
    system: Arc<ColorSystem>,
    application: Arc<ColorUse>,
    surface: Arc<ColorSurface>,
    opacity: Option<f64>,
    contrast: Option<Wcag22Criterion>,
) -> Result<Arc<ColorUse>> {
    reapply(
        &system,
        &application,
        &surface,
        opacity.map(MaterialOpacity::Fixed),
        contrast,
    )
}

fn reapply(
    system: &ColorSystem,
    application: &ColorUse,
    surface: &ColorSurface,
    opacity: Option<MaterialOpacity<'_>>,
    contrast: Option<Wcag22Criterion>,
) -> Result<Arc<ColorUse>> {
    let op = "reapply";
    system.local(&application.identity, op)?;
    system.local(&surface.identity, op)?;
    let mut draft = system.edit(op)?;
    let core::AuthoredColorNode::Use {
        role,
        opacity: inherited,
        ..
    } = draft.graph.nodes[application.node]
    else {
        return Err(LabColorsError::new("program_internal_invariant", op));
    };
    let binding = match opacity {
        Some(value) => value.resolve(system, op)?,
        None => BoundOpacity::inherited(&draft.options, application.node, inherited),
    };
    let opacity = binding.reference;
    let node = draft.graph.nodes.len();
    binding.bind(&mut draft.options, node);
    draft.graph.nodes.push(core::AuthoredColorNode::Use {
        role,
        backdrop: surface.node,
        opacity,
        contrast: contrast.map(Wcag22Criterion::to_core),
        tone: None,
    });
    draft.options.shared_paints.insert(node, application.node);
    Ok(Arc::new(ColorUse {
        identity: system.identity.clone(),
        node,
    }))
}

#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum ColorToneValue {
    Lightness { value: f64 },
    Swatch { color: ProgramRgb8 },
}

impl From<ColorToneValue> for core::ColorToneCoordinate {
    fn from(value: ColorToneValue) -> Self {
        match value {
            ColorToneValue::Lightness { value } => Self::Lightness(value),
            ColorToneValue::Swatch { color } => Self::Swatch(color.into()),
        }
    }
}

#[derive(Clone, uniffi::Record)]
pub struct ColorToneStop {
    pub input: ColorToneValue,
    pub desired: ColorToneValue,
}

#[derive(uniffi::Record)]
pub struct ColorToneCurve {
    pub stops: Vec<ColorToneStop>,
    #[uniffi(default = None)]
    pub from: Option<Arc<ColorSurface>>,
}

enum ApplicationTone {
    Automatic,
    Curve(ColorToneCurve),
    Reference,
}

impl From<Option<ColorToneCurve>> for ApplicationTone {
    fn from(curve: Option<ColorToneCurve>) -> Self {
        curve.map_or(Self::Automatic, Self::Curve)
    }
}

impl ColorSystem {
    fn edit(&self, op: &str) -> Result<MutexGuard<'_, Declaration>> {
        enter(&self.declaration, op, "color_busy")
    }

    fn local(&self, identity: &Arc<()>, op: &str) -> Result<()> {
        if Arc::ptr_eq(&self.identity, identity) {
            Ok(())
        } else {
            Err(LabColorsError::new("color_foreign_reference", op))
        }
    }

    fn declare_role(
        self: &Arc<Self>,
        name: String,
        anchor: ProgramRgb8,
        kind: RoleKind,
        palette: Option<Vec<ProgramRgb8>>,
    ) -> Result<Arc<ColorRole>> {
        let op = match kind {
            RoleKind::Fixed => "fixed",
            RoleKind::Adaptive(..) => "role",
        };
        let palette = palette
            .map(|colors| {
                core::AuthoredPigmentPalette::new(colors.into_iter().map(Srgb8::from).collect())
                    .map_err(|_| {
                        LabColorsError::new("color_invalid_definition", "role_from_palette")
                    })
            })
            .transpose()?;
        let source = Srgb8::from(anchor);
        let (neutral, prefer, limits) = match kind {
            RoleKind::Fixed => (false, None, None),
            RoleKind::Adaptive(options, relative) => {
                if palette.is_some() && options.neutral {
                    return Err(LabColorsError::new(
                        "color_invalid_definition",
                        "role_from_palette",
                    ));
                }
                let limits = options.limits(relative)?;
                if let Some(limits) = limits {
                    limits
                        .validate_for_domain(source, options.neutral, palette.is_some())
                        .map_err(|_| LabColorsError::new("color_invalid_definition", op))?;
                }
                (options.neutral, options.prefer, limits)
            }
        };
        let mut draft = self.edit(op)?;
        if name.is_empty() || !draft.roles.insert(name.clone()) {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        let role = draft.graph.roles.len();
        if let Some(palette) = palette {
            draft.options.role_palettes.insert(role, palette);
        }
        if let Some(limits) = limits {
            draft.options.role_limits.insert(role, limits);
        }
        if let Some(prefer) = prefer {
            let value = match prefer {
                ColorRolePreference::HueAndChroma => core::ColorRolePreference::HueAndChroma,
                ColorRolePreference::Pigment => core::ColorRolePreference::Pigment,
            };
            draft.options.role_preferences.insert(role, value);
        }
        draft.graph.roles.push(core::AuthoredColorRole {
            name,
            anchor: source,
            fixed: matches!(kind, RoleKind::Fixed),
            neutral,
        });
        Ok(Arc::new(ColorRole {
            system: self.clone(),
            role,
            character: None,
            clean_radius: None,
            target: None,
        }))
    }
}

#[uniffi::export]
impl ColorSystem {
    pub fn surface(self: Arc<Self>, name: String) -> Result<Arc<ColorSurface>> {
        let op = "surface";
        let mut draft = self.edit(op)?;
        if name.is_empty() || !draft.inputs.insert(name.clone()) {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        let node = draft.graph.nodes.len();
        let reference = self
            .reference
            .as_ref()
            .and_then(|values| values.get(&name))
            .copied()
            .map(Into::into);
        draft
            .graph
            .nodes
            .push(core::AuthoredColorNode::Input { name, reference });
        drop(draft);
        Ok(Arc::new(ColorSurface {
            identity: self.identity.clone(),
            node,
        }))
    }

    #[uniffi::method(default(neutral = false))]
    pub fn role(
        self: Arc<Self>,
        name: String,
        anchor: ProgramRgb8,
        neutral: bool,
    ) -> Result<Arc<ColorRole>> {
        self.role_with_options(
            name,
            anchor,
            ColorRoleOptions {
                neutral,
                ..Default::default()
            },
        )
    }
    pub fn role_with_options(
        self: Arc<Self>,
        name: String,
        anchor: ProgramRgb8,
        options: ColorRoleOptions,
    ) -> Result<Arc<ColorRole>> {
        self.declare_role(name, anchor, RoleKind::Adaptive(options, None), None)
    }
    /// Limits the adaptive source to exact, authored RGB8 pigments.
    pub fn role_from_palette(
        self: Arc<Self>,
        name: String,
        anchor: ProgramRgb8,
        colors: Vec<ProgramRgb8>,
        options: ColorRoleOptions,
    ) -> Result<Arc<ColorRole>> {
        self.declare_role(
            name,
            anchor,
            RoleKind::Adaptive(options, None),
            Some(colors),
        )
    }

    pub fn fixed(self: Arc<Self>, name: String, anchor: ProgramRgb8) -> Result<Arc<ColorRole>> {
        self.declare_role(name, anchor, RoleKind::Fixed, None)
    }

    pub fn separate(
        &self,
        left: Arc<ColorUse>,
        right: Arc<ColorUse>,
        minimum: f64,
        maximum: f64,
    ) -> Result<()> {
        let op = "separate";
        let members = self.separation_members(&left, &right)?;
        if !(0.0..=maximum).contains(&minimum) || !(0.0..=2.0).contains(&maximum) {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        self.edit(op)?
            .graph
            .relations
            .push(core::AuthoredColorRelation::Separate {
                members,
                minimum,
                maximum,
            });
        Ok(())
    }

    pub fn preserve_backdrop_separation(
        &self,
        application: Arc<ColorUse>,
        minimum_factor: f64,
        maximum_factor: f64,
    ) -> Result<()> {
        let op = "preserveBackdropSeparation";
        self.local(&application.identity, op)?;
        if self.reference.is_none()
            || !(0.0..=1.0).contains(&minimum_factor)
            || !maximum_factor.is_finite()
            || maximum_factor < 1.0
        {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        self.edit(op)?.graph.relations.push(
            core::AuthoredColorRelation::BackdropSeparationFromReference {
                application: application.node,
                minimum_factor,
                maximum_factor,
            },
        );
        Ok(())
    }

    #[uniffi::method(default(allow_ties = false))]
    pub fn order_by_lightness(&self, uses: Vec<Arc<ColorUse>>, allow_ties: bool) -> Result<()> {
        let op = "orderByLightness";
        let members = self.ordered_members(uses, op)?;
        self.edit(op)?
            .graph
            .relations
            .push(core::AuthoredColorRelation::LightnessOrder {
                members,
                allow_ties,
            });
        Ok(())
    }

    #[uniffi::method(default(allow_ties = false))]
    pub fn order_by_contrast(&self, uses: Vec<Arc<ColorUse>>, allow_ties: bool) -> Result<()> {
        let op = "orderByContrast";
        let members = self.ordered_members(uses, op)?;
        self.edit(op)?
            .graph
            .relations
            .push(core::AuthoredColorRelation::ContrastOrder {
                members,
                allow_ties,
            });
        Ok(())
    }

    pub fn preserve_tonal_hierarchy(&self, uses: Vec<Arc<ColorUse>>) -> Result<()> {
        let op = "preserveTonalHierarchy";
        for u in &uses {
            self.local(&u.identity, op)?;
        }
        let mut draft = self.edit(op)?;
        let mut members = Vec::with_capacity(uses.len());
        let mut seen = HashSet::new();
        let mut shared_backdrop = None;
        if self.reference.is_none() || uses.len() < 2 {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        for u in uses {
            let core::AuthoredColorNode::Use { backdrop, .. } = draft.graph.nodes[u.node] else {
                return Err(LabColorsError::new("program_internal_invariant", op));
            };
            if !seen.insert(u.node) || *shared_backdrop.get_or_insert(backdrop) != backdrop {
                return Err(LabColorsError::new("color_invalid_definition", op));
            }
            members.push(u.node);
        }
        draft
            .graph
            .relations
            .push(core::AuthoredColorRelation::Hierarchy(members));
        Ok(())
    }

    pub fn compile(&self, outputs: Vec<Arc<ColorUse>>) -> Result<Arc<ColorProgram>> {
        self.compile_outputs(outputs, None)
    }
}

impl ColorSystem {
    fn ordered_members(&self, uses: Vec<Arc<ColorUse>>, op: &'static str) -> Result<Vec<usize>> {
        let mut members = Vec::with_capacity(uses.len());
        let mut seen = HashSet::new();
        for application in uses {
            self.local(&application.identity, op)?;
            if !seen.insert(application.node) {
                return Err(LabColorsError::new("color_invalid_definition", op));
            }
            members.push(application.node);
        }
        if members.len() < 2 {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        Ok(members)
    }

    fn compile_outputs(
        &self,
        outputs: Vec<Arc<ColorUse>>,
        material_field: Option<(String, HashMap<usize, core::ProgramByteOpacityV1>)>,
    ) -> Result<Arc<ColorProgram>> {
        let op = "compileColors";
        let nodes = outputs
            .iter()
            .map(|u| {
                self.local(&u.identity, op)?;
                Ok(u.node)
            })
            .collect::<Result<Vec<_>>>()?;
        let draft = self.edit(op)?;
        if self
            .reference
            .as_ref()
            .is_some_and(|values| values.keys().any(|name| !draft.inputs.contains(name)))
        {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        let mut encoded = draft
            .graph
            .encode_with_options(&nodes, self.reference.is_some(), &draft.options)
            .map_err(|e| runtime_error(e, op))?;
        let mut inputs = Vec::with_capacity(encoded.composition.inputs.len());
        for &node in &encoded.composition.inputs {
            let core::AuthoredColorNode::Input { name, .. } = &draft.graph.nodes[node] else {
                return Err(LabColorsError::new("program_internal_invariant", op));
            };
            inputs.push(name.clone());
        }
        let bytes = std::mem::take(&mut encoded.composition.bytes);
        let (coordinate, mut directions) = material_field
            .map(|(name, bindings)| (Some(name), bindings))
            .unwrap_or_default();
        let mut bindings = Vec::with_capacity(directions.len());
        let mut reference_opacities = HashMap::new();
        let mut opacity_inputs = Vec::new();
        for &(port, id) in &encoded.opacity_ports {
            if let Some(direction) = directions.remove(&port) {
                bindings.push((id, direction));
            } else {
                let (name, alpha) = &draft.opacity_names[&port];
                opacity_inputs.push((name.clone(), id));
                if self.reference.is_some() {
                    reference_opacities.insert(name.clone(), *alpha);
                }
            }
        }
        if !directions.is_empty() {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        let raster = self.reference.as_ref().map(|source| {
            ColorCompositionContext::reference(
                inputs
                    .iter()
                    .map(|name| (name.clone(), source[name]))
                    .collect(),
                reference_opacities,
            )
        });
        let applications = CompiledApplications::new(
            self.identity.clone(),
            &draft.graph,
            encoded,
            coordinate,
            inputs,
            &nodes,
        )?;
        drop(draft);
        let owner = if bindings.is_empty() {
            core::compile_program_wire_owned(bytes)
        } else {
            core::compile_color_program_with_byte_material(&bytes, &bindings)
        }
        .map_err(|e| runtime_error(e, op))?;
        let session = owner.instantiate(1).map_err(|e| runtime_error(e, op))?;
        Ok(Arc::new(ColorProgram {
            session: Mutex::new((session, 0)),
            outputs: outputs.into(),
            raster,
            opacity_inputs: opacity_inputs.into(),
            applications: Arc::new(applications),
        }))
    }
}

#[uniffi::export]
impl ColorRole {
    /// Prefer a clean paint within this Oklab distance without rejecting other feasible paints.
    pub fn prefer_clean(&self, within: f64) -> Result<Arc<ColorRole>> {
        if !(within > 0.0 && within <= 2.0) {
            return Err(LabColorsError::new(
                "color_invalid_definition",
                "preferClean",
            ));
        }
        Ok(Arc::new(Self {
            clean_radius: Some(within),
            ..self.clone()
        }))
    }

    /// Reuses the original pigment for subsequent applications without changing the role.
    /// `at` supplies only the reference lightness; the local tone policy still applies.
    #[uniffi::method(default(at = None))]
    pub fn with_character(&self, strength: f64, at: Option<ProgramRgb8>) -> Result<Arc<ColorRole>> {
        let character = core::AuthoredColorCharacter::new(strength, at.map(Into::into))
            .map_err(|_| LabColorsError::new("color_invalid_definition", "withCharacter"))?;
        Ok(Arc::new(Self {
            character: Some(character),
            ..self.clone()
        }))
    }

    /// Follow edits to the role's pigment using an approved physical paint as the reference.
    #[uniffi::method(default(from = None))]
    pub fn with_character_sample(
        &self,
        sample: ProgramRgb8,
        from: Option<ProgramRgb8>,
    ) -> Arc<ColorRole> {
        Arc::new(Self {
            character: Some(core::AuthoredColorCharacter::from_sample(
                sample.into(),
                from.map(Into::into),
            )),
            ..self.clone()
        })
    }

    #[uniffi::method(default(opacity = 1.0, contrast = None, tone = None))]
    pub fn on(
        &self,
        surface: Arc<ColorSurface>,
        opacity: f64,
        contrast: Option<Wcag22Criterion>,
        tone: Option<ColorToneCurve>,
    ) -> Result<Arc<ColorUse>> {
        self.apply(
            surface,
            MaterialOpacity::Fixed(opacity),
            contrast,
            tone.into(),
        )
    }

    #[uniffi::method(default(opacity = 1.0, contrast = None))]
    pub fn on_reference_tone(
        &self,
        surface: Arc<ColorSurface>,
        opacity: f64,
        contrast: Option<Wcag22Criterion>,
    ) -> Result<Arc<ColorUse>> {
        self.apply(
            surface,
            MaterialOpacity::Fixed(opacity),
            contrast,
            ApplicationTone::Reference,
        )
    }
}

impl ColorRole {
    fn apply(
        &self,
        surface: Arc<ColorSurface>,
        opacity: MaterialOpacity<'_>,
        contrast: Option<Wcag22Criterion>,
        tone: ApplicationTone,
    ) -> Result<Arc<ColorUse>> {
        let op = "on";
        self.system.local(&surface.identity, op)?;
        let binding = opacity.resolve(&self.system, op)?;
        let opacity = binding.reference;
        let mut draft = self.system.edit(op)?;
        if (!matches!(tone, ApplicationTone::Automatic)
            || self.target == Some(ColorMatch::Visible)
            || self.clean_radius.is_some())
            && draft.graph.roles[self.role].fixed
            && self.character.is_none()
        {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        let node = draft.graph.nodes.len();
        let curve = match tone {
            ApplicationTone::Automatic => None,
            ApplicationTone::Reference => {
                if self.system.reference.is_none() {
                    return Err(LabColorsError::new("color_invalid_definition", op));
                }
                if self.target == Some(ColorMatch::Pigment)
                    || (self.target.is_none()
                        && matches!(
                            draft.options.role_preferences.get(&self.role),
                            Some(core::ColorRolePreference::Pigment)
                        ))
                {
                    return Err(LabColorsError::new(
                        "color_invalid_definition",
                        "on_reference_tone: pigment role",
                    ));
                }
                draft.options.reference_tones.insert(node);
                None
            }
            ApplicationTone::Curve(curve) => {
                if let Some(input) = curve.from.as_ref() {
                    self.system.local(&input.identity, op)?;
                    if !matches!(
                        draft.graph.nodes[input.node],
                        core::AuthoredColorNode::Input { .. }
                    ) {
                        return Err(LabColorsError::new("color_invalid_definition", op));
                    }
                }
                Some(core::AuthoredToneCurve {
                    input: curve.from.map(|s| s.node),
                    stops: curve
                        .stops
                        .into_iter()
                        .map(|s| [s.input.into(), s.desired.into()])
                        .collect(),
                })
            }
        };
        binding.bind(&mut draft.options, node);
        if let Some(radius) = self.clean_radius {
            draft.options.clean_radii.insert(node, radius);
        }
        if let Some(target) = self.target {
            draft.options.application_matches.insert(node, target);
        }
        if let Some(character) = self.character {
            draft.options.characters.insert(node, character);
        }
        draft.graph.nodes.push(core::AuthoredColorNode::Use {
            role: self.role,
            backdrop: surface.node,
            opacity,
            contrast: contrast.map(Wcag22Criterion::to_core),
            tone: curve,
        });
        Ok(Arc::new(ColorUse {
            identity: self.system.identity.clone(),
            node,
        }))
    }
}

#[uniffi::export]
impl ColorUse {
    /// The visible result of this use can be the backdrop of another application.
    pub fn surface(&self) -> Arc<ColorSurface> {
        Arc::new(ColorSurface {
            identity: self.identity.clone(),
            node: self.node,
        })
    }
    /// Compares the declaration even across independently returned SDK handles.
    pub fn same_as(&self, other: Arc<ColorUse>) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity) && self.node == other.node
    }
}

#[derive(uniffi::Object)]
pub struct ColorProgram {
    session: Mutex<(core::ProgramSessionV1, u64)>,
    outputs: Arc<[Arc<ColorUse>]>,
    raster: Option<Arc<ColorCompositionContext>>,
    opacity_inputs: Arc<[(String, u32)]>,
    applications: Arc<CompiledApplications>,
}

#[derive(uniffi::Object)]
pub struct ColorFrame {
    snapshot: Arc<ProgramSnapshot>,
    applications: Arc<CompiledApplications>,
    missing_inputs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ColorPaint {
    pub rgb: ProgramRgb8,
    pub opacity: f64,
}

#[derive(uniffi::Record)]
pub struct ColorUpdate {
    pub accepted: bool,
    /// Снимок предложения, включая свидетельство отказа. Только accepted означает установку.
    pub frame: Arc<ColorFrame>,
}

#[uniffi::export]
impl ColorFrame {
    /// Name of the material coordinate declared by this program.
    pub fn material_coordinate(&self) -> Option<String> {
        self.applications.material_coordinate.clone()
    }
    pub fn snapshot(&self) -> Arc<ProgramSnapshot> {
        self.snapshot.clone()
    }
    pub fn state(&self) -> String {
        if self.snapshot.inner.state() == core::ProgramSnapshotStateV1::Ready
            && !self.snapshot.inner.field_assessments().is_empty()
        {
            "modeled".into()
        } else {
            self.snapshot.state()
        }
    }
    /// Core's reason for an incomplete frame, shared with its low-level snapshot.
    pub fn reason(&self) -> Option<String> {
        self.snapshot.reason()
    }
    pub fn missing_inputs(&self) -> Vec<String> {
        self.missing_inputs.clone()
    }
    #[uniffi::method(default(application = None))]
    pub fn violations(&self, application: Option<Arc<ColorUse>>) -> Result<Vec<ColorViolation>> {
        self.applications.violations(
            self.snapshot.inner.diagnostics(),
            application.as_deref(),
            |_, violation| Ok(violation),
        )
    }
    pub fn paint(&self, application: Arc<ColorUse>) -> Result<Option<ColorPaint>> {
        let op = "paint";
        if !Arc::ptr_eq(&self.applications.identity, &application.identity) {
            return Err(LabColorsError::new("color_foreign_reference", op));
        }
        let slot = self
            .applications
            .slots
            .get(&application.node)
            .ok_or_else(|| LabColorsError::new("color_unexported_use", op))?;
        self.ready_outputs()
            .map(|outputs| Self::paint_for_slot(outputs, *slot, op))
            .transpose()
    }

    /// All paints in compile(outputs) order, including repeats, from this frame only.
    pub fn copy_paints(&self) -> Result<Option<Vec<ColorPaint>>> {
        let Some(outputs) = self.ready_outputs() else {
            return Ok(None);
        };
        let slots = &self.applications.ordered_slots;
        let mut paints = storage(slots.len(), "copyPaints")?;
        for &slot in slots {
            paints.push(Self::paint_for_slot(outputs, slot, "copyPaints")?);
        }
        Ok(Some(paints))
    }
}

impl ColorFrame {
    fn ready_outputs(&self) -> Option<&[core::ProgramPaintOutputV1]> {
        let snapshot = &self.snapshot.inner;
        (snapshot.state() == core::ProgramSnapshotStateV1::Ready).then(|| snapshot.outputs())
    }

    fn paint_for_slot(
        outputs: &[core::ProgramPaintOutputV1],
        slot: u32,
        op: &str,
    ) -> Result<ColorPaint> {
        let i = outputs
            .binary_search_by_key(&slot, |p| p.slot())
            .map_err(|_| LabColorsError::new("program_internal_invariant", op))?;
        let output = outputs[i];
        Ok(ColorPaint {
            rgb: output.source().into(),
            opacity: output.opacity(),
        })
    }
}

/// The host could not complete its atomic frame installation.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ColorUpdateError {
    #[error("frame installation failed")]
    Failed,
}

impl From<uniffi::UnexpectedUniFFICallbackError> for ColorUpdateError {
    fn from(_: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Failed
    }
}

#[uniffi::export(callback_interface)]
pub trait ColorUpdateHost: Send + Sync {
    fn accept(&self, frame: Arc<ColorFrame>) -> std::result::Result<bool, ColorUpdateError>;
}

/// Search priority of one observed point update. The compiled program is shared.
#[derive(Clone, Copy, Debug, Default, uniffi::Enum)]
pub enum ColorResolutionPriority {
    #[default]
    Quality,
    FirstFrame,
}

impl From<ColorResolutionPriority> for core::ProgramResolutionGoalV1 {
    fn from(priority: ColorResolutionPriority) -> Self {
        match priority {
            ColorResolutionPriority::Quality => Self::Quality,
            ColorResolutionPriority::FirstFrame => Self::FirstFrame,
        }
    }
}

enum ColorObservation<'a> {
    Points(ColorResolutionPriority),
    AnchoredPoints(ColorResolutionPriority, &'a HashMap<String, ProgramRgb8>),
    Gradients(
        ColorResolutionPriority,
        HashMap<String, ColorGradient>,
        &'a HashMap<String, ProgramRgb8>,
    ),
    Pixels(
        ColorResolutionPriority,
        pixels::PixelContext<'a>,
        Option<&'a HashMap<String, ProgramRgb8>>,
    ),
}

#[uniffi::export(default(opacities = None))]
pub fn resolve_point_colors(
    program: Arc<ColorProgram>,
    surfaces: HashMap<String, ProgramRgb8>,
    priority: ColorResolutionPriority,
    opacities: Option<HashMap<String, f64>>,
) -> Result<Arc<ColorFrame>> {
    program.resolve_context(
        &surfaces,
        ColorObservation::Points(priority),
        opacities.as_ref(),
        "resolve",
    )
}

#[uniffi::export(default(opacities = None))]
pub fn resolve_point_colors_with(
    program: Arc<ColorProgram>,
    surfaces: HashMap<String, ProgramRgb8>,
    priority: ColorResolutionPriority,
    host: Box<dyn ColorUpdateHost>,
    opacities: Option<HashMap<String, f64>>,
) -> Result<ColorUpdate> {
    program.resolve_context_with(
        &surfaces,
        ColorObservation::Points(priority),
        opacities.as_ref(),
        host,
        "resolveWith",
    )
}

#[uniffi::export]
pub fn stopped_after_initial_proposals(snapshot: Arc<ProgramSnapshot>) -> bool {
    snapshot
        .inner
        .diagnostics()
        .is_some_and(core::ProgramDiagnosticsV1::stopped_after_initial_proposals)
}

impl ColorProgram {
    fn with_proposal<T>(
        &self,
        values: &HashMap<String, ProgramRgb8>,
        observation: ColorObservation<'_>,
        opacities: Option<&HashMap<String, f64>>,
        op: &str,
        complete: impl FnOnce(core::PreparedProgramUpdateV1<'_>, Vec<String>) -> Result<(T, bool)>,
    ) -> Result<T> {
        let mut session = enter(&self.session, op, "color_busy")?;
        self.with_session_proposal(
            &mut session,
            values,
            observation,
            opacities,
            None,
            op,
            complete,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn with_session_proposal<T>(
        &self,
        session: &mut (core::ProgramSessionV1, u64),
        values: &HashMap<String, ProgramRgb8>,
        observation: ColorObservation<'_>,
        opacities: Option<&HashMap<String, f64>>,
        trial_ports: Option<&[(u32, f64)]>,
        op: &str,
        complete: impl FnOnce(core::PreparedProgramUpdateV1<'_>, Vec<String>) -> Result<(T, bool)>,
    ) -> Result<T> {
        let (current, accepted_revision) = session;
        let revision = accepted_revision
            .checked_add(1)
            .ok_or_else(|| LabColorsError::new("program_resource_exhausted", op))?;
        let invalid = || LabColorsError::new("color_invalid_context", op);
        let mut missing = Vec::new();
        let (pixels, priority, anchors, mut gradients) = match observation {
            ColorObservation::Points(priority) => (None, priority, None, None),
            ColorObservation::AnchoredPoints(priority, anchors) => {
                (None, priority, Some(anchors), None)
            }
            ColorObservation::Gradients(priority, gradients, anchors) => {
                (None, priority, Some(anchors), Some(gradients))
            }
            ColorObservation::Pixels(priority, pixels, anchors) => {
                (Some(pixels), priority, anchors, None)
            }
        };
        let mut replacement = None;
        if let Some(anchors) = anchors.filter(|anchors| !anchors.is_empty()) {
            let changes =
                crate::program::palette_edits(&self.applications.anchor_targets, anchors, op)?;
            replacement = current
                .with_anchors(&changes)
                .map_err(|e| runtime_error(e, op))?;
        }
        let planes = pixels.map(|context| context.planes());
        let plane_count = planes.map_or(0, HashMap::len);
        let grid = pixels
            .map(|context| context.grid().ok_or_else(invalid))
            .transpose()?;
        let placed = pixels
            .and_then(|context| context.placed_scene())
            .map(|scene| scene.occurrences(&self.applications, op))
            .transpose()?;
        let inputs = &self.applications.inputs;
        let mut rgb = Vec::with_capacity(if grid.is_none() { inputs.len() * 3 } else { 0 });
        let mut sampled = Vec::with_capacity(if grid.is_some() { inputs.len() } else { 0 });
        let mut fields = Vec::new();
        for (index, name) in inputs.iter().enumerate() {
            if let Some(gradient) = gradients.as_mut().and_then(|values| values.remove(name)) {
                if values.contains_key(name) {
                    return Err(invalid());
                }
                if gradient.coordinate.is_some()
                    && gradient.coordinate == self.applications.material_coordinate
                {
                    return Err(LabColorsError::new("color_unsupported_context", op));
                }
                fields.push(crate::ProgramGradientField {
                    input_index: index as u32,
                    stops: gradient.stops,
                    coordinate: gradient.coordinate,
                });
                // Core reads this input from its gradient, preserving schema order.
                rgb.extend_from_slice(&[0; 3]);
                continue;
            }
            match (values.get(name), planes.and_then(|planes| planes.get(name))) {
                (None, None) => {
                    missing.push(name.clone());
                    if gradients.is_some() {
                        rgb.extend_from_slice(&[0; 3]);
                    }
                }
                (Some(_), Some(_)) => return Err(invalid()),
                (None, Some(plane)) => {
                    if !grid.is_some_and(|grid| std::ptr::eq(grid, plane.plane.grid())) {
                        return Err(LabColorsError::new("color_unsupported_context", op));
                    }
                    sampled.push(plane.plane.input());
                }
                (Some(&color), None) if grid.is_some() => {
                    sampled.push(core::ProgramPixelInputV1::solid(color.into()))
                }
                (Some(color), None) => rgb.extend_from_slice(&[color.red, color.green, color.blue]),
            }
        }
        if gradients.is_some_and(|values| !values.is_empty())
            || inputs.len() - missing.len() != values.len() + plane_count + fields.len()
        {
            return Err(invalid());
        }
        let mut fractions = Vec::with_capacity(self.opacity_inputs.len());
        let planes = pixels.and_then(pixels::PixelContext::opacity_planes);
        let mut coverage = Vec::with_capacity(planes.map_or(0, HashMap::len));
        for (name, id) in self.opacity_inputs.iter() {
            match (
                opacities.and_then(|values| values.get(name)),
                planes.and_then(|p| p.get(name)),
            ) {
                (None, Some(plane)) => coverage.push((*id, plane.plane.clone())),
                (None, None) => missing.push(name.clone()),
                (Some(value), None) if (0.0..=1.0).contains(value) => fractions.push((*id, *value)),
                _ => return Err(invalid()),
            }
        }
        if fractions.len() != opacities.map_or(0, HashMap::len)
            || coverage.len() != planes.map_or(0, HashMap::len)
        {
            return Err(invalid());
        }
        coverage.sort_unstable_by_key(|p| p.0);
        let fractions = trial_ports.unwrap_or(&fractions);
        let runtime = replacement.as_mut().unwrap_or(current);
        let proposed = if !fields.is_empty() {
            crate::program_gradients::with_coordinate_gradients(
                &rgb,
                fields,
                op,
                "color_invalid_context",
                |field| {
                    if missing.is_empty() {
                        runtime.prepare_declared_field_with_goal(
                            revision,
                            field,
                            fractions,
                            priority.into(),
                        )
                    } else {
                        runtime.prepare_unknown(revision, 1)
                    }
                    .map_err(|e| runtime_error(e, op))
                },
            )?
        } else {
            (if !missing.is_empty() {
                runtime.prepare_unknown(revision, 1)
            } else if let Some(grid) = grid.filter(|_| placed.is_some() || !coverage.is_empty()) {
                runtime.prepare_registered_material_pixels(
                    revision,
                    grid,
                    &sampled,
                    placed.as_deref().unwrap_or_default(),
                    &coverage,
                    fractions,
                    priority.into(),
                )
            } else if let Some(grid) = grid {
                runtime.prepare_observed_pixels_with_goal(
                    revision,
                    grid,
                    &sampled,
                    fractions,
                    priority.into(),
                )
            } else {
                let context = core::ProgramObservationV1::from_rgb8(&[1], &rgb, inputs.len())
                    .map_err(|_| invalid())?;
                runtime.prepare_observed_view_with_goal(
                    revision,
                    context,
                    fractions,
                    priority.into(),
                )
            })
            .map_err(|e| runtime_error(e, op))?
        };
        let ready = proposed.snapshot().state() == core::ProgramSnapshotStateV1::Ready;
        let (out, accepted) = complete(proposed, missing)?;
        if accepted {
            if let Some(next) = replacement.filter(|_| ready) {
                *current = next;
            }
            *accepted_revision = revision;
        }
        Ok(out)
    }

    fn frame(
        &self,
        inner: core::ProgramSnapshotV1,
        missing_inputs: Vec<String>,
    ) -> Arc<ColorFrame> {
        Arc::new(ColorFrame {
            snapshot: Arc::new(ProgramSnapshot { inner }),
            applications: self.applications.clone(),
            missing_inputs,
        })
    }
}

impl ColorProgram {
    fn resolve_context(
        &self,
        surfaces: &HashMap<String, ProgramRgb8>,
        observation: ColorObservation<'_>,
        opacities: Option<&HashMap<String, f64>>,
        op: &str,
    ) -> Result<Arc<ColorFrame>> {
        self.with_proposal(surfaces, observation, opacities, op, |proposal, missing| {
            Ok((self.frame(proposal.commit(), missing), true))
        })
    }

    fn resolve_context_with(
        &self,
        surfaces: &HashMap<String, ProgramRgb8>,
        observation: ColorObservation<'_>,
        opacities: Option<&HashMap<String, f64>>,
        host: Box<dyn ColorUpdateHost>,
        op: &str,
    ) -> Result<ColorUpdate> {
        self.with_proposal(surfaces, observation, opacities, op, |proposal, missing| {
            proposal.commit_with_result(|snapshot| {
                let ready = snapshot.state() == core::ProgramSnapshotStateV1::Ready;
                let frame = self.frame(snapshot, missing);
                let accepted = if ready {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        host.accept(frame.clone())
                    }))
                    .unwrap_or(Err(ColorUpdateError::Failed))
                    .map_err(|_| {
                        LabColorsError::new("program_host_protocol", "ColorUpdateHost.accept")
                    })?
                } else {
                    false
                };
                Ok((ColorUpdate { frame, accepted }, accepted))
            })
        })
    }
}

#[uniffi::export]
impl ColorProgram {
    /// Try pigments from the current palette in a separate program with its own observations.
    pub fn preview(&self, anchors: HashMap<String, ProgramRgb8>) -> Result<Arc<ColorProgram>> {
        let op = "preview";
        let edits = crate::program::palette_edits(&self.applications.anchor_targets, &anchors, op)?;
        let session = enter(&self.session, op, "color_busy")?
            .0
            .preview_anchors(&edits)
            .map_err(|error| runtime_error(error, op))?;
        Ok(Arc::new(Self {
            session: Mutex::new((session, 0)),
            outputs: self.outputs.clone(),
            raster: self.raster.clone(),
            opacity_inputs: self.opacity_inputs.clone(),
            applications: self.applications.clone(),
        }))
    }

    /// Propose new authored anchors and an observation in a single point update.
    #[uniffi::method(default(priority = None, opacities = None))]
    pub fn resolve_anchors(
        &self,
        surfaces: HashMap<String, ProgramRgb8>,
        anchors: HashMap<String, ProgramRgb8>,
        priority: Option<ColorResolutionPriority>,
        opacities: Option<HashMap<String, f64>>,
    ) -> Result<Arc<ColorFrame>> {
        self.resolve_context(
            &surfaces,
            ColorObservation::AnchoredPoints(
                priority.unwrap_or(ColorResolutionPriority::Quality),
                &anchors,
            ),
            opacities.as_ref(),
            "resolveAnchors",
        )
    }

    /// Install new anchors only when the host accepts the complete ready frame.
    #[uniffi::method(default(priority = None, opacities = None))]
    pub fn resolve_anchors_with(
        &self,
        surfaces: HashMap<String, ProgramRgb8>,
        anchors: HashMap<String, ProgramRgb8>,
        host: Box<dyn ColorUpdateHost>,
        priority: Option<ColorResolutionPriority>,
        opacities: Option<HashMap<String, f64>>,
    ) -> Result<ColorUpdate> {
        self.resolve_context_with(
            &surfaces,
            ColorObservation::AnchoredPoints(
                priority.unwrap_or(ColorResolutionPriority::Quality),
                &anchors,
            ),
            opacities.as_ref(),
            host,
            "resolveAnchorsWith",
        )
    }

    pub fn resolve(&self, surfaces: HashMap<String, ProgramRgb8>) -> Result<Arc<ColorFrame>> {
        self.resolve_context(
            &surfaces,
            ColorObservation::Points(ColorResolutionPriority::Quality),
            None,
            "resolve",
        )
    }

    pub fn resolve_with(
        &self,
        surfaces: HashMap<String, ProgramRgb8>,
        host: Box<dyn ColorUpdateHost>,
    ) -> Result<ColorUpdate> {
        self.resolve_context_with(
            &surfaces,
            ColorObservation::Points(ColorResolutionPriority::Quality),
            None,
            host,
            "resolveWith",
        )
    }
}
