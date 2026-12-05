use super::{ProgramOperation, ProgramRuntime};
use js_sys::{Array, Float64Array, Function, Uint32Array};
use labcolors_core::Srgb8;
use labcolors_core::program_wire::{
    CompositionFrame, MaterialOpacityTrial, RasterPreparation, select_source_over,
};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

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
        registration: &Array,
        prepare: &Function,
    ) -> Result<Array, JsValue> {
        let observed = super::material_inputs(observed, ProgramOperation::OpacityTrial)?;
        let op = |error| super::to_program_js_error(error, ProgramOperation::OpacityTrial);
        let invalid = || JsValue::from_str("invalid registered source-over inputs");
        let column = |i| -> Result<Vec<u32>, JsValue> {
            Ok(registration.get(i).dyn_into::<Uint32Array>()?.to_vec())
        };
        let roots = column(0)?;
        let layout = self
            .inner
            .raster_definition()
            .map_err(op)?
            .composition_layout(&roots)
            .map_err(op)?;
        let occurrences = column(1)?;
        let positions: HashMap<_, _> = occurrences
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| (id, 2 * i))
            .collect();
        let surface_ports = column(2)?;
        let grounds = |ids: Vec<u32>| -> Result<HashMap<u32, u32>, JsValue> {
            if ids.len() != surface_ports.len() {
                return Err(invalid());
            }
            let registered: HashMap<_, _> = surface_ports.iter().copied().zip(ids).collect();
            if registered.len() != surface_ports.len() {
                return Err(invalid());
            }
            Ok(registered)
        };
        let before = grounds(column(3)?)?;
        let current = grounds(column(4)?)?;
        if positions.len() != occurrences.len() {
            return Err(invalid());
        }
        let resolved = |slot: i32| {
            let rows = read
                .call1(&JsValue::UNDEFINED, &slot.into())?
                .dyn_into::<Float64Array>()?
                .to_vec();
            if rows.len() != occurrences.len() * 2 {
                return Err(invalid());
            }
            let surfaces = if slot < 0 { &before } else { &current };
            layout
                .resolved(
                    |id| surfaces.get(&id).copied(),
                    |id| {
                        let i = *positions.get(&id)?;
                        let packed = rows[i] as u32;
                        if rows[i] != f64::from(packed) {
                            return None;
                        }
                        let [0, r, g, b] = packed.to_be_bytes() else {
                            return None;
                        };
                        Some((Srgb8::new([r, g, b]), rows[i + 1]))
                    },
                )
                .map_err(op)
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
                layout
                    .structure(
                        |id| current.get(&id).copied(),
                        &trial.bind_observed(observed.clone()).map_err(op)?,
                    )
                    .map_err(op)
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
