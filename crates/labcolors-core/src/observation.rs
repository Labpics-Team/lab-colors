//! Admission of correlated point-sRGB8 observations.
//!
//! This module owns canonicalization and a linear prepare transaction only.
//! The F2 Session is the sole production owner of the current payload and the
//! only code allowed to bind an admitted observation to evaluator evidence.

mod material_field;
pub(crate) mod pixels;
use crate::shared::Shared;
use core::cmp::Ordering;
use core::ops::{Index, Range};
pub use material_field::ProgramByteOpacityV1;
pub(crate) use material_field::{ObservedOpacitiesV1, OpacityByteCases, OpacityCaseV1};
use pixels::PixelCapture;
use std::iter::FusedIterator;
use std::num::NonZeroUsize;

use crate::Srgb8;
use crate::appearance::SurfaceInputPortId;
use crate::field_context::DeclaredFieldV1;
pub(crate) use crate::field_context::{DeclaredFieldViewV1, SchemaOrderedFieldSourceV1};
use crate::lcs_occurrence::ColorSignal;

/// Schema-ordered values borrowed from one admitted physical case. A declared
/// coordinate changes its participating slots without copying fixed values.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PhysicalValuesV1<'a> {
    fixed: &'a [ColorSignal],
    replacement: FieldReplacement<'a>,
    pub(crate) material: Option<OpacityCaseV1<'a>>,
}

#[derive(Debug, Clone, Copy)]
enum FieldReplacement<'a> {
    None,
    One(usize, &'a ColorSignal),
    Joint(&'a DeclaredFieldV1, usize),
}

impl<'a> PhysicalValuesV1<'a> {
    fn from_slice(fixed: &'a [ColorSignal]) -> Self {
        Self {
            fixed,
            replacement: FieldReplacement::None,
            material: None,
        }
    }

    pub(crate) fn with_override(
        fixed: &'a [ColorSignal],
        index: usize,
        value: &'a ColorSignal,
    ) -> Self {
        Self {
            fixed,
            replacement: FieldReplacement::One(index, value),
            material: None,
        }
    }

    pub(crate) fn with_field(field: &'a DeclaredFieldV1, row: usize) -> Self {
        Self {
            fixed: field.fixed_values(),
            replacement: FieldReplacement::Joint(field, row),
            material: None,
        }
    }

    pub(crate) const fn len(self) -> usize {
        self.fixed.len()
    }

    pub(crate) fn get(self, index: usize) -> Option<&'a ColorSignal> {
        match self.replacement {
            FieldReplacement::One(replaced, value) if index == replaced => Some(value),
            FieldReplacement::Joint(field, row) => field.value_at(row, index),
            _ => self.fixed.get(index),
        }
    }

    /// Finite observations retain their original shared, contiguous backing.
    /// A compact field case has no equivalent borrowed contiguous slice.
    pub(crate) fn as_slice(self) -> Option<&'a [ColorSignal]> {
        matches!(self.replacement, FieldReplacement::None).then_some(self.fixed)
    }

    pub(crate) fn iter(self) -> PhysicalValuesIterV1<'a> {
        PhysicalValuesIterV1 {
            values: self,
            indices: 0..self.len(),
        }
    }
}

impl Index<usize> for PhysicalValuesV1<'_> {
    type Output = ColorSignal;

    fn index(&self, index: usize) -> &Self::Output {
        self.get(index)
            .expect("physical input index is in the admitted schema")
    }
}

impl PartialEq for PhysicalValuesV1<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.material == other.material && self.iter().eq(other.iter())
    }
}

impl Eq for PhysicalValuesV1<'_> {}

#[derive(Debug, Clone)]
pub(crate) struct PhysicalValuesIterV1<'a> {
    values: PhysicalValuesV1<'a>,
    indices: Range<usize>,
}

impl<'a> Iterator for PhysicalValuesIterV1<'a> {
    type Item = &'a ColorSignal;

    fn next(&mut self) -> Option<Self::Item> {
        self.values.get(self.indices.next()?)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.indices.size_hint()
    }
}

impl DoubleEndedIterator for PhysicalValuesIterV1<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.values.get(self.indices.next_back()?)
    }
}

impl ExactSizeIterator for PhysicalValuesIterV1<'_> {}
impl FusedIterator for PhysicalValuesIterV1<'_> {}

impl<'a> IntoIterator for PhysicalValuesV1<'a> {
    type Item = &'a ColorSignal;
    type IntoIter = PhysicalValuesIterV1<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Stable compile-time identity of one atomic observation boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ObservationGroupId(u32);

impl ObservationGroupId {
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }
}

/// Runtime instance/epoch of one atomic observation stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ObservationStreamId(u32);

impl ObservationStreamId {
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub(crate) const fn value(self) -> u32 {
        self.0
    }
}

/// Monotonic revision inside one [`ObservationStreamId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Revision(u64);

impl Revision {
    pub(crate) const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub(crate) const fn value(self) -> u64 {
        self.0
    }
}

/// Opaque provenance of one simultaneously observed tuple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ScenarioId(u32);

impl ScenarioId {
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub(crate) const fn value(self) -> u32 {
        self.0
    }
}

/// Opaque reason why the current observation is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct UnknownReasonId(u32);

impl UnknownReasonId {
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub(crate) const fn value(self) -> u32 {
        self.0
    }
}

/// One raw surface-input binding inside a correlated scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SurfaceInputBinding {
    pub(crate) port: SurfaceInputPortId,
    pub(crate) value: ColorSignal,
}

impl SurfaceInputBinding {
    pub(crate) const fn new(port: SurfaceInputPortId, value: ColorSignal) -> Self {
        Self { port, value }
    }
}

/// Raw tuple: every binding was observed simultaneously.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScenarioInput {
    pub(crate) id: ScenarioId,
    pub(crate) bindings: Vec<SurfaceInputBinding>,
}

/// Raw scenario collection before schema validation and canonicalization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ObservedScenarioSetInput {
    pub(crate) scenarios: Vec<ScenarioInput>,
}

/// Raw payload of one revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ObservationPayloadInput {
    Scenarios(ObservedScenarioSetInput),
    Unknown(UnknownReasonId),
}

/// Atomic update of one stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ObservationUpdateInput {
    pub(crate) stream: ObservationStreamId,
    pub(crate) revision: Revision,
    pub(crate) payload: ObservationPayloadInput,
}

/// Borrowed schema-ordered point-sRGB8 source for the package hot path.
///
/// The trait is crate-private. Callers provide one
/// value per compiled schema ordinal; no port IDs, transport words, or
/// intermediate keyed binding collections enter Core admission.
pub(crate) trait SchemaOrderedScenarioSourceV1 {
    fn materials(&self) -> Option<&ObservedOpacitiesV1> {
        None
    }
    /// Registered input has its own physical identity and a checked finite projection.
    fn pixel_capture(&self) -> Option<&Shared<PixelCapture>> {
        None
    }

