use super::{ProgramRuntime, ProgramSnapshot};
use labcolors_core::program_wire::{
    CleanlinessPresentation, CompositionProposal, MaterialFieldPreference, OpaqueRasterReference,
    ProgramRasterProposals, ProgramRuntimeErrorV1, RasterOpacityDomains, RasterPreparation,
    RasterSelection, RasterTrial, SwatchRaster, raster_paint_proposal, select_material_rasters,
};
use std::rc::Rc;
use wasm_bindgen::prelude::*;

fn presentation(value: &str) -> Result<CleanlinessPresentation, JsValue> {
    match value {
        "scene" => Ok(CleanlinessPresentation::Scene),
        "isolated-swatch" => Ok(CleanlinessPresentation::IsolatedSwatch),
        _ => Err(JsValue::from_str("unknown field presentation")),
    }
}

#[wasm_bindgen(js_name = cleanlinessPresentationModel)]
pub fn presentation_model(value: &str) -> Result<Option<String>, JsValue> {
    Ok(presentation(value)?.model().map(str::to_owned))
}

#[wasm_bindgen]
pub struct RasterReference {
    bitmap: Rc<OpaqueRasterReference>,
    opacities: RasterOpacityDomains,
    restoration: Option<Rc<Restoration>>,
}

struct Restoration {
    plan: ProgramRasterProposals,
    prepare: js_sys::Function,
    same_viewing_context: bool,
}

fn extent(width: JsValue, height: JsValue) -> Option<(u32, u32)> {
    super::checked_u32(width).zip(super::checked_u32(height))
}

fn renderer_row(row: JsValue) -> Result<(Option<(u32, u32)>, js_sys::Uint8ClampedArray), JsValue> {
    if !js_sys::Array::is_array(&row) {
        return Err(JsValue::from_str(
            "expected renderer image dimensions and pixels",
        ));
    }
    let row: js_sys::Array = row.unchecked_into();
    Ok((
        extent(row.get(0), row.get(1)),
        super::renderer_pixels(&row.get(2), false)?,
    ))
}

fn copy_pixels(pixels: js_sys::Uint8ClampedArray, storage: &mut Vec<u8>) -> Result<(), JsValue> {
    let exhausted = || {
        super::to_program_js_error(
            ProgramRuntimeErrorV1::ResourceExhausted,
            super::ProgramOperation::OpacityTrial,
        )
    };
    let len = pixels.length() as usize;
    // A host can render into this instance's own memory. Allocating the
    // owned raster may grow it and detach precisely that input view.
    let memory: js_sys::WebAssembly::Memory = wasm_bindgen::memory().unchecked_into();
    let source = if js_sys::Object::is(&pixels.buffer(), &memory.buffer()) {
        super::snapshot_renderer_pixels(&pixels).map_err(|e| {
            if e.is_instance_of::<js_sys::RangeError>() {
                exhausted()
            } else {
                e
            }
        })?
    } else {
        pixels
    };
    storage
        .try_reserve_exact(len.saturating_sub(storage.len()))
        .map_err(|_| exhausted())?;
    storage.resize(len, 0);
    source.copy_to(storage);
    Ok(())
}

struct FieldReadback {
    width: u32,
    height: u32,
    pixels: js_sys::Uint8ClampedArray,
}

impl FieldReadback {
    fn draw(renderer: &js_sys::Function, frame: &JsValue) -> Result<Self, JsValue> {
        Self::from_row(renderer.call1(&JsValue::UNDEFINED, frame)?)
    }

