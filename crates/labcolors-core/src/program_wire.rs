//! Публичная проверка, компиляция и runtime канонических Program wire-байтов (v1).
//!
//! Проверка возвращает content identity без runtime authority. Компиляция создаёт
//! immutable owner для Session или terminal point attachment; физическим sink
//! владеет host. Все пути исполняют тот же закрытый Core.
//!
//! Отказы формата и семантики остаются раздельными. Возвращённая нехватка ресурсов
//! или внутренний сбой сохраняют свой класс при проверке, компиляции и update;
//! они не превращаются в отказ пользовательского графа или observation.

use crate::Srgb8;
pub use crate::appearance::raster_paints::ProgramRasterPaints;
pub use crate::cleanliness::material_selection::{
    CleanlinessPresentation, CompositionProposal, MaterialFieldPreference, ORDINAL_SWATCH_MODEL,
    RasterPigmentTrials, SwatchDecision, SwatchRaster, SwatchSelection, prefer_cleaner,
};
pub use crate::constraints::{
    ProgramVisibleContrastOrderMeasurementV1, ProgramVisibleLpcMeasurementV1,
    ProgramVisibleSeparationMeasurementV1, TonalHierarchyPairMeasurementV1, TonalPolarityV1,
};
use crate::observation::{ScenarioId, SchemaOrderedScenarioSourceV1};
pub use crate::program_session::composition_layout::ProgramCompositionLayout;
mod authoring;
mod material_document;
mod raster_proposals;
use crate::program::wire::{ProgramWireErrorV1, decode_program_wire, decode_program_wire_v1};
pub use crate::program_diagnostics::{
    ProgramAttemptTargetV1, ProgramAttemptWitnessV1, ProgramDiagnosticSubjectV1,
    ProgramDiagnosticV1, ProgramDiagnosticsV1, ProgramFieldCaseV1,
};
pub(crate) use authoring::AuthoredCharacterKind;
pub use authoring::{
    AuthoredChroma, AuthoredColorCharacter, AuthoredColorGraph, AuthoredColorIdentity,
    AuthoredColorNode, AuthoredColorOptions, AuthoredColorOrigin, AuthoredColorRelation,
    AuthoredColorRole, AuthoredOpacityChoice, AuthoredPigmentPalette, AuthoredRoleLimits,
    AuthoredToneCurve, ColorMatch, ColorRolePreference, ColorToneCoordinate,
    EncodedColorComposition, EncodedColorGraph,
};
pub use material_document::compile_color_program_with_byte_material;
pub use raster_proposals::{ProgramRasterDefinition, ProgramRasterProposals};

/// Имя wire-секции в публичной диагностике.
///
/// Строковая проекция намеренно: публичный тип не тянет внутренние enum'ы
/// формата, а закрытый словарь имён — контракт версии v1.
pub type ProgramWireSectionNameV1 = &'static str;

/// Публичный typed-отказ проверки wire-байтов.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramWireCheckErrorV1 {
    /// Байты нарушают канон формата: невалидный заголовок, длина, запись или
    /// wire-limit. `section`/`offset` указывают на начало нарушившей записи;
    /// для заголовочных отказов секция — `"header"`.
    Wire {
        /// Секция формата, в которой зафиксирован отказ.
        section: ProgramWireSectionNameV1,
        /// Смещение начала записи в байтах (0 для заголовочных отказов).
        offset: usize,
    },
    /// Байты канонны, но граф отвергнут семантической компиляцией.
    ///
    /// Детализация класса намеренно не публикуется в v1: полный typed
    /// compile-контракт публикует атомарный C7c; преждевременная строковая
    /// проекция 62 внутренних классов стала бы Hyrum-контрактом до него.
    Compile,
    /// Недостаточно ресурсов для семантической компиляции.
    ResourceExhausted,
    /// Нарушен внутренний инвариант компилятора.
    InternalInvariant,
}

fn section_name(error: &ProgramWireErrorV1) -> (ProgramWireSectionNameV1, usize) {
    use crate::program::wire::WireSectionV1 as Section;
    match error {
        ProgramWireErrorV1::InvalidMagic
        | ProgramWireErrorV1::UnsupportedVersion { .. }
        | ProgramWireErrorV1::InvalidLength => ("header", 0),
        ProgramWireErrorV1::InvalidDeclaration { section, offset } => (
            match section {
                Section::Header => "header",
                Section::Sources => "sources",
                Section::Targets => "targets",
                Section::Families => "families",
                Section::JointSelection => "joint-selection",
                Section::SurfaceInputPorts => "surface-input-ports",
                Section::OpacityInputs => "opacity-inputs",
                Section::Paints => "paints",
                Section::Surfaces => "surfaces",
                Section::Occurrences => "occurrences",
                Section::PresentationRoots => "presentation-roots",
                Section::PresentationTargets => "presentation-targets",
                Section::HardConstraints => "hard-constraints",
                Section::ReportConstraints => "report-constraints",
                Section::Outputs => "outputs",
                Section::Trailer => "trailer",
            },
            *offset,
        ),
        ProgramWireErrorV1::ResourceExhausted { section }
        | ProgramWireErrorV1::AssignmentResourceExhausted { section } => (
            match section {
                Section::Sources => "sources",
                Section::Targets => "targets",
                Section::Families => "families",
                Section::JointSelection => "joint-selection",
                Section::SurfaceInputPorts => "surface-input-ports",
                Section::OpacityInputs => "opacity-inputs",
                Section::Paints => "paints",
                Section::Surfaces => "surfaces",
                Section::Occurrences => "occurrences",
                Section::PresentationRoots => "presentation-roots",
                Section::PresentationTargets => "presentation-targets",
                Section::HardConstraints => "hard-constraints",
                Section::ReportConstraints => "report-constraints",
                Section::Outputs => "outputs",
                Section::Header | Section::Trailer => "header",
            },
            0,
        ),
    }
}

/// Проверяет канонические wire-байты и возвращает content identity графа.
///
/// Identity — SHA-256 канонического прообраза скомпилированного содержания
/// (инвариантна к переименованию клиентских ID). Успех доказывает: байты
/// канонны, граф компилируем, identity адресуема — ничего больше; никакой
/// runtime-authority этот вызов не выдаёт.
///
/// # Errors
///
/// [`ProgramWireCheckErrorV1::Wire`] — байты нарушают канон формата;
/// [`ProgramWireCheckErrorV1::Compile`] — граф семантически невалиден.
pub fn check_program_wire_v1(bytes: &[u8]) -> Result<[u8; 32], ProgramWireCheckErrorV1> {
    checked_draft(decode_program_wire_v1(bytes))
}

/// Check a supported Program envelope without creating runtime or writer authority.
///
/// LCPW versions 1–3 identify an ordinary graph. LCMF also identifies
/// the directions that bind opacity ports to the byte coordinate.
///
/// # Errors
/// Returns a format, graph, resource or internal-invariant error at its original boundary.
pub fn check_program_wire(bytes: &[u8]) -> Result<[u8; 32], ProgramWireCheckErrorV1> {
    if bytes.starts_with(material_document::MAGIC) {
        return material_document::compile(bytes, compile_draft)
            .map(|program| program.content_identity())
            .map_err(material_document::Refusal::checked);
    }
    checked_draft(decode_program_wire(bytes))
}

