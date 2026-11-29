//! Транспорт совместно зарегистрированных плоскостей. Core определяет реальные кортежи и их координаты.
use super::{
    ProgramOperation, ProgramRuntime, ProgramSnapshot, accept_program_update, checked_u32,
    report_pixel, report_pixel_region, to_program_js_error,
};
use js_sys::{Float64Array, Uint8Array, Uint32Array};
use labcolors_core::Srgb8;
use labcolors_core::program_wire::{
    PreparedProgramUpdateV1, ProgramPixelGridV1, ProgramPixelInputV1, ProgramPixelPlaneV1,
    ProgramRuntimeErrorV1, ProgramSessionV1,
};
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::prelude::*;

// Keep typed arrays in JS until the allocation has succeeded. wasm-bindgen's
// slice ABI calls its infallible allocator before entering the Rust function.
fn copy_input<T: Default + Clone>(
    length: u32,
    operation: ProgramOperation,
    copy: impl FnOnce(&mut [T]),
) -> Result<Vec<T>, JsValue> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(length as usize)
        .map_err(|_| to_program_js_error(ProgramRuntimeErrorV1::ResourceExhausted, operation))?;
    values.resize(length as usize, T::default());
    copy(&mut values);
    Ok(values)
}

fn capture_plane(
    grid: &Arc<ProgramPixelGridV1>,
    rgba: &Uint8Array,
    operation: ProgramOperation,
) -> Result<ProgramPixelPlaneV1, JsValue> {
    let bytes = copy_input(rgba.length(), operation, |dst| rgba.copy_to(dst))?;
    grid.own_rgba8(bytes)
        .map_err(|e| to_program_js_error(e, operation))
}

#[wasm_bindgen]
pub struct RegisteredPixelGrid {
    grid: Arc<ProgramPixelGridV1>,
}

#[wasm_bindgen]
impl RegisteredPixelGrid {
    #[wasm_bindgen(constructor)]
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Result<Self, JsValue> {
        let grid = ProgramPixelGridV1::new(x, y, width, height)
            .map_err(|e| to_program_js_error(e, ProgramOperation::UpdateObservedPixels))?;
        Ok(Self {
            grid: Arc::new(grid),
        })
    }

    pub fn capture(&self, rgba: &Uint8Array) -> Result<RegisteredPixelPlane, JsValue> {
        let plane = capture_plane(&self.grid, rgba, ProgramOperation::UpdateObservedPixels)?;
        Ok(RegisteredPixelPlane {
            plane: Rc::new(plane),
        })
    }

    pub fn observation(&self, solids: &Uint8Array) -> Result<RegisteredPixelInputs, JsValue> {
        let op = ProgramOperation::UpdateObservedPixels;
        let n = solids.length() as usize;
        if !n.is_multiple_of(3) {
            return Err(to_program_js_error(ProgramRuntimeErrorV1::Update, op));
        }
        let bytes = copy_input(solids.length(), op, |dst| solids.copy_to(dst))?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(n / 3)
            .map_err(|_| to_program_js_error(ProgramRuntimeErrorV1::ResourceExhausted, op))?;
        values.extend(
            bytes
                .chunks_exact(3)
                .map(|rgb| RegisteredInput::Solid(Srgb8::new([rgb[0], rgb[1], rgb[2]]))),
        );
        Ok(RegisteredPixelInputs {
            grid: self.grid.clone(),
            values,
        })
    }
}

#[wasm_bindgen]
pub struct RegisteredPixelPlane {
    plane: Rc<ProgramPixelPlaneV1>,
}

enum RegisteredInput {
    Solid(Srgb8),
    Plane(Rc<ProgramPixelPlaneV1>),
}

#[wasm_bindgen]
pub struct RegisteredPixelInputs {
    grid: Arc<ProgramPixelGridV1>,
    values: Vec<RegisteredInput>,
}

#[wasm_bindgen]
impl RegisteredPixelInputs {
    pub fn bind(&mut self, slot: u32, plane: &RegisteredPixelPlane) -> Result<(), JsValue> {
        let entry = self.values.get_mut(slot as usize).ok_or_else(|| {
            to_program_js_error(
                ProgramRuntimeErrorV1::Update,
                ProgramOperation::UpdateObservedPixels,
            )
        })?;
        *entry = RegisteredInput::Plane(plane.plane.clone());
        Ok(())
    }
}