    fn from_row(row: JsValue) -> Result<Self, JsValue> {
        let (extent, pixels) = renderer_row(row)?;
        let (width, height) = extent.ok_or_else(|| JsValue::from_str("invalid raster extent"))?;
        if SwatchRaster::byte_len(width, height) != Some(pixels.length() as usize) {
            return Err(JsValue::from_str("invalid complete RGBA8 raster"));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    fn complete(self) -> Result<SwatchRaster, JsValue> {
        let mut rgba = Vec::new();
        copy_pixels(self.pixels, &mut rgba)?;
        SwatchRaster::new(self.width, self.height, rgba)
            .ok_or_else(|| JsValue::from_str("invalid complete RGBA8 raster"))
    }

    fn trial(
        self,
        ordinary: &SwatchRaster,
        preference: MaterialFieldPreference<'_>,
    ) -> Result<Option<SwatchRaster>, JsValue> {
        let first = std::array::from_fn(|channel| self.pixels.get_index(channel as u32));
        if ordinary.admits_trial_pixel_for(preference, self.width, self.height, first) {
            self.complete().map(Some)
        } else {
            Ok(None)
        }
    }
}

#[wasm_bindgen(js_name = captureRasterReference)]
pub fn capture_raster_reference(
    width: JsValue,
    height: JsValue,
    rgba: Vec<u8>,
) -> Option<RasterReference> {
    let (w, h) = extent(width, height)?;
    Some(RasterReference {
        bitmap: Rc::new(OpaqueRasterReference::capture(w, h, rgba).ok()?),
        opacities: Default::default(),
        restoration: None,
    })
}

#[wasm_bindgen]
impl ProgramRuntime {
    /// Selects an actual renderer input. JS retains the ordinary input and
    /// returns that same object when a trial supplies the same visible paints.
    #[wasm_bindgen(js_name = preferCleanerMaterial)]
    pub fn prefer_cleaner_material(
        &self,
        field: &str,
        ordinary: JsValue,
        observed: Option<Vec<f64>>,
        prepare: &js_sys::Function,
        draw: &js_sys::Function,
    ) -> Result<js_sys::Array, JsValue> {
        self.choose_rendered_field(
            ObservedPreference::Presentation(presentation(field)?),
            false,
            ordinary,
            observed,
            prepare,
            draw,
            None,
        )
    }

    #[wasm_bindgen(js_name = preferReferenceMaterial)]
    pub fn prefer_reference_material(
        &self,
        reference: &RasterReference,
        ordinary: JsValue,
        observed: Option<Vec<f64>>,
        prepare: &js_sys::Function,
        draw: &js_sys::Function,
    ) -> Result<js_sys::Array, JsValue> {
        self.choose_rendered_field(
            ObservedPreference::Reference(Rc::clone(&reference.bitmap), None),
            false,
            ordinary,
            observed,
            prepare,
            draw,
            None,
        )
    }

    /// The prepare callback receives material ports, source pigment pins and the optional
    /// exact visible pin. Stable opaque handles identify identical physical assignments.
    /// A fresh handle may instead define its full ordered Float64Array of paints and
    /// material inputs at Symbol.for("@labpics/colors.physical-paint-rows.v1").
    #[wasm_bindgen(js_name = preferCleanerComposition)]
    pub fn prefer_cleaner_composition(
        &self,
        field: &str,
        ordinary: JsValue,
        observed: Option<Vec<f64>>,
        prepare: &js_sys::Function,
        draw: &js_sys::Function,
    ) -> Result<js_sys::Array, JsValue> {
        self.choose_rendered_field(
            ObservedPreference::Presentation(presentation(field)?),
            true,
            ordinary,
            observed,
            prepare,
            draw,
            None,
        )
    }

    #[wasm_bindgen(js_name = preferReferenceComposition)]
    pub fn prefer_reference_composition(
        &self,
        reference: &RasterReference,
        ordinary: JsValue,
        observed: Option<Vec<f64>>,
        prepare: &js_sys::Function,
        draw: &js_sys::Function,
        reference_paints: Option<js_sys::Array>,
    ) -> Result<js_sys::Array, JsValue> {
        self.choose_rendered_field(
            ObservedPreference::from(reference),
            true,
            ordinary,
            observed,
            prepare,
            draw,
            reference_paints,
        )
    }

    /// Draws may return Promises for pixels supplied by another renderer thread.
    /// With include_image=false, returns only the frame, decision and two RGB reports.
    #[wasm_bindgen(js_name = preferCleanerCompositionAsync)]
    pub fn prefer_cleaner_composition_async(
        &self,
        field: &str,
        ordinary: JsValue,
        observed: Option<Vec<f64>>,
        prepare: js_sys::Function,
        draw: js_sys::Function,
        include_image: Option<bool>,
    ) -> Result<js_sys::Promise, JsValue> {
        self.observed_composition(
            ObservedPreference::Presentation(presentation(field)?),
            ordinary,
            observed,
            prepare,
            draw,
            None,
            include_image.unwrap_or(true),
        )
    }

    /// Returns the same selection tuple as preferCleanerCompositionAsync.
    #[wasm_bindgen(js_name = preferReferenceCompositionAsync)]
    #[allow(clippy::too_many_arguments)]
    pub fn prefer_reference_composition_async(
        &self,
        reference: &RasterReference,
        ordinary: JsValue,
        observed: Option<Vec<f64>>,
        prepare: js_sys::Function,
        draw: js_sys::Function,
        reference_paints: Option<js_sys::Array>,
        include_image: Option<bool>,
    ) -> Result<js_sys::Promise, JsValue> {
        self.observed_composition(
            ObservedPreference::from(reference),
            ordinary,
            observed,
            prepare,
            draw,
            reference_paints,
            include_image.unwrap_or(true),
        )
    }
}

/// Read the same physical registration used to project both ready frames.
fn reference_paint_rows(
    rows: &js_sys::Array,
) -> Result<std::collections::HashMap<u32, (labcolors_core::Srgb8, labcolors_core::Srgb8)>, JsValue>
{
    let invalid = || JsValue::from_str("expected matching registered source paint rows");
    if rows.length() != 3 {
        return Err(invalid());
    }
    let registration = rows
        .get(0)
        .dyn_into::<js_sys::Uint32Array>()
        .map_err(|_| invalid())?;
    let authored = rows
        .get(1)
        .dyn_into::<js_sys::Float64Array>()
        .map_err(|_| invalid())?;
    let ordinary = rows
        .get(2)
        .dyn_into::<js_sys::Float64Array>()
        .map_err(|_| invalid())?;
    if registration.length() % 2 != 0
        || authored.length() != ordinary.length()
        || authored.length() < registration.length()
    {
        return Err(invalid());
    }
    let rgb = |packed: f64| {
        if packed.fract() != 0. || !(0.0..=16777215.0).contains(&packed) {
            return Err(invalid());
        }
        let [_, r, g, b] = (packed as u32).to_be_bytes();
        Ok(labcolors_core::Srgb8::new([r, g, b]))
    };
    let mut values = std::collections::HashMap::new();
    values
        .try_reserve((registration.length() / 2) as usize)
        .map_err(|_| {
            super::to_program_js_error(
                ProgramRuntimeErrorV1::ResourceExhausted,
                super::ProgramOperation::OpacityTrial,
            )
        })?;
    for i in (0..registration.length()).step_by(2) {
        if registration.get_index(i + 1) == 0 {
            values.insert(
                registration.get_index(i),
                (rgb(authored.get_index(i))?, rgb(ordinary.get_index(i))?),
            );
        }
    }
    Ok(values)
}

/// Opaque callback handles use identity. A renderer that supplies its complete
/// ordered physical paints may encounter the same frame through different pins.
struct RenderedFrame {
    token: JsValue,
    rows: Option<Vec<f64>>,
}

impl PartialEq for RenderedFrame {
    fn eq(&self, other: &Self) -> bool {
        match (&self.rows, &other.rows) {
            (Some(a), Some(b)) => a == b,
            (None, None) => self.token == other.token,
            _ => false,
        }
    }
}

impl RenderedFrame {
    fn read(token: JsValue, marker: Option<&js_sys::Symbol>) -> Result<Self, JsValue> {
        let mut rows = None;
        if let Some(key) = marker.filter(|_| token.is_object() && !token.is_null()) {
            let descriptor = js_sys::Reflect::get(&token, key)?;
            if !descriptor.is_undefined() {
                let values = descriptor
                    .dyn_into::<js_sys::Float64Array>()
                    .map_err(|_| JsValue::from_str("expected physical paint rows"))?;
                // Renderer-provided rows may alias this instance's growing memory.
                let memory: js_sys::WebAssembly::Memory = wasm_bindgen::memory().unchecked_into();
                let owned = if js_sys::Object::is(&values.buffer(), &memory.buffer()) {
                    values.slice(0, values.length())
                } else {
                    values
                };
                let mut copy = Vec::new();
                copy.try_reserve_exact(owned.length() as usize)
                    .map_err(|_| {
                        super::to_program_js_error(
                            ProgramRuntimeErrorV1::ResourceExhausted,
                            super::ProgramOperation::OpacityTrial,
                        )
                    })?;
                copy.resize(owned.length() as usize, 0.);
                owned.copy_to(&mut copy);
                rows = Some(copy);
            }
        }
        Ok(Self { token, rows })
    }
}

enum ObservedPreference {
    Presentation(CleanlinessPresentation),
    Reference(Rc<OpaqueRasterReference>, Option<Rc<Restoration>>),
}

impl From<&RasterReference> for ObservedPreference {
    fn from(reference: &RasterReference) -> Self {
        Self::Reference(Rc::clone(&reference.bitmap), reference.restoration.clone())
    }
}

impl ObservedPreference {
    fn field(&self) -> MaterialFieldPreference<'_> {
        match self {
            Self::Presentation(p) => (*p).into(),
            Self::Reference(bitmap, _) => MaterialFieldPreference::TowardReference(bitmap),
        }
    }

    fn restoration(
        &self,
        runtime: &ProgramRuntime,
        observed: &[(u32, f64)],
    ) -> Option<Rc<Restoration>> {
        match self {
            Self::Reference(_, Some(r)) if r.plan.applies_to(&runtime.inner, observed) => {
                Some(Rc::clone(r))
            }
            _ => None,
        }
    }

    fn relation(
        &self,
        selected: &labcolors_core::program_wire::SwatchSelection<RenderedFrame>,
    ) -> Option<&'static str> {
        match self {
            Self::Reference(bitmap, Some(r)) => Some(
                selected
                    .field_relation(bitmap, r.same_viewing_context)
                    .as_str(),
            ),
            _ => None,
        }
    }
}