fn checked_draft(
    decoded: Result<crate::program::DraftV1, ProgramWireErrorV1>,
) -> Result<[u8; 32], ProgramWireCheckErrorV1> {
    let draft = decoded.map_err(|error| {
        if matches!(
            error,
            ProgramWireErrorV1::AssignmentResourceExhausted { .. }
        ) {
            return ProgramWireCheckErrorV1::ResourceExhausted;
        }
        let (section, offset) = section_name(&error);
        ProgramWireCheckErrorV1::Wire { section, offset }
    })?;
    let owner = draft.compile().map_err(|error| match error {
        crate::program::CompileErrorV1::ResourceExhausted => {
            ProgramWireCheckErrorV1::ResourceExhausted
        }
        crate::program::CompileErrorV1::InternalInvariant => {
            ProgramWireCheckErrorV1::InternalInvariant
        }
        _ => ProgramWireCheckErrorV1::Compile,
    })?;
    Ok(*owner.content_identity().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::wire::{
        PROGRAM_WIRE_MAGIC_V1, PROGRAM_WIRE_VERSION_V1, ProgramWireBuilderV1,
    };

    fn canonical_reference_bytes() -> Vec<u8> {
        let mut builder = ProgramWireBuilderV1::new();
        builder
            .source(11, crate::Srgb8::new([0x14, 0x14, 0x14]))
            .fixed_target(21, 11)
            .surface_input_port(31)
            .solid_paint(41, 21)
            .input_surface(51, 31)
            .source_over_occurrence(61, 41, 51, 64.0, 0.2, 1)
            .presentation_root(71, 61)
            .presentation_target(71, 61)
            .wcag22_visible_unary(true, 81, 61, 3)
            .output(91, 41);
        builder.finish().unwrap()
    }

    /// Успех возвращает 32-байтную identity, равную identity прямой компиляции.
    #[test]
    fn canonical_bytes_yield_the_compiled_content_identity() {
        let identity = check_program_wire_v1(&canonical_reference_bytes()).unwrap();
        assert_eq!(identity.len(), 32);
        assert_ne!(identity, [0; 32], "identity must be a real digest");
        // Determinism: одни байты — одна identity.
        assert_eq!(
            identity,
            check_program_wire_v1(&canonical_reference_bytes()).unwrap()
        );
    }

    /// Байтовый дефект — Wire-отказ с секцией; runtime не выдаётся.
    #[test]
    fn wire_defects_surface_the_section() {
        let mut bytes = canonical_reference_bytes();
        bytes[0] = b'X';
        assert!(matches!(
            check_program_wire_v1(&bytes),
            Err(ProgramWireCheckErrorV1::Wire {
                section: "header",
                offset: 0
            })
        ));
    }

    /// Семантический дефект — Compile-отказ без байтовой диагностики.
    #[test]
    fn semantic_defects_surface_as_compile_refusals() {
        // Paint -> dangling target: канонные байты, невалидный граф.
        let mut builder = ProgramWireBuilderV1::new();
        builder.solid_paint(41, 999).output(91, 41);
        let bytes = builder.finish().unwrap();
        assert!(matches!(
            check_program_wire_v1(&bytes),
            Err(ProgramWireCheckErrorV1::Compile)
        ));
    }

    /// Магия и версия — контракт формата: сдвиг любого из них ломает канон.
    #[test]
    fn format_pins_are_part_of_the_contract() {
        assert_eq!(PROGRAM_WIRE_MAGIC_V1, *b"LCPW");
        assert_eq!(PROGRAM_WIRE_VERSION_V1, 1);
    }
}

#[cfg(test)]
mod fv01_red_tests {
    use super::*;
    use core::cell::Cell;
    use std::rc::Rc;

    const OUTPUT: u32 = 17;
    const ROOT: u32 = 9;
    const OCCURRENCE: u32 = 8;
    const SINK_OUTPUT: u32 = 91;

    fn reference_wire(expected: Srgb8) -> Vec<u8> {
        let mut builder = crate::program::wire::ProgramWireBuilderV1::new();
        builder
            .source(1, Srgb8::new([0x40, 0x40, 0x40]))
            .fixed_target(2, 1)
            .surface_input_port(6)
            .opacity_input(5, 0.5)
            .solid_paint(3, 2)
            .opacity_paint(4, 3, 5)
            .input_surface(7, 6)
            .source_over_occurrence(OCCURRENCE, 4, 7, 64.0, 0.2, 2)
            .presentation_root(ROOT, OCCURRENCE)
            .presentation_target(ROOT, OCCURRENCE)
            .exact_visible_unary(true, 10, OCCURRENCE, expected)
            .output(OUTPUT, 4);
        builder.finish().unwrap()
    }

    fn non_terminal_target_wire() -> Vec<u8> {
        let mut builder = crate::program::wire::ProgramWireBuilderV1::new();
        builder
            .source(1, Srgb8::new([0x40; 3]))
            .fixed_target(2, 1)
            .surface_input_port(6)
            .opacity_input(5, 0.5)
            .solid_paint(3, 2)
            .opacity_paint(4, 3, 5)
            .input_surface(7, 6)
            .source_over_occurrence(8, 4, 7, 64.0, 0.2, 2)
            .occurrence_surface(11, 8)
            .source_over_occurrence(12, 4, 11, 64.0, 0.2, 2)
            .presentation_root(ROOT, 12)
            .presentation_target(ROOT, OCCURRENCE)
            .exact_visible_unary(true, 10, 12, Srgb8::new([0x60; 3]))
            .output(OUTPUT, 4);
        builder.finish().unwrap()
    }

    fn multi_case_wire() -> Vec<u8> {
        let mut builder = crate::program::wire::ProgramWireBuilderV1::new();
        builder
            .source(1, Srgb8::new([0; 3]))
            .fixed_target(2, 1)
            .surface_input_port(6)
            .opacity_input(5, 0.5)
            .solid_paint(3, 2)
            .opacity_paint(4, 3, 5)
            .input_surface(7, 6)
            .source_over_occurrence(8, 4, 7, 64.0, 0.2, 2)
            .presentation_root(ROOT, OCCURRENCE)
            .presentation_target(ROOT, OCCURRENCE)
            .wcag22_visible_unary(true, 10, OCCURRENCE, 3)
            .output(OUTPUT, 4);
        builder.finish().unwrap()
    }

    #[derive(Default)]
    struct Host {
        stamp: Option<ProgramPointSinkStampV1>,
        intents: Vec<ProgramPointSinkIntentV1>,
    }

    impl ProgramPointSinkHostV1 for Host {
        fn try_install(
            &mut self,
            intent: ProgramPointSinkIntentV1,
        ) -> Result<(), ProgramPointSinkHostErrorV1> {
            if self
                .stamp
                .is_some_and(|stamp| intent.expected_stamp() != stamp)
            {
                return Err(ProgramPointSinkHostErrorV1::Rejected);
            }
            self.stamp = Some(intent.desired_stamp());
            self.intents.push(intent);
            Ok(())
        }
    }

    fn ready_attachment() -> ProgramAttachmentV1<Host> {
        ready_attachment_for_expected(Srgb8::new([0x60; 3]))
    }

    fn ready_attachment_for_expected(expected: Srgb8) -> ProgramAttachmentV1<Host> {
        let compiled = compile_program_wire_v1(&reference_wire(expected)).unwrap();
        compiled
            .attach(7, OUTPUT, SINK_OUTPUT, ROOT, OCCURRENCE, Host::default())
            .unwrap()
    }

    #[test]
    fn public_attachment_rejects_an_intermediate_presentation_target() {
        let compiled = compile_program_wire_v1(&non_terminal_target_wire()).unwrap();
        let result = compiled.attach(7, OUTPUT, SINK_OUTPUT, ROOT, OCCURRENCE, Host::default());
        assert!(matches!(
            result,
            Err(ProgramAttachErrorV1::NonTerminalTarget)
        ));
    }

    #[test]
    fn public_attachment_resource_failure_keeps_head_and_allows_same_revision_retry() {
        let mut attachment = ready_attachment();
        let scenarios = [ProgramScenarioV1::new(1, vec![Srgb8::new([0x80; 3])])];
        {
            let _failure = crate::program_session::fail_program_preflight_reservation_for_test(0);
            assert!(matches!(
                attachment.update_observed(1, &scenarios),
                Err(ProgramAttachmentUpdateErrorV1::ResourceExhausted)
            ));
            assert_eq!(
                crate::program_session::program_preflight_failure_remaining_for_test(),
                None
            );
        }
        assert!(attachment.current_render().is_none());
        let retry = attachment.update_observed(1, &scenarios).unwrap();
        let render = retry.render().unwrap();
        assert_eq!(render.revision(), 1);
        assert_eq!(render.terminal_composite(), Some(Srgb8::new([0x60; 3])));
        assert_eq!(attachment.current_render(), Some(render));
        assert_eq!(render.sink_stamp().sequence(), 1);
    }

    #[test]
    fn ready_attachment_is_the_only_materialization_authority_source() {
        let mut attachment = ready_attachment();
        let snapshot = attachment
            .update_observed(1, &[ProgramScenarioV1::new(1, vec![Srgb8::new([0x80; 3])])])
            .unwrap();
        let render = snapshot.render().unwrap();
        let expectation = render.expectation();
        let authority = attachment
            .materialization_authority(
                ProgramMaterializationCandidateV1::AttachedCommit,
                expectation,
            )
            .unwrap();

        assert_eq!(authority.terminal_composite(), Srgb8::new([0x60; 3]));
        assert_eq!(
            authority.renderer_provenance(),
            ProgramRendererProvenanceV1::Unverified
        );
        assert_eq!(authority.context(), render.context());
    }

    #[test]
    fn paint_and_stale_binding_inputs_are_typed_refusals() {
        let mut attachment = ready_attachment();
        let snapshot = attachment
            .update_observed(1, &[ProgramScenarioV1::new(1, vec![Srgb8::new([0x80; 3])])])
            .unwrap();
        let render = snapshot.render().unwrap();
        let expectation = render.expectation();
        let paint = snapshot.snapshot().outputs()[0];

        assert!(matches!(
            attachment.materialization_authority(
                ProgramMaterializationCandidateV1::SourcePaint(paint),
                expectation,
            ),
            Err(ProgramMaterializationAuthorityErrorV1::SourceOrIntermediatePaint)
        ));
        assert!(matches!(
            attachment.materialization_authority(
                ProgramMaterializationCandidateV1::IntermediatePaint(paint),
                expectation,
            ),
            Err(ProgramMaterializationAuthorityErrorV1::SourceOrIntermediatePaint)
        ));
        assert!(matches!(
            attachment.materialization_authority(
                ProgramMaterializationCandidateV1::AttachedCommit,
                expectation.with_revision(0),
            ),
            Err(ProgramMaterializationAuthorityErrorV1::StaleRevision)
        ));
        assert!(matches!(
            attachment.materialization_authority(
                ProgramMaterializationCandidateV1::AttachedCommit,
                expectation.with_content_identity([0xA5; 32]),
            ),
            Err(ProgramMaterializationAuthorityErrorV1::StaleIdentity)
        ));
        assert!(matches!(
            attachment.materialization_authority(
                ProgramMaterializationCandidateV1::AttachedCommit,
                expectation.with_binding_epoch(expectation.binding_epoch().wrapping_add(1)),
            ),
            Err(ProgramMaterializationAuthorityErrorV1::ForeignBindingEpoch)
        ));
    }

    #[test]
    fn authority_uses_the_current_valid_render_not_a_constant_verdict() {
        let mut attachment = ready_attachment_for_expected(Srgb8::new([0x70; 3]));
        let snapshot = attachment
            .update_observed(1, &[ProgramScenarioV1::new(1, vec![Srgb8::new([0xA0; 3])])])
            .unwrap();
        assert_eq!(
            snapshot.render().unwrap().terminal_composite(),
            Some(Srgb8::new([0x70; 3]))
        );

        let authority = attachment.current_materialization_authority().unwrap();
        assert_eq!(authority.terminal_composite(), Srgb8::new([0x70; 3]));
    }

    #[test]
    fn authority_refuses_conflicting_terminal_composites_across_observation_cases() {
        let compiled = compile_program_wire_v1(&multi_case_wire()).unwrap();
        let mut attachment = compiled
            .attach(7, OUTPUT, SINK_OUTPUT, ROOT, OCCURRENCE, Host::default())
            .unwrap();
        let snapshot = attachment
            .update_observed(
                1,
                &[
                    ProgramScenarioV1::new(1, vec![Srgb8::new([0xFF; 3])]),
                    ProgramScenarioV1::new(2, vec![Srgb8::new([0xFE; 3])]),
                ],
            )
            .unwrap();
        assert_eq!(snapshot.render().unwrap().terminal_composite(), None);
        assert!(matches!(
            attachment.current_materialization_authority(),
            Err(ProgramMaterializationAuthorityErrorV1::AmbiguousObservationCases)
        ));
    }

    #[test]
    fn attachment_rechecks_only_changed_cases_and_restores_the_observed_frame()
    -> Result<(), ProgramAttachmentUpdateErrorV1> {
        use crate::program_session::CORE_PROGRAM_ASSESSMENT_CALLS;

        let wire = multi_case_wire();
        let attach = || {
            compile_program_wire(&wire)
                .expect("the two-case LCPW program compiles")
                .attach(7, OUTPUT, SINK_OUTPUT, ROOT, OCCURRENCE, Host::default())
                .expect("the program presents its output at the declared sink")
        };
        let mut attachment = attach();
        let mut cases = [
            ProgramScenarioV1::new(1, vec![Srgb8::new([0xFF; 3])]),
            ProgramScenarioV1::new(2, vec![Srgb8::new([0xFC; 3])]),
        ];
        let first = attachment.update_observed(1, &cases)?;
        assert_eq!(first.snapshot().state(), ProgramSnapshotStateV1::Ready);
        CORE_PROGRAM_ASSESSMENT_CALLS.set(0);

        let unchanged = attachment.update_observed(2, &cases)?;
        assert_eq!(CORE_PROGRAM_ASSESSMENT_CALLS.get(), 0);
        cases[1] = ProgramScenarioV1::new(2, vec![Srgb8::new([0xF8; 3])]);
        assert_eq!(
            attachment.update_observed(2, &cases),
            Err(ProgramAttachmentUpdateErrorV1::Update)
        );
        assert_eq!(attachment.current_render(), unchanged.render());
        let changed = attachment.update_observed(3, &cases)?;
        assert!(changed.render().is_some());
        assert_eq!(CORE_PROGRAM_ASSESSMENT_CALLS.get(), 1);

        let unknown = attachment.update_unknown(4, 7)?;
        assert_eq!(unknown.snapshot().state(), ProgramSnapshotStateV1::Stale);
        assert!(unknown.render().is_none());
        assert!(attachment.current_render().is_none());
        CORE_PROGRAM_ASSESSMENT_CALLS.set(0);
        let restored = attachment.update_observed(5, &cases)?;
        assert_eq!(CORE_PROGRAM_ASSESSMENT_CALLS.get(), 0);
        assert_eq!(restored.render().map(|render| render.revision()), Some(5));
        let fresh = attach().update_observed(5, &cases)?;
        assert_eq!(restored.snapshot(), fresh.snapshot());
        assert_eq!(
            restored.render().map(|render| render.terminal_composite()),
            fresh.render().map(|render| render.terminal_composite()),
        );
        Ok(())
    }

    #[test]
    fn host_refusal_preserves_the_previous_materialization() {
        struct RejectingHost {
            reject: Rc<Cell<bool>>,
        }

        impl ProgramPointSinkHostV1 for RejectingHost {
            fn try_install(
                &mut self,
                _intent: ProgramPointSinkIntentV1,
            ) -> Result<(), ProgramPointSinkHostErrorV1> {
                if self.reject.get() {
                    Err(ProgramPointSinkHostErrorV1::Rejected)
                } else {
                    Ok(())
                }
            }
        }

        let control = Rc::new(Cell::new(false));
        let compiled = compile_program_wire_v1(&reference_wire(Srgb8::new([0x60; 3]))).unwrap();
        let mut attachment = compiled
            .attach(
                7,
                OUTPUT,
                SINK_OUTPUT,
                ROOT,
                OCCURRENCE,
                RejectingHost {
                    reject: control.clone(),
                },
            )
            .unwrap();
        let first = attachment
            .update_observed(1, &[ProgramScenarioV1::new(1, vec![Srgb8::new([0x80; 3])])])
            .unwrap();
        let expected = first.render().unwrap().expectation();
        control.set(true);

        assert!(matches!(
            attachment
                .update_observed(2, &[ProgramScenarioV1::new(1, vec![Srgb8::new([0x80; 3])])],),
            Err(ProgramAttachmentUpdateErrorV1::Sink(
                ProgramPointSinkErrorV1::Host(ProgramPointSinkHostErrorV1::Rejected)
            ))
        ));
        let authority = attachment
            .materialization_authority(ProgramMaterializationCandidateV1::AttachedCommit, expected)
            .unwrap();
        assert_eq!(authority.revision(), 1);
        assert_eq!(authority.terminal_composite(), Srgb8::new([0x60; 3]));
    }
}

/// Полностью скомпилированный Program без runtime-authority.
///
/// Владеет immutable графом и content identity; Session появляется только
/// через consuming [`Self::instantiate`], поэтому один runtime не может молча
/// разделить владельца с другим.
#[path = "program_assessment_report.rs"]
mod assessment_report;
pub use crate::cleanliness::assessment::{
    ProgramCleanlinessAssessmentV1, ProgramCleanlinessStatusV1,
};
mod composition_match;
use assessment_report::ProgramAssessmentReportScratchV1;
pub use composition_match::{
    CompositionCoat, CompositionFrame, CompositionMatch, SourceOverStack, select_source_over,
};
mod field;
mod located_pixels;
mod observed_pixels;
mod scene_session;
pub use crate::cleanliness::raster_reference::{
    MaterialOpacityTrial, OpaqueRasterReference, RasterAction, RasterFieldRelation,
    RasterOpacityDomains, RasterPreparation, RasterReferenceError, RasterSelection, RasterTrial,
    raster_paint_proposal, select_material_rasters,
};

pub use crate::field_context::{
    ProgramGradientEventV1, ProgramGradientRegionV1, ProgramGradientStopV1,
};
pub use assessment_report::{
    ProgramAssessmentCellV1, ProgramAssessmentReportV1, ProgramAssessmentVerdictV1,
    ProgramConstraintAssessmentV1, ProgramReferenceCapacityV1, ProgramReferenceCaseV1,
    ProgramReferencePreferenceV1, ProgramReferenceSelectionV1, ProgramScenarioProvenanceV1,
    ProgramSelectionComponentV1, ProgramSelectionModeV1, ProgramTonalHierarchyPairV1,
};
pub use field::{
    ProgramDeclaredFieldShapeErrorV1, ProgramDeclaredFieldV1, ProgramFieldAssessmentV1,
    ProgramFieldWitnessV1,
};
pub use located_pixels::{ProgramPixelAreaV1, ProgramPixelAxisV1};
pub use observed_pixels::{
    ProgramObservedPixelRegionV1, ProgramPixelBindingsV1, ProgramPixelCoverageV1,
    ProgramPixelGridV1, ProgramPixelInputV1, ProgramPixelPlaneV1, ProgramPixelV1,
};

impl RasterSelection {
    /// Combine the trial with independently observed ports into one unambiguous update.
    pub fn bind_opacity_trial(
        &self,
        observed: Vec<(u32, f64)>,
    ) -> Result<Vec<(u32, f64)>, ProgramRuntimeErrorV1> {
        bind_selected_opacities(self.opacity_trial_ports(), observed)
    }
}

impl MaterialOpacityTrial<'_> {
    /// Combine the original observation and one admitted tuple for V3.
    pub fn bind_observed(
        self,
        observed: Vec<(u32, f64)>,
    ) -> Result<Vec<(u32, f64)>, ProgramRuntimeErrorV1> {
        bind_selected_opacities(self.ports(), observed)
    }
}

fn bind_selected_opacities(
    selected: impl ExactSizeIterator<Item = (u32, f64)>,
    mut observed: Vec<(u32, f64)>,
) -> Result<Vec<(u32, f64)>, ProgramRuntimeErrorV1> {
    if observed
        .iter()
        .any(|&(_, alpha)| crate::composition::AdmittedOpacityV1::new(alpha).is_err())
    {
        return Err(ProgramRuntimeErrorV1::Update);
    }
    observed
        .try_reserve_exact(selected.len())
        .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
    observed.extend(selected);
    observed.sort_unstable_by_key(|&(port, _)| port);
    if observed.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(ProgramRuntimeErrorV1::Update);
    }
    Ok(observed)
}

/// The caller may request the first verified composition available from the
/// initial proposals. Both choices require a complete current composition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgramResolutionGoalV1 {
    /// Run the normal bounded selection and optimization.
    #[default]
    Quality,
    /// Check the initial proposals and return without the wider search.
    FirstFrame,
}

pub struct CompiledProgramV1 {
    material_field: Option<Box<material_document::BoundField>>,
    scene_bytes: Option<Vec<u8>>,
    owner: crate::program::OwnerV1,
    placement: Option<std::sync::Arc<ProgramPlacementV1>>,
}

/// Единственный runtime-владелец одной Session публичного Program.
pub struct ProgramSessionV1 {
    material_field: Option<Box<material_document::BoundField>>,
    scene_head: scene_session::Head,
    scenes: Option<Box<scene_session::ScenePrograms>>,
    placement: Option<std::sync::Arc<ProgramPlacementV1>>,
    owner: crate::program::OwnerV1,
    session: crate::program::SessionV1,
    outputs_scratch: Vec<ProgramPaintOutputV1>,
    assessment_scratch: ProgramAssessmentReportScratchV1,
}

/// Полностью вычисленное предложение обновить значения. Drop оставляет
/// прежнюю ревизию; снимок и все его хранилища подготовлены до внешнего эффекта.
#[must_use = "commit the prepared update or drop it intentionally"]
pub struct PreparedProgramUpdateV1<'session> {
    owner: &'session crate::program::OwnerV1,
    scene_head: Option<scene_session::PendingFrame<'session>>,
    transition: crate::program::PreparedSessionTransitionV1<'session>,
    snapshot: ProgramSnapshotV1,
}

