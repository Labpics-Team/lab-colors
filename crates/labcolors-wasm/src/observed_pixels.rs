//! Транспорт совместно зарегистрированных плоскостей. Core определяет реальные кортежи и их координаты.
use super::{
    ProgramOperation, ProgramRuntime, ProgramSnapshot, accept_program_update, checked_u32,
    report_pixel, report_pixel_region, to_program_js_error,
};
use labcolors_core::Srgb8;
use labcolors_core::program_wire::{
    PreparedProgramUpdateV1, ProgramPixelGridV1, ProgramPixelInputV1, ProgramRuntimeErrorV1,
    ProgramSessionV1,
};
use wasm_bindgen::prelude::*;

fn prepare<'a>(
    session: &'a mut ProgramSessionV1,
    revision: JsValue,
    region: &[f64],
    solids: &[u8],
    plane_slots: &[u32],
    rgba: &[u8],
    operation: ProgramOperation,
) -> Result<PreparedProgramUpdateV1<'a>, JsValue> {
    let invalid = || to_program_js_error(ProgramRuntimeErrorV1::Update, operation);
    let revision = u64::try_from(revision).map_err(|_| invalid())?;
    let &[x, y, width, height] = region else {
        return Err(invalid());
    };
    let (left, top, w, h) = (x as i32, y as i32, width as u32, height as u32);
    if [f64::from(left), f64::from(top), f64::from(w), f64::from(h)] != *region
        || !solids.len().is_multiple_of(3)
        || plane_slots.is_empty()
    {
        return Err(invalid());
    }
    let grid =
        ProgramPixelGridV1::new(left, top, w, h).map_err(|e| to_program_js_error(e, operation))?;
    let plane_bytes = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(invalid)?;
    if plane_slots.len().checked_mul(plane_bytes) != Some(rgba.len()) {
        return Err(invalid());
    }
    let mut inputs = Vec::new();
    inputs
        .try_reserve_exact(solids.len() / 3)
        .map_err(|_| to_program_js_error(ProgramRuntimeErrorV1::ResourceExhausted, operation))?;
    let mut planes = plane_slots
        .iter()
        .copied()
        .zip(rgba.chunks_exact(plane_bytes))
        .peekable();
    for (index, color) in solids.chunks_exact(3).enumerate() {
        let input = if let Some((_, bytes)) = planes.next_if(|(slot, _)| *slot as usize == index) {
            grid.rgba8(bytes)
                .map_err(|e| to_program_js_error(e, operation))?
        } else {
            ProgramPixelInputV1::solid(Srgb8::new([color[0], color[1], color[2]]))
        };
        inputs.push(input);
    }
    if planes.next().is_some() {
        return Err(invalid());
    }
    session
        .prepare_observed_pixels(revision, &grid, &inputs)
        .map_err(|e| to_program_js_error(e, operation))
}

#[wasm_bindgen]
impl ProgramRuntime {
    /// One rectangular device region [x,y,width,height], sorted schema slots and contiguous RGBA8 planes.
    #[wasm_bindgen(js_name = updateObservedPixels)]
    pub fn update_observed_pixels(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "bigint")] revision: JsValue,
        region: &[f64],
        solids: &[u8],
        plane_slots: &[u32],
        rgba: &[u8],
    ) -> Result<ProgramSnapshot, JsValue> {
        let proposal = prepare(
            &mut self.inner,
            revision,
            region,
            solids,
            plane_slots,
            rgba,
            ProgramOperation::UpdateObservedPixels,
        )?;
        Ok(ProgramSnapshot {
            inner: proposal.commit(),
        })
    }

    /// The consumer accepts or refuses the complete observed revision and its selected paints.
    #[wasm_bindgen(js_name = updateObservedPixelsWith, unchecked_return_type = "ProgramSnapshot | undefined")]
    pub fn update_observed_pixels_with(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "bigint")] revision: JsValue,
        region: &[f64],
        solids: &[u8],
        plane_slots: &[u32],
        rgba: &[u8],
        #[wasm_bindgen(unchecked_param_type = "(snapshot: ProgramSnapshot) => boolean")]
        accept: &js_sys::Function,
    ) -> Result<JsValue, JsValue> {
        let op = ProgramOperation::UpdateObservedPixelsWith;
        let proposal = prepare(
            &mut self.inner,
            revision,
            region,
            solids,
            plane_slots,
            rgba,
            op,
        )?;
        accept_program_update(proposal, accept, op)
    }
}

#[wasm_bindgen]
impl ProgramSnapshot {
    /// Physical extent of the supplied pixel observations on this revision.
    #[wasm_bindgen(js_name = observedPixelRegion, unchecked_return_type = "Readonly<{x: number; y: number; width: number; height: number}> | null")]
    pub fn observed_pixel_region(&self) -> Result<JsValue, JsValue> {
        let Some(region) = self.inner.observed_pixel_region() else {
            return Ok(JsValue::NULL);
        };
        let origin = region.origin();
        report_pixel_region(origin.x, origin.y, region.width(), region.height()).map_err(|_| {
            to_program_js_error(
                ProgramRuntimeErrorV1::ResourceExhausted,
                ProgramOperation::Diagnostics,
            )
        })
    }
    /// Original index in diagnostics.witness.violations. Unlocated violations return null.
    #[wasm_bindgen(js_name = observedPixelWitness, unchecked_return_type = "Readonly<{x: number; y: number}> | null")]
    pub fn observed_pixel_witness(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] violation: JsValue,
    ) -> Result<JsValue, JsValue> {
        let Some(pixel) =
            checked_u32(violation).and_then(|i| self.inner.observed_pixel_witness(i as usize))
        else {
            return Ok(JsValue::NULL);
        };
        report_pixel(pixel.x, pixel.y).map_err(|_| {
            to_program_js_error(
                ProgramRuntimeErrorV1::ResourceExhausted,
                ProgramOperation::Diagnostics,
            )
        })
    }
}
