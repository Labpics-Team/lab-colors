//! Передача именованных координат из обоих нативных SDK в схему Core.

use std::collections::HashMap;

use labcolors_core::program_wire::ProgramDeclaredFieldV1;

use crate::{LabColorsError, ProgramGradientStop, program::storage};

/// Opaque stops for one input. Equal names share a normalized coordinate in this update.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgramGradientField {
    pub input_index: u32,
    pub stops: Vec<ProgramGradientStop>,
    #[uniffi(default = None)]
    pub coordinate: Option<String>,
}

pub(crate) fn with_coordinate_gradients<T>(
    surfaces: &[u8],
    mut fields: Vec<ProgramGradientField>,
    operation: &str,
    invalid_code: &str,
    update: impl FnOnce(ProgramDeclaredFieldV1<'_>) -> Result<T, LabColorsError>,
) -> Result<T, LabColorsError> {
    let invalid = || LabColorsError::new(invalid_code, operation);
    let exhausted = || LabColorsError::new("program_resource_exhausted", operation);
    fields.sort_unstable_by_key(|field| field.input_index);
    let stop_count = fields.iter().try_fold(0usize, |count, field| {
        count.checked_add(field.stops.len()).ok_or_else(exhausted)
    })?;
    u32::try_from(stop_count).map_err(|_| invalid())?;
    let mut inputs = storage(fields.len(), operation)?;
    let mut coordinates = storage(fields.len(), operation)?;
    let mut offsets = storage(
        fields.len().checked_add(1).ok_or_else(exhausted)?,
        operation,
    )?;
    let mut positions = storage(stop_count, operation)?;
    let mut colors = storage(stop_count.checked_mul(3).ok_or_else(exhausted)?, operation)?;
    let mut leaders = HashMap::new();

    offsets.push(0);
    for field in fields {
        let input = field.input_index;
        let leader = match field.coordinate {
            Some(name) if name.is_empty() => return Err(invalid()),
            Some(name) => {
                leaders.try_reserve(1).map_err(|_| exhausted())?;
                *leaders.entry(name).or_insert(input)
            }
            None => input,
        };
        inputs.push(input);
        coordinates.push(leader);
        for stop in field.stops {
            positions.push(stop.at);
            colors.extend_from_slice(&[stop.color.red, stop.color.green, stop.color.blue]);
        }
        offsets.push(positions.len() as u32);
    }
    let declaration = match inputs.as_slice() {
        [input] => ProgramDeclaredFieldV1::from_gradient_rgb8(
            surfaces,
            *input as usize,
            &positions,
            &colors,
        ),
        _ => ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
            surfaces,
            &inputs,
            &coordinates,
            &offsets,
            &positions,
            &colors,
        ),
    }
    .map_err(|_| invalid())?;
    update(declaration)
}
