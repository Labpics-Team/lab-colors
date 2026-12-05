use super::{ProgramOperation, ProgramRuntime};
use js_sys::{Array, Float64Array, Function};
use labcolors_core::Srgb8;
use labcolors_core::program_wire::{
    CompositionCoat, CompositionFrame, MaterialOpacityTrial, RasterPreparation, SourceOverStack,
    select_source_over,
};
use wasm_bindgen::prelude::*;

fn passes<Paint: Copy>(
    rows: JsValue,
    pigment: impl Fn(u32) -> Option<Paint>,
) -> Result<Vec<SourceOverStack<u32, Paint>>, JsValue> {
    let invalid = || JsValue::from_str("invalid declared source-over stack");
    rows.dyn_into::<Array>()?
        .iter()
        .map(|row| {
            let row = row.dyn_into::<Array>()?;
            if row.length() % 2 != 1 {
                return Err(invalid());
            }
            let mut pass =
                SourceOverStack::new(super::checked_u32(row.get(0)).ok_or_else(invalid)?);
            for i in (1..row.length()).step_by(2) {
                let paint = super::checked_u32(row.get(i))
                    .and_then(&pigment)
                    .ok_or_else(invalid)?;
                let alpha = row.get(i + 1).as_f64().ok_or_else(invalid)?;
                pass.push(CompositionCoat::new(paint, alpha).ok_or_else(invalid)?);
            }
            Ok(pass)
        })
        .collect()
}

fn ports(trial: MaterialOpacityTrial<'_>, observed: &[(u32, f64)]) -> Result<JsValue, JsValue> {
    let bound = trial
        .bind_observed(observed.to_vec())
        .map_err(|e| super::to_program_js_error(e, ProgramOperation::OpacityTrial))?;
    let values: Vec<_> = bound
        .into_iter()
        .flat_map(|(port, alpha)| [f64::from(port), alpha])
        .collect();
    Ok(Float64Array::from(values.as_slice()).into())
}

fn pack(rgb: Srgb8) -> u32 {
    let [r, g, b] = rgb.bytes();
    u32::from_be_bytes([0, r, g, b])
}

#[wasm_bindgen]
impl ProgramRuntime {
    /// Source-over stacks and pigment slots come from the same lowered graph.
    /// Each physically compatible structure gets a joint V3 preparation.
    #[wasm_bindgen(js_name = matchSourceOver)]
    pub fn match_source_over(
        &self,
        reference_ready: bool,
        ordinary_ready: bool,
        observed: Option<Vec<f64>>,
        read: &Function,
        structure: &Function,
        prepare: &Function,
    ) -> Result<Array, JsValue> {
        let observed = super::material_inputs(observed, ProgramOperation::OpacityTrial)?;
        let resolved = |slot: i32| {
            passes(read.call1(&JsValue::UNDEFINED, &slot.into())?, |packed| {
                let [0, r, g, b] = packed.to_be_bytes() else {
                    return None;
                };
                Some(Srgb8::new([r, g, b]))
            })
        };
        let reference = reference_ready.then(|| resolved(-1)).transpose()?;
        let ordinary = if ordinary_ready {
            Some(CompositionFrame {
                frame: 0,
                passes: resolved(0)?,
            })
        } else {
            None
        };
        let (outcome, selected) = select_source_over(
            reference.as_deref(),
            ordinary,
            self.inner.raster_opacities(),
            |trial| {
                passes(
                    structure.call1(&JsValue::UNDEFINED, &ports(trial, &observed)?)?,
                    Some,
                )
            },
            |trial, paints| -> Result<_, JsValue> {
                let values: Vec<_> = paints
                    .iter()
                    .flat_map(|&(slot, rgb)| [slot, pack(rgb)])
                    .collect();
                let pins = js_sys::Uint32Array::from(values.as_slice());
                let status =
                    prepare.call2(&JsValue::UNDEFINED, &ports(trial, &observed)?, &pins)?;
                match status.as_string().as_deref() {
                    Some("ready") => Ok(RasterPreparation::Ready(CompositionFrame {
                        frame: 1,
                        passes: resolved(1)?,
                    })),
                    Some("not-ready") => Ok(RasterPreparation::NotReady),
                    Some("search-limit") => Ok(RasterPreparation::SearchLimit),
                    Some("proposal-limit") => Ok(RasterPreparation::ProposalLimit),
                    _ => Err(JsValue::from_str("invalid composition proposal status")),
                }
            },
        )?;
        let result = Array::new();
        result.push(&outcome.as_str().into());
        let Some(selected) = selected else {
            return Ok(result);
        };
        result.push(&JsValue::from(selected.frame));
        let lists = Array::new();
        for pass in selected.passes {
            let row = Array::new();
            row.push(&pass.surface().copied().map_or(JsValue::NULL, JsValue::from));
            for coat in pass.coats() {
                row.push(&pack(coat.paint()).into());
                row.push(&coat.opacity().into());
            }
            lists.push(&row);
        }
        result.push(&lists);
        Ok(result)
    }
}
