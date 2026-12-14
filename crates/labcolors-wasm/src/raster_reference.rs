use super::ProgramRuntime;
use labcolors_core::program_wire::{
    CleanlinessPresentation, MaterialFieldPreference, OpaqueRasterReference, ProgramRuntimeErrorV1,
    RasterOpacityDomains, RasterPreparation, RasterSelection, RasterTrial, SwatchRaster,
    raster_paint_proposal, select_material_rasters,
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
        super::renderer_pixels(&row.get(2))?,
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
    })
}

type PigmentDomains = Vec<(u32, std::sync::Arc<[labcolors_core::Srgb8]>)>;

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
            presentation(field)?.into(),
            None,
            ordinary,
            observed,
            prepare,
            draw,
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
            MaterialFieldPreference::TowardReference(&reference.bitmap),
            None,
            ordinary,
            observed,
            prepare,
            draw,
        )
    }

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
            presentation(field)?.into(),
            Some(self.inner.raster_pigments()),
            ordinary,
            observed,
            prepare,
            draw,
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
    ) -> Result<js_sys::Array, JsValue> {
        self.choose_rendered_field(
            MaterialFieldPreference::TowardReference(&reference.bitmap),
            Some(self.inner.raster_pigments()),
            ordinary,
            observed,
            prepare,
            draw,
        )
    }
}

impl ProgramRuntime {
    fn choose_rendered_field(
        &self,
        preference: MaterialFieldPreference<'_>,
        pigments: Option<PigmentDomains>,
        ordinary: JsValue,
        observed: Option<Vec<f64>>,
        prepare: &js_sys::Function,
        draw: &js_sys::Function,
    ) -> Result<js_sys::Array, JsValue> {
        let operation = super::ProgramOperation::OpacityTrial;
        let observed = super::material_inputs(observed, operation)?;
        let image = FieldReadback::draw(draw, &ordinary)?.complete()?;
        let selected = image.select_composition(
            preference,
            ordinary,
            self.inner.raster_opacities(),
            pigments.as_deref().unwrap_or_default(),
            |trial, pins| {
                let ports = super::composition_input::ports(trial, &observed)?;
                let reply = if pigments.is_some() {
                    prepare.call2(
                        &JsValue::UNDEFINED,
                        &ports,
                        &super::composition_input::pigment_pins(pins),
                    )?
                } else {
                    prepare.call1(&JsValue::UNDEFINED, &ports)?
                };
                if reply.is_object() && !reply.is_null() {
                    return Ok(RasterPreparation::Ready(reply));
                }
                Ok(match reply.as_string().as_deref() {
                    Some("not-ready") => RasterPreparation::NotReady,
                    Some("search-limit") => RasterPreparation::SearchLimit,
                    Some("proposal-limit") => RasterPreparation::ProposalLimit,
                    _ => return Err(JsValue::from_str("invalid material preparation")),
                })
            },
            |frame, ordinary_image| {
                FieldReadback::draw(draw, frame)?.trial(ordinary_image, preference)
            },
        )?;
        let result = js_sys::Array::new();
        let rgb = |value: Option<labcolors_core::Srgb8>| {
            value.map_or(JsValue::NULL, |v| {
                js_sys::Uint8Array::from(v.bytes().as_slice()).into()
            })
        };
        result.push(&selected.frame);
        result.push(&JsValue::from_str(selected.decision.as_str()));
        result.push(&rgb(selected.ordinary_rgb));
        result.push(&rgb(selected.selected_rgb));
        result.push(&selected.image.width().into());
        result.push(&selected.image.height().into());
        result.push(&js_sys::Uint8ClampedArray::from(
            selected.image.into_rgba().as_slice(),
        ));
        Ok(result)
    }
}

#[wasm_bindgen]
impl ProgramRuntime {
    /// Open a private trial over the accepted graph. Each pair is a stable
    /// target id and its packed RGB24 pigment; all material ports retain their ids.
    #[wasm_bindgen(js_name = compositionTrial)]
    pub fn composition_trial(&self, pigments: &[u32]) -> Result<Option<ProgramRuntime>, JsValue> {
        use labcolors_core::program_wire::ProgramRuntimeErrorV1 as Error;
        let error = |e| super::to_program_js_error(e, super::ProgramOperation::OpacityTrial);
        let pairs = pigments.chunks_exact(2);
        if !pairs.remainder().is_empty() {
            return Err(error(Error::Update));
        }
        let mut pins = Vec::new();
        pins.try_reserve_exact(pairs.len())
            .map_err(|_| error(Error::ResourceExhausted))?;
        for pair in pairs {
            let [0, r, g, b] = pair[1].to_be_bytes() else {
                return Err(error(Error::Update));
            };
            pins.push((pair[0], labcolors_core::Srgb8::new([r, g, b])));
        }
        self.inner
            .raster_definition()
            .and_then(|definition| definition.composition_trial(&pins))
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
    let ports = paints.opacities_at(0);
    values
        .try_reserve_exact(rows.len().saturating_add(if include_opacities {
            ports.len()
        } else {
            0
        }))
        .map_err(|_| error(E::ResourceExhausted))?;
    for row in rows.chunks_exact(2) {
        let byte = u8::try_from(row[1]).map_err(|_| error(E::Update))?;
        let (rgb, alpha) = paints.paint(row[0], byte).ok_or_else(|| error(E::Update))?;
        let [r, g, b] = rgb.bytes();
        values.extend([f64::from(u32::from_be_bytes([0, r, g, b])), alpha]);
    }
    if include_opacities {
        values.extend(ports);
    }
    Ok(js_sys::Float64Array::from(values.as_slice()).into())
}