    /// An admitted local observation whose full set of input values and witness
    /// addresses was proven to match this source. Only a committed binding can replay.
    fn verified_observation(&self) -> Option<&RevisionBoundObservationV1> {
        None
    }

    fn scenario_count(&self) -> usize;
    fn scenario_id(&self, scenario_index: usize) -> ScenarioId;
    fn value_count(&self, scenario_index: usize) -> usize;
    fn value(&self, scenario_index: usize, binding_index: usize) -> Srgb8;
}

/// One unique physical tuple inside the shared canonical backing.
///
/// Values are stored once in schema order. The schema remains attached to the
/// backing itself instead of being repeated beside every value.
#[derive(Debug, PartialEq, Eq)]
struct PhysicalScenario {
    values: Range<usize>,
    provenance: Range<usize>,
}

/// First canonical ordinal where an observation's intrinsic keyed schema and a
/// compiled consumer schema differ. `None` represents an exhausted side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ObservationSchemaMismatchV1 {
    case_index: usize,
    binding_index: usize,
    expected: Option<SurfaceInputPortId>,
    actual: Option<SurfaceInputPortId>,
}

impl ObservationSchemaMismatchV1 {
    pub(crate) const fn new(
        case_index: usize,
        binding_index: usize,
        expected: Option<SurfaceInputPortId>,
        actual: Option<SurfaceInputPortId>,
    ) -> Self {
        Self {
            case_index,
            binding_index,
            expected,
            actual,
        }
    }

    pub(crate) const fn into_parts(
        self,
    ) -> (
        usize,
        usize,
        Option<SurfaceInputPortId>,
        Option<SurfaceInputPortId>,
    ) {
        (
            self.case_index,
            self.binding_index,
            self.expected,
            self.actual,
        )
    }
}

/// Повторно используемое хранилище связанного набора сценариев. Успешно
/// выданный `RevisionBoundObservationV1` всегда непуст; `empty()` создаёт
/// только начальное состояние свободного pool-слота. Значения и provenance
/// лежат в плоских буферах.
#[derive(Debug, PartialEq, Eq)]
struct ObservedScenarioSet {
    pixel_capture: Option<Shared<PixelCapture>>,
    cases: Vec<PhysicalScenario>,
    values: Vec<ColorSignal>,
    provenance: Vec<ScenarioId>,
}

impl ObservedScenarioSet {
    const fn empty() -> Self {
        Self {
            pixel_capture: None,
            cases: Vec::new(),
            values: Vec::new(),
            provenance: Vec::new(),
        }
    }

    fn values(&self, case_index: usize) -> Option<&[ColorSignal]> {
        if let Some(capture) = &self.pixel_capture {
            let columns = capture.columns();
            let offset = case_index.checked_mul(columns)?;
            return self.values.get(offset..offset.checked_add(columns)?);
        }
        let values = &self.cases.get(case_index)?.values;
        self.values.get(values.start..values.end)
    }

    fn provenance(&self, case_index: usize) -> Option<&[ScenarioId]> {
        if self.pixel_capture.is_some() {
            return self.provenance.get(case_index).map(std::slice::from_ref);
        }
        let provenance = &self.cases.get(case_index)?.provenance;
        self.provenance.get(provenance.start..provenance.end)
    }
}

/// Finite observations and an analytic declared source remain distinct after
/// admission, while evaluators share the same physical case value projection.
#[derive(Debug, PartialEq, Eq)]
enum AdmittedContextV1 {
    Observations(ObservedScenarioSet),
    Field(DeclaredFieldV1),
}

/// Canonical immutable schema shared by the compiled recheck and every
/// admitted observation backing created for it.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(Clone))]
pub(crate) struct CanonicalObservationSchemaV1(Shared<[SurfaceInputPortId]>);

impl CanonicalObservationSchemaV1 {
    pub(crate) fn as_slice(&self) -> &[SurfaceInputPortId] {
        &self.0
    }

    fn shares_backing_with(&self, other: &Self) -> bool {
        Shared::ptr_eq(&self.0, &other.0)
    }

    /// Admission is the sole production boundary allowed to share the compiled
    /// schema handle: the immutable observation backing must prove the exact
    /// schema against which it was admitted.
    fn share_for_observation(&self) -> Self {
        Self(Shared::clone(&self.0))
    }

    #[cfg(test)]
    pub(crate) fn backing_ptr_for_test(&self) -> *const SurfaceInputPortId {
        self.0.as_ptr()
    }

    #[cfg(test)]
    pub(crate) fn strong_count_for_test(&self) -> usize {
        Shared::strong_count(&self.0)
    }
}

/// Автомату Session достаточно ровно трёх observation-lease: Failed удерживает
/// `cause + previous`, пока полностью материализованный prospective update ждёт
/// commit. Четвёртый слот был бы недоказанным запасом, а двух недостаточно для
/// атомарного отказа.
pub(crate) const OBSERVATION_ARENA_SLOT_COUNT_V1: usize = 3;

/// Закрытая identity общего слота observation backing и evaluator arena.
/// Она идентифицирует только хранилище; Session остаётся lifecycle-authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ObservationArenaSlotV1(u8);

impl ObservationArenaSlotV1 {
    const ALL: [Self; OBSERVATION_ARENA_SLOT_COUNT_V1] = [Self(0), Self(1), Self(2)];

    pub(crate) const fn index(self) -> usize {
        self.0 as usize
    }
}

mod arena {
    use super::{
        AdmittedContextV1, CanonicalObservationSchemaV1, DeclaredFieldV1,
        OBSERVATION_ARENA_SLOT_COUNT_V1, ObservationArenaSlotV1, ObservationError,
        ObservedScenarioSet, SchemaOrderedFieldSourceV1,
    };
    use crate::shared::Shared;

