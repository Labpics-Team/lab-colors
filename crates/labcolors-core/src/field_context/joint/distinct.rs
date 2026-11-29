use super::*;
use crate::gradient_domain::{AffineSegmentPartition, GradientPosition};
use std::cmp::Ordering;

/// A transition in an original gradient segment. The normalized position is
/// exactly start + (end-start) * numerator/denominator, including subnormals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramGradientEventV1 {
    /// Input in the original schema.
    pub input_index: usize,
    /// First stop of the original segment.
    pub segment_index: usize,
    /// Numerator of the exact segment-local position.
    pub numerator: u16,
    /// Positive denominator of the exact segment-local position.
    pub denominator: u16,
}

/// A point, or the open interval between two consecutive byte transitions.
/// Every position inside such an interval produces the same complete tuple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramGradientRegionV1 {
    /// The exact event position.
    At(ProgramGradientEventV1),
    /// The open interval between two consecutive events on the same axis.
    Between {
        /// Lower boundary, excluded.
        lower: ProgramGradientEventV1,
        /// Upper boundary, excluded.
        upper: ProgramGradientEventV1,
    },
}

#[derive(Debug, Clone, Copy)]
struct Event {
    position: GradientPosition,
    address: ProgramGradientEventV1,
    cell: FieldCell,
}

impl Event {
    fn new(field: &InputField, cell: FieldCell) -> Self {
        let segment = cell.segment_index;
        let local = cell.local.representative();
        Self {
            position: GradientPosition::new(
                field.stops[segment].position(),
                field.stops[segment + 1].position(),
                local,
            ),
            address: ProgramGradientEventV1 {
                input_index: field.input,
                segment_index: segment,
                numerator: local.numerator(),
                denominator: local.denominator(),
            },
            cell,
        }
    }
}

#[derive(Debug)]
pub(super) struct Cursor {
    next: Option<Event>,
    active: FieldCell,
    right_of_event: Option<FieldCell>,
    partition: AffineSegmentPartition,
}

fn partition(field: &InputField, i: usize) -> AffineSegmentPartition {
    OpaqueSrgb8AffineSegment::new(
        field.stops[i].color.bytes(),
        field.stops[i + 1].color.bytes(),
    )
    .partition()
}

impl Cursor {
    fn new(field: &InputField) -> Result<Self, ObservationError> {
        let mut partition = partition(field, 0);
        let cell = FieldCell {
            segment_index: 0,
            local: partition
                .next()
                .ok_or(ObservationError::InternalInvariant)?,
        };
        Ok(Self {
            next: Some(Event::new(field, cell)),
            active: cell,
            right_of_event: None,
            partition,
        })
    }

    fn at_event(
        &mut self,
        field: &InputField,
        at: GradientPosition,
    ) -> Result<(), ObservationError> {
        let Some(event) = self.next else {
            return Ok(());
        };
        if event.position.compare(at) != Ordering::Equal {
            return Ok(());
        }
        self.active = event.cell;
        let mut segment_index = event.cell.segment_index;
        if event.cell.local.representative() == SegmentCoordinate::ONE
            && segment_index + 2 < field.stops.len()
        {
            segment_index += 1;
            self.partition = partition(field, segment_index);
            // The next segment starts at the very same stop. Consume it once.
            self.partition
                .next()
                .ok_or(ObservationError::InternalInvariant)?;
        }
        self.right_of_event = self.partition.next().map(|local| FieldCell {
            segment_index,
            local,
        });
        self.next = self.partition.next().map(|local| {
            Event::new(
                field,
                FieldCell {
                    segment_index,
                    local,
                },
            )
        });
        Ok(())
    }
}

pub(super) fn materialize(
    fields: &mut [InputField],
    members: &[usize],
    scratch: &mut JointPartitionScratch,
    witnesses: &mut Vec<ProgramGradientRegionV1>,
) -> Result<(), ObservationError> {
    use ProgramGradientRegionV1::{At, Between};
    let JointPartitionScratch {
        cursors,
        cells,
        tuple,
        seen,
        ..
    } = scratch;
    cursors.clear();
    seen.clear();
    tuple.clear();
    reserve_total(cursors, members.len())?;
    reserve_total(cells, members.len())?;
    reserve_total(tuple, members.len())?;
    for &i in members {
        fields[i].support.clear();
        cursors.push(Cursor::new(&fields[i])?);
    }
    let mut previous = None;
    let mut region_count = 0_usize;
    while let Some(event) = cursors
        .iter()
        .filter_map(|cursor| cursor.next)
        .min_by(|a, b| a.position.compare(b.position))
    {
        // Between native events all members stay in their current cells. At
        // a shared boundary all changes take effect together before any report.
        for region in previous
            .map(|lower| Between {
                lower,
                upper: event.address,
            })
            .into_iter()
            .chain(std::iter::once(At(event.address)))
        {
            region_count = region_count
                .checked_add(1)
                .ok_or(ObservationError::ResourceExhausted)?;
            cells.clear();
            for (&i, cursor) in members.iter().zip(cursors.iter_mut()) {
                if matches!(region, At(_)) {
                    cursor.at_event(&fields[i], event.position)?;
                }
                cells.push(cursor.active);
            }
            if store_tuple(fields, members, cells, tuple, Some(seen))? {
                witnesses
                    .try_reserve(1)
                    .map_err(|_| ObservationError::ResourceExhausted)?;
                witnesses.push(region);
            }
        }
        for cursor in cursors.iter_mut() {
            if let Some(right) = cursor.right_of_event.take() {
                cursor.active = right;
            }
        }
        previous = Some(event.address);
    }
    seen.clear();
    for &i in members {
        fields[i].region_count = region_count;
    }
    Ok(())
}