struct CompositionSources {
    opacities: RasterOpacityDomains,
    palettes: Vec<(u32, std::sync::Arc<[labcolors_core::Srgb8]>)>,
    occurrences: Vec<u32>,
    reference: Vec<(u32, labcolors_core::Srgb8)>,
}

impl CompositionSources {
    fn capture(
        runtime: &ProgramRuntime,
        composition: bool,
        reference_paints: Option<js_sys::Array>,
    ) -> Result<Self, JsValue> {
        let (pigments, occurrences) = if composition {
            (
                runtime.inner.raster_pigments(),
                runtime.inner.raster_visible_occurrences(),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let reference_pigments = match reference_paints {
            None => Vec::new(),
            Some(rows) => {
                let paints = reference_paint_rows(&rows)?;
                runtime
                    .inner
                    .raster_reference_pigments(|id| paints.get(&id).copied())
            }
        };
        Ok(Self {
            opacities: runtime.inner.raster_opacities(),
            palettes: pigments,
            occurrences,
            reference: reference_pigments,
        })
    }

    fn trials(&self) -> labcolors_core::program_wire::RasterPigmentTrials<'_> {
        labcolors_core::program_wire::RasterPigmentTrials {
            palettes: &self.palettes,
            visible_occurrences: &self.occurrences,
            reference_pigments: &self.reference,
        }
    }
}

fn call_preparer(
    prepare: &js_sys::Function,
    trial: labcolors_core::program_wire::MaterialOpacityTrial<'_>,
    observed: &[(u32, f64)],
    proposal: CompositionProposal<'_>,
    restoration: Option<&Restoration>,
    composition: bool,
) -> Result<JsValue, JsValue> {
    let ports = super::composition_input::ports(trial, observed)?;
    let (pins, visible) = match proposal {
        CompositionProposal::Pigments { pins, visible } => (pins, visible),
        CompositionProposal::Restore(action) => {
            let restoration =
                restoration.ok_or_else(|| JsValue::from_str("missing restoration plan"))?;
            let trial = restoration.plan.program_at_opacities(action).map_err(|e| {
                super::to_program_js_error(e, super::ProgramOperation::OpacityTrial)
            })?;
            return match trial {
                RasterPreparation::Ready(inner) => restoration.prepare.call2(
                    &JsValue::UNDEFINED,
                    &ProgramRuntime { inner }.into(),
                    &ports,
                ),
                RasterPreparation::NotReady => Ok("not-ready".into()),
                RasterPreparation::SearchLimit => Ok("search-limit".into()),
                RasterPreparation::ProposalLimit => Ok("proposal-limit".into()),
            };
        }
    };
    if composition {
        let visible = visible.as_ref().map_or(JsValue::UNDEFINED, |pin| {
            super::composition_input::pigment_pins(std::slice::from_ref(pin)).into()
        });
        prepare.call3(
            &JsValue::UNDEFINED,
            &ports,
            &super::composition_input::pigment_pins(pins),
            &visible,
        )
    } else {
        prepare.call1(&JsValue::UNDEFINED, &ports)
    }
}

fn read_prepared(
    reply: JsValue,
    marker: Option<&js_sys::Symbol>,
) -> Result<RasterPreparation<RenderedFrame>, JsValue> {
    if reply.is_object() && !reply.is_null() {
        return Ok(RasterPreparation::Ready(RenderedFrame::read(
            reply, marker,
        )?));
    }
    Ok(match reply.as_string().as_deref() {
        Some("not-ready") => RasterPreparation::NotReady,
        Some("search-limit") => RasterPreparation::SearchLimit,
        Some("proposal-limit") => RasterPreparation::ProposalLimit,
        _ => return Err(JsValue::from_str("invalid material preparation")),
    })
}

fn selected_field(
    selected: labcolors_core::program_wire::SwatchSelection<RenderedFrame>,
    include_image: bool,
    relation: Option<&str>,
) -> js_sys::Array {
    let result = js_sys::Array::new();
    let rgb = |value: Option<labcolors_core::Srgb8>| {
        value.map_or(JsValue::NULL, |v| {
            js_sys::Uint8Array::from(v.bytes().as_slice()).into()
        })
    };
    result.push(&selected.frame.token);
    result.push(&JsValue::from_str(selected.decision.as_str()));
    result.push(&rgb(selected.ordinary_rgb));
    result.push(&rgb(selected.selected_rgb));
    if include_image {
        result.push(&selected.image.width().into());
        result.push(&selected.image.height().into());
        result.push(&js_sys::Uint8ClampedArray::from(
            selected.image.into_rgba().as_slice(),
        ));
    }
    if let Some(relation) = relation {
        result.push(&relation.into());
    }
    result
}

async fn observed_readback(
    draw: &js_sys::Function,
    frame: &RenderedFrame,
) -> Result<FieldReadback, JsValue> {
    let row = draw.call1(&JsValue::UNDEFINED, &frame.token)?;
    FieldReadback::from_row(js_sys::Promise::resolve(&row).await?)
}

impl ProgramRuntime {
    #[allow(clippy::too_many_arguments)]
    fn observed_composition(
        &self,
        preference: ObservedPreference,
        ordinary: JsValue,
        observed: Option<Vec<f64>>,
        prepare: js_sys::Function,
        draw: js_sys::Function,
        reference_paints: Option<js_sys::Array>,
        include_image: bool,
    ) -> Result<js_sys::Promise, JsValue> {
        let observed = super::material_inputs(observed, super::ProgramOperation::OpacityTrial)?;
        let marker = js_sys::Symbol::for_("@labpics/colors.physical-paint-rows.v1");
        let ordinary = RenderedFrame::read(ordinary, Some(&marker))?;
        // No borrowed runtime or JS reference handle survives an asynchronous renderer.
        let sources = CompositionSources::capture(self, true, reference_paints)?;
        let restoration = preference.restoration(self, &observed);
        Ok(js_sys::futures::future_to_promise(async move {
            let field = preference.field();
            let image = observed_readback(&draw, &ordinary).await?.complete()?;
            let selected = image
                .select_composition_with_restoration_async(
                    field,
                    ordinary,
                    sources.opacities.clone(),
                    sources.trials(),
                    restoration.as_ref().map(|r| &r.plan),
                    async |trial, proposal| {
                        let value = call_preparer(
                            &prepare,
                            trial,
                            &observed,
                            proposal,
                            restoration.as_deref(),
                            true,
                        )?;
                        read_prepared(js_sys::Promise::resolve(&value).await?, Some(&marker))
                    },
                    async |frame, baseline| {
                        observed_readback(&draw, frame)
                            .await?
                            .trial(baseline, field)
                    },
                )
                .await?;
            let relation = preference.relation(&selected);
            Ok(selected_field(selected, include_image, relation).into())
        }))
    }