    /// Приватные поля делают construction backing недоступным даже через alias;
    /// родительский admission получает только готовый pool-owned handle.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) struct ObservationBackingV1 {
        arena_slot: ObservationArenaSlotV1,
        schema: CanonicalObservationSchemaV1,
        context: AdmittedContextV1,
        pub(super) opacities: Option<super::ObservedOpacitiesV1>,
    }

    impl ObservationBackingV1 {
        pub(super) const fn arena_slot(&self) -> ObservationArenaSlotV1 {
            self.arena_slot
        }

        pub(super) const fn schema(&self) -> &CanonicalObservationSchemaV1 {
            &self.schema
        }

        pub(super) const fn context(&self) -> &AdmittedContextV1 {
            &self.context
        }

        pub(super) const fn set(&self) -> Option<&ObservedScenarioSet> {
            match &self.context {
                AdmittedContextV1::Observations(set) => Some(set),
                AdmittedContextV1::Field(_) => None,
            }
        }
    }

    /// Три постоянных backing allocation во владении одной Session.
    ///
    /// Pool хранит ровно один `Shared` каждого свободного слота. Raw-head и evidence
    /// клонируют только этот control block, поэтому уникальность без аллокации
    /// доказывает, что освобождённый слот можно перезаписать.
    #[derive(Debug)]
    pub(crate) struct ObservationArenaPoolV1 {
        field_scratch: Option<crate::field_context::FieldPartitionScratch>,
        slots: [Shared<ObservationBackingV1>; OBSERVATION_ARENA_SLOT_COUNT_V1],
    }

    impl ObservationArenaPoolV1 {
        pub(crate) fn new(schema: &CanonicalObservationSchemaV1) -> Self {
            Self {
                field_scratch: None,
                slots: ObservationArenaSlotV1::ALL.map(|arena_slot| {
                    Shared::new(ObservationBackingV1 {
                        arena_slot,
                        schema: schema.share_for_observation(),
                        opacities: None,
                        context: AdmittedContextV1::Observations(ObservedScenarioSet::empty()),
                    })
                }),
            }
        }

        #[cfg(kani)]
        pub(super) fn distinct_backings(&self) -> [Shared<ObservationBackingV1>; 2] {
            let [first, second, _] = &self.slots;
            [Shared::clone(first), Shared::clone(second)]
        }

        pub(super) fn materialize_into(
            &mut self,
            opacities: Option<&super::ObservedOpacitiesV1>,
            materialize: impl FnOnce(&mut ObservedScenarioSet) -> Result<(), ObservationError>,
        ) -> Result<Shared<ObservationBackingV1>, ObservationError> {
            let index = self
                .reusable_slot(|context| matches!(context, AdmittedContextV1::Observations(_)))?;
            let slot = &mut self.slots[index];
            let backing = Shared::get_mut(slot).ok_or(ObservationError::InternalInvariant)?;
            if !matches!(backing.context, AdmittedContextV1::Observations(_)) {
                backing.context = AdmittedContextV1::Observations(ObservedScenarioSet::empty());
            }
            let AdmittedContextV1::Observations(set) = &mut backing.context else {
                unreachable!()
            };
            materialize(set)?;
            backing.opacities = opacities.cloned();
            Ok(Shared::clone(slot))
        }

        pub(super) fn materialize_field<Source: SchemaOrderedFieldSourceV1 + ?Sized>(
            &mut self,
            source: &Source,
        ) -> Result<Shared<ObservationBackingV1>, ObservationError> {
            let index =
                self.reusable_slot(|context| matches!(context, AdmittedContextV1::Field(_)))?;
            let slot = &mut self.slots[index];
            let backing = Shared::get_mut(slot).ok_or(ObservationError::InternalInvariant)?;
            if !matches!(backing.context, AdmittedContextV1::Field(_)) {
                backing.context = AdmittedContextV1::Field(DeclaredFieldV1::empty());
            }
            let AdmittedContextV1::Field(field) = &mut backing.context else {
                unreachable!()
            };
            field.materialize(
                source,
                self.field_scratch.get_or_insert_with(Default::default),
            )?;
            if let Some(layout) = source
                .materials()
                .and_then(|m| m.cases(field.physical_case_count()))
            {
                layout.len().ok_or(ObservationError::ResourceExhausted)?;
            }
            backing.opacities = source.materials().cloned();
            Ok(Shared::clone(slot))
        }

        fn reusable_slot(
            &mut self,
            has_matching_buffers: impl Fn(&AdmittedContextV1) -> bool,
        ) -> Result<usize, ObservationError> {
            let mut first_free = None;
            let mut matching = None;
            for (index, slot) in self.slots.iter_mut().enumerate() {
                let Some(backing) = Shared::get_mut(slot) else {
                    continue;
                };
                first_free.get_or_insert(index);
                if has_matching_buffers(&backing.context) {
                    matching = Some(index);
                    break;
                }
            }
            // A retained revision can never be selected. Preserve warm buffers
            // of the requested kind before converting any other free backing.
            matching
                .or(first_free)
                .ok_or(ObservationError::InternalInvariant)
        }

        pub(super) fn shares_schema_backing_with(
            &self,
            schema: &CanonicalObservationSchemaV1,
        ) -> bool {
            self.slots
                .iter()
                .all(|slot| slot.schema.shares_backing_with(schema))
        }
    }
}

pub(crate) use arena::ObservationArenaPoolV1;
use arena::ObservationBackingV1;

/// Sealed observation admitted against the exact schema owned by its sealed
/// Session plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RevisionBoundObservationV1 {
    stream: ObservationStreamId,
    revision: Revision,
    backing: Shared<ObservationBackingV1>,
}

impl RevisionBoundObservationV1 {
    pub(crate) fn materials(&self) -> Option<&ObservedOpacitiesV1> {
        self.backing.opacities.as_ref()
    }

    pub(crate) const fn stream(&self) -> ObservationStreamId {
        self.stream
    }

    pub(crate) const fn revision(&self) -> Revision {
        self.revision
    }

    pub(crate) fn arena_slot(&self) -> ObservationArenaSlotV1 {
        self.backing.arena_slot()
    }

    pub(crate) fn schema(&self) -> &[SurfaceInputPortId] {
        self.backing.schema().as_slice()
    }

    /// Spatial support is shared by all UNORM8 material states. A scalar
    /// observation contributes exactly one tuple to this product.
    pub(crate) fn material_cases(&self) -> Option<OpacityByteCases> {
        self.materials()?.cases(match self.backing.context() {
            AdmittedContextV1::Observations(_) => 1,
            AdmittedContextV1::Field(field) => field.physical_case_count(),
        })
    }

    pub(crate) fn reads_byte(
        &self,
        slots: &[usize],
        schema: &[crate::appearance::OpacityInputId],
    ) -> bool {
        self.materials()
            .and_then(ObservedOpacitiesV1::byte_ports)
            .is_some_and(|ports| {
                slots
                    .iter()
                    .any(|&slot| ports.binary_search_by_key(&schema[slot], |p| p.0).is_ok())
            })
    }

    /// One witness per physical position of this factor, including fields
    /// whose global report had to enumerate both axes for another constraint.
    pub(crate) fn case_origin(
        &self,
        inputs: &[usize],
        reads_byte: bool,
        row: usize,
    ) -> Result<crate::program_diagnostics::ProgramCaseOriginV1, ()> {
        use crate::program_diagnostics::ProgramCaseOriginV1 as Origin;
        let field = self.declared_field();
        let Some(layout) = self.material_cases() else {
            return field.map_or(Ok(Origin::Observed), |f| f.case_origin(inputs, row));
        };
        let (x, phase) = layout.coordinates(row).ok_or(())?;
        if !reads_byte && phase != 0 {
            return Ok(Origin::OtherMarginal);
        }
        let origin = field.map_or(Ok(Origin::Fixed), |f| f.case_origin(inputs, x))?;
        if reads_byte && origin != Origin::OtherMarginal {
            return Ok(Origin::Byte {
                phase,
                field: origin.field_case(),
            });
        }
        Ok(origin)
    }

