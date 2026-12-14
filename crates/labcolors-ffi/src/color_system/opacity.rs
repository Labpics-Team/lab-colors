//! Именованная физическая непрозрачность, общая для связанных материалов.
use super::*;

#[derive(uniffi::Object)]
pub struct ColorOpacity {
    pub(super) identity: Arc<()>,
    pub(super) port: usize,
    reference: f64,
}

/// One shared UNORM8 coordinate. Each member is a named opacity of this declaration.
#[derive(uniffi::Record)]
pub struct ColorMaterialField {
    pub coordinate: String,
    #[uniffi(default = [])]
    pub direct: Vec<Arc<ColorOpacity>>,
    #[uniffi(default = [])]
    pub complement: Vec<Arc<ColorOpacity>>,
}

impl ColorMaterialField {
    pub(super) fn directions(
        &self,
        system: &ColorSystem,
        op: &str,
    ) -> Result<HashMap<usize, core::ProgramByteOpacityV1>> {
        use super::core::ProgramByteOpacityV1::{Complement, Direct};
        let mut directions = HashMap::new();
        if self.coordinate.is_empty() || (self.direct.is_empty() && self.complement.is_empty()) {
            return Err(LabColorsError::new("color_invalid_definition", op));
        }
        for (ports, direction) in [(&self.direct, Direct), (&self.complement, Complement)] {
            for port in ports {
                system.local(&port.identity, op)?;
                if directions.insert(port.port, direction).is_some() {
                    return Err(LabColorsError::new("color_invalid_definition", op));
                }
            }
        }
        Ok(directions)
    }
}

/// Kept separate from the original compile symbol for already built consumers.
#[uniffi::export]
pub fn compile_material_colors(
    system: Arc<ColorSystem>,
    outputs: Vec<Arc<ColorUse>>,
    material_field: ColorMaterialField,
) -> Result<Arc<ColorProgram>> {
    system.compile_outputs(outputs, Some(material_field))
}

pub(super) enum MaterialOpacity<'a> {
    Fixed(f64),
    Port(&'a ColorOpacity),
}

impl MaterialOpacity<'_> {
    pub(super) fn resolve(self, system: &ColorSystem, op: &str) -> Result<(f64, Option<usize>)> {
        match self {
            Self::Fixed(value) if (0.0..=1.0).contains(&value) => Ok((value, None)),
            Self::Fixed(_) => Err(LabColorsError::new("color_invalid_definition", op)),
            Self::Port(input) => {
                system.local(&input.identity, op)?;
                Ok((input.reference, Some(input.port)))
            }
        }
    }
}

/// Объявляет авторское значение входа. Фактическая доля приходит с каждым кадром.
#[uniffi::export]
pub fn declare_color_opacity(
    system: Arc<ColorSystem>,
    name: String,
    reference: f64,
) -> Result<Arc<ColorOpacity>> {
    let op = "opacity";
    let mut draft = system.edit(op)?;
    if name.is_empty()
        || !(0.0..=1.0).contains(&reference)
        || system
            .reference
            .as_ref()
            .is_some_and(|colors| colors.contains_key(&name))
        || !draft.inputs.insert(name.clone())
    {
        return Err(LabColorsError::new("color_invalid_definition", op));
    }
    let port = draft.next_material;
    draft.next_material += 1;
    draft.opacity_names.insert(port, (name, reference));
    Ok(Arc::new(ColorOpacity {
        identity: system.identity.clone(),
        port,
        reference,
    }))
}

/// Область подбора доли краски из исходного окружения.
#[derive(uniffi::Enum)]
pub enum ColorOpacityDomain {
    Values {
        preferred: f64,
        alternatives: Vec<f64>,
    },
    Unorm8 {
        from_byte: u8,
        through_byte: u8,
    },
}

#[uniffi::export]
pub fn select_color_opacity(
    system: Arc<ColorSystem>,
    domain: ColorOpacityDomain,
) -> Result<Arc<ColorOpacity>> {
    let op = "opacity";
    let choice = match domain {
        ColorOpacityDomain::Values {
            preferred,
            alternatives,
        } => core::AuthoredOpacityChoice::values(preferred, alternatives),
        ColorOpacityDomain::Unorm8 {
            from_byte,
            through_byte,
        } => core::AuthoredOpacityChoice::unorm8(from_byte, through_byte),
    }
    .map_err(|_| LabColorsError::new("color_invalid_definition", op))?;
    let reference = choice.preferred();
    let mut draft = system.edit(op)?;
    let port = draft.next_material;
    draft.next_material += 1;
    draft.options.selected_opacities.insert(port, choice);
    Ok(Arc::new(ColorOpacity {
        identity: system.identity.clone(),
        port,
        reference,
    }))
}