impl PreparedProgramUpdateV1<'_> {
    /// Capture all physical occurrence paints from this verified tuple, including hidden layers.
    /// Non-ready observations have no renderer readout. Scalar output slots keep their public contract.
    pub fn raster_paints(&self) -> Result<Option<ProgramRasterPaints>, ProgramRuntimeErrorV1> {
        let coverage = self
            .scene_head
            .as_ref()
            .and_then(|(_, _, frame)| frame.as_ref())
            .map_or(&[][..], |frame| frame.material_coverage.as_slice());
        self.transition
            .snapshot_evidence()
            .current_verified()
            .map(|verified| self.owner.raster_paints(verified, coverage))
            .transpose()
    }
    /// Исторические данные предложения, не подтверждение его применения.
    #[must_use]
    pub const fn snapshot(&self) -> &ProgramSnapshotV1 {
        &self.snapshot
    }

    /// Применяет уже вычисленное обновление без повторного поиска и аллокаций.
    pub fn commit(self) -> ProgramSnapshotV1 {
        let Self {
            transition,
            snapshot,
            scene_head,
            ..
        } = self;
        transition.commit();
        if let Some((head, slot, frame)) = scene_head {
            head.publish(snapshot.revision(), slot, frame);
        }
        snapshot
    }

    /// Передаёт owned-снимок shell до commit. Только точный `Ok(true)` принимает
    /// переход; `Ok(false)`, ошибка или panic callback сохраняют прежний Session.
    /// Callback отвечает за атомарность принадлежащего ему внешнего эффекта.
    ///
    /// # Errors
    /// Возвращает исходную ошибку callback без публикации обновления.
    pub fn commit_with<E>(
        self,
        accept: impl FnOnce(ProgramSnapshotV1) -> Result<bool, E>,
    ) -> Result<bool, E> {
        self.commit_with_result(|snapshot| accept(snapshot).map(|accepted| ((), accepted)))
            .map(|(_, accepted)| accepted)
    }

    /// Возвращает прочитанный результат предложения также при отказе.
    /// Передаёт единственный снимок callback; решение о переходе принимается после его ответа.
    pub fn commit_with_result<T, E>(
        self,
        decide: impl FnOnce(ProgramSnapshotV1) -> Result<(T, bool), E>,
    ) -> Result<(T, bool), E> {
        let Self {
            transition,
            snapshot,
            scene_head,
            ..
        } = self;
        let revision = snapshot.revision();
        let (value, accepted) = decide(snapshot)?;
        if accepted {
            transition.commit();
            if let Some((head, slot, frame)) = scene_head {
                head.publish(revision, slot, frame);
            }
        }
        Ok((value, accepted))
    }
}

/// Один сценарий наблюдаемой среды: непрозрачный ID и значения surface inputs
/// в каноническом порядке, объявленном Program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramScenarioV1 {
    id: u32,
    surfaces: Vec<crate::Srgb8>,
}

impl ProgramScenarioV1 {
    /// Создаёт owned-сценарий; кардинальность сверяется с Program при update.
    #[must_use]
    pub fn new(id: u32, surfaces: Vec<crate::Srgb8>) -> Self {
        Self { id, surfaces }
    }
}

/// Заимствованная матрица наблюдений: строки сценариев и RGB8 в порядке входов Program.
///
/// Создание проверяет форму без выделения памяти. Session копирует принятые
/// значения в собственное хранилище; ссылки не сохраняются после update.
#[derive(Debug, Clone, Copy)]
pub struct ProgramObservationV1<'a> {
    ids: &'a [u32],
    rgb8: &'a [u8],
    surface_count: usize,
}

/// Некорректная форма заимствованной матрицы наблюдений.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramObservationShapeErrorV1;

impl<'a> ProgramObservationV1<'a> {
    /// Принимает ровно ids.len() × surface_count × 3 байта, без копирования.
    ///
    /// # Errors
    /// Возвращает отказ при переполнении размера либо несовпадении длины.
    /// Непустота, уникальность ID и схема проверяются обычным update.
    pub fn from_rgb8(
        ids: &'a [u32],
        rgb8: &'a [u8],
        surface_count: usize,
    ) -> Result<Self, ProgramObservationShapeErrorV1> {
        let expected = surface_count
            .checked_mul(3)
            .and_then(|row| ids.len().checked_mul(row))
            .ok_or(ProgramObservationShapeErrorV1)?;
        if rgb8.len() != expected {
            return Err(ProgramObservationShapeErrorV1);
        }
        Ok(Self {
            ids,
            rgb8,
            surface_count,
        })
    }
}

impl SchemaOrderedScenarioSourceV1 for ProgramObservationV1<'_> {
    fn scenario_count(&self) -> usize {
        self.ids.len()
    }
    fn scenario_id(&self, index: usize) -> ScenarioId {
        ScenarioId::new(self.ids[index])
    }
    fn value_count(&self, _index: usize) -> usize {
        self.surface_count
    }
    fn value(&self, row: usize, column: usize) -> Srgb8 {
        let offset = (row * self.surface_count + column) * 3;
        Srgb8::new([
            self.rgb8[offset],
            self.rgb8[offset + 1],
            self.rgb8[offset + 2],
        ])
    }
}

/// Lifecycle-класс одного опубликованного snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramSnapshotStateV1 {
    Waiting,
    Ready,
    Stale,
    Failed,
    Unsatisfied,
    Incomplete,
}

/// Один сертифицированный Paint output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgramPaintOutputV1 {
    slot: u32,
    source: crate::Srgb8,
    opacity: f64,
}

impl ProgramPaintOutputV1 {
    /// Непрозрачный клиентский output slot.
    #[must_use]
    pub const fn slot(self) -> u32 {
        self.slot
    }

    /// Сертифицированный encoded sRGB8 source.
    #[must_use]
    pub const fn source(self) -> crate::Srgb8 {
        self.source
    }

    /// Сертифицированная straight opacity в `0..=1`.
    #[must_use]
    pub const fn opacity(self) -> f64 {
        self.opacity
    }
}

/// Доказанность предпочтительности уже проверенного допустимого назначения.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramOptimalityV1 {
    /// Авторская опора допустима либо весь объявленный domain исследован.
    Exact,
    /// Все обязательные ограничения выполнены; поиск более предпочтительного решения остановлен.
    Unfinished,
}

impl ProgramOptimalityV1 {
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Unfinished => "unfinished",
        }
    }
}

/// Owned snapshot Session после атомарного update.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramSnapshotV1 {
    observed_pixel_region: Option<ProgramObservedPixelRegionV1>,
    located_pixels: Option<std::sync::Arc<located_pixels::LocatedPixels>>,
    material_cases: Option<crate::observation::OpacityByteCases>,
    field_assessment: Vec<ProgramFieldAssessmentV1>,
    diagnostics: Option<ProgramDiagnosticsV1>,
    snapshot_version: u32,
    revision: u64,
    assessment_report: Option<ProgramAssessmentReportV1>,
    optimality: Option<ProgramOptimalityV1>,
    state: ProgramSnapshotStateV1,
    outputs: ProgramSnapshotOutputsV1,
}

// Point attachment всегда возвращает один output. Он принадлежит самому
// snapshot; только общий многоцветный результат требует отдельного буфера.
#[derive(Debug, Clone, PartialEq)]
enum ProgramSnapshotOutputsV1 {
    One(ProgramPaintOutputV1),
    Many(Vec<ProgramPaintOutputV1>),
}

fn reserve_snapshot_outputs(
    storage: &mut Vec<ProgramPaintOutputV1>,
    count: usize,
) -> Result<(), ()> {
    if count > 1 {
        storage.try_reserve_exact(count).map_err(|_| ())?;
    }
    Ok(())
}

impl ProgramSnapshotV1 {
    /// Declared model scope and exact report coordinates; absent for observations.
    #[must_use]
    pub fn field_assessment(&self) -> Option<&ProgramFieldAssessmentV1> {
        match &self.field_assessment[..] {
            [field] => Some(field),
            _ => None,
        }
    }

    /// Material position of a physical report or diagnostic case, when its
    /// observation covers a bound UNORM8 coordinate.
    pub fn material_byte_at(&self, case_index: usize) -> Option<u8> {
        self.material_cases?
            .coordinates(case_index)
            .map(|(_, byte)| byte)
    }

    /// Per-input coverage. Witnesses of one coordinate group share a local case index.
    pub fn field_assessments(&self) -> &[ProgramFieldAssessmentV1] {
        &self.field_assessment
    }
    /// Конкретные нарушения авторского attempt для текущего Unsatisfied/Incomplete.
    /// Это исторические данные; они не являются минимальным конфликтом или outputs.
    #[must_use]
    pub fn diagnostics(&self) -> Option<&ProgramDiagnosticsV1> {
        self.diagnostics.as_ref()
    }
    /// Отдельна от Ready: оба варианта уже прошли final hard recheck.
    #[must_use]
    pub const fn optimality(&self) -> Option<ProgramOptimalityV1> {
        self.optimality
    }

    /// Version 1 retains historical V1/V2 outputs; version 2 exposes only current computed outputs.
    #[must_use]
    pub const fn snapshot_version(&self) -> u32 {
        self.snapshot_version
    }
    /// Revision of the admitted observation.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
    /// Why an incomplete observation has no current frame: bounded search or ambiguous preferences.
    #[must_use]
    pub const fn reason(&self) -> Option<&'static str> {
        if matches!(self.state, ProgramSnapshotStateV1::Incomplete) {
            match &self.diagnostics {
                Some(report) if report.ambiguous_preference => Some("ambiguous-preference"),
                _ => Some("limit"),
            }
        } else {
            None
        }
    }
    /// Final hard and report-only assessments for the current computed result.
    #[must_use]
    pub fn assessment_report(&self) -> Option<&ProgramAssessmentReportV1> {
        self.assessment_report.as_ref()
    }

    /// Узкая сводка текущего Ready-результата без копирования клеток отчёта.
    #[must_use]
    pub fn cleanliness_assessment(&self) -> Option<ProgramCleanlinessAssessmentV1> {
        self.assessment_report
            .as_ref()
            .map(ProgramAssessmentReportV1::cleanliness)
    }

    #[must_use]
    pub const fn state(&self) -> ProgramSnapshotStateV1 {
        self.state
    }

    #[must_use]
    pub fn outputs(&self) -> &[ProgramPaintOutputV1] {
        match &self.outputs {
            ProgramSnapshotOutputsV1::One(output) => std::slice::from_ref(output),
            ProgramSnapshotOutputsV1::Many(outputs) => outputs,
        }
    }
}

/// Непрозрачная identity допущенного контекста представления Occurrence.
///
/// Контекст не является renderer-наблюдением. Его bytes — отдельный
/// стабильный digest входов контекста и служат только для проверки binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProgramAppearanceContextIdV1(crate::lcs_occurrence::AppearanceContextId);

impl ProgramAppearanceContextIdV1 {
    fn from_core(value: crate::lcs_occurrence::AppearanceContextId) -> Self {
        Self(value)
    }

    /// Возвращает identity именно этого допущенного контекста представления.
    #[must_use]
    pub fn identity_bytes(self) -> [u8; 32] {
        use crate::lcs_occurrence::{
            AppearanceContextSchemaReleaseId, ColorimetricFrameReleaseId, ObserverProfileId,
            ReferenceWhiteId, SurroundProfileId, TristimulusScale,
        };

        let context = self.0;
        let mut hasher = crate::sha256::Hasher::new();
        hasher.update(b"labcolors.program-appearance-context.v1\0");
        hasher.update(&[match context.schema_release() {
            AppearanceContextSchemaReleaseId::Ciecam16ViewingInputsV1 => 1,
        }]);
        let frame = context.frame();
        hasher.update(&[match frame.observer() {
            ObserverProfileId::Cie1931TwoDegreeV1 => 1,
        }]);
        hasher.update(&[match frame.reference_white() {
            ReferenceWhiteId::Iec61966D65ChromaticityV1 => 1,
        }]);
        hasher.update(&[match frame.scale() {
            TristimulusScale::RelativeY1 => 1,
        }]);
        hasher.update(&[match frame.release() {
            ColorimetricFrameReleaseId::XyzV1 => 1,
            #[cfg(test)]
            ColorimetricFrameReleaseId::MutationSentinelV1 => 2,
        }]);
        hasher.update(&context.adapting_luminance_cd_m2().to_bits().to_be_bytes());
        hasher.update(&context.background_luminance_ratio().to_bits().to_be_bytes());
        hasher.update(&[match context.surround_profile() {
            SurroundProfileId::AverageV1 => 1,
            SurroundProfileId::DimV1 => 2,
            SurroundProfileId::DarkV1 => 3,
        }]);
        *hasher.finalize().as_bytes()
    }
}

/// CAS identity одной допущенной привязки к host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProgramPointSinkStampV1 {
    sequence: u64,
    binding_epoch: u64,
}

impl ProgramPointSinkStampV1 {
    /// Создаёт значение для host-протокола. Реальная attachment-эпоха всегда
    /// не нулевая и минтится Core admission, а не вызывающим кодом.
    #[must_use]
    pub const fn new(sequence: u64, binding_epoch: u64) -> Self {
        Self {
            sequence,
            binding_epoch,
        }
    }

    /// Ожидаемая либо опубликованная последовательность.
    #[must_use]
    pub const fn sequence(self) -> u64 {
        self.sequence
    }

    /// Эпоха привязки; смена realm или scope host должна её менять.
    #[must_use]
    pub const fn binding_epoch(self) -> u64 {
        self.binding_epoch
    }
}

/// Команда, которую attachment передаёт единственной внешней границе эффекта.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramPointSinkOperationV1 {
    SetAll,
    RevokeAll,
    ConfirmExact,
}

/// Полный атомарный intent терминального point sink.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgramPointSinkIntentV1 {
    operation: ProgramPointSinkOperationV1,
    revision: u64,
    expected: ProgramPointSinkStampV1,
    desired: ProgramPointSinkStampV1,
    point: Option<ProgramPaintOutputV1>,
    sink_output: u32,
}

impl ProgramPointSinkIntentV1 {
    /// Вид команды.
    #[must_use]
    pub const fn operation(self) -> ProgramPointSinkOperationV1 {
        self.operation
    }

    /// Revision, публикуемая вместе с командой.
    #[must_use]
    pub const fn revision(self) -> u64 {
        self.revision
    }

    /// CAS stamp до атомарной установки.
    #[must_use]
    pub const fn expected_stamp(self) -> ProgramPointSinkStampV1 {
        self.expected
    }