    pub(crate) fn physical_case_count(&self) -> usize {
        if let Some(layout) = self.material_cases() {
            return layout.len().expect("cardinality checked during admission");
        }
        match self.backing.context() {
            AdmittedContextV1::Observations(set) if set.pixel_capture.is_some() => {
                set.provenance.len()
            }
            AdmittedContextV1::Observations(set) => set.cases.len(),
            AdmittedContextV1::Field(field) => field.physical_case_count(),
        }
    }

    pub(crate) fn physical_values(&self, case_index: usize) -> Option<PhysicalValuesV1<'_>> {
        if let Some(layout) = self.material_cases() {
            let (spatial, byte) = layout.coordinates(case_index)?;
            let mut values = self.spatial_values(spatial)?;
            values.material = Some(OpacityCaseV1::Coordinate {
                byte,
                ports: self.materials()?.byte_ports()?,
            });
            Some(values)
        } else {
            let mut values = self.spatial_values(case_index)?;
            if let Some(ObservedOpacitiesV1::Pixels { columns, .. }) = self.materials() {
                values.material = Some(OpacityCaseV1::Pixels {
                    values: values.fixed,
                    columns,
                });
            }
            Some(values)
        }
    }

    fn spatial_values(&self, case_index: usize) -> Option<PhysicalValuesV1<'_>> {
        match self.backing.context() {
            AdmittedContextV1::Observations(set) => {
                set.values(case_index).map(PhysicalValuesV1::from_slice)
            }
            AdmittedContextV1::Field(field) => field.values(case_index),
        }
    }

    pub(crate) fn provenance(&self, case_index: usize) -> Option<&[ScenarioId]> {
        if self
            .materials()
            .and_then(ObservedOpacitiesV1::byte_ports)
            .is_some()
        {
            return (case_index < self.physical_case_count()).then_some(&[][..]);
        }
        match self.backing.context() {
            AdmittedContextV1::Observations(set) => set.provenance(case_index),
            // A valid field case has no observed scenario IDs. Its provenance
            // is the exact coordinate domain, available through declared_field.
            // None remains an invalid case ordinal, including for diagnostics.
            AdmittedContextV1::Field(field) => {
                (case_index < field.physical_case_count()).then_some(&[])
            }
        }
    }

    pub(crate) fn declared_field(&self) -> Option<DeclaredFieldViewV1<'_>> {
        match self.backing.context() {
            AdmittedContextV1::Observations(_) => None,
            AdmittedContextV1::Field(field) => Some(field.view()),
        }
    }

    pub(crate) fn pixel_capture(&self) -> Option<&Shared<PixelCapture>> {
        self.backing.set()?.pixel_capture.as_ref()
    }

    pub(crate) fn added_pixel_cases_since(&self, previous: &Self) -> Option<&[usize]> {
        if self.materials() != previous.materials() {
            return None;
        }
        self.pixel_capture()?.added_since(previous.pixel_capture()?)
    }

    pub(crate) fn shares_observation_backing(&self, other: &Self) -> bool {
        self.stream == other.stream
            // The backing seals both the surface samples and the observed opacities.
            && Shared::ptr_eq(&self.backing, &other.backing)
    }

    pub(crate) fn validate_surface_schema(
        &self,
        expected: &[SurfaceInputPortId],
    ) -> Result<(), ObservationSchemaMismatchV1> {
        let actual = self.schema();
        let schema_len = expected.len().max(actual.len());
        for binding_index in 0..schema_len {
            let expected_input = expected.get(binding_index).copied();
            let actual_input = actual.get(binding_index).copied();
            if expected_input != actual_input {
                return Err(ObservationSchemaMismatchV1::new(
                    0,
                    binding_index,
                    expected_input,
                    actual_input,
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn shares_schema_backing_with(
        &self,
        expected: &CanonicalObservationSchemaV1,
    ) -> bool {
        self.backing.schema().shares_backing_with(expected)
    }

    pub(crate) fn is_same_binding_as(&self, other: &Self) -> bool {
        self.revision == other.revision && self.shares_observation_backing(other)
    }

    fn has_canonical_input(
        &self,
        schema: &CanonicalObservationSchemaV1,
        scenarios: &[ScenarioInput],
    ) -> bool {
        self.backing.schema() == schema
            && self.backing.set().is_some_and(|set| {
                set.pixel_capture.is_none() && canonical_input_matches_set(set, scenarios)
            })
    }

    fn has_schema_ordered_input<Source: SchemaOrderedScenarioSourceV1 + ?Sized>(
        &self,
        schema: &CanonicalObservationSchemaV1,
        source: &Source,
        order: &[usize],
    ) -> bool {
        self.backing.schema() == schema
            && self.backing.set().is_some_and(|set| {
                set.pixel_capture.is_none()
                    && schema_ordered_input_matches_set(set, source, order, schema.as_slice().len())
            })
    }

    #[cfg(test)]
    pub(crate) fn backing_ptr_for_test(&self) -> *const () {
        Shared::as_ptr(&self.backing).cast()
    }

    #[cfg(test)]
    pub(crate) fn schema_ptr_for_test(&self) -> *const SurfaceInputPortId {
        self.backing.schema().backing_ptr_for_test()
    }
}

/// Типизированное представление доказывает непустоту набора допущенных
/// физических сценариев до входа в evaluator hot path.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NonEmptyScenarioSetV1<'a> {
    observation: &'a RevisionBoundObservationV1,
    len: NonZeroUsize,
}

impl<'a> NonEmptyScenarioSetV1<'a> {
    /// `None` здесь означает нарушение приватного инварианта, а не пустой
    /// восстанавливаемый public input.
    pub(crate) fn from_admitted(observation: &'a RevisionBoundObservationV1) -> Option<Self> {
        Some(Self {
            observation,
            len: NonZeroUsize::new(observation.physical_case_count())?,
        })
    }

    pub(crate) const fn observation(self) -> &'a RevisionBoundObservationV1 {
        self.observation
    }

    pub(crate) const fn len(self) -> NonZeroUsize {
        self.len
    }

    pub(crate) fn physical_values(self, case_index: usize) -> Option<PhysicalValuesV1<'a>> {
        self.observation.physical_values(case_index)
    }
}

/// Revision-bound current `Unknown` payload. It contains no previous evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RevisionBoundUnknownV1 {
    stream: ObservationStreamId,
    revision: Revision,
    reason: UnknownReasonId,
}

