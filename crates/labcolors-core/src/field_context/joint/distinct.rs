use super::*;
use crate::gradient_domain::{AffineSegmentPartition, GradientPosition};
use std::cmp::{Ordering, Reverse};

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

/// A point, or the open interval between two consecutive partition events.
/// Events include every field's original stops and byte transitions inside
/// each original segment. Every position inside an interval produces the same
/// complete tuple.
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
pub(super) struct Event {
    member: usize,
    position: GradientPosition,
    address: ProgramGradientEventV1,
    cell: FieldCell,
}

impl Event {
    fn new(member: usize, field: &InputField, cell: FieldCell) -> Self {
        let segment = cell.segment_index;
        let local = cell.local.representative();
        Self {
            member,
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

impl Ord for Event {
    fn cmp(&self, other: &Self) -> Ordering {
        self.position
            .compare(other.position)
            .then(self.member.cmp(&other.member))
    }
}

impl PartialOrd for Event {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Event {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Event {}

#[derive(Debug)]
pub(super) struct Cursor {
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
    fn new(member: usize, field: &InputField) -> Result<(Self, Event), ObservationError> {
        let mut partition = partition(field, 0);
        let cell = FieldCell {
            segment_index: 0,
            local: partition
                .next()
                .ok_or(ObservationError::InternalInvariant)?,
        };
        Ok((
            Self {
                right_of_event: None,
                partition,
            },
            Event::new(member, field, cell),
        ))
    }

    fn at_event(
        &mut self,
        field: &InputField,
        event: Event,
    ) -> Result<Option<Event>, ObservationError> {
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
        Ok(self.partition.next().map(|local| {
            Event::new(
                event.member,
                field,
                FieldCell {
                    segment_index,
                    local,
                },
            )
        }))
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
        events,
        advanced,
        cells,
        tuple,
        seen,
        ..
    } = scratch;
    cursors.clear();
    events.clear();
    cells.clear();
    seen.clear();
    tuple.clear();
    reserve_total(cursors, members.len())?;
    events
        .try_reserve(members.len())
        .map_err(|_| ObservationError::ResourceExhausted)?;
    reserve_total(advanced, members.len())?;
    reserve_total(cells, members.len())?;
    reserve_total(tuple, members.len())?;
    for (member, &i) in members.iter().enumerate() {
        fields[i].support.clear();
        let (cursor, event) = Cursor::new(member, &fields[i])?;
        cells.push(event.cell);
        events.push(Reverse(event));
        cursors.push(cursor);
    }
    let mut previous = None;
    let mut region_count = 0_usize;
    let mut changed = true;
    while let Some(Reverse(first)) = events.pop() {
        region_count = region_count
            .checked_add(if previous.is_some() { 2 } else { 1 })
            .ok_or(ObservationError::ResourceExhausted)?;
        if let Some(lower) = previous {
            if changed && store_tuple(fields, members, cells, tuple, Some(seen))? {
                store_region(
                    witnesses,
                    Between {
                        lower,
                        upper: first.address,
                    },
                )?;
            }
            changed = false;
        }
        advanced.clear();
        let mut event = first;
        loop {
            let member = event.member;
            advanced.push(member);
            changed |= cells[member].local.nominal() != event.cell.local.nominal();
            cells[member] = event.cell;
            if let Some(next) = cursors[member].at_event(&fields[members[member]], event)? {
                events.push(Reverse(next));
            }
            // All members at the same physical position must change before
            // recording a tuple. Schema order selects a reproducible address.
            let Some(Reverse(next)) = events.peek() else {
                break;
            };
            if !next.position.compare(first.position).is_eq() {
                break;
            }
            event = events.pop().ok_or(ObservationError::InternalInvariant)?.0;
        }
        if changed && store_tuple(fields, members, cells, tuple, Some(seen))? {
            store_region(witnesses, At(first.address))?;
        }
        changed = false;
        for &member in advanced.iter() {
            if let Some(right) = cursors[member].right_of_event.take() {
                changed |= cells[member].local.nominal() != right.local.nominal();
                cells[member] = right;
            }
        }
        previous = Some(first.address);
    }
    seen.clear();
    for &i in members {
        fields[i].region_count = region_count;
    }
    Ok(())
}

fn store_region(
    witnesses: &mut Vec<ProgramGradientRegionV1>,
    region: ProgramGradientRegionV1,
) -> Result<(), ObservationError> {
    witnesses
        .try_reserve(1)
        .map_err(|_| ObservationError::ResourceExhausted)?;
    witnesses.push(region);
    Ok(())
}