#[uniffi::export(default(contrast = None, tone = None))]
pub fn apply_color_with_opacity(
    role: Arc<ColorRole>,
    surface: Arc<ColorSurface>,
    opacity: Arc<ColorOpacity>,
    contrast: Option<Wcag22Criterion>,
    tone: Option<ColorToneCurve>,
) -> Result<Arc<ColorUse>> {
    role.apply(
        surface,
        MaterialOpacity::Port(&opacity),
        contrast,
        tone.into(),
    )
}

#[uniffi::export(default(contrast = None))]
pub fn apply_reference_tone_with_opacity(
    role: Arc<ColorRole>,
    surface: Arc<ColorSurface>,
    opacity: Arc<ColorOpacity>,
    contrast: Option<Wcag22Criterion>,
) -> Result<Arc<ColorUse>> {
    role.apply(
        surface,
        MaterialOpacity::Port(&opacity),
        contrast,
        ApplicationTone::Reference,
    )
}

#[uniffi::export(default(contrast = None))]
pub fn reapply_color_with_opacity(
    system: Arc<ColorSystem>,
    application: Arc<ColorUse>,
    surface: Arc<ColorSurface>,
    opacity: Arc<ColorOpacity>,
    contrast: Option<Wcag22Criterion>,
) -> Result<Arc<ColorUse>> {
    reapply(
        &system,
        &application,
        &surface,
        Some(MaterialOpacity::Port(&opacity)),
        contrast,
    )
}

#[uniffi::export]
pub fn resolve_color_opacities(
    program: Arc<ColorProgram>,
    surfaces: HashMap<String, ProgramRgb8>,
    opacities: HashMap<String, f64>,
) -> Result<Arc<ColorFrame>> {
    program.resolve_context(
        &surfaces,
        ColorObservation::Points(ColorResolutionPriority::Quality),
        Some(&opacities),
        "resolve",
    )
}

#[uniffi::export]
pub fn resolve_color_opacities_with(
    program: Arc<ColorProgram>,
    surfaces: HashMap<String, ProgramRgb8>,
    opacities: HashMap<String, f64>,
    host: Box<dyn ColorUpdateHost>,
) -> Result<ColorUpdate> {
    program.resolve_context_with(
        &surfaces,
        ColorObservation::Points(ColorResolutionPriority::Quality),
        Some(&opacities),
        host,
        "resolveWith",
    )
}

#[uniffi::export(default(surfaces = None))]
pub fn resolve_pixel_opacities(
    program: Arc<ColorProgram>,
    planes: HashMap<String, Arc<ColorPixelPlane>>,
    opacities: HashMap<String, f64>,
    surfaces: Option<HashMap<String, ProgramRgb8>>,
) -> Result<Arc<ColorFrame>> {
    program.resolve_context(
        &surfaces.unwrap_or_default(),
        ColorObservation::Pixels(
            crate::ColorResolutionPriority::Quality,
            pixels::PixelContext::Whole(&planes),
            None,
        ),
        Some(&opacities),
        "resolvePixels",
    )
}

#[uniffi::export(default(surfaces = None))]
pub fn resolve_pixel_opacities_with(
    program: Arc<ColorProgram>,
    planes: HashMap<String, Arc<ColorPixelPlane>>,
    opacities: HashMap<String, f64>,
    host: Box<dyn ColorUpdateHost>,
    surfaces: Option<HashMap<String, ProgramRgb8>>,
) -> Result<ColorUpdate> {
    program.resolve_context_with(
        &surfaces.unwrap_or_default(),
        ColorObservation::Pixels(
            crate::ColorResolutionPriority::Quality,
            pixels::PixelContext::Whole(&planes),
            None,
        ),
        Some(&opacities),
        host,
        "resolvePixelsWith",
    )
}

#[uniffi::export]
pub fn resolve_scene_opacities(
    program: Arc<ColorProgram>,
    scene: Arc<ColorPixelScene>,
    opacities: HashMap<String, f64>,
) -> Result<Arc<ColorFrame>> {
    program.resolve_context(
        &scene.surfaces,
        ColorObservation::Pixels(
            crate::ColorResolutionPriority::Quality,
            pixels::PixelContext::Scene(&scene),
            None,
        ),
        Some(&opacities),
        "resolveScene",
    )
}

#[uniffi::export]
pub fn resolve_scene_opacities_with(
    program: Arc<ColorProgram>,
    scene: Arc<ColorPixelScene>,
    opacities: HashMap<String, f64>,
    host: Box<dyn ColorUpdateHost>,
) -> Result<ColorUpdate> {
    program.resolve_context_with(
        &scene.surfaces,
        ColorObservation::Pixels(
            crate::ColorResolutionPriority::Quality,
            pixels::PixelContext::Scene(&scene),
            None,
        ),
        Some(&opacities),
        host,
        "resolveSceneWith",
    )
}