impl RevisionBoundUnknownV1 {
    pub(crate) const fn stream(self) -> ObservationStreamId {
        self.stream
    }

    pub(crate) const fn revision(self) -> Revision {
        self.revision
    }

    pub(crate) const fn reason(self) -> UnknownReasonId {
        self.reason
    }
}

/// Allocation-free read projection of the one current payload owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObservationHeadViewV1<'owner> {
    Empty,
    Unknown(&'owner RevisionBoundUnknownV1),
    Observed(&'owner RevisionBoundObservationV1),
}

impl ObservationHeadViewV1<'_> {
    pub(crate) const fn revision(self) -> Option<Revision> {
        match self {
            Self::Empty => None,
            Self::Unknown(unknown) => Some(unknown.revision),
            Self::Observed(observation) => Some(observation.revision),
        }
    }
}

/// Implemented only by the closed Session state and test-only admission owner.
/// The transaction borrows this owner linearly through evaluation and commit.
pub(crate) trait ObservationOwnerV1 {
    fn observation_head(&self) -> ObservationHeadViewV1<'_>;
}

/// Typed admission failures. Preparing an update never mutates its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ObservationError {
    EmptyCompiledSurfaceInputSchema,
    DuplicateCompiledSurfaceInputPort {
        input: SurfaceInputPortId,
    },
    StreamMismatch {
        expected: ObservationStreamId,
        actual: ObservationStreamId,
    },
    EmptyScenarioSet,
    DuplicateScenarioId {
        scenario: ScenarioId,
    },
    SchemaOrderedValueCountMismatch {
        scenario: ScenarioId,
        expected: usize,
        actual: usize,
    },
    DeclaredFieldValueCountMismatch {
        expected: usize,
        actual: usize,
    },
    DeclaredFieldInputOutOfBounds {
        input_index: usize,
        input_count: usize,
    },
    DuplicateSurfaceInputBinding {
        scenario: ScenarioId,
        input: SurfaceInputPortId,
    },
    MissingSurfaceInputBinding {
        scenario: ScenarioId,
        input: SurfaceInputPortId,
    },
    UnexpectedSurfaceInputBinding {
        scenario: ScenarioId,
        input: SurfaceInputPortId,
    },
    RevisionOutOfOrder {
        current: Revision,
        incoming: Revision,
    },
    RevisionConflict {
        revision: Revision,
    },
    ResourceExhausted,
    InternalInvariant,
}

/// Exact replay performed no state transition.
pub(crate) struct PreparedIdempotentV1<'owner, Owner> {
    owner: &'owner mut Owner,
}

impl<'owner, Owner> PreparedIdempotentV1<'owner, Owner> {
    pub(crate) fn into_owner(self) -> &'owner mut Owner {
        self.owner
    }
}

/// Higher-revision admitted `Unknown`, still uncommitted.
pub(crate) struct PreparedUnknownV1<'owner, Owner> {
    owner: &'owner mut Owner,
    unknown: RevisionBoundUnknownV1,
}

impl<'owner, Owner> PreparedUnknownV1<'owner, Owner> {
    #[cfg(test)]
    pub(crate) const fn unknown(&self) -> RevisionBoundUnknownV1 {
        self.unknown
    }

    pub(crate) fn into_parts(self) -> (&'owner mut Owner, RevisionBoundUnknownV1) {
        (self.owner, self.unknown)
    }
}

/// Higher-revision admitted observation, still uncommitted and unbound to any
/// evaluator result.
pub(crate) struct PreparedObservedV1<'owner, Owner> {
    owner: &'owner mut Owner,
    observation: RevisionBoundObservationV1,
}

impl<'owner, Owner> PreparedObservedV1<'owner, Owner> {
    #[cfg(test)]
    pub(crate) const fn observation(&self) -> &RevisionBoundObservationV1 {
        &self.observation
    }

    pub(crate) fn into_parts(self) -> (&'owner mut Owner, RevisionBoundObservationV1) {
        (self.owner, self.observation)
    }
}

/// Linear prepare result. Variant-specific owners make an invalid commit
/// structurally unrepresentable and no read projection clones canonical data.
pub(crate) enum PreparedObservationUpdateV1<'owner, Owner> {
    Idempotent(PreparedIdempotentV1<'owner, Owner>),
    Unknown(PreparedUnknownV1<'owner, Owner>),
    Observed(PreparedObservedV1<'owner, Owner>),
}

/// Canonicalize and validate a compiled surface-input schema.
///
/// Sorting and duplicate detection reuse the supplied `Vec`. Converting its
/// storage into the immutable `Shared`-backed schema can still allocate through the
/// global allocator; this function does not claim allocator-wide recoverable
/// OOM semantics.
pub(crate) fn canonicalize_observation_schema(
    mut ports: Vec<SurfaceInputPortId>,
) -> Result<CanonicalObservationSchemaV1, ObservationError> {
    if ports.is_empty() {
        return Err(ObservationError::EmptyCompiledSurfaceInputSchema);
    }
    ports.sort_unstable();
    if let Some(duplicate) = ports.windows(2).find(|window| window[0] == window[1]) {
        return Err(ObservationError::DuplicateCompiledSurfaceInputPort {
            input: duplicate[0],
        });
    }
    Ok(CanonicalObservationSchemaV1(Shared::from(
        ports.into_boxed_slice(),
    )))
}

/// Prepare without mutation. Stream identity always precedes payload handling.
/// `Scenarios` are fully admitted before revision comparison so malformed
/// correlated input is never masked by an otherwise valid revision error.
/// `Unknown` has no payload structure to admit and takes the cheap revision
/// path directly.
pub(crate) fn prepare_observation<'owner, Owner: ObservationOwnerV1>(
    owner: &'owner mut Owner,
    arenas: &mut ObservationArenaPoolV1,
    stream: ObservationStreamId,
    schema: &CanonicalObservationSchemaV1,
    update: ObservationUpdateInput,
) -> Result<PreparedObservationUpdateV1<'owner, Owner>, ObservationError> {
    if !arenas.shares_schema_backing_with(schema) {
        return Err(ObservationError::InternalInvariant);
    }
    if update.stream != stream {
        return Err(ObservationError::StreamMismatch {
            expected: stream,
            actual: update.stream,
        });
    }

    match update.payload {
        ObservationPayloadInput::Unknown(reason) => {
            let current_revision = owner.observation_head().revision();
            if let Some(current) = current_revision {
                if update.revision < current {
                    return Err(ObservationError::RevisionOutOfOrder {
                        current,
                        incoming: update.revision,
                    });
                }
            }
            if current_revision == Some(update.revision) {
                let exact = matches!(
                    owner.observation_head(),
                    ObservationHeadViewV1::Unknown(current) if current.reason == reason
                );
                return if exact {
                    Ok(PreparedObservationUpdateV1::Idempotent(
                        PreparedIdempotentV1 { owner },
                    ))
                } else {
                    Err(ObservationError::RevisionConflict {
                        revision: update.revision,
                    })
                };
            }
            Ok(PreparedObservationUpdateV1::Unknown(PreparedUnknownV1 {
                owner,
                unknown: RevisionBoundUnknownV1 {
                    stream,
                    revision: update.revision,
                    reason,
                },
            }))
        }
        ObservationPayloadInput::Scenarios(raw) => {
            let scenarios = canonicalize_scenarios_input(schema.as_slice(), raw)?;
            let current_revision = owner.observation_head().revision();
            if let Some(current) = current_revision {
                if update.revision < current {
                    return Err(ObservationError::RevisionOutOfOrder {
                        current,
                        incoming: update.revision,
                    });
                }
            }
            if current_revision == Some(update.revision)
                && !matches!(owner.observation_head(), ObservationHeadViewV1::Observed(_))
            {
                return Err(ObservationError::RevisionConflict {
                    revision: update.revision,
                });
            }

            if current_revision == Some(update.revision) {
                let exact = matches!(
                    owner.observation_head(), ObservationHeadViewV1::Observed(current)
                        if current.materials().is_none() && current.has_canonical_input(schema, &scenarios)
                );
                return if exact {
                    Ok(PreparedObservationUpdateV1::Idempotent(
                        PreparedIdempotentV1 { owner },
                    ))
                } else {
                    Err(ObservationError::RevisionConflict {
                        revision: update.revision,
                    })
                };
            }

            let backing = arenas.materialize_into(None, |set| {
                set.pixel_capture = None;
                materialize_scenarios_into(set, schema.as_slice(), scenarios)
            })?;
            Ok(PreparedObservationUpdateV1::Observed(PreparedObservedV1 {
                owner,
                observation: RevisionBoundObservationV1 {
                    stream,
                    revision: update.revision,
                    backing,
                },
            }))
        }
    }
}

