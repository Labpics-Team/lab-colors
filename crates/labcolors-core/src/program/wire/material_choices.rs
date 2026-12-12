use super::*;
use crate::composition::AdmittedOpacityV1;
use crate::program_session::OpacityAlternativesV1;
use std::collections::HashSet;
use std::sync::Arc;

pub(super) enum EncodedAlternatives {
    Values(Arc<[AdmittedOpacityV1]>),
    Through(u8),
}

impl EncodedAlternatives {
    pub(super) fn admit(self, reference: f64) -> Option<OpacityAlternativesV1> {
        let reference = AdmittedOpacityV1::new(reference).ok()?;
        match self {
            Self::Values(values) => {
                (!values.contains(&reference)).then_some(OpacityAlternativesV1::Values(values))
            }
            Self::Through(through) => {
                let from = (reference.value() * 255.0).round() as u8;
                (from != through && reference.value() == f64::from(from) / 255.0)
                    .then_some(OpacityAlternativesV1::Unorm8 { from, through })
            }
        }
    }
}

pub(super) fn read(
    reader: &mut WireReader<'_>,
    observed: &[u32],
) -> Result<Vec<(u32, Option<EncodedAlternatives>)>, ProgramWireErrorV1> {
    let offset = reader.offset;
    let count = reader.read_count()?;
    if count == 0 {
        return Err(reader.declaration_error(offset));
    }
    let exhausted = || ProgramWireErrorV1::ResourceExhausted {
        section: WireSectionV1::JointSelection,
    };
    let mut records = Vec::new();
    records
        .try_reserve_exact(count as usize)
        .map_err(|_| exhausted())?;
    let mut literal_budget = MAX_SECTION_ENTRIES_V1;
    for _ in 0..count {
        let offset = reader.offset;
        let port = reader.read_u32()?;
        if records.last().is_some_and(|&(last, _)| last >= port)
            || observed.binary_search(&port).is_ok()
        {
            return Err(reader.declaration_error(offset));
        }
        let encoded = match reader.read_u8()? {
            1 => {
                let n = reader.read_count()?;
                if n == 0 {
                    return Err(reader.declaration_error(offset));
                }
                literal_budget = literal_budget.checked_sub(n).ok_or_else(exhausted)?;
                let mut values = Vec::new();
                let mut seen = HashSet::new();
                values
                    .try_reserve_exact(n as usize)
                    .map_err(|_| exhausted())?;
                seen.try_reserve(n as usize).map_err(|_| exhausted())?;
                for _ in 0..n {
                    let alpha = AdmittedOpacityV1::new(reader.read_f64_bits()?)
                        .map_err(|_| reader.declaration_error(offset))?;
                    if !seen.insert(alpha.bits()) {
                        return Err(reader.declaration_error(offset));
                    }
                    values.push(alpha);
                }
                EncodedAlternatives::Values(values.into())
            }
            2 => EncodedAlternatives::Through(reader.read_u8()?),
            _ => return Err(reader.declaration_error(offset)),
        };
        records.push((port, Some(encoded)));
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(
        kind: u8,
        payload: &[u8],
        observed: &[u32],
    ) -> Result<EncodedAlternatives, ProgramWireErrorV1> {
        let mut bytes = Vec::from(1u32.to_le_bytes());
        bytes.extend(9u32.to_le_bytes());
        bytes.push(kind);
        bytes.extend(payload);
        let mut reader = WireReader::new(&bytes);
        reader.enter(WireSectionV1::JointSelection);
        read(&mut reader, observed)?
            .pop()
            .and_then(|(_, alternatives)| alternatives)
            .ok_or_else(|| reader.declaration_error(0))
    }

    #[test]
    fn placed_equality_uses_the_emitter_of_the_chosen_material_at_the_same_coordinate()
    -> Result<(), crate::program_wire::ProgramRuntimeErrorV1> {
        use crate::program_wire::{
            ProgramPixelGridV1, ProgramPixelInputV1, ProgramSnapshotStateV1, compile_color_program,
        };
        let gray = Srgb8::new([128; 3]);
        let mut builder = ProgramWireBuilderV1::new();
        builder
            .source(1, gray)
            .fixed_target(2, 1)
            .surface_input_port(3)
            .opacity_input(4, 0.5)
            .opacity_input(5, 0.5)
            .solid_paint(6, 2)
            .opacity_paint(7, 6, 4)
            .opacity_paint(8, 6, 5)
            .input_surface(9, 3)
            .source_over_occurrence(10, 7, 9, 0.0, 0.0, 0)
            .occurrence_surface(11, 10)
            .source_over_occurrence(12, 8, 11, 0.0, 0.0, 0)
            .output(13, 8);
        let rule = builder.constraint_section(true);
        push_u32(rule, 14);
        rule.push(KIND_VISIBLE_PAIR_SEPARATION);
        push_u32(rule, 10);
        push_u32(rule, 12);
        push_f64_bits(rule, 0.0);
        push_f64_bits(rule, 0.0);
        let mut selection = (5 | MATERIAL_CHOICES_FLAG_V3).to_le_bytes().to_vec();
        push_u32(&mut selection, 0);
        push_u32(&mut selection, 1);
        push_u32(&mut selection, 5);
        selection.push(1);
        push_u32(&mut selection, 1);
        push_f64_bits(&mut selection, 0.0);
        let bytes = builder
            .finish_with_selection(PROGRAM_WIRE_VERSION_V3, 1, &selection)
            .expect("encode the two overlapping occurrences");
        let mut session = compile_color_program(&bytes)?.instantiate(1)?;
        let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 2, 1)?);
        let first = grid.points(&[0, 0])?;
        let axis = first.correspondence();
        let parent = first.on_axis(&axis)?;
        let coincident = grid.points(&[0, 0])?.on_axis(&axis)?;
        let separate = grid.points(&[1, 0])?.on_axis(&axis)?;
        let inputs = [ProgramPixelInputV1::solid(gray)];
        for (revision, child) in [(1, &coincident), (2, &separate), (3, &coincident)] {
            let frame = session
                .prepare_placed_pixels(revision, &grid, &inputs, &[(10, &parent), (12, child)])?
                .commit();
            if revision == 2 {
                assert_eq!(frame.state(), ProgramSnapshotStateV1::Unsatisfied);
            } else {
                assert_eq!(frame.state(), ProgramSnapshotStateV1::Ready);
                assert_eq!(frame.outputs()[0].opacity(), 0.0);
            }
        }
        Ok(())
    }

    #[test]
    fn stepped_materials_require_an_exact_distinct_start_and_an_internal_port() {
        assert!(record(2, &[127], &[]).unwrap().admit(0.5).is_none());
        assert!(
            record(2, &[128], &[])
                .unwrap()
                .admit(128.0 / 255.0)
                .is_none()
        );
        assert!(
            record(2, &[129], &[])
                .unwrap()
                .admit(128.0 / 255.0)
                .is_some()
        );
        assert!(record(2, &[127], &[9]).is_err());
        assert!(record(2, &[], &[]).is_err());
    }

    #[test]
    fn literal_materials_preserve_values_and_reject_empty_or_repeated_preferences()
    -> Result<(), ProgramWireErrorV1> {
        let values = |values: &[f64]| {
            let mut bytes = Vec::from((values.len() as u32).to_le_bytes());
            for alpha in values {
                bytes.extend(alpha.to_le_bytes());
            }
            record(1, &bytes, &[])
        };
        for invalid in [&[][..], &[0.0, -0.0], &[1.1], &[f64::NAN]] {
            assert!(values(invalid).is_err());
        }
        assert!(values(&[0.25])?.admit(0.25).is_none());
        let admitted = values(&[0.5001, 0.5])?
            .admit(0.2)
            .expect("two distinct alternatives to 0.2");
        assert_eq!(admitted.at(0).value(), 0.5001);
        assert_eq!(admitted.at(1).value(), 0.5);
        Ok(())
    }
}
