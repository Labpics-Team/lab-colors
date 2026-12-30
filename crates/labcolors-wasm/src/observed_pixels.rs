//! Транспорт совместно зарегистрированных плоскостей. Core определяет реальные кортежи и их координаты.
use super::{
    ProgramOperation, ProgramRuntime, ProgramSnapshot, accept_program_update, checked_u32,
    report_pixel, report_pixel_region, to_program_js_error,
};
use js_sys::{Float64Array, Int32Array, Uint8Array, Uint32Array};
use labcolors_core::program_wire::{
    PreparedProgramUpdateV1, ProgramPixelBindingsV1, ProgramPixelGridV1, ProgramPixelPlaneV1,
    ProgramRuntimeErrorV1, ProgramSessionV1,
};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

fn invalid_pixels() -> JsValue {
    to_program_js_error(
        ProgramRuntimeErrorV1::Update,
        ProgramOperation::UpdateObservedPixels,
    )
}

fn signed_coordinate(value: JsValue) -> Result<i32, JsValue> {
    let value = value
        .as_f64()
        .filter(|n| n.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(n))
        .ok_or_else(invalid_pixels)?;
    Ok(value as i32)
}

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
pub struct ColorPixelGrid {
    grid: Arc<ProgramPixelGridV1>,
}

#[wasm_bindgen]
impl ColorPixelGrid {
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "number")] x: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] y: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] width: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] height: JsValue,
    ) -> Result<Self, JsValue> {
        let grid = ProgramPixelGridV1::new(
            signed_coordinate(x)?,
            signed_coordinate(y)?,
            checked_u32(width).ok_or_else(invalid_pixels)?,
            checked_u32(height).ok_or_else(invalid_pixels)?,
        )
        .map_err(|e| to_program_js_error(e, ProgramOperation::UpdateObservedPixels))?;
        Ok(Self {
            grid: Arc::new(grid),
        })
    }

    pub fn alpha8(&self, input: &Uint8Array) -> Result<ColorPixelCoverage, JsValue> {
        let op = ProgramOperation::UpdateObservedPixels;
        let bytes = copy_input(input.length(), op, |dst| input.copy_to(dst))?;
        self.grid
            .own_alpha8(bytes)
            .map(|plane| ColorPixelCoverage { plane })
            .map_err(|e| to_program_js_error(e, op))
    }

    pub fn rgba8(&self, rgba: &Uint8Array) -> Result<ColorPixelPlane, JsValue> {
        let plane = capture_plane(&self.grid, rgba, ProgramOperation::UpdateObservedPixels)?;
        Ok(ColorPixelPlane { plane })
    }

    pub fn rectangle(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] x: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] y: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] width: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] height: JsValue,
    ) -> Result<ColorPixelArea, JsValue> {
        self.grid
            .rectangle(
                signed_coordinate(x)?,
                signed_coordinate(y)?,
                checked_u32(width).ok_or_else(invalid_pixels)?,
                checked_u32(height).ok_or_else(invalid_pixels)?,
            )
            .map(|area| ColorPixelArea { area })
            .map_err(|error| to_program_js_error(error, ProgramOperation::UpdateObservedPixels))
    }

    pub fn points(&self, xy: &Int32Array) -> Result<ColorPixelArea, JsValue> {
        if !xy.is_instance_of::<Int32Array>() {
            return Err(invalid_pixels());
        }
        let op = ProgramOperation::UpdateObservedPixels;
        let points = copy_input(xy.length(), op, |dst| xy.copy_to(dst))?;
        self.grid
            .points(&points)
            .map(|area| ColorPixelArea { area })
            .map_err(|e| to_program_js_error(e, op))
    }

    pub fn mask(&self, bytes: &Uint8Array) -> Result<ColorPixelArea, JsValue> {
        let op = ProgramOperation::UpdateObservedPixels;
        let bytes = copy_input(bytes.length(), op, |dst| bytes.copy_to(dst))?;
        self.grid
            .mask(&bytes)
            .map(|area| ColorPixelArea { area })
            .map_err(|error| to_program_js_error(error, op))
    }

    pub fn observation(&self, solids: &Uint8Array) -> Result<RegisteredPixelInputs, JsValue> {
        let op = ProgramOperation::UpdateObservedPixels;
        let bytes = copy_input(solids.length(), op, |dst| solids.copy_to(dst))?;
        let bindings = ProgramPixelBindingsV1::new(self.grid.clone(), &bytes)
            .map_err(|e| to_program_js_error(e, op))?;
        Ok(RegisteredPixelInputs { bindings })
    }
}

#[wasm_bindgen]
pub struct ColorPixelPlane {
    plane: ProgramPixelPlaneV1,
}