    #[allow(clippy::too_many_arguments)]
    fn choose_rendered_field(
        &self,
        preference: ObservedPreference,
        composition: bool,
        ordinary: JsValue,
        observed: Option<Vec<f64>>,
        prepare: &js_sys::Function,
        draw: &js_sys::Function,
        reference_paints: Option<js_sys::Array>,
    ) -> Result<js_sys::Array, JsValue> {
        let operation = super::ProgramOperation::OpacityTrial;
        let observed = super::material_inputs(observed, operation)?;
        let marker =
            composition.then(|| js_sys::Symbol::for_("@labpics/colors.physical-paint-rows.v1"));
        let ordinary = RenderedFrame::read(ordinary, marker.as_ref())?;
        let sources = CompositionSources::capture(self, composition, reference_paints)?;
        let image = FieldReadback::draw(draw, &ordinary.token)?.complete()?;
        let restoration = preference.restoration(self, &observed);
        let field = preference.field();
        let selected = image.select_composition_with_restoration(
            field,
            ordinary,
            sources.opacities.clone(),
            sources.trials(),
            restoration.as_ref().map(|r| &r.plan),
            |trial, proposal| {
                let value = call_preparer(
                    prepare,
                    trial,
                    &observed,
                    proposal,
                    restoration.as_deref(),
                    composition,
                )?;
                read_prepared(value, marker.as_ref())
            },
            |frame, ordinary_image| {
                FieldReadback::draw(draw, &frame.token)?.trial(ordinary_image, field)
            },
        )?;
        let relation = preference.relation(&selected);
        Ok(selected_field(selected, true, relation))
    }
}

#[wasm_bindgen]
impl ProgramRuntime {
    /// Open a private trial over the accepted graph. Each pair is a stable
    /// target id and its packed RGB24 pigment; all material ports retain their ids.
    #[wasm_bindgen(js_name = compositionTrial)]
    pub fn composition_trial(&self, pigments: &[u32]) -> Result<Option<ProgramRuntime>, JsValue> {
        self.composition_trial_with_visible(pigments, None)
    }