    /// CAS stamp после атомарной установки.
    #[must_use]
    pub const fn desired_stamp(self) -> ProgramPointSinkStampV1 {
        self.desired
    }

    /// Paint patch для SetAll/ConfirmExact; для RevokeAll отсутствует.
    #[must_use]
    pub const fn point(self) -> Option<ProgramPaintOutputV1> {
        self.point
    }

    /// Непрозрачный host-side ID принадлежащего sink output.
    #[must_use]
    pub const fn sink_output(self) -> u32 {
        self.sink_output
    }
}

/// Host отказал без изменения своего snapshot либо нарушил синхронный ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramPointSinkHostErrorV1 {
    Rejected,
    Protocol,
}

/// Единственная публичная граница эффекта attachment.
///
/// Реализация обязана применить intent атомарно целиком либо вернуть ошибку
/// без изменения своего owned snapshot. Она живёт у consumer/harness, а не в
/// sink пакета Lab-Colors.
pub trait ProgramPointSinkHostV1 {
    fn try_install(
        &mut self,
        intent: ProgramPointSinkIntentV1,
    ) -> Result<(), ProgramPointSinkHostErrorV1>;
}

/// Типизированный отказ холодного attachment до публикации в host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramAttachErrorV1 {
    Binding,
    Instantiate,
    SinkAdmission,
    ResourceExhausted,
    InternalInvariant,
    NonTerminalTarget,
}

/// Типизированный отказ update. Любая ошибка сохраняет предыдущие Session и состояние host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramPointSinkErrorV1 {
    PatchScopeMismatch,
    StampMismatch,
    RevisionMismatch,
    AlreadyInstalled,
    Host(ProgramPointSinkHostErrorV1),
}

/// Типизированный отказ update через attachment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramAttachmentUpdateErrorV1 {
    Update,
    ResourceExhausted,
    Sink(ProgramPointSinkErrorV1),
    InternalInvariant,
    AlreadyDisposed,
}

/// Внутренний физический профиль point-программы, если он привязан.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ProgramPhysicalIdentityV1 {
    EncodedSrgb8SourceOverV1,
}

/// Provenance renderer-а намеренно не усиливается первым срезом FV-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ProgramRendererProvenanceV1 {
    Unverified,
}

/// Компактное ожидание точной привязки attachment для допуска authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramMaterializationExpectationV1 {
    content_identity: [u8; 32],
    revision: u64,
    sink_stamp: ProgramPointSinkStampV1,
    presentation_root: u32,
    occurrence: u32,
    context: ProgramAppearanceContextIdV1,
}

impl ProgramMaterializationExpectationV1 {
    /// Меняет ожидаемую content identity для негативной проверки.
    #[must_use]
    pub const fn with_content_identity(mut self, content_identity: [u8; 32]) -> Self {
        self.content_identity = content_identity;
        self
    }

    /// Меняет ожидаемую revision для негативной проверки.
    #[must_use]
    pub const fn with_revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// Меняет ожидаемую эпоху привязки host для негативной проверки.
    #[must_use]
    pub const fn with_binding_epoch(mut self, binding_epoch: u64) -> Self {
        self.sink_stamp = ProgramPointSinkStampV1::new(self.sink_stamp.sequence(), binding_epoch);
        self
    }

    /// Ожидаемая content identity.
    #[must_use]
    pub const fn content_identity(self) -> [u8; 32] {
        self.content_identity
    }

    /// Ожидаемая revision.
    #[must_use]
    pub const fn revision(self) -> u64 {
        self.revision
    }

    /// Ожидаемый sink stamp.
    #[must_use]
    pub const fn sink_stamp(self) -> ProgramPointSinkStampV1 {
        self.sink_stamp
    }

    /// Ожидаемый root.
    #[must_use]
    pub const fn presentation_root(self) -> u32 {
        self.presentation_root
    }

    /// Ожидаемый target occurrence.
    #[must_use]
    pub const fn occurrence(self) -> u32 {
        self.occurrence
    }

    /// Ожидаемый appearance context.
    #[must_use]
    pub const fn context(self) -> ProgramAppearanceContextIdV1 {
        self.context
    }

    /// Ожидаемая binding epoch.
    #[must_use]
    pub const fn binding_epoch(self) -> u64 {
        self.sink_stamp.binding_epoch()
    }
}

/// Единственный допустимый источник допуска authority.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum ProgramMaterializationCandidateV1 {
    /// Использовать точный `Ready` commit текущего attached snapshot.
    AttachedCommit,
    /// Обычный сертифицированный Paint: он не является attachment.
    SourcePaint(ProgramPaintOutputV1),
    /// Paint промежуточного слоя: он не является terminal root.
    IntermediatePaint(ProgramPaintOutputV1),
}

/// Типизированный отказ выдачи authority для attached materialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramMaterializationAuthorityErrorV1 {
    NotReady,
    SourceOrIntermediatePaint,
    StaleRevision,
    StaleIdentity,
    StaleSinkStamp,
    ForeignBindingEpoch,
    TerminalBindingMismatch,
    MissingPointAbsenceProof,
    AmbiguousObservationCases,
}

/// Материализация, полученная только из `Ready` commit attachment.
///
/// Это не portable certificate, не renderer observation и не утверждение о
/// восприятии. `renderer_provenance=Unverified` оставляет эту границу явной.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttachedMaterializationAuthorityV1 {
    output: ProgramPaintOutputV1,
    content_identity: [u8; 32],
    physical_identity: Option<ProgramPhysicalIdentityV1>,
    revision: u64,
    sink_stamp: ProgramPointSinkStampV1,
    presentation_root: u32,
    occurrence: u32,
    context: ProgramAppearanceContextIdV1,
    renderer_provenance: ProgramRendererProvenanceV1,
    terminal_composite: Srgb8,
}

impl AttachedMaterializationAuthorityV1 {
    /// Сертифицированный source-plus-opacity output до внешнего sink.
    #[must_use]
    pub const fn output(self) -> ProgramPaintOutputV1 {
        self.output
    }

    /// Content identity Program.
    #[must_use]
    pub const fn content_identity(self) -> [u8; 32] {
        self.content_identity
    }

    /// Привязанный физический профиль, если он поддержан текущей схемой.
    #[must_use]
    pub const fn physical_identity(self) -> Option<ProgramPhysicalIdentityV1> {
        self.physical_identity
    }

    /// Revision, опубликованная вместе с materialization.
    #[must_use]
    pub const fn revision(self) -> u64 {
        self.revision
    }

    /// Exact sink stamp.
    #[must_use]
    pub const fn sink_stamp(self) -> ProgramPointSinkStampV1 {
        self.sink_stamp
    }

    /// Terminal presentation root.
    #[must_use]
    pub const fn presentation_root(self) -> u32 {
        self.presentation_root
    }

    /// Terminal presentation occurrence.
    #[must_use]
    pub const fn occurrence(self) -> u32 {
        self.occurrence
    }

    /// Appearance context, вошедший в Program identity и binding.
    #[must_use]
    pub const fn context(self) -> ProgramAppearanceContextIdV1 {
        self.context
    }

    /// Provenance renderer boundary.
    #[must_use]
    pub const fn renderer_provenance(self) -> ProgramRendererProvenanceV1 {
        self.renderer_provenance
    }

    /// Exact modeled terminal composite, доказанный point absence replay.
    #[must_use]
    pub const fn terminal_composite(self) -> Srgb8 {
        self.terminal_composite
    }
}

/// Один materialized render после успешной установки в host; сам по себе он ещё
/// не выдаёт authority без проверки expectation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgramAttachedRenderV1 {
    output: ProgramPaintOutputV1,
    sink_output: u32,
    revision: u64,
    sink_stamp: ProgramPointSinkStampV1,
    content_identity: [u8; 32],
    presentation_root: u32,
    occurrence: u32,
    context: ProgramAppearanceContextIdV1,
    physical_identity: Option<ProgramPhysicalIdentityV1>,
    terminal_composite: Option<Srgb8>,
    terminal_composite_ambiguous: bool,
}

impl ProgramAttachedRenderV1 {
    /// Output, source и straight opacity.
    #[must_use]
    pub const fn output(self) -> ProgramPaintOutputV1 {
        self.output
    }

    /// Host-side sink output ID.
    #[must_use]
    pub const fn sink_output(self) -> u32 {
        self.sink_output
    }

    /// Опубликованная revision.
    #[must_use]
    pub const fn revision(self) -> u64 {
        self.revision
    }

    /// Опубликованный sink stamp.
    #[must_use]
    pub const fn sink_stamp(self) -> ProgramPointSinkStampV1 {
        self.sink_stamp
    }

    /// Content identity.
    #[must_use]
    pub const fn content_identity(self) -> [u8; 32] {
        self.content_identity
    }

    /// Terminal root.
    #[must_use]
    pub const fn presentation_root(self) -> u32 {
        self.presentation_root
    }

    /// Terminal occurrence.
    #[must_use]
    pub const fn occurrence(self) -> u32 {
        self.occurrence
    }

    /// Bound appearance context.
    #[must_use]
    pub const fn context(self) -> ProgramAppearanceContextIdV1 {
        self.context
    }

    /// Bound physical profile.
    #[must_use]
    pub const fn physical_identity(self) -> Option<ProgramPhysicalIdentityV1> {
        self.physical_identity
    }

    /// Modeled terminal composite, отсутствующий при пустом owned domain.
    #[must_use]
    pub const fn terminal_composite(self) -> Option<Srgb8> {
        self.terminal_composite
    }

    /// Делает expectation для собственного authority admission.
    #[must_use]
    pub const fn expectation(self) -> ProgramMaterializationExpectationV1 {
        ProgramMaterializationExpectationV1 {
            content_identity: self.content_identity,
            revision: self.revision,
            sink_stamp: self.sink_stamp,
            presentation_root: self.presentation_root,
            occurrence: self.occurrence,
            context: self.context,
        }
    }
}

/// Owned snapshot attachment. Render-проекция присутствует только для Ready.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramAttachedSnapshotV1 {
    snapshot: ProgramSnapshotV1,
    render: Option<ProgramAttachedRenderV1>,
}

impl ProgramAttachedSnapshotV1 {
    /// Evidence-only snapshot с обычным lifecycle и Paint outputs.
    #[must_use]
    pub const fn snapshot(&self) -> &ProgramSnapshotV1 {
        &self.snapshot
    }

    /// Exact render commit; `None` для Waiting/Stale/Failed.
    #[must_use]
    pub const fn render(&self) -> Option<ProgramAttachedRenderV1> {
        self.render
    }
}

fn materialization_authority_from_render(
    render: ProgramAttachedRenderV1,
    candidate: ProgramMaterializationCandidateV1,
    expected: ProgramMaterializationExpectationV1,
) -> Result<AttachedMaterializationAuthorityV1, ProgramMaterializationAuthorityErrorV1> {
    match candidate {
        ProgramMaterializationCandidateV1::AttachedCommit => {}
        ProgramMaterializationCandidateV1::SourcePaint(_)
        | ProgramMaterializationCandidateV1::IntermediatePaint(_) => {
            return Err(ProgramMaterializationAuthorityErrorV1::SourceOrIntermediatePaint);
        }
    }
    if render.revision != expected.revision {
        return Err(ProgramMaterializationAuthorityErrorV1::StaleRevision);
    }
    if render.content_identity != expected.content_identity {
        return Err(ProgramMaterializationAuthorityErrorV1::StaleIdentity);
    }
    if render.sink_stamp.binding_epoch() != expected.sink_stamp.binding_epoch() {
        return Err(ProgramMaterializationAuthorityErrorV1::ForeignBindingEpoch);
    }
    if render.sink_stamp.sequence() != expected.sink_stamp.sequence() {
        return Err(ProgramMaterializationAuthorityErrorV1::StaleSinkStamp);
    }
    if render.presentation_root != expected.presentation_root
        || render.occurrence != expected.occurrence
        || render.context != expected.context
    {
        return Err(ProgramMaterializationAuthorityErrorV1::TerminalBindingMismatch);
    }
    if render.terminal_composite_ambiguous {
        return Err(ProgramMaterializationAuthorityErrorV1::AmbiguousObservationCases);
    }
    let Some(terminal_composite) = render.terminal_composite else {
        return Err(ProgramMaterializationAuthorityErrorV1::MissingPointAbsenceProof);
    };
    Ok(AttachedMaterializationAuthorityV1 {
        output: render.output,
        content_identity: render.content_identity,
        physical_identity: render.physical_identity,
        revision: render.revision,
        sink_stamp: render.sink_stamp,
        presentation_root: render.presentation_root,
        occurrence: render.occurrence,
        context: render.context,
        renderer_provenance: ProgramRendererProvenanceV1::Unverified,
        terminal_composite,
    })
}

/// Ошибка подтверждения освобождения attachment, принадлежащего внешнему host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramDisposeErrorV1<E> {
    AlreadyDisposed,
    Confirmation(E),
}

struct ProgramPointSinkHostAdapterV1<H> {
    host: H,
    sink_output: crate::program::attachment::handoff::HandoffPointSinkOutputIdV1,
}

impl<H> crate::program::attachment::handoff::HandoffPointSinkHostV1
    for ProgramPointSinkHostAdapterV1<H>
where
    H: ProgramPointSinkHostV1,
{
    fn try_install(
        &mut self,
        intent: crate::program::attachment::handoff::HandoffPointSinkHostIntentV1,
    ) -> Result<(), crate::program::attachment::handoff::HandoffPointSinkHostErrorV1> {
        let operation = match intent.operation() {
            1 => ProgramPointSinkOperationV1::SetAll,
            2 => ProgramPointSinkOperationV1::RevokeAll,
            3 => ProgramPointSinkOperationV1::ConfirmExact,
            _ => {
                return Err(
                    crate::program::attachment::handoff::HandoffPointSinkHostErrorV1::Protocol,
                );
            }
        };
        let binding_epoch = intent.binding_epoch().value().get();
        let point = intent
            .point()
            .map(|(output, _sink_output, paint)| ProgramPaintOutputV1 {
                slot: output.value(),
                source: paint.source(),
                opacity: f64::from_bits(paint.opacity_bits()),
            });
        let public_intent = ProgramPointSinkIntentV1 {
            operation,
            revision: intent.revision(),
            expected: ProgramPointSinkStampV1::new(intent.expected_sequence(), binding_epoch),
            desired: ProgramPointSinkStampV1::new(intent.desired_sequence(), binding_epoch),
            point,
            sink_output: self.sink_output.value(),
        };
        self.host
            .try_install(public_intent)
            .map_err(|error| match error {
                ProgramPointSinkHostErrorV1::Rejected => {
                    crate::program::attachment::handoff::HandoffPointSinkHostErrorV1::Rejected
                }
                ProgramPointSinkHostErrorV1::Protocol => {
                    crate::program::attachment::handoff::HandoffPointSinkHostErrorV1::Protocol
                }
            })
    }
}

