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

fn point(values: &[f64], context: &str, operation: &str) -> Result<LcsPoint, JsValue> {
    let &[jp, u, v] = values else {
        return Err(invalid("invalid_lcs_point", operation));
    };
    let viewing = viewing(context).ok_or_else(|| invalid("invalid_lcs_viewing", operation))?;
    Ok(LcsPoint { jp, u, v, viewing })
}

#[wasm_bindgen(js_name = lcsFromSrgbValue)]
pub fn from_srgb(rgb: &[u8], context: &str) -> Result<Vec<f64>, JsValue> {
    const OP: &str = "lcsFromSrgb";
    let bytes = rgb.try_into().map_err(|_| invalid("invalid_color", OP))?;
    let viewing = viewing(context).ok_or_else(|| invalid("invalid_lcs_viewing", OP))?;
    let p = LcsPoint::from_srgb(Srgb8::new(bytes), viewing);
    Ok(vec![p.jp, p.u, p.v])
}

#[wasm_bindgen(js_name = lcsInterpolateValue)]
pub fn interpolate(
    start: &[f64],
    start_context: &str,
    end: &[f64],
    end_context: &str,
    fraction: f64,
) -> Result<Vec<f64>, JsValue> {
    const OP: &str = "lcsInterpolate";
    let p = point(start, start_context, OP)?
        .interpolate(point(end, end_context, OP)?, fraction)
        .map_err(|e| invalid(e.sdk_code(), OP))?;
    Ok(vec![p.jp, p.u, p.v])
}

#[wasm_bindgen(js_name = lcsToXyzValue)]
pub fn to_xyz(value: &[f64], context: &str) -> Result<Option<Vec<f64>>, JsValue> {
    const OP: &str = "lcsToXyz";
    point(value, context, OP)?
        .to_xyz()
        .map(|xyz| xyz.map(Vec::from))
        .map_err(|e| invalid(e.sdk_code(), OP))
}

#[wasm_bindgen(js_name = lcsProjectSrgbValue)]
pub fn project(value: &[f64], context: &str) -> Result<Vec<u8>, JsValue> {
    const OP: &str = "lcsProjectSrgb";
    point(value, context, OP)?
        .project_srgb()
        .map(|v| Vec::from(v.bytes()))
        .map_err(|e| invalid(e.sdk_code(), OP))
}