/// Prepare one borrowed schema-ordered observation without constructing keyed
/// port bindings. One caller-owned index scratch is sorted first by opaque
/// scenario ID for canonical validation and then by physical tuple plus ID for
/// canonical materialization. Both passes are bounded by comparison sorting;
/// admission performs no per-scenario allocation, and exact replay can be
/// allocation-free after scratch growth. A higher revision materializes the
/// canonical backing exactly once; exact replay compares against the existing
/// backing without rebuilding it.
pub(crate) fn prepare_schema_ordered_observation<
    'owner,
    Owner: ObservationOwnerV1,
    Source: SchemaOrderedScenarioSourceV1 + ?Sized,
>(
    owner: &'owner mut Owner,
    arenas: &mut ObservationArenaPoolV1,
    stream: ObservationStreamId,
    schema: &CanonicalObservationSchemaV1,
    revision: Revision,
    source: &Source,
    order_scratch: &mut Vec<usize>,
) -> Result<PreparedObservationUpdateV1<'owner, Owner>, ObservationError> {
    if !arenas.shares_schema_backing_with(schema) {
        return Err(ObservationError::InternalInvariant);
    }
    if let Some(verified) = source.verified_observation() {
        let ObservationHeadViewV1::Observed(current) = owner.observation_head() else {
            return Err(ObservationError::InternalInvariant);
        };
        if !current.is_same_binding_as(verified) || current.materials() != source.materials() {
            return Err(ObservationError::InternalInvariant);
        }
        if revision < current.revision {
            return Err(ObservationError::RevisionOutOfOrder {
                current: current.revision,
                incoming: revision,
            });
        }
        if revision == current.revision {
            return Ok(PreparedObservationUpdateV1::Idempotent(
                PreparedIdempotentV1 { owner },
            ));
        }
        let observation = RevisionBoundObservationV1 {
            stream,
            revision,
            backing: current.backing.clone(),
        };
        return Ok(PreparedObservationUpdateV1::Observed(PreparedObservedV1 {
            owner,
            observation,
        }));
    }
    if let Some(capture) = source.pixel_capture() {
        let head = owner.observation_head();
        if let Some(current) = head.revision() {
            if revision < current {
                return Err(ObservationError::RevisionOutOfOrder {
                    current,
                    incoming: revision,
                });
            }
            let matching = match head {
                ObservationHeadViewV1::Observed(observation)
                    if observation.materials() == source.materials()
                        && observation
                            .pixel_capture()
                            .is_some_and(|accepted| Shared::ptr_eq(capture, accepted)) =>
                {
                    Some(observation)
                }
                _ => None,
            };
            if revision == current {
                return if matching.is_some() {
                    Ok(PreparedObservationUpdateV1::Idempotent(
                        PreparedIdempotentV1 { owner },
                    ))
                } else {
                    Err(ObservationError::RevisionConflict { revision })
                };
            }
        }
        let count = source.scenario_count();
        let columns = schema.as_slice().len();
        if count == 0 || source.value_count(0) != columns {
            return Err(ObservationError::InternalInvariant);
        }
        // Captures construct one earliest witness per distinct tuple in canonical order.
        // No external scenario IDs or arbitrary schema-ordered sources enter this path.
        let backing = arenas.materialize_into(source.materials(), |set| {
            let cells = count
                .checked_mul(columns)
                .ok_or(ObservationError::ResourceExhausted)?;
            try_reserve_total(&mut set.values, cells)?;
            try_reserve_total(&mut set.provenance, count)?;
            set.values.clear();
            set.cases.clear();
            set.provenance.clear();
            for case in 0..count {
                set.provenance.push(source.scenario_id(case));
                set.values.extend(
                    (0..columns).map(|column| ColorSignal::from_srgb8(source.value(case, column))),
                );
            }
            set.pixel_capture = Some(capture.clone());
            Ok(())
        })?;
        return Ok(PreparedObservationUpdateV1::Observed(PreparedObservedV1 {
            owner,
            observation: RevisionBoundObservationV1 {
                stream,
                revision,
                backing,
            },
        }));
    }
    let scenario_count = source.scenario_count();
    if scenario_count == 0 {
        return Err(ObservationError::EmptyScenarioSet);
    }

    order_scratch.clear();
    order_scratch
        .try_reserve_exact(scenario_count)
        .map_err(|_| ObservationError::ResourceExhausted)?;
    order_scratch.extend(0..scenario_count);
    order_scratch.sort_unstable_by_key(|&scenario_index| source.scenario_id(scenario_index));

    if let Some(duplicate) = order_scratch
        .windows(2)
        .find(|pair| source.scenario_id(pair[0]) == source.scenario_id(pair[1]))
    {
        return Err(ObservationError::DuplicateScenarioId {
            scenario: source.scenario_id(duplicate[0]),
        });
    }

    for &scenario_index in order_scratch.iter() {
        let actual = source.value_count(scenario_index);
        if actual != schema.as_slice().len() {
            return Err(ObservationError::SchemaOrderedValueCountMismatch {
                scenario: source.scenario_id(scenario_index),
                expected: schema.as_slice().len(),
                actual,
            });
        }
    }

    order_scratch.sort_unstable_by(|&left, &right| {
        compare_schema_ordered_scenarios(source, left, right, schema.as_slice().len())
    });

    let current_revision = owner.observation_head().revision();
    if let Some(current) = current_revision {
        if revision < current {
            return Err(ObservationError::RevisionOutOfOrder {
                current,
                incoming: revision,
            });
        }
    }
    if current_revision == Some(revision)
        && !matches!(owner.observation_head(), ObservationHeadViewV1::Observed(_))
    {
        return Err(ObservationError::RevisionConflict { revision });
    }
    if current_revision == Some(revision) {
        let exact = matches!(
            owner.observation_head(),
            ObservationHeadViewV1::Observed(current)
                if current.materials() == source.materials() && current.has_schema_ordered_input(schema, source, order_scratch)
        );
        return if exact {
            Ok(PreparedObservationUpdateV1::Idempotent(
                PreparedIdempotentV1 { owner },
            ))
        } else {
            Err(ObservationError::RevisionConflict { revision })
        };
    }

    let backing = arenas.materialize_into(source.materials(), |set| {
        set.pixel_capture = None;
        materialize_schema_ordered_scenarios_into(set, schema.as_slice(), source, order_scratch)
    })?;
    Ok(PreparedObservationUpdateV1::Observed(PreparedObservedV1 {
        owner,
        observation: RevisionBoundObservationV1 {
            stream,
            revision,
            backing,
        },
    }))
}