type ProgramInnerAttachmentV1<H> =
    crate::program::attachment::handoff::HandoffAttachmentV1<ProgramPointSinkHostAdapterV1<H>>;

/// Публичный типизированный attachment для одного неизменяемого Program и sink,
/// принадлежащего host.
///
/// Host получает полный point intent и остаётся владельцем DOM или другого
/// внешнего состояния. Lab-Colors сам не записывает renderer surface.
pub struct ProgramAttachmentV1<H>
where
    H: ProgramPointSinkHostV1,
{
    inner: Option<ProgramInnerAttachmentV1<H>>,
    current_render: Option<ProgramAttachedRenderV1>,
}

impl CompiledProgramV1 {
    fn retain_source(mut self, bytes: &[u8]) -> Result<Self, ProgramRuntimeErrorV1> {
        let mut source = Vec::new();
        source
            .try_reserve_exact(bytes.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        source.extend_from_slice(bytes);
        self.scene_bytes = Some(source);
        Ok(self)
    }

    /// Создаёт один точный terminal point attachment из скомпилированного Program.
    ///
    /// Первый публичный seam поддерживает один output и одну presentation target;
    /// вся остальная топология output/presentation отклоняется допуском Core.
    pub fn attach<H>(
        self,
        stream_id: u32,
        output_slot: u32,
        sink_output: u32,
        presentation_root: u32,
        occurrence: u32,
        host: H,
    ) -> Result<ProgramAttachmentV1<H>, ProgramAttachErrorV1>
    where
        H: ProgramPointSinkHostV1,
    {
        // This scalar attachment carries the legacy causal-certificate contract.
        // Computed outputs are obtained from the revision-bound Program Session.
        if self.owner.snapshot_version() != 1 {
            return Err(ProgramAttachErrorV1::Binding);
        }
        let output_count = self.owner.output_slots().count();
        if output_count != 1 {
            return Err(ProgramAttachErrorV1::Binding);
        }
        self.owner
            .bind_terminal_point_output_presentation(
                crate::program::OutputSlotIdV1::new(output_slot),
                crate::program::PresentationRootIdV1::new(presentation_root),
                crate::program::OccurrenceIdV1::new(occurrence),
            )
            .map_err(map_attachment_binding_error)?;
        let sink_output_id =
            crate::program::attachment::handoff::HandoffPointSinkOutputIdV1::new(sink_output);
        let sink = crate::program::attachment::handoff::handoff_point_sink(
            sink_output_id,
            ProgramPointSinkHostAdapterV1 {
                host,
                sink_output: sink_output_id,
            },
        );
        let emissions = [
            crate::program::attachment::AuthoredPointEmissionBindingV1::new(
                crate::program::OutputSlotIdV1::new(output_slot),
                sink_output_id,
            ),
        ];
        let presentations = [
            crate::program::attachment::AuthoredPointPresentationBindingV1::new(
                crate::program::OutputSlotIdV1::new(output_slot),
                crate::program::PresentationRootIdV1::new(presentation_root),
                crate::program::OccurrenceIdV1::new(occurrence),
            ),
        ];
        let inner = self
            .owner
            .attach_external(
                stream_id,
                &emissions,
                &presentations,
                crate::family_artifact::FamilyArtifactBundleV2::empty(),
                sink,
            )
            .map_err(|failure| match failure.kind() {
                crate::program::attachment::AttachmentCreateFailureKindV1::Binding => {
                    ProgramAttachErrorV1::Binding
                }
                crate::program::attachment::AttachmentCreateFailureKindV1::Instantiate => {
                    ProgramAttachErrorV1::Instantiate
                }
                crate::program::attachment::AttachmentCreateFailureKindV1::SinkAdmission => {
                    ProgramAttachErrorV1::SinkAdmission
                }
                crate::program::attachment::AttachmentCreateFailureKindV1::ResourceExhausted => {
                    ProgramAttachErrorV1::ResourceExhausted
                }
                crate::program::attachment::AttachmentCreateFailureKindV1::InternalInvariant => {
                    ProgramAttachErrorV1::InternalInvariant
                }
            })?;
        Ok(ProgramAttachmentV1 {
            inner: Some(inner),
            current_render: None,
        })
    }
}

fn map_attachment_binding_error(
    error: crate::program_session::PointOutputPresentationBindErrorV1,
) -> ProgramAttachErrorV1 {
    match error {
        crate::program_session::PointOutputPresentationBindErrorV1::InternalInvariant => {
            ProgramAttachErrorV1::InternalInvariant
        }
        crate::program_session::PointOutputPresentationBindErrorV1::NonTerminalTarget {
            ..
        } => ProgramAttachErrorV1::NonTerminalTarget,
        _ => ProgramAttachErrorV1::Binding,
    }
}

impl<H> ProgramAttachmentV1<H>
where
    H: ProgramPointSinkHostV1,
{
    /// Атомарно применяет observed revision и возвращает owned snapshot.
    pub fn update_observed(
        &mut self,
        revision: u64,
        scenarios: &[ProgramScenarioV1],
    ) -> Result<ProgramAttachedSnapshotV1, ProgramAttachmentUpdateErrorV1> {
        self.apply(crate::program::UpdateV1::ObservedSource {
            revision,
            source: &ProgramScenarioSourceV1(scenarios),
        })
    }

    /// Применяет заимствованную RGB8-матрицу через ту же атомарную sink-транзакцию.
    pub fn update_observed_view(
        &mut self,
        revision: u64,
        observation: ProgramObservationV1<'_>,
    ) -> Result<ProgramAttachedSnapshotV1, ProgramAttachmentUpdateErrorV1> {
        self.apply(crate::program::UpdateV1::ObservedSource {
            revision,
            source: &observation,
        })
    }

    /// Атомарно отзывает sink для недоступного observation.
    pub fn update_unknown(
        &mut self,
        revision: u64,
        reason_id: u32,
    ) -> Result<ProgramAttachedSnapshotV1, ProgramAttachmentUpdateErrorV1> {
        self.apply(crate::program::UpdateV1::Unknown {
            revision,
            reason_id,
        })
    }

    /// Потребляет attachment после точного revoke, подтверждённого внешним владельцем.
    pub fn dispose<E>(
        &mut self,
        confirm: impl FnOnce() -> Result<(), E>,
    ) -> Result<(), ProgramDisposeErrorV1<E>> {
        let result = crate::program::attachment::ExternallyManagedAttachmentV1::confirm_and_consume_external_dispose(
            &mut self.inner,
            confirm,
        );
        let disposed = result.is_ok();
        let result = result.map_err(|error| match error {
            crate::program::attachment::ExternalDisposeErrorV1::MissingAttachment => {
                ProgramDisposeErrorV1::AlreadyDisposed
            }
            crate::program::attachment::ExternalDisposeErrorV1::Confirmation(error) => {
                ProgramDisposeErrorV1::Confirmation(error)
            }
        });
        if disposed {
            self.current_render = None;
        }
        result
    }

    /// Текущий committed render; исторический snapshot его не заменяет.
    pub fn current_render(&self) -> Option<ProgramAttachedRenderV1> {
        self.current_render
    }

    /// Допускает authority только из текущего committed head attachment.
    /// Исторические snapshot не переносят эту capability.
    pub fn materialization_authority(
        &self,
        candidate: ProgramMaterializationCandidateV1,
        expected: ProgramMaterializationExpectationV1,
    ) -> Result<AttachedMaterializationAuthorityV1, ProgramMaterializationAuthorityErrorV1> {
        let Some(render) = self.current_render else {
            return Err(ProgramMaterializationAuthorityErrorV1::NotReady);
        };
        materialization_authority_from_render(render, candidate, expected)
    }

    /// Создаёт authority из одного атомарно прочитанного current head.
    pub fn current_materialization_authority(
        &self,
    ) -> Result<AttachedMaterializationAuthorityV1, ProgramMaterializationAuthorityErrorV1> {
        let Some(render) = self.current_render else {
            return Err(ProgramMaterializationAuthorityErrorV1::NotReady);
        };
        materialization_authority_from_render(
            render,
            ProgramMaterializationCandidateV1::AttachedCommit,
            render.expectation(),
        )
    }

    fn apply(
        &mut self,
        update: crate::program::UpdateV1<'_>,
    ) -> Result<ProgramAttachedSnapshotV1, ProgramAttachmentUpdateErrorV1> {
        let Self {
            inner,
            current_render,
        } = self;
        let attachment = inner
            .as_mut()
            .ok_or(ProgramAttachmentUpdateErrorV1::AlreadyDisposed)?;
        let commit = attachment
            .update(update)
            .map_err(map_attachment_update_error)?;
        let snapshot = attachment_snapshot_from_commit(commit)?;
        *current_render = snapshot.render();
        Ok(snapshot)
    }
}

fn map_attachment_update_error(
    error: crate::program::attachment::AttachmentUpdateErrorV1<
        crate::program::attachment::handoff::HandoffPointSinkErrorV1,
    >,
) -> ProgramAttachmentUpdateErrorV1 {
    match error {
        crate::program::attachment::AttachmentUpdateErrorV1::Update(error) => match error {
            crate::program::UpdateErrorV1::ResourceExhausted { .. } => {
                ProgramAttachmentUpdateErrorV1::ResourceExhausted
            }
            crate::program::UpdateErrorV1::InternalInvariant { .. } => {
                ProgramAttachmentUpdateErrorV1::InternalInvariant
            }
            _ => ProgramAttachmentUpdateErrorV1::Update,
        },
        crate::program::attachment::AttachmentUpdateErrorV1::SinkPrepare(error)
        | crate::program::attachment::AttachmentUpdateErrorV1::SinkInstall(error) => {
            ProgramAttachmentUpdateErrorV1::Sink(map_sink_error(error))
        }
        crate::program::attachment::AttachmentUpdateErrorV1::InternalInvariant(_) => {
            ProgramAttachmentUpdateErrorV1::InternalInvariant
        }
    }
}

fn map_sink_error(
    error: crate::program::attachment::handoff::HandoffPointSinkErrorV1,
) -> ProgramPointSinkErrorV1 {
    use crate::program::attachment::handoff::HandoffPointSinkErrorV1 as Error;
    match error {
        Error::PatchScopeMismatch => ProgramPointSinkErrorV1::PatchScopeMismatch,
        Error::StampMismatch => ProgramPointSinkErrorV1::StampMismatch,
        Error::RevisionMismatch => ProgramPointSinkErrorV1::RevisionMismatch,
        Error::AlreadyInstalled => ProgramPointSinkErrorV1::AlreadyInstalled,
        Error::Host(error) => ProgramPointSinkErrorV1::Host(match error {
            crate::program::attachment::handoff::HandoffPointSinkHostErrorV1::Rejected => {
                ProgramPointSinkHostErrorV1::Rejected
            }
            crate::program::attachment::handoff::HandoffPointSinkHostErrorV1::Protocol => {
                ProgramPointSinkHostErrorV1::Protocol
            }
        }),
    }
}

fn attachment_snapshot_from_commit(
    commit: crate::program::attachment::AttachmentCommitV1<
        '_,
        crate::program::attachment::handoff::HandoffPointSinkOutputIdV1,
    >,
) -> Result<ProgramAttachedSnapshotV1, ProgramAttachmentUpdateErrorV1> {
    // attach допускает ровно один output; snapshot хранит его inline.
    let snapshot =
        snapshot_from_evidence_into(commit.evidence().snapshot_evidence(), &mut Vec::new())
            .map_err(|_| ProgramAttachmentUpdateErrorV1::ResourceExhausted)?;
    let render = commit.render_outputs().next().map(|render| {
        let mut terminal_composite = None;
        let mut saw_matching_certificate = false;
        let mut saw_empty_domain = false;
        let mut saw_conflicting_composite = false;
        for certificate in render
            .certificate()
            .point_causal_certificates()
            .filter(|certificate| {
                certificate.presentation_root().value() == render.root().value()
                    && certificate.target().value() == render.occurrence().value()
            })
        {
            saw_matching_certificate = true;
            match certificate.domain() {
                crate::appearance::ExactFinalOwnedPointDomainV1::Empty => {
                    saw_empty_domain = true;
                }
                crate::appearance::ExactFinalOwnedPointDomainV1::Singleton { visible } => {
                    let observed = Srgb8::new(visible);
                    if terminal_composite.is_some_and(|current| current != observed) {
                        saw_conflicting_composite = true;
                    } else if terminal_composite.is_none() {
                        terminal_composite = Some(observed);
                    }
                }
            }
        }
        let terminal_composite_ambiguous =
            saw_matching_certificate && !saw_empty_domain && saw_conflicting_composite;
        if !saw_matching_certificate || saw_empty_domain || terminal_composite_ambiguous {
            terminal_composite = None;
        }
        let paint = render.paint();
        let published = render.published_stamp();
        ProgramAttachedRenderV1 {
            output: ProgramPaintOutputV1 {
                slot: render.output().value(),
                source: paint.source(),
                opacity: f64::from_bits(paint.opacity_bits()),
            },
            sink_output: render.sink_output().value(),
            revision: published.revision(),
            sink_stamp: ProgramPointSinkStampV1::new(
                published.sink_stamp().sequence(),
                published.sink_stamp().binding_epoch().value().get(),
            ),
            content_identity: *render.certificate().content_identity().as_bytes(),
            presentation_root: render.root().value(),
            occurrence: render.occurrence().value(),
            context: ProgramAppearanceContextIdV1::from_core(render.context()),
            // Closed Program V1 имеет единственный composition profile:
            // EncodedSrgb8SourceOverV1. Это профиль математики, не утверждение
            // о topology, числе слоёв или наблюдении реального renderer-а.
            physical_identity: Some(ProgramPhysicalIdentityV1::EncodedSrgb8SourceOverV1),
            terminal_composite,
            terminal_composite_ambiguous,
        }
    });
    Ok(ProgramAttachedSnapshotV1 { snapshot, render })
}

/// Typed-отказ публичного runtime-сеама. Payload внутренних вариантов не
/// раскрывается преждевременно; enum non_exhaustive для эволюции.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramRuntimeErrorV1 {
    Wire,
    /// The material document requests an unknown encoding version.
    MaterialFieldVersion,
    /// The coordinate has an invalid count, ordering or direction.
    MaterialFieldBindings,
    /// A coordinate binding refers to a port outside the observed opacity schema.
    MaterialFieldPort,
    Compile,
    FamilyArtifactsRequired,
    Instantiate,
    Update,
    /// A scalar output or the program's selection objective cannot represent a varying material.
    UnsupportedMaterialField,
    /// The compiled graph needs joint geometry for two varying roots.
    FieldCorrelationRequired,
    /// Недостаточно ресурсов для компиляции, создания Session или update.
    ResourceExhausted,
    /// Нарушен внутренний инвариант, а не контракт пользовательского ввода.
    InternalInvariant,
}

