//! Flat copies across the generated ABI; the root SDK exposes named points.

use labcolors_core::Srgb8;
use labcolors_core::lcs::{LcsPoint, LcsViewing};
use wasm_bindgen::prelude::*;

fn invalid(code: &str, operation: &str) -> JsValue {
    super::program_error("Invalid LCS request", code, operation).into()
}

fn viewing(name: &str) -> Option<LcsViewing> {
    match name {
        "average" => Some(LcsViewing::Average),
        "dim" => Some(LcsViewing::Dim),
        _ => None,
    }
}

fn point(values: &js_sys::Array, operation: &str) -> Result<LcsPoint, JsValue> {
    if values.length() != 4 {
        return Err(invalid("invalid_lcs_point", operation));
    }
    let coordinate = |i| {
        values
            .get(i)
            .as_f64()
            .ok_or_else(|| invalid("invalid_lcs_point", operation))
    };
    let viewing = values
        .get(3)
        .as_string()
        .as_deref()
        .and_then(viewing)
        .ok_or_else(|| invalid("invalid_lcs_viewing", operation))?;
    Ok(LcsPoint {
        jp: coordinate(0)?,
        u: coordinate(1)?,
        v: coordinate(2)?,
        viewing,
    })
}

#[wasm_bindgen(js_name = lcsFromSrgbValue)]
pub fn lcs_from_srgb(rgb: &[u8], context: &str) -> Result<Vec<f64>, JsValue> {
    const OP: &str = "lcsFromSrgb";
    let bytes = rgb.try_into().map_err(|_| invalid("invalid_color", OP))?;
    let viewing = viewing(context).ok_or_else(|| invalid("invalid_lcs_viewing", OP))?;
    let p = LcsPoint::from_srgb(Srgb8::new(bytes), viewing);
    Ok(vec![p.jp, p.u, p.v])
}

#[wasm_bindgen(js_name = lcsInterpolateValue)]
pub fn lcs_interpolate(
    start: &js_sys::Array,
    end: &js_sys::Array,
    fraction: f64,
) -> Result<Vec<f64>, JsValue> {
    const OP: &str = "lcsInterpolate";
    let p = point(start, OP)?
        .interpolate(point(end, OP)?, fraction)
        .map_err(|e| invalid(e.sdk_code(), OP))?;
    Ok(vec![p.jp, p.u, p.v])
}

#[wasm_bindgen(js_name = lcsToXyzValue)]
pub fn lcs_to_xyz(value: &js_sys::Array) -> Result<Option<Vec<f64>>, JsValue> {
    const OP: &str = "lcsToXyz";
    point(value, OP)?
        .to_xyz()
        .map(|xyz| xyz.map(Vec::from))
        .map_err(|e| invalid(e.sdk_code(), OP))
}

#[wasm_bindgen(js_name = lcsProjectSrgbValue)]
pub fn lcs_project_srgb(value: &js_sys::Array) -> Result<Vec<u8>, JsValue> {
    const OP: &str = "lcsProjectSrgb";
    point(value, OP)?
        .project_srgb()
        .map(|v| Vec::from(v.bytes()))
        .map_err(|e| invalid(e.sdk_code(), OP))
}