    /// Additionally fix one nominal visible RGB on a declared occurrence.
    #[wasm_bindgen(js_name = compositionTrialWithVisible)]
    pub fn composition_trial_with_visible(
        &self,
        pigments: &[u32],
        visible: Option<Vec<u32>>,
    ) -> Result<Option<ProgramRuntime>, JsValue> {
        use labcolors_core::program_wire::ProgramRuntimeErrorV1 as Error;
        let error = |e| super::to_program_js_error(e, super::ProgramOperation::OpacityTrial);
        let pin = |pair: &[u32]| -> Result<_, JsValue> {
            let [subject, packed] = pair else {
                return Err(error(Error::Update));
            };
            let [0, r, g, b] = packed.to_be_bytes() else {
                return Err(error(Error::Update));
            };
            Ok((*subject, labcolors_core::Srgb8::new([r, g, b])))
        };
        let visible = visible.as_deref().map(pin).transpose()?;
        let pairs = pigments.chunks_exact(2);
        if !pairs.remainder().is_empty() {
            return Err(error(Error::Update));
        }
        let mut pins = Vec::new();
        pins.try_reserve_exact(pairs.len())
            .map_err(|_| error(Error::ResourceExhausted))?;
        for pair in pairs {
            pins.push(pin(pair)?);
        }
        self.inner
            .raster_definition()
            .and_then(|definition| definition.composition_trial_with_visible(&pins, visible))
            .map(|trial| trial.map(|inner| Self { inner }))
            .map_err(error)
    }