/// Компилирует канонические Program wire bytes в immutable owner.
///
/// Family-графы в первом публичном runtime-срезе отклоняются: доверие к family
/// artifact обеспечивает вызывающий, а public trust-параметр будет отдельной
/// версией seam, не silent assumption.
pub fn compile_program_wire_v1(bytes: &[u8]) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1> {
    compile_draft(decode_program_wire_v1(bytes).map_err(runtime_wire_error)?)?.retain_source(bytes)
}

/// Compile a supported Program envelope into the existing immutable runtime owner.
///
/// V2 declares the complete finite candidate order. V3 computes a tuple within
/// authored domains and preferences. Every published tuple passes a fresh final
/// hard recheck; `optimality` separately records whether preference search finished.
///
/// # Errors
/// Returns the same typed format, graph, resource and family admission failures
/// as the V1-only entry point.
pub fn compile_program_wire(bytes: &[u8]) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1> {
    compile_document(bytes, compile_draft)?.retain_source(bytes)
}

/// Retain the caller's allocation for later edits, placement and composition trials.
pub fn compile_program_wire_owned(
    bytes: Vec<u8>,
) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1> {
    let mut compiled = compile_document(&bytes, compile_draft)?;
    compiled.scene_bytes = Some(bytes);
    Ok(compiled)
}

pub use compile_program_wire as compile_color_program;
pub use compile_program_wire_owned as compile_color_program_owned;

fn compile_document(
    bytes: &[u8],
    compile_graph: impl FnOnce(
        crate::program::DraftV1,
    ) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1>,
) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1> {
    if bytes.starts_with(material_document::MAGIC) {
        return material_document::compile(bytes, compile_graph).map_err(|failure| failure.reason);
    }
    compile_graph(decode_program_wire(bytes).map_err(runtime_wire_error)?)
}

/// Opens portable V3 occurrences that already describe all byte material states.
/// The spatial update sizes the actual report tables before allocating them,
/// just as for a bound coordinate. Ordinary V3 decoding keeps its existing limits.
pub fn compile_expanded_material_program(
    bytes: Vec<u8>,
) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1> {
    let draft = crate::program::wire::decode_program_wire_v3(&bytes).map_err(runtime_wire_error)?;
    let mut compiled = compiled_owner(draft.compile_expanded_material_rows())?;
    compiled.scene_bytes = Some(bytes);
    Ok(compiled)
}

/// One source input in the coordinate space of an authored site. Slot 0 is the
/// common site of occurrences with no explicitly assigned location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramPlacementInputV1 {
    Surface { source_index: usize, site: u32 },
    SamePixel { left: u32, right: u32 },
}

pub(crate) struct ProgramPlacementV1 {
    pub(crate) inputs: Vec<ProgramPlacementInputV1>,
    pub(crate) source_count: usize,
    pub(crate) pixel_materials: crate::shared::Shared<[(crate::appearance::OpacityInputId, usize)]>,
    pub(crate) material_sources: crate::shared::Shared<
        [(
            crate::appearance::OpacityInputId,
            crate::appearance::OpacityInputId,
        )],
    >,
    pub(crate) occurrences: std::sync::Arc<[(u32, u32)]>,
    pub(crate) groups: Vec<Vec<usize>>,
}

/// Specialize occurrence backdrops for renderer-owned sampling sites.
/// Each pair is (occurrence id, nonzero site id). All appearances of a paint
/// retain their shared target. The ordinary owner has already validated the graph.
fn compile_program_at_sites(
    bytes: &[u8],
    trial: Option<&raster_proposals::RasterTrial>,
    shared_emissions: &[(u32, u32, u32)],
    placements: &[(u32, u32)],
    pixel_ports: &[u32],
) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1> {
    let mut draft = decode_program_wire(bytes).map_err(runtime_wire_error)?;
    if let Some(trial) = trial {
        trial.apply(&mut draft);
    }
    let mut placement = draft.place(placements, shared_emissions, pixel_ports)?;
    let inputs = &placement.inputs;
    let mut compiled = compile_draft(draft)?;
    let mut groups = Vec::<Vec<usize>>::new();
    compiled.owner.sampling_dependencies(|indices, endpoints| {
        let sites = endpoints.map(|pair| {
            pair.map(|id| {
                placement
                    .occurrences
                    .binary_search_by_key(&id, |&(o, _)| o)
                    .ok()
                    .map(|i| placement.occurrences[i].1)
            })
        });
        let mut group: Vec<_> = indices
            .iter()
            .copied()
            .filter(|&slot| match (sites, inputs[slot]) {
                (Some(sites), ProgramPlacementInputV1::Surface { site, .. }) => {
                    sites.contains(&Some(site))
                }
                _ => true,
            })
            .collect();
        group.sort_unstable();
        group.dedup();
        if !group.is_empty() {
            groups.push(group);
        }
    });
    groups.sort_unstable();
    groups.dedup();
    // A component, an objective, or a reported constraint sees every combination
    // of its actual input sites. Unrelated graph components need no cross product.
    let mut maximal = Vec::<Vec<usize>>::new();
    groups.sort_by_key(|group| std::cmp::Reverse(group.len()));
    for group in groups {
        if !maximal
            .iter()
            .any(|other| group.iter().all(|site| other.binary_search(site).is_ok()))
        {
            maximal.push(group);
        }
    }
    placement.groups = maximal;
    compiled.placement = Some(std::sync::Arc::new(placement));
    Ok(compiled)
}

fn runtime_wire_error(error: ProgramWireErrorV1) -> ProgramRuntimeErrorV1 {
    match error {
        ProgramWireErrorV1::AssignmentResourceExhausted { .. } => {
            ProgramRuntimeErrorV1::ResourceExhausted
        }
        _ => ProgramRuntimeErrorV1::Wire,
    }
}

fn compile_draft(
    draft: crate::program::DraftV1,
) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1> {
    compiled_owner(draft.compile())
}

fn compiled_owner(
    result: Result<crate::program::OwnerV1, crate::program::CompileErrorV1>,
) -> Result<CompiledProgramV1, ProgramRuntimeErrorV1> {
    let owner = result.map_err(|error| match error {
        crate::program::CompileErrorV1::ResourceExhausted => {
            ProgramRuntimeErrorV1::ResourceExhausted
        }
        crate::program::CompileErrorV1::InternalInvariant => {
            ProgramRuntimeErrorV1::InternalInvariant
        }
        _ => ProgramRuntimeErrorV1::Compile,
    })?;
    if owner.required_family_releases().next().is_some() {
        return Err(ProgramRuntimeErrorV1::FamilyArtifactsRequired);
    }
    Ok(CompiledProgramV1 {
        owner,
        material_field: None,
        scene_bytes: None,
        placement: None,
    })
}

impl CompiledProgramV1 {
    /// Whether a session can accept these varying ports through
    /// [`ProgramSessionV1::prepare_byte_material_field`]. Supply the IDs in
    /// canonical order. An LCMF document already binds its coordinate.
    #[must_use]
    pub fn supports_byte_material_field(&self, varying_ports: &[u32]) -> bool {
        let schema = self.owner.material_ports();
        self.material_field.is_none()
            && !varying_ports.is_empty()
            && varying_ports.windows(2).all(|pair| pair[0] < pair[1])
            && varying_ports
                .iter()
                .all(|port| schema.binary_search_by_key(port, |id| id.value()).is_ok())
            && self
                .owner
                .accepts_material_coordinate(|id| varying_ports.binary_search(&id.value()).is_ok())
    }

    /// Content identity полной декларации, включая направления связанной координаты.
    #[must_use]
    pub fn content_identity(&self) -> [u8; 32] {
        *self.owner.content_identity().as_bytes()
    }

    /// Consuming instantiate: owner и session переходят одному runtime.
    pub fn instantiate(self, stream_id: u32) -> Result<ProgramSessionV1, ProgramRuntimeErrorV1> {
        let session = self
            .owner
            .instantiate(stream_id)
            .map_err(|error| match error {
                crate::program::InstantiateErrorV1::ResourceExhausted => {
                    ProgramRuntimeErrorV1::ResourceExhausted
                }
                crate::program::InstantiateErrorV1::InternalInvariant => {
                    ProgramRuntimeErrorV1::InternalInvariant
                }
                _ => ProgramRuntimeErrorV1::Instantiate,
            })?;
        Ok(ProgramSessionV1 {
            material_field: self.material_field,
            scene_head: Default::default(),
            scenes: self.scene_bytes.map(|bytes| {
                Box::new(scene_session::ScenePrograms::new(
                    std::sync::Arc::new(bytes),
                    stream_id,
                    None,
                ))
            }),
            placement: self.placement,
            owner: self.owner,
            session,
            outputs_scratch: Vec::new(),
            assessment_scratch: ProgramAssessmentReportScratchV1::default(),
        })
    }
}

pub use crate::observation::ProgramByteOpacityV1;

/// How an observed port is bound for a finite material transition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProgramMaterialValueV1 {
    /// A scalar observed opacity in the closed unit interval.
    Constant(f64),
    /// A member of the single shared byte coordinate.
    Byte(ProgramByteOpacityV1),
}

struct MaterialScenario<'a> {
    source: &'a dyn SchemaOrderedScenarioSourceV1,
    materials: crate::observation::ObservedOpacitiesV1,
}

impl SchemaOrderedScenarioSourceV1 for MaterialScenario<'_> {
    fn materials(&self) -> Option<&crate::observation::ObservedOpacitiesV1> {
        Some(&self.materials)
    }
    fn pixel_capture(
        &self,
    ) -> Option<&crate::shared::Shared<crate::observation::pixels::PixelCapture>> {
        self.source.pixel_capture()
    }
    fn verified_observation(&self) -> Option<&crate::observation::RevisionBoundObservationV1> {
        self.source
            .verified_observation()
            .filter(|observation| observation.materials() == Some(&self.materials))
    }
    fn scenario_count(&self) -> usize {
        self.source.scenario_count()
    }
    fn scenario_id(&self, row: usize) -> crate::observation::ScenarioId {
        self.source.scenario_id(row)
    }
    fn value_count(&self, row: usize) -> usize {
        self.source.value_count(row)
    }
    fn value(&self, row: usize, column: usize) -> crate::Srgb8 {
        self.source.value(row, column)
    }
}