/// Admit an analytic field directly. Descriptor identity and all fixed inputs
/// are revision-bound; equal byte support alone is never an exact replay.
pub(crate) fn prepare_schema_ordered_field_observation<
    'owner,
    Owner: ObservationOwnerV1,
    Source: SchemaOrderedFieldSourceV1 + ?Sized,
>(
    owner: &'owner mut Owner,
    arenas: &mut ObservationArenaPoolV1,
    stream: ObservationStreamId,
    schema: &CanonicalObservationSchemaV1,
    revision: Revision,
    source: &Source,
) -> Result<PreparedObservationUpdateV1<'owner, Owner>, ObservationError> {
    if !arenas.shares_schema_backing_with(schema) {
        return Err(ObservationError::InternalInvariant);
    }
    let expected = schema.as_slice().len();
    let actual = source.value_count();
    if actual != expected {
        return Err(ObservationError::DeclaredFieldValueCountMismatch { expected, actual });
    }
    for field in 0..source.field_count() {
        let input_index = source.field_input(field);
        if input_index >= expected {
            return Err(ObservationError::DeclaredFieldInputOutOfBounds {
                input_index,
                input_count: expected,
            });
        }
    }
    let current_revision = owner.observation_head().revision();
    if let Some(current) = current_revision {
        if revision < current {
            return Err(ObservationError::RevisionOutOfOrder {
                current,
                incoming: revision,
            });
        }
    }
    if current_revision == Some(revision) {
        let exact = matches!(
            owner.observation_head(),
            ObservationHeadViewV1::Observed(current)
                if current.materials() == source.materials() && current.backing.schema() == schema
                    && matches!(current.backing.context(), AdmittedContextV1::Field(field) if field.matches(source))
        );
        return if exact {
            Ok(PreparedObservationUpdateV1::Idempotent(
                PreparedIdempotentV1 { owner },
            ))
        } else {
            Err(ObservationError::RevisionConflict { revision })
        };
    }
    let backing = arenas.materialize_field(source)?;
    Ok(PreparedObservationUpdateV1::Observed(PreparedObservedV1 {
        owner,
        observation: RevisionBoundObservationV1 {
            stream,
            revision,
            backing,
        },
    }))
}