    #[wasm_bindgen(js_name = captureRasterReference)]
    pub fn capture_raster(
        &self,
        width: JsValue,
        height: JsValue,
        rgba: Vec<u8>,
    ) -> Option<RasterReference> {
        let mut field = capture_raster_reference(width, height, rgba)?;
        field.opacities = self.inner.raster_opacities();
        Some(field)
    }

    /// Keep the opaque reference and the joint paint proposals from both ready reports.
    /// prepare receives an owned, constrained ProgramRuntime and the current opacity ports.
    #[wasm_bindgen(js_name = captureCompositionReference)]
    #[allow(clippy::too_many_arguments)]
    pub fn capture_composition_reference(
        &self,
        width: JsValue,
        height: JsValue,
        #[wasm_bindgen(unchecked_param_type = "Uint8Array | Uint8ClampedArray")] rgba: JsValue,
        authored: &ProgramSnapshot,
        ordinary: &ProgramSnapshot,
        observed: Option<js_sys::Float64Array>,
        same_viewing_context: bool,
        prepare: js_sys::Function,
    ) -> Result<Option<RasterReference>, JsValue> {
        if [authored.inner.state(), ordinary.inner.state()]
            != [labcolors_core::program_wire::ProgramSnapshotStateV1::Ready; 2]
        {
            return Ok(None);
        }
        let Some((width, height)) = extent(width, height) else {
            return Ok(None);
        };
        let pixels = super::renderer_pixels(&rgba, true)?;
        if SwatchRaster::byte_len(width, height) != Some(pixels.length() as usize) {
            return Ok(None);
        }
        // Both inputs may alias this instance. Stabilize the small ports before
        // allocating the bitmap; copy_pixels already protects a WASM-backed image.
        let memory: js_sys::WebAssembly::Memory = wasm_bindgen::memory().unchecked_into();
        let ports = observed
            .map(|ports| super::capture_material_ports(&ports, &memory.buffer()))
            .transpose()?;
        let mut bytes = Vec::new();
        copy_pixels(pixels, &mut bytes)?;
        let Ok(bitmap) = OpaqueRasterReference::capture(width, height, bytes) else {
            return Ok(None);
        };
        let op = super::ProgramOperation::OpacityTrial;
        let observed = super::material_inputs(ports.map(|p| p.to_vec()), op)?;
        let plan = self
            .inner
            .raster_definition()
            .and_then(|d| d.raster_proposals(&authored.inner, &ordinary.inner, &observed))
            .map_err(|e| super::to_program_js_error(e, op))?;
        Ok(Some(RasterReference {
            bitmap: Rc::new(bitmap),
            opacities: self.inner.raster_opacities(),
            restoration: Some(Rc::new(Restoration {
                plan,
                prepare,
                same_viewing_context,
            })),
        }))
    }

