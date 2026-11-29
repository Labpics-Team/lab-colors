//! Materialize complete encoded tuples on one explicitly shared coordinate.
use super::{FieldCell, FieldSupportV1, InputField, reserve_total};
use crate::Srgb8;
use crate::gradient_domain::{OpaqueSrgb8AffineSegment, SegmentCoordinate, joint_regions};
use crate::lcs_occurrence::ColorSignal;
use crate::observation::ObservationError;
use std::collections::HashSet;

mod distinct;
pub use distinct::{ProgramGradientEventV1, ProgramGradientRegionV1};

#[derive(Debug, Default)]
pub(super) struct JointPartitionScratch {
    segments: Vec<OpaqueSrgb8AffineSegment>,
    crossings: Vec<SegmentCoordinate>,
    cells: Vec<FieldCell>,
    cursors: Vec<distinct::Cursor>,
    events: std::collections::BinaryHeap<std::cmp::Reverse<distinct::Event>>,
    advanced: Vec<usize>,
    tuple: Vec<[u8; 3]>,
    seen: HashSet<Vec<[u8; 3]>>,
}

fn store_tuple(
    fields: &mut [InputField],
    members: &[usize],
    cells: &[FieldCell],
    tuple: &mut Vec<[u8; 3]>,
    seen: Option<&mut HashSet<Vec<[u8; 3]>>>,
) -> Result<bool, ObservationError> {
    if tuple
        .iter()
        .copied()
        .eq(cells.iter().map(|cell| cell.local.nominal()))
    {
        return Ok(false);
    }
    tuple.clear();
    tuple.extend(cells.iter().map(|cell| cell.local.nominal()));
    if let Some(seen) = seen {
        if seen.contains(tuple.as_slice()) {
            return Ok(false);
        }
        let mut key = Vec::new();
        reserve_total(&mut key, tuple.len())?;
        key.extend_from_slice(tuple);
        seen.try_reserve(1)
            .map_err(|_| ObservationError::ResourceExhausted)?;
        seen.insert(key);
    }
    for (&i, &witness) in members.iter().zip(cells) {
        let support = &mut fields[i].support;
        support
            .try_reserve(1)
            .map_err(|_| ObservationError::ResourceExhausted)?;
        support.push(FieldSupportV1 {
            value: ColorSignal::from_srgb8(Srgb8::new(witness.local.nominal())),
            witness,
        });
    }
    Ok(true)
}

pub(super) fn materialize_joint(
    fields: &mut [InputField],
    members: &[usize],
    scratch: &mut JointPartitionScratch,
    witnesses: &mut Vec<ProgramGradientRegionV1>,
) -> Result<(), ObservationError> {
    let grid = &fields[members[0]].stops;
    if members[1..].iter().any(|&i| {
        !fields[i]
            .stops
            .iter()
            .map(|stop| stop.position_bits)
            .eq(grid.iter().map(|stop| stop.position_bits))
    }) {
        return distinct::materialize(fields, members, scratch, witnesses);
    }
    let piecewise = grid.len() > 2;
    let JointPartitionScratch {
        segments,
        crossings,
        cells,
        tuple,
        seen,
        ..
    } = scratch;
    reserve_total(segments, members.len())?;
    reserve_total(cells, members.len())?;
    reserve_total(tuple, members.len())?;
    seen.clear();
    tuple.clear();
    for &member in members {
        fields[member].support.clear();
    }
    let mut region_count = 0usize;
    for s in 0..fields[members[0]].stops.len() - 1 {
        segments.clear();
        segments.extend(members.iter().map(|&i| {
            let stops = &fields[i].stops;
            OpaqueSrgb8AffineSegment::new(stops[s].color.bytes(), stops[s + 1].color.bytes())
        }));
        let regions =
            joint_regions(segments, crossings).map_err(|_| ObservationError::ResourceExhausted)?;
        for region in regions.skip(usize::from(s > 0)) {
            region_count = region_count
                .checked_add(1)
                .ok_or(ObservationError::ResourceExhausted)?;
            cells.clear();
            cells.extend(region.cells_on(segments).map(|local| FieldCell {
                segment_index: s,
                local,
            }));
            // On one affine segment every channel is monotone. Once a tuple
            // changes it cannot return. A piecewise path may revisit a tuple.
            store_tuple(fields, members, cells, tuple, piecewise.then_some(seen))?;
        }
    }
    seen.clear();
    for &member in members {
        fields[member].region_count = region_count;
    }
    Ok(())
}