fn compare_schema_ordered_scenarios<Source: SchemaOrderedScenarioSourceV1 + ?Sized>(
    source: &Source,
    left: usize,
    right: usize,
    binding_count: usize,
) -> Ordering {
    for binding_index in 0..binding_count {
        let ordering = source
            .value(left, binding_index)
            .cmp(&source.value(right, binding_index));
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    source.scenario_id(left).cmp(&source.scenario_id(right))
}

fn canonicalize_scenarios_input(
    schema: &[SurfaceInputPortId],
    raw: ObservedScenarioSetInput,
) -> Result<Vec<ScenarioInput>, ObservationError> {
    if raw.scenarios.is_empty() {
        return Err(ObservationError::EmptyScenarioSet);
    }

    let mut scenarios = raw.scenarios;
    scenarios.sort_unstable_by_key(|scenario| scenario.id);
    if let Some(duplicate) = scenarios
        .windows(2)
        .find(|window| window[0].id == window[1].id)
    {
        return Err(ObservationError::DuplicateScenarioId {
            scenario: duplicate[0].id,
        });
    }

    for scenario in &mut scenarios {
        scenario
            .bindings
            .sort_unstable_by_key(|binding| binding.port);
        if let Some(duplicate) = scenario
            .bindings
            .windows(2)
            .find(|window| window[0].port == window[1].port)
        {
            return Err(ObservationError::DuplicateSurfaceInputBinding {
                scenario: scenario.id,
                input: duplicate[0].port,
            });
        }

        if let Some(missing) = schema.iter().find(|required| {
            scenario
                .bindings
                .binary_search_by_key(*required, |binding| binding.port)
                .is_err()
        }) {
            return Err(ObservationError::MissingSurfaceInputBinding {
                scenario: scenario.id,
                input: *missing,
            });
        }
        if let Some(unexpected) = scenario
            .bindings
            .iter()
            .find(|binding| schema.binary_search(&binding.port).is_err())
        {
            return Err(ObservationError::UnexpectedSurfaceInputBinding {
                scenario: scenario.id,
                input: unexpected.port,
            });
        }
    }

    // Reuse the caller-owned outer Vec and every bindings Vec. This complete
    // canonical input is enough for lower/same-revision decisions without any
    // new allocation; only an applied higher revision materializes backing.
    scenarios.sort_unstable_by(|left, right| {
        left.bindings
            .cmp(&right.bindings)
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(scenarios)
}

fn canonical_input_matches_set(set: &ObservedScenarioSet, scenarios: &[ScenarioInput]) -> bool {
    let mut case_index = 0;
    let mut scenario_index = 0;
    while scenario_index < scenarios.len() {
        let bindings = &scenarios[scenario_index].bindings;
        let Some(values) = set.values(case_index) else {
            return false;
        };
        if bindings.len() != values.len()
            || bindings
                .iter()
                .zip(values)
                .any(|(binding, value)| binding.value != *value)
        {
            return false;
        }

        let first = scenario_index;
        scenario_index += 1;
        while scenario_index < scenarios.len()
            && scenarios[scenario_index].bindings.as_slice() == bindings.as_slice()
        {
            scenario_index += 1;
        }
        let Some(provenance) = set.provenance(case_index) else {
            return false;
        };
        if provenance.len() != scenario_index - first
            || scenarios[first..scenario_index]
                .iter()
                .zip(provenance)
                .any(|(scenario, provenance)| scenario.id != *provenance)
        {
            return false;
        }
        case_index += 1;
    }
    case_index == set.cases.len()
}

fn schema_ordered_input_matches_set<Source: SchemaOrderedScenarioSourceV1 + ?Sized>(
    set: &ObservedScenarioSet,
    source: &Source,
    order: &[usize],
    binding_count: usize,
) -> bool {
    let mut case_index = 0;
    let mut scenario_ordinal = 0;
    while scenario_ordinal < order.len() {
        let scenario_index = order[scenario_ordinal];
        let Some(values) = set.values(case_index) else {
            return false;
        };
        if values.len() != binding_count
            || values.iter().enumerate().any(|(binding_index, value)| {
                *value != ColorSignal::from_srgb8(source.value(scenario_index, binding_index))
            })
        {
            return false;
        }

        let first = scenario_ordinal;
        scenario_ordinal += 1;
        while scenario_ordinal < order.len()
            && schema_ordered_scenarios_equal(
                source,
                order[first],
                order[scenario_ordinal],
                binding_count,
            )
        {
            scenario_ordinal += 1;
        }
        let Some(provenance) = set.provenance(case_index) else {
            return false;
        };
        if provenance.len() != scenario_ordinal - first
            || order[first..scenario_ordinal]
                .iter()
                .zip(provenance)
                .any(|(&source_index, expected)| source.scenario_id(source_index) != *expected)
        {
            return false;
        }
        case_index += 1;
    }
    case_index == set.cases.len()
}

fn schema_ordered_scenarios_equal<Source: SchemaOrderedScenarioSourceV1 + ?Sized>(
    source: &Source,
    left: usize,
    right: usize,
    binding_count: usize,
) -> bool {
    (0..binding_count).all(|binding_index| {
        source.value(left, binding_index) == source.value(right, binding_index)
    })
}

fn materialize_schema_ordered_scenarios_into<Source: SchemaOrderedScenarioSourceV1 + ?Sized>(
    set: &mut ObservedScenarioSet,
    schema: &[SurfaceInputPortId],
    source: &Source,
    order: &[usize],
) -> Result<(), ObservationError> {
    debug_assert!(!order.is_empty());

    let unique_case_count = 1 + order
        .windows(2)
        .filter(|pair| !schema_ordered_scenarios_equal(source, pair[0], pair[1], schema.len()))
        .count();
    let value_count = unique_case_count
        .checked_mul(schema.len())
        .ok_or(ObservationError::ResourceExhausted)?;

    try_reserve_total(&mut set.cases, unique_case_count)?;
    try_reserve_total(&mut set.values, value_count)?;
    try_reserve_total(&mut set.provenance, order.len())?;
    set.cases.clear();
    set.values.clear();
    set.provenance.clear();

    let mut scenario_ordinal = 0;
    while scenario_ordinal < order.len() {
        let first_source_index = order[scenario_ordinal];
        let values_start = set.values.len();
        set.values.extend((0..schema.len()).map(|binding_index| {
            ColorSignal::from_srgb8(source.value(first_source_index, binding_index))
        }));
        let values_end = set.values.len();
        let provenance_start = set.provenance.len();
        set.provenance.push(source.scenario_id(first_source_index));
        scenario_ordinal += 1;
        while scenario_ordinal < order.len()
            && schema_ordered_scenarios_equal(
                source,
                first_source_index,
                order[scenario_ordinal],
                schema.len(),
            )
        {
            set.provenance
                .push(source.scenario_id(order[scenario_ordinal]));
            scenario_ordinal += 1;
        }
        let provenance_end = set.provenance.len();
        set.cases.push(PhysicalScenario {
            values: values_start..values_end,
            provenance: provenance_start..provenance_end,
        });
    }

    debug_assert_eq!(set.cases.len(), unique_case_count);
    debug_assert_eq!(set.values.len(), value_count);
    Ok(())
}

fn materialize_scenarios_into(
    set: &mut ObservedScenarioSet,
    schema: &[SurfaceInputPortId],
    scenarios: Vec<ScenarioInput>,
) -> Result<(), ObservationError> {
    debug_assert!(!scenarios.is_empty());

    let unique_case_count = 1 + scenarios
        .windows(2)
        .filter(|window| window[0].bindings.as_slice() != window[1].bindings.as_slice())
        .count();
    let value_count = unique_case_count
        .checked_mul(schema.len())
        .ok_or(ObservationError::ResourceExhausted)?;

    // Все буферы растут до очистки и записи: ошибка reserve оставляет свободный
    // слот пригодным к повтору и не открывает частично записанный набор.
    let provenance_count = scenarios.len();
    try_reserve_total(&mut set.cases, unique_case_count)?;
    try_reserve_total(&mut set.values, value_count)?;
    try_reserve_total(&mut set.provenance, provenance_count)?;
    set.cases.clear();
    set.values.clear();
    set.provenance.clear();

    let mut scenarios = scenarios.into_iter().peekable();
    while let Some(ScenarioInput {
        id: first_id,
        bindings,
    }) = scenarios.next()
    {
        let values_start = set.values.len();
        set.values
            .extend(bindings.iter().map(|binding| binding.value));
        let values_end = set.values.len();
        let provenance_start = set.provenance.len();
        set.provenance.push(first_id);
        while let Some(ScenarioInput { id, .. }) =
            scenarios.next_if(|candidate| candidate.bindings.as_slice() == bindings.as_slice())
        {
            set.provenance.push(id);
        }
        let provenance_end = set.provenance.len();
        set.cases.push(PhysicalScenario {
            values: values_start..values_end,
            provenance: provenance_start..provenance_end,
        });
    }

    debug_assert_eq!(set.cases.len(), unique_case_count);
    debug_assert_eq!(set.values.len(), value_count);
    Ok(())
}

fn try_reserve_total<T>(storage: &mut Vec<T>, required: usize) -> Result<(), ObservationError> {
    if storage.capacity() < required {
        // Vec гарантирует `len <= capacity < required`, поэтому дополнительный
        // объём вычисляется точно и без отдельной недостижимой ветки ошибки.
        storage
            .try_reserve_exact(required - storage.len())
            .map_err(|_| ObservationError::ResourceExhausted)?;
    }
    Ok(())
}

#[cfg(kani)]
mod proofs;