    /// Stream one author's readback and all still-possible frames at the same byte.
    #[wasm_bindgen(js_name = compareMaterialRasters)]
    pub fn compare_material_rasters(
        &self,
        has_paints: bool,
        same_view: bool,
        observed: Option<Vec<f64>>,
        prepare: &js_sys::Function,
        draw: &js_sys::Function,
    ) -> Result<js_sys::Array, JsValue> {
        let observed = super::material_inputs(observed, super::ProgramOperation::OpacityTrial)?;
        let read = |slot: Option<&usize>, byte: u8, storage: &mut Vec<u8>| -> Result<_, JsValue> {
            let key = slot.map_or(-1, |&key| key as i32);
            let (dimensions, pixels) =
                renderer_row(draw.call2(&JsValue::UNDEFINED, &key.into(), &byte.into())?)?;
            copy_pixels(pixels, storage)?;
            Ok(dimensions)
        };
        let (selection, index) = select_material_rasters(
            self.inner.raster_opacities(),
            has_paints,
            0,
            |plan, slot| {
                let action = plan.action();
                let ports = if action == labcolors_core::program_wire::RasterAction::TryOpacity {
                    js_sys::Float64Array::from(opacity_values(plan, observed.clone())?.as_slice())
                        .into()
                } else {
                    JsValue::UNDEFINED
                };
                let status = prepare.call3(
                    &JsValue::UNDEFINED,
                    &JsValue::from_str(action.as_str()),
                    &ports,
                    &JsValue::from(slot as u32),
                )?;
                if let Some(key) =
                    super::checked_u32(status.clone()).filter(|&key| key as usize <= slot)
                {
                    return Ok(RasterPreparation::Ready(key as usize));
                }
                Ok(match status.as_string().as_deref() {
                    Some("not-ready") => RasterPreparation::NotReady,
                    Some("search-limit") => RasterPreparation::SearchLimit,
                    Some("proposal-limit") => RasterPreparation::ProposalLimit,
                    _ => return Err(JsValue::from_str("invalid raster proposal status")),
                })
            },
            read,
        )?;
        let result = js_sys::Array::new();
        result.push(&JsValue::from_str(selection.action().as_str()));
        result.push(&JsValue::from_str(
            selection.field_relation(same_view).as_str(),
        ));
        result.push(&JsValue::from(index as u32));
        Ok(result)
    }
}

#[wasm_bindgen]
impl RasterReference {
    pub fn start(
        &self,
        width: JsValue,
        height: JsValue,
        rgba: &[u8],
        has_paints: bool,
    ) -> RasterChoice {
        let selection = match extent(width, height) {
            Some((w, h)) => {
                self.bitmap
                    .start_selection(w, h, rgba, has_paints, self.opacities.clone())
            }
            None => RasterSelection::start(None, has_paints),
        };
        RasterChoice {
            reference: Rc::clone(&self.bitmap),
            selection,
        }
    }
}

/// Scoped driver: JavaScript renders only the proposals requested by Core.
#[wasm_bindgen]
pub struct RasterChoice {
    reference: Rc<OpaqueRasterReference>,
    selection: RasterSelection,
}

#[wasm_bindgen]
impl RasterChoice {
    /// Merge original external observations with one Core-selected tuple for the trial runtime.
    #[wasm_bindgen(js_name = opacityTrial)]
    pub fn opacity_trial(&self, observed: Option<Vec<f64>>) -> Result<Vec<f64>, JsValue> {
        opacity_values(
            &self.selection,
            super::material_inputs(observed, super::ProgramOperation::OpacityTrial)?,
        )
    }