impl RegisteredPixelInputs {
    fn prepare<'a>(
        &self,
        session: &'a mut ProgramSessionV1,
        revision: JsValue,
        op: ProgramOperation,
    ) -> Result<PreparedProgramUpdateV1<'a>, JsValue> {
        let revision = u64::try_from(revision)
            .map_err(|_| to_program_js_error(ProgramRuntimeErrorV1::Update, op))?;
        let mut inputs = Vec::new();
        inputs
            .try_reserve_exact(self.values.len())
            .map_err(|_| to_program_js_error(ProgramRuntimeErrorV1::ResourceExhausted, op))?;
        inputs.extend(self.values.iter().map(|value| match value {
            RegisteredInput::Solid(color) => ProgramPixelInputV1::solid(*color),
            RegisteredInput::Plane(plane) => plane.input(),
        }));
        session
            .prepare_observed_pixels(revision, &self.grid, &inputs)
            .map_err(|e| to_program_js_error(e, op))
    }
}

fn prepare<'a>(
    session: &'a mut ProgramSessionV1,
    revision: JsValue,
    region: &Float64Array,
    solids: &Uint8Array,
    plane_slots: &Uint32Array,
    rgba: &Uint8Array,
    operation: ProgramOperation,
) -> Result<PreparedProgramUpdateV1<'a>, JsValue> {
    let invalid = || to_program_js_error(ProgramRuntimeErrorV1::Update, operation);
    let revision = u64::try_from(revision).map_err(|_| invalid())?;
    let mut bounds = [0.0; 4];
    if region.length() != 4 {
        return Err(invalid());
    }
    region.copy_to(&mut bounds);
    let [x, y, width, height] = bounds;
    let (left, top, w, h) = (x as i32, y as i32, width as u32, height as u32);
    if [f64::from(left), f64::from(top), f64::from(w), f64::from(h)] != bounds {
        return Err(invalid());
    }
    let grid =
        ProgramPixelGridV1::new(left, top, w, h).map_err(|e| to_program_js_error(e, operation))?;
    let colors = copy_input(solids.length(), operation, |dst| solids.copy_to(dst))?;
    let slots = copy_input(plane_slots.length(), operation, |dst| {
        plane_slots.copy_to(dst)
    })?;
    let plane_bytes = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(invalid)?;
    if plane_slots.length().checked_mul(plane_bytes) != Some(rgba.length()) {
        return Err(invalid());
    }
    let grid = Arc::new(grid);
    let mut planes = Vec::new();
    planes
        .try_reserve_exact(slots.len())
        .map_err(|_| to_program_js_error(ProgramRuntimeErrorV1::ResourceExhausted, operation))?;
    for i in 0..plane_slots.length() {
        let start = i * plane_bytes;
        planes.push(capture_plane(
            &grid,
            &rgba.subarray(start, start + plane_bytes),
            operation,
        )?);
    }
    session
        .prepare_observed_pixel_planes(revision, &grid, &colors, &slots, &planes)
        .map_err(|e| to_program_js_error(e, operation))
}

#[wasm_bindgen]
impl RegisteredPixelInputs {
    #[wasm_bindgen(unchecked_return_type = "ProgramSnapshot | undefined")]
    pub fn update(
        &self,
        runtime: &mut ProgramRuntime,
        #[wasm_bindgen(unchecked_param_type = "bigint")] revision: JsValue,
        accept: Option<js_sys::Function>,
    ) -> Result<JsValue, JsValue> {
        if let Some(accept) = accept {
            let op = ProgramOperation::UpdateObservedPixelsWith;
            accept_program_update(self.prepare(&mut runtime.inner, revision, op)?, &accept, op)
        } else {
            let prepared = self.prepare(
                &mut runtime.inner,
                revision,
                ProgramOperation::UpdateObservedPixels,
            )?;
            Ok(ProgramSnapshot {
                inner: prepared.commit(),
            }
            .into())
        }
    }
}

#[wasm_bindgen]
impl ProgramRuntime {
    /// One rectangular device region `[x,y,width,height]`, sorted schema slots and contiguous RGBA8 planes.
    #[wasm_bindgen(js_name = updateObservedPixels)]
    pub fn update_observed_pixels(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "bigint")] revision: JsValue,
        region: &Float64Array,
        solids: &Uint8Array,
        plane_slots: &Uint32Array,
        rgba: &Uint8Array,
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
        region: &Float64Array,
        solids: &Uint8Array,
        plane_slots: &Uint32Array,
        rgba: &Uint8Array,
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