#[wasm_bindgen]
pub struct ColorPixelCoverage {
    plane: labcolors_core::program_wire::ProgramPixelCoverageV1,
}
#[wasm_bindgen]
impl ColorPixelCoverage {
    #[wasm_bindgen(js_name=alphaAt)]
    pub fn alpha_at(&self, x: f64, y: f64) -> Option<u8> {
        let (col, row) = (x as i32, y as i32);
        if f64::from(col) != x || f64::from(row) != y {
            return None;
        }
        self.plane.alpha8_at(col, row)
    }
    #[wasm_bindgen(js_name=copyAlpha8)]
    pub fn copy_alpha8(&self) -> Result<Vec<u8>, JsValue> {
        self.plane
            .copy_alpha8()
            .map_err(|e| to_program_js_error(e, ProgramOperation::UpdateObservedPixels))
    }
    #[wasm_bindgen(js_name=patchAlpha8)]
    pub fn patch_alpha8(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        input: &Uint8Array,
    ) -> Result<ColorPixelCoverage, JsValue> {
        let op = ProgramOperation::UpdateObservedPixels;
        let (left, top, w, h) = bounds(x, y, width, height)?;
        let bytes = copy_input(input.length(), op, |dst| input.copy_to(dst))?;
        let plane = self
            .plane
            .patch_alpha8(left, top, w, h, &bytes)
            .map_err(|e| to_program_js_error(e, op))?;
        Ok(Self { plane })
    }
}
fn bounds(x: f64, y: f64, width: f64, height: f64) -> Result<(i32, i32, u32, u32), JsValue> {
    let (left, top, w, h) = (x as i32, y as i32, width as u32, height as u32);
    if [f64::from(left), f64::from(top), f64::from(w), f64::from(h)] != [x, y, width, height] {
        return Err(invalid_pixels());
    }
    Ok((left, top, w, h))
}

#[wasm_bindgen]
pub struct ColorPixelArea {
    area: labcolors_core::program_wire::ProgramPixelAreaV1,
}

#[wasm_bindgen]
pub struct ColorPixelAxis {
    axis: Arc<labcolors_core::program_wire::ProgramPixelAxisV1>,
}
#[wasm_bindgen]
impl ColorPixelArea {
    pub fn correspondence(&self) -> ColorPixelAxis {
        ColorPixelAxis {
            axis: self.area.correspondence(),
        }
    }
    #[wasm_bindgen(js_name=onAxis)]
    pub fn on_axis(&self, axis: &ColorPixelAxis) -> Result<ColorPixelArea, JsValue> {
        self.area
            .on_axis(&axis.axis)
            .map(|area| ColorPixelArea { area })
            .map_err(|e| to_program_js_error(e, ProgramOperation::UpdateObservedPixels))
    }
}

#[wasm_bindgen]
impl ColorPixelPlane {
    #[wasm_bindgen(js_name = copyRgba8)]
    pub fn copy_rgba8(&self) -> Result<Vec<u8>, JsValue> {
        self.plane
            .copy_rgba8()
            .map_err(|e| to_program_js_error(e, ProgramOperation::UpdateObservedPixels))
    }

    #[wasm_bindgen(js_name = patchRgba8)]
    pub fn patch_rgba8(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        rgba: &Uint8Array,
    ) -> Result<ColorPixelPlane, JsValue> {
        let op = ProgramOperation::UpdateObservedPixels;
        let (left, top, w, h) = bounds(x, y, width, height)?;
        let bytes = copy_input(rgba.length(), op, |dst| rgba.copy_to(dst))?;
        let plane = self
            .plane
            .patch_rgba8(left, top, w, h, &bytes)
            .map_err(|e| to_program_js_error(e, op))?;
        Ok(Self { plane })
    }
}

#[wasm_bindgen]
pub struct RegisteredPixelInputs {
    bindings: ProgramPixelBindingsV1,
}

#[wasm_bindgen]
impl RegisteredPixelInputs {
    #[wasm_bindgen(js_name=bindOpacity)]
    pub fn bind_opacity(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number")] port: JsValue,
        coverage: &ColorPixelCoverage,
    ) -> Result<(), JsValue> {
        self.bindings
            .bind_opacity(
                checked_u32(port).ok_or_else(invalid_pixels)?,
                &coverage.plane,
            )
            .map_err(|e| to_program_js_error(e, ProgramOperation::UpdateObservedPixels))
    }

    #[wasm_bindgen(js_name=place)]
    pub fn place(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number")] occurrence: JsValue,
        area: &ColorPixelArea,
    ) -> Result<(), JsValue> {
        self.bindings
            .bind_area(
                checked_u32(occurrence).ok_or_else(invalid_pixels)?,
                &area.area,
            )
            .map_err(|e| to_program_js_error(e, ProgramOperation::UpdateObservedPixels))
    }