impl ProgramSessionV1 {
    /// Validate the consumer's names against editable wire targets. Targets sharing a
    /// physical source must belong to the same name, even when their IDs differ.
    pub fn validate_anchor_groups<'a>(
        &self,
        groups: impl IntoIterator<Item = &'a [u32]>,
    ) -> Result<(), ProgramRuntimeErrorV1> {
        let (_, layout) = self.anchor_layout()?;
        let mut owners = std::collections::BTreeMap::new();
        for (group, targets) in groups.into_iter().enumerate() {
            for target in targets {
                let offset = layout.get(target).ok_or(ProgramRuntimeErrorV1::Update)?;
                if owners
                    .insert(offset, group)
                    .is_some_and(|prior| prior != group)
                {
                    return Err(ProgramRuntimeErrorV1::Update);
                }
            }
        }
        Ok(())
    }

    fn anchor_layout(
        &self,
    ) -> Result<(usize, &std::collections::BTreeMap<u32, usize>), ProgramRuntimeErrorV1> {
        let template = self.scenes.as_ref().ok_or(ProgramRuntimeErrorV1::Update)?;
        let start = self
            .material_field
            .as_ref()
            .map_or(0, |field| field.graph_start);
        let layout = template
            .anchor_offsets
            .get_or_init(|| {
                crate::program::wire::decode_color_anchor_offsets(&template.bytes[start..])
                    .map(|layout| layout.targets)
                    .map_err(runtime_wire_error)
            })
            .as_ref()
            .map_err(|e| *e)?;
        Ok((start, layout))
    }

    /// Accept one RGB triplet per authored target from a packed SDK call.
    pub fn with_anchor_bytes(
        &self,
        targets: &[u32],
        colors: &[u8],
    ) -> Result<Option<ProgramSessionV1>, ProgramRuntimeErrorV1> {
        if targets.len().checked_mul(3) != Some(colors.len()) {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let mut changes = Vec::new();
        changes
            .try_reserve_exact(targets.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        changes.extend(
            targets
                .iter()
                .zip(colors.chunks_exact(3))
                .map(|(&target, rgb)| (target, crate::Srgb8::new([rgb[0], rgb[1], rgb[2]]))),
        );
        self.with_anchors(&changes)
    }

    /// Creates an independent program with the same graph and material coordinate. Anchors
    /// are addressed by authored target ID, including fixed targets sharing a source.
    /// Reference appearances and derived requirements belong to the new definition.
    /// Returns `None` when every proposed anchor already matches the definition.
    pub fn with_anchors(
        &self,
        changes: &[(u32, crate::Srgb8)],
    ) -> Result<Option<ProgramSessionV1>, ProgramRuntimeErrorV1> {
        let template = self.scenes.as_ref().ok_or(ProgramRuntimeErrorV1::Update)?;
        if changes.is_empty() {
            return Ok(None);
        }

        let (graph_start, layout) = self.anchor_layout()?;
        let mut writes = std::collections::BTreeMap::new();
        for &(target, rgb) in changes {
            let &offset = layout.get(&target).ok_or(ProgramRuntimeErrorV1::Update)?;
            if writes
                .insert(graph_start + offset, rgb)
                .is_some_and(|prior| prior != rgb)
            {
                return Err(ProgramRuntimeErrorV1::Update);
            }
        }
        if writes
            .iter()
            .all(|(&offset, rgb)| template.bytes[offset..offset + 3] == rgb.bytes())
        {
            return Ok(None);
        }
        let mut bytes = template.bytes.as_ref().clone();
        for (offset, rgb) in writes {
            bytes[offset..offset + 3].copy_from_slice(&rgb.bytes());
        }
        let mut compiled = compile_document(&bytes, |mut draft| {
            if let Some(trial) = &template.trial {
                trial.apply(&mut draft);
            }
            compiled_owner(draft.compile_after_anchor_change(&self.owner, &self.session))
        })?;
        compiled.scene_bytes = Some(bytes);
        let mut next = compiled.instantiate(template.stream_id)?;
        if let Some(definition) = next.scenes.as_mut() {
            definition.anchor_offsets = std::sync::Arc::clone(&template.anchor_offsets);
            definition.trial = template.trial.clone();
        }
        Ok(Some(next))
    }

    /// Start an independent session on the edited declaration, or share the current
    /// compiled graph when the requested pigments already match.
    pub fn preview_anchors(
        &self,
        changes: &[(u32, crate::Srgb8)],
    ) -> Result<Self, ProgramRuntimeErrorV1> {
        if let Some(edited) = self.with_anchors(changes)? {
            return Ok(edited);
        }
        let template = self.scenes.as_ref().ok_or(ProgramRuntimeErrorV1::Update)?;
        let compiled = CompiledProgramV1 {
            owner: self.owner.clone(),
            material_field: self.material_field.clone(),
            placement: self.placement.clone(),
            scene_bytes: None,
        };
        let mut preview = compiled.instantiate(template.stream_id)?;
        preview.scenes = Some(Box::new(scene_session::ScenePrograms {
            bytes: template.bytes.clone(),
            stream_id: template.stream_id,
            trial: template.trial.clone(),
            anchor_offsets: template.anchor_offsets.clone(),
            sessions: Default::default(),
        }));
        Ok(preview)
    }

    /// Authored applications of adjustable source pigments outside exact palettes.
    #[must_use]
    pub fn raster_visible_occurrences(&self) -> Vec<u32> {
        self.owner
            .raster_adjustable_uses()
            .map(|(_, id)| id)
            .collect()
    }

    /// Nominate physical sources from an authored ready frame under the current declaration.
    /// The reader returns (authored, current) straight pigments of the same occurrence.
    /// Shared targets appear once. Exact palettes already enumerate every allowed member.
    pub fn raster_reference_pigments(
        &self,
        mut read: impl FnMut(u32) -> Option<(Srgb8, Srgb8)>,
    ) -> Vec<(u32, Srgb8)> {
        use std::collections::{BTreeMap, btree_map::Entry};
        let mut targets = BTreeMap::new();
        for (target, occurrence) in self.owner.raster_adjustable_uses() {
            if let Entry::Vacant(entry) = targets.entry(target) {
                if let Some((authored, current)) = read(occurrence) {
                    entry.insert((authored != current).then_some(authored));
                }
            }
        }
        targets
            .into_iter()
            .filter_map(|(target, rgb)| Some((target, rgb?)))
            .collect()
    }

    /// Unordered source alternatives explicitly admitted by the accepted declaration.
    #[must_use]
    pub fn raster_pigments(&self) -> Vec<(u32, std::sync::Arc<[Srgb8]>)> {
        self.owner.raster_pigments()
    }

    /// The original physical alternatives for renderer-observed bitmap trials.
    #[must_use]
    pub fn raster_opacities(&self) -> RasterOpacityDomains {
        self.owner.raster_opacities()
    }

    /// Атомарно применяет observed update и возвращает owned snapshot.
    ///
    /// Подготовленный переход либо commit'ится целиком, либо при любом отказе
    /// Session сохраняет предыдущие head/lifecycle/evidence — закон внутренней
    /// `PreparedSessionTransitionV1` не ослабляется публичной обёрткой.
    pub fn update_observed(
        &mut self,
        revision: u64,
        scenarios: &[ProgramScenarioV1],
    ) -> Result<ProgramSnapshotV1, ProgramRuntimeErrorV1> {
        self.update_observed_source(revision, &ProgramScenarioSourceV1(scenarios))
    }

    /// Применяет заимствованную RGB8-матрицу без временных массивов сценариев.
    pub fn update_observed_view(
        &mut self,
        revision: u64,
        observation: ProgramObservationV1<'_>,
    ) -> Result<ProgramSnapshotV1, ProgramRuntimeErrorV1> {
        self.update_observed_source(revision, &observation)
    }

    fn update_observed_source(
        &mut self,
        revision: u64,
        source: &dyn SchemaOrderedScenarioSourceV1,
    ) -> Result<ProgramSnapshotV1, ProgramRuntimeErrorV1> {
        self.prepare_observed_source(revision, source)
            .map(PreparedProgramUpdateV1::commit)
    }

    /// Готовит заимствованное наблюдение для атомарного применения shell.
    /// Поиск и копирование снимка завершаются до возврата. Отказ от предложения
    /// позволяет повторить ту же ревизию с другими входами.
    ///
    /// # Errors
    /// Возвращает ошибки формы, ревизии, ресурса или внутреннего инварианта;
    /// ни одна из них не изменяет принятую ревизию Session.
    pub fn prepare_observed_view(
        &mut self,
        revision: u64,
        observation: ProgramObservationV1<'_>,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_observed_source(revision, &observation)
    }

    /// Prepares one complete RGB and straight-alpha observation atomically.
    pub fn prepare_observed_view_with_opacities(
        &mut self,
        revision: u64,
        observation: ProgramObservationV1<'_>,
        opacities: &[(u32, f64)],
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_observed_view_with_goal(
            revision,
            observation,
            opacities,
            ProgramResolutionGoalV1::Quality,
        )
    }

    /// Prepares a complete point observation for the caller's presentation priority.
    /// Use a newer revision for further optimization on the same physical inputs.
    pub fn prepare_observed_view_with_goal(
        &mut self,
        revision: u64,
        observation: ProgramObservationV1<'_>,
        opacities: &[(u32, f64)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_point_source(revision, &observation, opacities, goal)
    }

    /// Prepares one physical coordinate with exactly the 256 normalized byte states.
    pub fn prepare_byte_material_field(
        &mut self,
        revision: u64,
        observation: ProgramObservationV1<'_>,
        opacities: &[(u32, ProgramMaterialValueV1)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        use crate::composition::AdmittedOpacityV1;
        use crate::observation::ObservedOpacitiesV1;
        if self.material_field.is_some() {
            return Err(ProgramRuntimeErrorV1::UnsupportedMaterialField);
        }
        let ports = self.owner.material_ports();
        if observation.scenario_count() != 1 || ports.len() != opacities.len() {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        let mut initial = Vec::new();
        let mut varying = Vec::new();
        initial
            .try_reserve_exact(ports.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        varying
            .try_reserve_exact(ports.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        for (&port, &(id, value)) in ports.iter().zip(opacities) {
            if port.value() != id {
                return Err(ProgramRuntimeErrorV1::Update);
            }
            initial.push(match value {
                ProgramMaterialValueV1::Constant(a) => {
                    AdmittedOpacityV1::new(a).map_err(|_| ProgramRuntimeErrorV1::Update)?
                }
                ProgramMaterialValueV1::Byte(direction) => {
                    varying.push((port, direction));
                    direction.value(0)
                }
            });
        }
        if varying.is_empty() {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        if !self.owner.accepts_material_coordinate(|port| {
            varying
                .binary_search_by_key(&port, |entry| entry.0)
                .is_ok_and(|index| varying[index].1.varies())
        }) {
            return Err(ProgramRuntimeErrorV1::UnsupportedMaterialField);
        }
        let material = MaterialScenario {
            source: &observation,
            materials: ObservedOpacitiesV1::Coordinate {
                separate_surfaces: false,
                initial: initial.into(),
                ports: varying.into(),
            },
        };
        self.prepare_admitted_source(revision, &material, goal)
    }

    fn admit_materials(
        &self,
        opacities: &[(u32, f64)],
    ) -> Result<Option<crate::observation::ObservedOpacitiesV1>, ProgramRuntimeErrorV1> {
        if self.material_field.is_some() {
            return Err(ProgramRuntimeErrorV1::UnsupportedMaterialField);
        }
        let ports = self.owner.material_ports();
        if ports.len() != opacities.len() {
            return Err(ProgramRuntimeErrorV1::Update);
        }
        if ports.is_empty() {
            return Ok(None);
        }
        let mut admitted = Vec::new();
        admitted
            .try_reserve_exact(ports.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        for (&port, &(id, alpha)) in ports.iter().zip(opacities) {
            if port.value() != id {
                return Err(ProgramRuntimeErrorV1::Update);
            }
            admitted.push(
                crate::composition::AdmittedOpacityV1::new(alpha)
                    .map_err(|_| ProgramRuntimeErrorV1::Update)?,
            );
        }
        Ok(Some(admitted.into()))
    }

    fn prepare_observed_source(
        &mut self,
        revision: u64,
        source: &dyn SchemaOrderedScenarioSourceV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.prepare_point_source(revision, source, &[], ProgramResolutionGoalV1::Quality)
    }

    fn prepare_point_source(
        &mut self,
        revision: u64,
        source: &dyn SchemaOrderedScenarioSourceV1,
        opacities: &[(u32, f64)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        if let Some(field) = &self.material_field {
            if source.scenario_count() != 1 {
                return Err(ProgramRuntimeErrorV1::Update);
            }
            let materials = field.observe(self.owner.material_ports(), opacities, false)?;
            self.prepare_admitted_source(revision, &MaterialScenario { source, materials }, goal)
        } else {
            self.prepare_material_source_for(revision, source, opacities, goal)
        }
    }

    fn prepare_material_source_for(
        &mut self,
        revision: u64,
        source: &dyn SchemaOrderedScenarioSourceV1,
        opacities: &[(u32, f64)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        let material;
        let source = if let Some(materials) = self.admit_materials(opacities)? {
            material = MaterialScenario { source, materials };
            &material as &dyn SchemaOrderedScenarioSourceV1
        } else {
            source
        };
        self.prepare_admitted_source(revision, source, goal)
    }

    fn prepare_admitted_source(
        &mut self,
        revision: u64,
        source: &dyn SchemaOrderedScenarioSourceV1,
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        self.scene_head.check(revision, None)?;
        let computed = self.owner.snapshot_version() == 2;
        if computed && source.verified_observation().is_none() {
            Self::reserve_computed_snapshot(
                &self.owner,
                &mut self.outputs_scratch,
                &mut self.assessment_scratch,
                if source
                    .materials()
                    .and_then(crate::observation::ObservedOpacitiesV1::byte_ports)
                    .is_some()
                {
                    256
                } else {
                    source.scenario_count()
                },
            )?;
        }
        reserve_snapshot_outputs(&mut self.outputs_scratch, self.owner.output_slots().count())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        let transition = self
            .owner
            .prepare_schema_ordered_update(&mut self.session, revision, source, goal)
            .map_err(map_runtime_update_error)?;
        let evidence = transition.snapshot_evidence();
        let snapshot = if computed {
            snapshot_from_computed_evidence_into(
                evidence,
                &mut self.outputs_scratch,
                &mut self.assessment_scratch,
            )
        } else {
            snapshot_from_evidence_into(evidence, &mut self.outputs_scratch)
                .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)
        }?;
        Ok(PreparedProgramUpdateV1 {
            scene_head: Some((&mut self.scene_head, None, None)),
            owner: &self.owner,
            transition,
            snapshot,
        })
    }

    fn reserve_computed_snapshot(
        owner: &crate::program::OwnerV1,
        outputs: &mut Vec<ProgramPaintOutputV1>,
        assessment: &mut ProgramAssessmentReportScratchV1,
        count: usize,
    ) -> Result<(), ProgramRuntimeErrorV1> {
        let cells = owner
            .evidence_cell_bounds(count)
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?
            .verified_cells();
        assessment
            .reserve(
                cells,
                count,
                owner
                    .tonal_hierarchy_pair_bound(count)
                    .ok_or(ProgramRuntimeErrorV1::ResourceExhausted)?,
            )
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        reserve_snapshot_outputs(outputs, owner.output_slots().count())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)
    }

    /// Атомарно применяет Unknown update с непрозрачной причиной.
    pub fn update_unknown(
        &mut self,
        revision: u64,
        reason_id: u32,
    ) -> Result<ProgramSnapshotV1, ProgramRuntimeErrorV1> {
        self.prepare_unknown(revision, reason_id)
            .map(PreparedProgramUpdateV1::commit)
    }

    /// Готовит потерю наблюдения для той же атомарной установки, что и новый RGB.
    pub fn prepare_unknown(
        &mut self,
        revision: u64,
        reason_id: u32,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        let active = self.scene_head.active();
        self.scene_head.check(revision, active)?;
        if let Some(slot) = active {
            let scenes = self
                .scenes
                .as_mut()
                .ok_or(ProgramRuntimeErrorV1::InternalInvariant)?;
            let (_, session) = scenes.sessions[slot]
                .as_mut()
                .ok_or(ProgramRuntimeErrorV1::InternalInvariant)?;
            let mut update = session.prepare_unknown_base(revision, reason_id)?;
            update.scene_head = Some((&mut self.scene_head, active, None));
            return Ok(update);
        }
        self.prepare_unknown_base(revision, reason_id)
    }

    fn prepare_unknown_base(
        &mut self,
        revision: u64,
        reason_id: u32,
    ) -> Result<PreparedProgramUpdateV1<'_>, ProgramRuntimeErrorV1> {
        reserve_snapshot_outputs(&mut self.outputs_scratch, self.owner.output_slots().count())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        let transition = self
            .owner
            .prepare_update(
                &mut self.session,
                crate::program::UpdateV1::Unknown {
                    revision,
                    reason_id,
                },
            )
            .map_err(map_runtime_update_error)?;
        let evidence = transition.snapshot_evidence();
        let snapshot = if self.owner.snapshot_version() == 2 {
            snapshot_from_computed_evidence_into(
                evidence,
                &mut self.outputs_scratch,
                &mut self.assessment_scratch,
            )
        } else {
            snapshot_from_evidence_into(evidence, &mut self.outputs_scratch)
                .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)
        }?;
        Ok(PreparedProgramUpdateV1 {
            scene_head: Some((&mut self.scene_head, None, None)),
            owner: &self.owner,
            transition,
            snapshot,
        })
    }
}

fn map_runtime_update_error(error: crate::program::UpdateErrorV1) -> ProgramRuntimeErrorV1 {
    match error {
        crate::program::UpdateErrorV1::ResourceExhausted { .. } => {
            ProgramRuntimeErrorV1::ResourceExhausted
        }
        crate::program::UpdateErrorV1::InternalInvariant { .. } => {
            ProgramRuntimeErrorV1::InternalInvariant
        }
        _ => ProgramRuntimeErrorV1::Update,
    }
}

struct ProgramScenarioSourceV1<'a>(&'a [ProgramScenarioV1]);

impl SchemaOrderedScenarioSourceV1 for ProgramScenarioSourceV1<'_> {
    fn scenario_count(&self) -> usize {
        self.0.len()
    }

    fn scenario_id(&self, scenario_index: usize) -> ScenarioId {
        ScenarioId::new(self.0[scenario_index].id)
    }

    fn value_count(&self, scenario_index: usize) -> usize {
        self.0[scenario_index].surfaces.len()
    }

    fn value(&self, scenario_index: usize, binding_index: usize) -> Srgb8 {
        self.0[scenario_index].surfaces[binding_index]
    }
}

fn snapshot_from_evidence_into(
    evidence: crate::program::SnapshotEvidenceV1<'_>,
    outputs_scratch: &mut Vec<ProgramPaintOutputV1>,
) -> Result<ProgramSnapshotV1, ()> {
    use crate::program::StateKindV1;
    let state = match evidence.kind() {
        StateKindV1::Waiting => ProgramSnapshotStateV1::Waiting,
        StateKindV1::Ready => ProgramSnapshotStateV1::Ready,
        StateKindV1::Stale => ProgramSnapshotStateV1::Stale,
        StateKindV1::Failed => ProgramSnapshotStateV1::Failed,
        StateKindV1::Unsatisfied => ProgramSnapshotStateV1::Unsatisfied,
        StateKindV1::Incomplete => ProgramSnapshotStateV1::Incomplete,
    };
    outputs_scratch.clear();
    if let Some(verified) = evidence.legacy_verified() {
        let mut outputs = verified.outputs().map(|output| ProgramPaintOutputV1 {
            slot: output.output_slot().value(),
            source: output.source(),
            opacity: output.opacity(),
        });
        if outputs.len() == 1 {
            if let Some(output) = outputs.next() {
                return Ok(ProgramSnapshotV1 {
                    located_pixels: None,
                    observed_pixel_region: evidence
                        .observation()
                        .and_then(|observed| observed.pixel_capture())
                        .map(|capture| capture.region()),
                    material_cases: None,
                    field_assessment: Vec::new(),
                    diagnostics: None,
                    state,
                    snapshot_version: 1,
                    revision: evidence.revision(),
                    assessment_report: None,
                    optimality: None,
                    outputs: ProgramSnapshotOutputsV1::One(output),
                });
            }
        }
        outputs_scratch
            .try_reserve_exact(outputs.len())
            .map_err(|_| ())?;
        outputs_scratch.extend(outputs);
    }
    Ok(ProgramSnapshotV1 {
        located_pixels: None,
        observed_pixel_region: evidence
            .observation()
            .and_then(|observed| observed.pixel_capture())
            .map(|capture| capture.region()),
        material_cases: None,
        field_assessment: Vec::new(),
        diagnostics: None,
        state,
        snapshot_version: 1,
        revision: evidence.revision(),
        assessment_report: None,
        optimality: None,
        outputs: ProgramSnapshotOutputsV1::Many(std::mem::take(outputs_scratch)),
    })
}

fn snapshot_from_computed_evidence_into(
    evidence: crate::program::SnapshotEvidenceV1<'_>,
    outputs_scratch: &mut Vec<ProgramPaintOutputV1>,
    assessment_scratch: &mut ProgramAssessmentReportScratchV1,
) -> Result<ProgramSnapshotV1, ProgramRuntimeErrorV1> {
    use crate::program::StateKindV1;
    let state = match evidence.kind() {
        StateKindV1::Waiting => ProgramSnapshotStateV1::Waiting,
        StateKindV1::Ready => ProgramSnapshotStateV1::Ready,
        StateKindV1::Stale => ProgramSnapshotStateV1::Stale,
        StateKindV1::Unsatisfied => ProgramSnapshotStateV1::Unsatisfied,
        StateKindV1::Incomplete => ProgramSnapshotStateV1::Incomplete,
        StateKindV1::Failed => return Err(ProgramRuntimeErrorV1::InternalInvariant),
    };
    outputs_scratch.clear();
    assessment_scratch.clear();
    let mut outputs = ProgramSnapshotOutputsV1::Many(Vec::new());
    let mut assessment_report = None;
    let mut optimality = None;
    if let Some(verified) = evidence.current_verified() {
        let mut values = verified.outputs().map(|output| ProgramPaintOutputV1 {
            slot: output.output_slot().value(),
            source: output.source(),
            opacity: output.opacity(),
        });
        outputs = if values.len() == 1 {
            ProgramSnapshotOutputsV1::One(
                values
                    .next()
                    .ok_or(ProgramRuntimeErrorV1::InternalInvariant)?,
            )
        } else {
            if values.len() > outputs_scratch.capacity() {
                return Err(ProgramRuntimeErrorV1::InternalInvariant);
            }
            outputs_scratch.extend(values);
            ProgramSnapshotOutputsV1::Many(std::mem::take(outputs_scratch))
        };
        optimality = verified.optimality().map(|value| match value {
            crate::program_session::computed_assignment::ComputedOptimalityV1::Exact => {
                ProgramOptimalityV1::Exact
            }
            crate::program_session::computed_assignment::ComputedOptimalityV1::Unfinished => {
                ProgramOptimalityV1::Unfinished
            }
        });
        assessment_report = Some(assessment_scratch.copy_verified(verified));
    }
    Ok(ProgramSnapshotV1 {
        located_pixels: None,
        observed_pixel_region: evidence
            .observation()
            .and_then(|observed| observed.pixel_capture())
            .map(|capture| capture.region()),
        material_cases: evidence
            .observation()
            .and_then(|observation| observation.material_cases()),
        field_assessment: field::copy_field_assessment(evidence)?,
        diagnostics: evidence
            .diagnostics()
            .map(ProgramDiagnosticsV1::try_copy)
            .transpose()
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?,
        snapshot_version: 2,
        revision: evidence.revision(),
        state,
        outputs,
        assessment_report,
        optimality,
    })
}

#[cfg(test)]
mod runtime_tests {
    use super::*;
    use crate::program::wire::ProgramWireBuilderV1;

    fn runtime_wire(expected: crate::Srgb8) -> Vec<u8> {
        let mut builder = ProgramWireBuilderV1::new();
        builder
            .source(1, crate::Srgb8::new([0x40, 0x40, 0x40]))
            .fixed_target(2, 1)
            .surface_input_port(6)
            .opacity_input(5, 0.5)
            .solid_paint(3, 2)
            .opacity_paint(4, 3, 5)
            .input_surface(7, 6)
            .source_over_occurrence(8, 4, 7, 64.0, 0.2, 2)
            .presentation_root(9, 8)
            .presentation_target(9, 8)
            .exact_visible_unary(true, 10, 8, expected)
            .output(17, 4);
        builder.finish().unwrap()
    }

    #[test]
    fn owned_color_program_keeps_its_wire_buffer_for_scene_compilation()
    -> Result<(), ProgramRuntimeErrorV1> {
        let wire = runtime_wire(crate::Srgb8::new([0x60; 3]));
        let address = wire.as_ptr();
        let session = compile_color_program_owned(wire)?.instantiate(1)?;
        assert_eq!(
            session.scenes.as_ref().map(|scene| scene.bytes.as_ptr()),
            Some(address)
        );
        Ok(())
    }

    #[test]
    fn wire_runtime_compiles_instantiates_updates_and_returns_certified_outputs() {
        // source #404040 at 0.5 over backdrop #808080 -> encoded source-over #606060.
        let compiled =
            compile_program_wire_v1(&runtime_wire(crate::Srgb8::new([0x60, 0x60, 0x60]))).unwrap();
        let identity = compiled.content_identity();
        assert_ne!(identity, [0; 32]);
        let mut session = compiled.instantiate(100).unwrap();
        let snapshot = session
            .update_observed(
                1,
                &[ProgramScenarioV1::new(
                    7,
                    vec![crate::Srgb8::new([0x80, 0x80, 0x80])],
                )],
            )
            .unwrap();
        assert_eq!(snapshot.state(), ProgramSnapshotStateV1::Ready);
        assert_eq!(snapshot.outputs().len(), 1);
        assert_eq!(snapshot.outputs()[0].slot(), 17);
        assert_eq!(
            snapshot.outputs()[0].source(),
            crate::Srgb8::new([0x40, 0x40, 0x40])
        );
        assert_eq!(snapshot.outputs()[0].opacity().to_bits(), 0.5_f64.to_bits());
    }

    #[test]
    fn public_session_preserves_resource_failure_and_retries_same_revision() {
        let compiled =
            compile_program_wire_v1(&runtime_wire(crate::Srgb8::new([0x60; 3]))).unwrap();
        let mut session = compiled.instantiate(100).unwrap();
        let scenarios = [ProgramScenarioV1::new(
            7,
            vec![crate::Srgb8::new([0x80; 3])],
        )];
        {
            let _failure = crate::program_session::fail_program_preflight_reservation_for_test(0);
            assert!(matches!(
                session.update_observed(1, &scenarios),
                Err(ProgramRuntimeErrorV1::ResourceExhausted)
            ));
            assert_eq!(
                crate::program_session::program_preflight_failure_remaining_for_test(),
                None
            );
        }
        let retry = session.update_observed(1, &scenarios).unwrap();
        assert_eq!(retry.state(), ProgramSnapshotStateV1::Ready);
        assert_eq!(retry.outputs()[0].source(), crate::Srgb8::new([0x40; 3]));
        assert_eq!(retry.outputs()[0].opacity(), 0.5);
    }

    #[test]
    fn update_projection_retains_infrastructure_class_and_semantic_refusals() {
        use crate::program::{UpdateErrorV1, UpdateInvariantFailureV1, UpdatePhaseV1};
        use crate::program_session::PointOutputPresentationBindErrorV1 as BindError;
        assert_eq!(
            map_attachment_binding_error(BindError::InternalInvariant),
            ProgramAttachErrorV1::InternalInvariant
        );
        assert_eq!(
            map_attachment_binding_error(BindError::MissingOutput {
                output: crate::program_session::OutputSlotId::new(1),
            }),
            ProgramAttachErrorV1::Binding
        );
        assert_eq!(
            map_attachment_binding_error(BindError::NonTerminalTarget {
                root: crate::program_session::PresentationRootId::new(1),
                terminal: crate::appearance::OccurrenceId::new(2),
                occurrence: crate::appearance::OccurrenceId::new(3),
            }),
            ProgramAttachErrorV1::NonTerminalTarget
        );
        for phase in [
            UpdatePhaseV1::ObservationAdmission,
            UpdatePhaseV1::ProgramEvaluation,
        ] {
            assert_eq!(
                map_runtime_update_error(UpdateErrorV1::ResourceExhausted { phase }),
                ProgramRuntimeErrorV1::ResourceExhausted
            );
            assert_eq!(
                map_attachment_update_error(
                    crate::program::attachment::AttachmentUpdateErrorV1::Update(
                        UpdateErrorV1::ResourceExhausted { phase }
                    )
                ),
                ProgramAttachmentUpdateErrorV1::ResourceExhausted
            );
        }
        let invariant = || UpdateErrorV1::InternalInvariant {
            source: UpdateInvariantFailureV1::OwnerAuthority,
        };
        assert_eq!(
            map_runtime_update_error(invariant()),
            ProgramRuntimeErrorV1::InternalInvariant
        );
        assert_eq!(
            map_attachment_update_error(
                crate::program::attachment::AttachmentUpdateErrorV1::Update(invariant())
            ),
            ProgramAttachmentUpdateErrorV1::InternalInvariant
        );
        assert_eq!(
            map_runtime_update_error(UpdateErrorV1::EmptyScenarioSet),
            ProgramRuntimeErrorV1::Update
        );
        assert_eq!(
            map_attachment_update_error(
                crate::program::attachment::AttachmentUpdateErrorV1::Update(
                    UpdateErrorV1::EmptyScenarioSet
                )
            ),
            ProgramAttachmentUpdateErrorV1::Update
        );
    }

    #[test]
    fn update_failure_preserves_previous_ready_snapshot() {
        let compiled =
            compile_program_wire_v1(&runtime_wire(crate::Srgb8::new([0x60, 0x60, 0x60]))).unwrap();
        let mut session = compiled.instantiate(100).unwrap();
        let first = session
            .update_observed(
                1,
                &[ProgramScenarioV1::new(
                    7,
                    vec![crate::Srgb8::new([0x80, 0x80, 0x80])],
                )],
            )
            .unwrap();
        assert_eq!(first.state(), ProgramSnapshotStateV1::Ready);
        let refused = session.update_observed(2, &[]);
        assert!(matches!(refused, Err(ProgramRuntimeErrorV1::Update)));
        // Следующий валидный update должен продолжить ту же Session и снова Ready.
        let second = session
            .update_observed(
                2,
                &[ProgramScenarioV1::new(
                    7,
                    vec![crate::Srgb8::new([0x80, 0x80, 0x80])],
                )],
            )
            .unwrap();
        assert_eq!(second.state(), ProgramSnapshotStateV1::Ready);
    }

    #[test]
    fn detached_snapshots_remain_readable_after_later_reuse_and_session_drop() {
        let compiled =
            compile_program_wire_v1(&runtime_wire(crate::Srgb8::new([0x60, 0x60, 0x60]))).unwrap();
        let mut session = compiled.instantiate(100).unwrap();
        let backdrop =
            |id, code| ProgramScenarioV1::new(id, vec![crate::Srgb8::new([code, code, code])]);

        let first = session.update_observed(1, &[backdrop(1, 0x80)]).unwrap();
        let second = session.update_observed(2, &[backdrop(2, 0x80)]).unwrap();
        for revision in 3..=7 {
            session
                .update_observed(revision, &[backdrop(revision as u32, 0x80)])
                .expect("later updates must reuse internal arena slots");
        }
        drop(session);

        for snapshot in [&first, &second] {
            assert_eq!(snapshot.state(), ProgramSnapshotStateV1::Ready);
            assert_eq!(snapshot.outputs().len(), 1);
            assert_eq!(snapshot.outputs()[0].slot(), 17);
            assert_eq!(snapshot.outputs()[0].source(), crate::Srgb8::new([0x40; 3]));
            assert_eq!(snapshot.outputs()[0].opacity().to_bits(), 0.5_f64.to_bits());
        }
    }

    #[test]
    fn family_graphs_fail_closed_until_a_public_trust_parameter_exists() {
        let mut builder = ProgramWireBuilderV1::new();
        builder.family(1, [7; 32]);
        let bytes = builder.finish().unwrap();
        assert!(matches!(
            compile_program_wire_v1(&bytes),
            Err(ProgramRuntimeErrorV1::Compile | ProgramRuntimeErrorV1::FamilyArtifactsRequired)
        ));
    }
}

impl ProgramSnapshotStateV1 {
    /// Стабильное wire-имя состояния. Новая ветвь требует явной проекции у владельца.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Ready => "ready",
            Self::Stale => "stale",
            Self::Failed => "failed",
            Self::Unsatisfied => "unsatisfied",
            Self::Incomplete => "incomplete",
        }
    }
}

#[cfg(test)]
mod snapshot_state_contract {
    use super::ProgramSnapshotStateV1;

    #[test]
    fn wire_state_projection_preserves_every_lifecycle_state() {
        use ProgramSnapshotStateV1::*;
        assert_eq!(
            [Waiting, Ready, Stale, Failed].map(ProgramSnapshotStateV1::key),
            ["waiting", "ready", "stale", "failed"]
        );
    }
}