    pub fn action(&self) -> String {
        self.selection.action().as_str().into()
    }

    #[wasm_bindgen(js_name = fieldRelation)]
    pub fn field_relation(&self, same_viewing_context: bool) -> String {
        self.selection
            .field_relation(same_viewing_context)
            .as_str()
            .into()
    }

    pub fn inspect(&mut self, width: JsValue, height: JsValue, rgba: &[u8]) {
        let same = extent(width, height).and_then(|(w, h)| self.reference.same_field(w, h, rgba));
        self.selection.observe(same.into());
    }

    #[wasm_bindgen(js_name = proposalLimit)]
    pub fn proposal_limit(&mut self) {
        self.selection.observe(RasterTrial::ProposalLimit);
    }

    pub fn refused(&mut self, search_limit: bool) {
        self.selection.observe(if search_limit {
            RasterTrial::SearchLimit
        } else {
            RasterTrial::NotReady
        });
    }
}

fn opacity_values(
    selection: &RasterSelection,
    observed: Vec<(u32, f64)>,
) -> Result<Vec<f64>, JsValue> {
    let op = super::ProgramOperation::OpacityTrial;
    let ports = selection
        .bind_opacity_trial(observed)
        .map_err(|error| super::to_program_js_error(error, op))?;
    let mut values = Vec::new();
    values.try_reserve_exact(ports.len()).map_err(|_| {
        super::to_program_js_error(
            labcolors_core::program_wire::ProgramRuntimeErrorV1::ResourceExhausted,
            op,
        )
    })?;
    values.extend(
        ports
            .into_iter()
            .map(|(port, alpha)| [f64::from(port), alpha]),
    );
    Ok(values.into_flattened())
}

/// Wire projection of one opaque/alpha proposal, packed as RGB24. Absence is kept distinct from black.
#[wasm_bindgen(js_name = rasterPaintProposal)]
pub fn paint_proposal(desired: &[u8], backdrop: &[u8], alpha: f64) -> Option<u32> {
    let [r, g, b] =
        raster_paint_proposal(desired.try_into().ok()?, backdrop.try_into().ok()?, alpha)?;
    Some(u32::from_be_bytes([0, r, g, b]))
}

/// The owned array keeps exact RGB24 and binary64 alpha after the private session is released.
pub(super) fn paint_rows(
    prepared: &labcolors_core::program_wire::PreparedProgramUpdateV1<'_>,
    rows: &[u32],
    include_opacities: bool,
    operation: super::ProgramOperation,
) -> Result<JsValue, JsValue> {
    if !rows.chunks_exact(2).remainder().is_empty() {
        return Err(JsValue::from_str("expected occurrence and phase pairs"));
    }
    use labcolors_core::program_wire::ProgramRuntimeErrorV1 as E;
    let error = |e| super::to_program_js_error(e, operation);
    let Some(paints) = prepared.raster_paints().map_err(error)? else {
        return Ok(JsValue::UNDEFINED);
    };
    let mut values = Vec::new();
    let ports = paints.material_samples(0);
    values
        .try_reserve_exact(rows.len().saturating_add(if include_opacities {
            ports.len()
        } else {
            0
        }))
        .map_err(|_| error(E::ResourceExhausted))?;
    for row in rows.chunks_exact(2) {
        let byte = u8::try_from(row[1]).map_err(|_| error(E::Update))?;
        let rgb = paints.source(row[0]).ok_or_else(|| error(E::Update))?;
        let alpha = paints.paint(row[0], byte).map_or(-1.0, |paint| paint.1);
        let [r, g, b] = rgb.bytes();
        values.extend([f64::from(u32::from_be_bytes([0, r, g, b])), alpha]);
    }
    if include_opacities {
        values.extend(ports.map(|alpha| alpha.unwrap_or(-1.0)));
    }
    Ok(js_sys::Float64Array::from(values.as_slice()).into())
}