    pub fn bind(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number")] slot: JsValue,
        plane: &ColorPixelPlane,
    ) -> Result<(), JsValue> {
        self.bindings
            .bind(checked_u32(slot).ok_or_else(invalid_pixels)?, &plane.plane)
            .map_err(|e| to_program_js_error(e, ProgramOperation::UpdateObservedPixels))
    }
}

impl RegisteredPixelInputs {
    fn prepare<'a>(
        &self,
        session: &'a mut ProgramSessionV1,
        revision: JsValue,
        op: ProgramOperation,
        opacities: Option<Vec<f64>>,
        priority: Option<&str>,
    ) -> Result<PreparedProgramUpdateV1<'a>, JsValue> {
        let revision = u64::try_from(revision)
            .map_err(|_| to_program_js_error(ProgramRuntimeErrorV1::Update, op))?;
        self.bindings
            .prepare_with_goal(
                session,
                revision,
                &super::material_inputs(opacities, op)?,
                super::resolution_goal(priority, op)?,
            )
            .map_err(|e| to_program_js_error(e, op))
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare<'a>(
    session: &'a mut ProgramSessionV1,
    revision: JsValue,
    region: &Float64Array,
    solids: &Uint8Array,
    plane_slots: &Uint32Array,
    rgba: &Uint8Array,
    opacities: Option<Vec<f64>>,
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
        .prepare_observed_pixel_planes_with_opacities(
            revision,
            &grid,
            &colors,
            &slots,
            &planes,
            &super::material_inputs(opacities, operation)?,
        )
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
        opacities: Option<Vec<f64>>,
        priority: Option<String>,
    ) -> Result<JsValue, JsValue> {
        if let Some(accept) = accept {
            let op = ProgramOperation::UpdateObservedPixelsWith;
            accept_program_update(
                self.prepare(
                    &mut runtime.inner,
                    revision,
                    op,
                    opacities,
                    priority.as_deref(),
                )?,
                &accept,
                op,
            )
        } else {
            let prepared = self.prepare(
                &mut runtime.inner,
                revision,
                ProgramOperation::UpdateObservedPixels,
                opacities,
                priority.as_deref(),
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
        opacities: Option<Vec<f64>>,
    ) -> Result<ProgramSnapshot, JsValue> {
        let proposal = prepare(
            &mut self.inner,
            revision,
            region,
            solids,
            plane_slots,
            rgba,
            opacities,
            ProgramOperation::UpdateObservedPixels,
        )?;
        Ok(ProgramSnapshot {
            inner: proposal.commit(),
        })
    }

    /// The consumer accepts or refuses the complete observed revision and its selected paints.
    #[wasm_bindgen(js_name = updateObservedPixelsWith, unchecked_return_type = "ProgramSnapshot | undefined")]
    #[allow(clippy::too_many_arguments)]
    pub fn update_observed_pixels_with(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "bigint")] revision: JsValue,
        region: &Float64Array,
        solids: &Uint8Array,
        plane_slots: &Uint32Array,
        rgba: &Uint8Array,
        #[wasm_bindgen(unchecked_param_type = "(snapshot: ProgramSnapshot) => boolean")]
        accept: &js_sys::Function,
        opacities: Option<Vec<f64>>,
    ) -> Result<JsValue, JsValue> {
        let op = ProgramOperation::UpdateObservedPixelsWith;
        let proposal = prepare(
            &mut self.inner,
            revision,
            region,
            solids,
            plane_slots,
            rgba,
            opacities,
            op,
        )?;
        accept_program_update(proposal, accept, op)
    }
}

#[wasm_bindgen]
impl ProgramSnapshot {
    #[wasm_bindgen(js_name=placedPixelWitness,unchecked_return_type="Readonly<{x: number; y: number}> | null")]
    pub fn placed_pixel_witness(
        &self,
        violation: JsValue,
        occurrence: JsValue,
    ) -> Result<JsValue, JsValue> {
        let Some((violation, occurrence)) = checked_u32(violation).zip(checked_u32(occurrence))
        else {
            return Ok(JsValue::NULL);
        };
        let Some(pixel) = self
            .inner
            .placed_pixel_witness(violation as usize, occurrence)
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

    #[wasm_bindgen(js_name=locatedPixelRegion,unchecked_return_type="Readonly<{x: number; y: number; width: number; height: number}> | null")]
    pub fn located_pixel_region(&self) -> Result<JsValue, JsValue> {
        let Some(region) = self.inner.located_pixel_region() else {
            return Ok(JsValue::NULL);
        };
        report_pixel_region(
            region.origin().x,
            region.origin().y,
            region.width(),
            region.height(),
        )
        .map_err(|_| {
            to_program_js_error(
                ProgramRuntimeErrorV1::ResourceExhausted,
                ProgramOperation::Diagnostics,
            )
        })
    }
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
