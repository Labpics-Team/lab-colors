//! Private generic point Program compiler and lowering path.
//!
//! The authored graph has no client/UI role vocabulary. Paints are physical
//! source-plus-straight-alpha programs, occurrences are modeled applications of
//! Paint to Surface, constraints declare assessments of those exact
//! occurrences, and outputs bind opaque slots back to Paints. The compiled
//! result owns only admitted, canonical topology. Every finite candidate is
//! one atomic source-plus-straight-alpha Paint value, so selection cannot
//! synthesize an undeclared cross-product combination. Runtime observation and
//! lifecycle belong to the sole revision-bound Session. Attachment, renderer
//! and actual terminal sink are outside this module.
//! Finite candidate search executes only hard constraints. Every fresh hard
//! phase completes across its whole physical support (and across every state
//! of an exhaustive conflict) before diagnostics execute. Report cells are
//! then restored to canonical ID order, keeping evidence order separate from
//! selection authority. A selected finite state whose fresh hard recheck fails
//! exits before diagnostics, preserving the authoritative typed failure. A
//! diagnostic evaluator error may abort fixed or exhaustive report construction
//! only after their hard verdict is fixed; no partial certificate is emitted.
//! The verified report retains exact physical occurrence evidence plus the
//! declared appearance context; a routed Paint output contains only its opaque
//! slot and encoded Paint. A modeled LCS occurrence is derived only through its
//! separate typed capability; neither claim is renderer observation or
//! human-subject evidence.

use crate::program_wire::ProgramResolutionGoalV1;
use crate::shared::{Shared, Weak};
use std::marker::PhantomData;
use std::num::NonZeroUsize;

use crate::Srgb8;
use crate::appearance::{
    AdmittedAppearanceBindings, AppearanceBindings, AppearanceConeCompilerV1,
    AppearanceEvaluationView, AppearanceGraphSpec, AppearanceWorkspace, BindingError, CompileError,
    CompiledAppearanceConeV1, CompiledAppearanceGraph, CompiledOccurrenceSlotV1,
    CompiledPaintInputSlotV1, CompiledPaintSlotV1, CompiledPointPresentationPathV1,
    EncodedPointPaintV1, EncodedPointPaintValueV1, ExactFinalOwnedPointDomainV1, OccurrenceId,
    OccurrenceSpec, OpacityInputId, PaintId, PaintInputId, PaintSpec,
    PointOccurrenceAbsenceReleaseV1, PointOccurrenceAbsenceStepV1, PointOccurrenceAbsenceSummaryV1,
    PointPresentationPathErrorV1, PreparedAppearancePaints, SurfaceId, SurfaceInputPortId,
    SurfaceSpec,
};
use crate::clean_set::{
    ClosedRejectedBlueIntervalV1, ExactNominalSrgb8CleanSetDecisionV1, ExactNominalSrgb8CleanSetV2,
};
use crate::composition::CompositionProfileV1;
use crate::constraints::{
    CompiledCoreIntrinsicUnaryInvocationV1, CompiledCoreRelationInvocationV1,
    CompiledTonalHierarchyV1, CoreComputedVisibleRelationInvocationV1,
    CoreIntrinsicUnaryInvocationV1, CoreIntrinsicUnaryMeasurementV1, CoreIntrinsicUnaryPassV1,
    CoreIntrinsicUnaryViolationV1, CoreRelationInvocationV1, CoreRelationMeasurementV1,
    CoreRelationPassV1, CoreRelationViolationV1, Evaluator, ExactSrgb8IdentityV1, HardDecision,
    ProgramConstraintContentV1, ProgramPointAssessmentErrorV1, ProgramPointEvaluatorContentV1,
    ProgramPointEvaluatorV1, ProgramPointInvocation, ProgramPointOccurrenceV1,
    ProgramPointTargetV1, ProgramVisiblePointBindingV1, ProgramVisiblePointPassEvidence,
    ProgramVisiblePointViolationEvidence, VisibleSeparationBoundsV1, VisibleSeparationV1,
    Wcag22Srgb8V1, assess_program_point_hard,
};
use crate::family::{FamilyDeclarationV2, FamilyId};
use crate::family_artifact::{
    BoundFamilyArtifactBundleV2, FamilyArtifactBindErrorV2, FamilyArtifactBundleV2,
    FamilyArtifactContractErrorV2, FamilyExecutionBindingsV2,
};
use crate::field_effect::{
    CompiledFieldProgramV1, FieldDeclarationsV1, FieldInputDeclarationV1,
    FieldOperatorDeclarationV1, FieldOperatorInstanceIdV1, FieldProgramCompileErrorV1,
    compile_field_program_v1,
};
use crate::joint::{
    AdmittedFiniteJointOrderV1, FiniteDomainOrdinalV1, FiniteJointOrderAdmissionErrorV1,
    FiniteJointOrderErrorV1, NonEmptyFiniteDomainCardinalitiesV1, admit_finite_joint_order_v1,
};
use crate::lcs_occurrence::{AppearanceContextId, ColorSignal};
use crate::observation::{
    CanonicalObservationSchemaV1, NonEmptyScenarioSetV1, OBSERVATION_ARENA_SLOT_COUNT_V1,
    ObservationArenaSlotV1, ObservationError, ObservationGroupId, ObservationSchemaMismatchV1,
    ObservationStreamId, RevisionBoundObservationV1, canonicalize_observation_schema,
};
pub use crate::output_slot::OutputSlotId;
use crate::relation::DirectedRelationV1;
use crate::selection_release::{MaterialisedSelectionV1, SelectionReleaseIdentityV1};
use crate::session::{
    Session, SessionDecision, SessionEvidenceV1, SessionObservationBindingPermitV1, SessionPlanV1,
    private as session_private,
};
use crate::wcag22::Wcag22CriterionV1;

pub(crate) mod composition_layout;
pub(crate) mod computed_assignment;
mod search_probe;
use search_probe::{SearchCell, SearchProbe};
mod placement;
pub(crate) mod raster_proposals;
mod reference;
pub(crate) use reference::ReferenceSeparationFactorsV1;

#[path = "program_identity.rs"]
mod identity;
use computed_assignment::{
    ComputedIdentityV1, ComputedSelectionV1, ComputedStoppedV1, ComputedTargetV1,
    ComputedVerifiedV1,
};
pub(crate) use identity::ProgramContentIdentityV9;
#[cfg(test)]
pub(crate) use identity::content_identity_with_clean_set_release_for_test;
#[cfg(test)]
pub(crate) use identity::graph_schema_for_test as program_identity_graph_schema_for_test;

fn component_root(parents: &mut [usize], mut target: usize) -> usize {
    while parents[target] != target {
        parents[target] = parents[parents[target]];
        target = parents[target];
    }
    target
}

fn join_component_members(parents: &mut [usize], members: &[usize]) {
    let Some((&first, others)) = members.split_first() else {
        return;
    };
    for &target in others {
        let left = component_root(parents, first);
        let right = component_root(parents, target);
        parents[right.max(left)] = left.min(right);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramOwnerIdentityV1 {
    Legacy(ProgramContentIdentityV9),
    Computed(ComputedIdentityV1),
}

impl ProgramOwnerIdentityV1 {
    pub(crate) const fn as_bytes(&self) -> &[u8; 32] {
        match self {
            Self::Legacy(id) => id.as_bytes(),
            Self::Computed(id) => &id.0,
        }
    }
    pub(crate) const fn snapshot_version(self) -> u32 {
        match self {
            Self::Legacy(_) => 1,
            Self::Computed(_) => 2,
        }
    }
    pub(crate) const fn legacy(self) -> Option<ProgramContentIdentityV9> {
        match self {
            Self::Legacy(identity) => Some(identity),
            Self::Computed(_) => None,
        }
    }
}

enum CandidateOriginV1 {
    Fixed,
    DeclaredFinite(usize),
    Computed {
        identity: ComputedIdentityV1,
        values: Box<[Srgb8]>,
    },
}

impl CandidateOriginV1 {
    const fn declared_state_index(&self) -> Option<usize> {
        match self {
            Self::DeclaredFinite(index) => Some(*index),
            Self::Fixed => None,
            Self::Computed { .. } => None,
        }
    }
}

/// Opaque identity of one immutable authored colour source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceId(u32);

impl SourceId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u32 {
        self.0
    }
}

/// One immutable encoded source owned by a [`Program`]. Sources carry data,
/// never solver freedom and never appear directly in Paint topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    id: SourceId,
    signal: ColorSignal,
}

impl Source {
    pub const fn new(id: SourceId, signal: ColorSignal) -> Self {
        Self { id, signal }
    }

    pub const fn id(self) -> SourceId {
        self.id
    }

    pub const fn signal(self) -> ColorSignal {
        self.signal
    }
}

/// Opaque identity of one jointly selected finite target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TargetId(u32);

impl TargetId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u32 {
        self.0
    }
}

/// Opaque identity of one candidate inside a finite target domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TargetCandidateId(u32);

impl TargetCandidateId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u32 {
        self.0
    }
}

/// One atomic source-plus-straight-alpha value in a finite target domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetCandidateV1 {
    id: TargetCandidateId,
    value: EncodedPointPaintValueV1,
}

impl TargetCandidateV1 {
    pub const fn new(id: TargetCandidateId, value: EncodedPointPaintValueV1) -> Self {
        Self { id, value }
    }

    pub const fn id(self) -> TargetCandidateId {
        self.id
    }

    pub const fn value(self) -> EncodedPointPaintValueV1 {
        self.value
    }
}

/// Admission failure for an authored finite Paint domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinitePaintDomainAdmissionErrorV1 {
    Empty,
}

/// A non-empty closed set of atomic Paint candidates.
///
/// Candidate order is authored data only until the declared joint order binds
/// it; an empty set is structurally impossible after admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinitePaintDomainV1(Vec<TargetCandidateV1>);

impl FinitePaintDomainV1 {
    pub fn try_new(
        candidates: Vec<TargetCandidateV1>,
    ) -> Result<Self, FinitePaintDomainAdmissionErrorV1> {
        if candidates.is_empty() {
            return Err(FinitePaintDomainAdmissionErrorV1::Empty);
        }
        Ok(Self(candidates))
    }

    pub fn candidates(&self) -> &[TargetCandidateV1] {
        &self.0
    }

    fn candidates_mut(&mut self) -> &mut [TargetCandidateV1] {
        &mut self.0
    }
}

/// Closed authored intent of one Target. Fixed targets reference immutable
/// source data; finite targets own all of their physical freedom directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetIntentV1 {
    FixedSource(SourceId),
    Finite(FinitePaintDomainV1),
    Computed(ComputedTargetV1),
}

impl TargetIntentV1 {
    const fn is_solver_dependent(&self) -> bool {
        !matches!(self, Self::FixedSource(_))
    }
}

/// Paint-addressable цель отдельно от source и appearance storage.
/// Finite и computed выбор получают собственные явные декларации порядка.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    id: TargetId,
    intent: TargetIntentV1,
}

impl Target {
    pub const fn new(id: TargetId, intent: TargetIntentV1) -> Self {
        Self { id, intent }
    }

    pub const fn fixed(id: TargetId, source: SourceId) -> Self {
        Self::new(id, TargetIntentV1::FixedSource(source))
    }

    pub const fn finite(id: TargetId, domain: FinitePaintDomainV1) -> Self {
        Self::new(id, TargetIntentV1::Finite(domain))
    }

    pub const fn id(&self) -> TargetId {
        self.id
    }

    pub const fn intent(&self) -> &TargetIntentV1 {
        &self.intent
    }
}

/// One typed target/candidate assignment inside a declared joint state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TargetCandidateChoiceV1 {
    target: TargetId,
    candidate: TargetCandidateId,
}

impl TargetCandidateChoiceV1 {
    pub const fn new(target: TargetId, candidate: TargetCandidateId) -> Self {
        Self { target, candidate }
    }

    pub const fn target(self) -> TargetId {
        self.target
    }

    pub const fn candidate(self) -> TargetCandidateId {
        self.candidate
    }
}

/// One complete joint candidate state. Choices are keyed, so authored choice
/// order has no physical meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JointCandidateStateV1 {
    choices: Vec<TargetCandidateChoiceV1>,
}

impl JointCandidateStateV1 {
    pub const fn new(choices: Vec<TargetCandidateChoiceV1>) -> Self {
        Self { choices }
    }

    pub fn choices(&self) -> &[TargetCandidateChoiceV1] {
        &self.choices
    }

    pub(crate) fn canonicalise_keyed_choices(mut self) -> Self {
        self.choices.sort_unstable_by_key(|choice| choice.target);
        self
    }
}

/// Explicit total order over every state in the finite product domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredJointSelectionV1 {
    states: Vec<JointCandidateStateV1>,
}

impl DeclaredJointSelectionV1 {
    pub const fn new(states: Vec<JointCandidateStateV1>) -> Self {
        Self { states }
    }

    pub fn states(&self) -> &[JointCandidateStateV1] {
        &self.states
    }
}

/// One immutable straight-alpha binding owned by a [`Program`].
#[derive(Debug, Clone, PartialEq)]
pub struct OpacityInput {
    id: OpacityInputId,
    value: f64,
    pub(crate) source: OpacitySourceV1,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OpacitySourceV1 {
    Fixed,
    Observed,
    /// The authored opacity comes first. Every fallback is a distinct, exact physical value.
    Selected(OpacityAlternativesV1),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OpacityAlternativesV1 {
    Values(std::sync::Arc<[crate::composition::AdmittedOpacityV1]>),
    Unorm8 { from: u8, through: u8 },
}

impl OpacityAlternativesV1 {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Values(values) => values.len(),
            Self::Unorm8 { from, through } => usize::from(from.abs_diff(*through)),
        }
    }

    pub(crate) fn at(&self, fallback: usize) -> crate::composition::AdmittedOpacityV1 {
        match self {
            Self::Values(values) => values[fallback],
            Self::Unorm8 { from, through } => {
                let step = u8::try_from(fallback + 1).expect("rank inside UNORM8 domain");
                let byte = if from < through {
                    from + step
                } else {
                    from - step
                };
                crate::composition::AdmittedOpacityV1::new(f64::from(byte) / 255.0)
                    .expect("the UNORM8 grid is inside the admitted unit interval")
            }
        }
    }
}

impl OpacityInput {
    pub const fn new(id: OpacityInputId, value: f64) -> Self {
        Self {
            id,
            value,
            source: OpacitySourceV1::Fixed,
        }
    }

    pub(crate) const fn observed(id: OpacityInputId, reference: f64) -> Self {
        Self {
            id,
            value: reference,
            source: OpacitySourceV1::Observed,
        }
    }

    pub(crate) fn choice_at(&self, rank: usize) -> crate::composition::AdmittedOpacityV1 {
        match (&self.source, rank) {
            (_, 0) => crate::composition::AdmittedOpacityV1::new(self.value)
                .expect("admitted material reference"),
            (OpacitySourceV1::Selected(alternatives), _) => alternatives.at(rank - 1),
            _ => unreachable!("compiled selectable material"),
        }
    }

    pub const fn id(&self) -> OpacityInputId {
        self.id
    }

    pub const fn value(&self) -> f64 {
        self.value
    }

    pub(crate) fn selected(
        id: OpacityInputId,
        reference: f64,
        alternatives: OpacityAlternativesV1,
    ) -> Self {
        Self {
            id,
            value: reference,
            source: OpacitySourceV1::Selected(alternatives),
        }
    }
}

/// Generic point Paint constructor algebra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Solid {
        id: PaintId,
        target: TargetId,
    },
    Opacity {
        id: PaintId,
        source: PaintId,
        opacity: OpacityInputId,
    },
}

/// Generic point Surface constructor algebra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Input {
        id: SurfaceId,
        input: SurfaceInputPortId,
    },
    FromOccurrence {
        id: SurfaceId,
        occurrence: OccurrenceId,
    },
}

/// Closed mathematical composition profile set for this Program version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompositionProfile {
    EncodedSrgb8SourceOverV1,
    /// Reference source-over with the package's encoded-byte raster allowance.
    RasterSrgb8SourceOverV1,
}

/// The canonical application of one Paint to one Surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Occurrence {
    id: OccurrenceId,
    subject: PaintId,
    against: SurfaceId,
    composition: CompositionProfile,
    context: AppearanceContextId,
}

impl Occurrence {
    pub const fn new(
        id: OccurrenceId,
        subject: PaintId,
        against: SurfaceId,
        composition: CompositionProfile,
        context: AppearanceContextId,
    ) -> Self {
        Self {
            id,
            subject,
            against,
            composition,
            context,
        }
    }

    pub const fn id(self) -> OccurrenceId {
        self.id
    }

    pub const fn subject(self) -> PaintId {
        self.subject
    }

    pub const fn against(self) -> SurfaceId {
        self.against
    }

    pub const fn composition(self) -> CompositionProfile {
        self.composition
    }

    pub const fn context(self) -> AppearanceContextId {
        self.context
    }
}

/// Opaque authored constraint identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConstraintId(u32);

impl ConstraintId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u32 {
        self.0
    }
}

/// Непрозрачный идентификатор одного корня моделируемого представления точки.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PresentationRootId(u32);

impl PresentationRootId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u32 {
        self.0
    }
}

/// Объявление терминального корня моделируемого точечного графа.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointPresentationRootV1 {
    id: PresentationRootId,
    terminal: OccurrenceId,
}

impl PointPresentationRootV1 {
    pub const fn new(id: PresentationRootId, terminal: OccurrenceId) -> Self {
        Self { id, terminal }
    }

    pub const fn id(self) -> PresentationRootId {
        self.id
    }

    pub const fn terminal(self) -> OccurrenceId {
        self.terminal
    }
}

/// Целевой `Occurrence`, для которого компилятор доказывает путь к объявленному
/// корню и фиксирует явную версию интервенции отсутствия.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointPresentationTargetV1 {
    root: PresentationRootId,
    occurrence: OccurrenceId,
    absence_release: PointOccurrenceAbsenceReleaseV1,
}

impl PointPresentationTargetV1 {
    pub const fn new(root: PresentationRootId, occurrence: OccurrenceId) -> Self {
        Self {
            root,
            occurrence,
            absence_release: PointOccurrenceAbsenceReleaseV1::BypassOwnBackdropV1,
        }
    }

    pub const fn root(self) -> PresentationRootId {
        self.root
    }

    pub const fn occurrence(self) -> OccurrenceId {
        self.occurrence
    }

    pub const fn absence_release(self) -> PointOccurrenceAbsenceReleaseV1 {
        self.absence_release
    }
}

/// Type-level marker for a mandatory constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardModeV1 {}

/// Type-level marker for a diagnostic-only constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportModeV1 {}

/// Атомарное тело одного ограничения над одним физически типизированным
/// объектом. Закрытая сумма не позволяет оценщику `Occurrence` и конвенции
/// `PointPresentation` притвориться взаимозаменяемыми либо хранить объект
/// ограничения отдельным полем.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProgramConstraintBodyV1<Invocation> {
    VisibleUnary {
        occurrence: OccurrenceId,
        invocation: Invocation,
    },
    ReferenceBackdropSeparation {
        occurrence: OccurrenceId,
        factors: ReferenceSeparationFactorsV1,
    },
    IntrinsicUnary {
        target: TargetId,
        invocation: CoreIntrinsicUnaryInvocationV1,
    },
    IntrinsicRelation {
        relation: DirectedRelationV1<TargetId>,
        invocation: CoreRelationInvocationV1,
    },
    VisibleRelation {
        relation: DirectedRelationV1<OccurrenceId>,
        invocation: CoreRelationInvocationV1,
    },
    ComputedVisibleRelation {
        occurrences: Vec<OccurrenceId>,
        invocation: CoreComputedVisibleRelationInvocationV1,
    },
    DeclaredSrgb8CleanSet {
        target: PointPresentationTargetV1,
    },
    #[cfg(test)]
    DeclaredSrgb8CleanSetFinalRecheckMutant {
        target: PointPresentationTargetV1,
    },
}

/// Одно атомарное типизированное ограничение над одним точным физическим объектом.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstraintInvocation<Invocation, Mode> {
    id: ConstraintId,
    body: ProgramConstraintBodyV1<Invocation>,
    mode: PhantomData<fn() -> Mode>,
}

impl<Invocation> ConstraintInvocation<Invocation, HardModeV1> {
    pub const fn visible_unary_hard(
        id: ConstraintId,
        occurrence: OccurrenceId,
        invocation: Invocation,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::VisibleUnary {
                occurrence,
                invocation,
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn reference_backdrop_separation(
        id: ConstraintId,
        occurrence: OccurrenceId,
        factors: ReferenceSeparationFactorsV1,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::ReferenceBackdropSeparation {
                occurrence,
                factors,
            },
            mode: PhantomData,
        }
    }

    pub(crate) fn preserve_tonal_hierarchy(
        id: ConstraintId,
        occurrences: Vec<OccurrenceId>,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::ComputedVisibleRelation {
                occurrences,
                invocation: CoreComputedVisibleRelationInvocationV1::PreserveTonalHierarchy,
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn exact_intrinsic_unary_hard(
        id: ConstraintId,
        target: TargetId,
        expected: Srgb8,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::IntrinsicUnary {
                target,
                invocation: CoreIntrinsicUnaryInvocationV1::exact_srgb8(expected),
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn intrinsic_family_membership_hard(
        id: ConstraintId,
        target: TargetId,
        family: FamilyId,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::IntrinsicUnary {
                target,
                invocation: CoreIntrinsicUnaryInvocationV1::family_membership(family),
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn exact_intrinsic_relation_hard(
        id: ConstraintId,
        relation: DirectedRelationV1<TargetId>,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::IntrinsicRelation {
                relation,
                invocation: CoreRelationInvocationV1::exact_srgb8(),
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn exact_visible_relation_hard(
        id: ConstraintId,
        relation: DirectedRelationV1<OccurrenceId>,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::VisibleRelation {
                relation,
                invocation: CoreRelationInvocationV1::exact_srgb8(),
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn exact_intrinsic_distinction_hard(
        id: ConstraintId,
        relation: DirectedRelationV1<TargetId>,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::IntrinsicRelation {
                relation,
                invocation: CoreRelationInvocationV1::exact_srgb8_distinction(),
            },
            mode: PhantomData,
        }
    }

    pub(crate) fn visible_lightness_order(
        id: ConstraintId,
        darker: OccurrenceId,
        lighter: OccurrenceId,
        allow_ties: bool,
    ) -> Result<Self, crate::relation::PairAdmissionError> {
        let relation = DirectedRelationV1::try_pair(darker, lighter)?;
        Ok(Self {
            id,
            body: ProgramConstraintBodyV1::VisibleRelation {
                relation,
                invocation: CoreRelationInvocationV1::VisibleLightnessOrder { allow_ties },
            },
            mode: PhantomData,
        })
    }

    pub(crate) fn visible_contrast_order(
        id: ConstraintId,
        stronger: OccurrenceId,
        weaker: OccurrenceId,
        allow_ties: bool,
    ) -> Result<Self, crate::relation::PairAdmissionError> {
        let relation = DirectedRelationV1::try_pair(stronger, weaker)?;
        Ok(Self {
            id,
            body: ProgramConstraintBodyV1::VisibleRelation {
                relation,
                invocation: CoreRelationInvocationV1::VisibleContrastOrder { allow_ties },
            },
            mode: PhantomData,
        })
    }

    pub(crate) fn pair_separation(
        id: ConstraintId,
        relation: DirectedRelationV1<OccurrenceId>,
        bounds: impl Into<Option<VisibleSeparationBoundsV1>>,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::VisibleRelation {
                relation,
                invocation: match bounds.into() {
                    Some(bounds) => CoreRelationInvocationV1::PairSeparation(bounds),
                    None => CoreRelationInvocationV1::ReferencePairSeparation,
                },
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn exact_visible_distinction_hard(
        id: ConstraintId,
        relation: DirectedRelationV1<OccurrenceId>,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::VisibleRelation {
                relation,
                invocation: CoreRelationInvocationV1::exact_srgb8_distinction(),
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn intrinsic_family_category_relation_hard(
        id: ConstraintId,
        relation: DirectedRelationV1<TargetId>,
        family: FamilyId,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::IntrinsicRelation {
                relation,
                invocation: CoreRelationInvocationV1::family_category(family),
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn declared_srgb8_clean_set_hard(
        id: ConstraintId,
        target: PointPresentationTargetV1,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::DeclaredSrgb8CleanSet { target },
            mode: PhantomData,
        }
    }

    #[cfg(test)]
    pub(crate) fn declared_srgb8_clean_set_final_recheck_mutant(
        id: ConstraintId,
        target: PointPresentationTargetV1,
    ) -> Self {
        CLEAN_SET_FINAL_RECHECK_MUTANT_CALLS.with(|calls| calls.set(0));
        Self {
            id,
            body: ProgramConstraintBodyV1::DeclaredSrgb8CleanSetFinalRecheckMutant { target },
            mode: PhantomData,
        }
    }
}

impl<Invocation> ConstraintInvocation<Invocation, ReportModeV1> {
    pub const fn visible_unary_report_only(
        id: ConstraintId,
        occurrence: OccurrenceId,
        invocation: Invocation,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::VisibleUnary {
                occurrence,
                invocation,
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn intrinsic_family_membership_report_only(
        id: ConstraintId,
        target: TargetId,
        family: FamilyId,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::IntrinsicUnary {
                target,
                invocation: CoreIntrinsicUnaryInvocationV1::family_membership(family),
            },
            mode: PhantomData,
        }
    }

    pub(crate) const fn declared_srgb8_clean_set_report_only(
        id: ConstraintId,
        target: PointPresentationTargetV1,
    ) -> Self {
        Self {
            id,
            body: ProgramConstraintBodyV1::DeclaredSrgb8CleanSet { target },
            mode: PhantomData,
        }
    }
}

impl<Invocation, Mode> ConstraintInvocation<Invocation, Mode> {
    pub const fn id(&self) -> ConstraintId {
        self.id
    }

    pub(crate) const fn body(&self) -> &ProgramConstraintBodyV1<Invocation> {
        &self.body
    }
}

/// The two authored modality domains remain type-separated until compilation.
#[derive(Debug, PartialEq, Eq)]
pub struct ConstraintSet<Invocation> {
    hard: Vec<ConstraintInvocation<Invocation, HardModeV1>>,
    report_only: Vec<ConstraintInvocation<Invocation, ReportModeV1>>,
}

impl<Invocation> ConstraintSet<Invocation> {
    pub fn new(
        hard: Vec<ConstraintInvocation<Invocation, HardModeV1>>,
        report_only: Vec<ConstraintInvocation<Invocation, ReportModeV1>>,
    ) -> Self {
        Self { hard, report_only }
    }

    pub fn hard(&self) -> &[ConstraintInvocation<Invocation, HardModeV1>] {
        &self.hard
    }

    pub fn report_only(&self) -> &[ConstraintInvocation<Invocation, ReportModeV1>] {
        &self.report_only
    }

    fn is_empty(&self) -> bool {
        self.hard.is_empty() && self.report_only.is_empty()
    }

    fn checked_len(&self) -> Option<usize> {
        self.hard.len().checked_add(self.report_only.len())
    }
}

/// Static dispatch contract used by one Program epoch. The invocation,
/// evaluator error, and both evidence branches are one closed type family;
/// no trait object or client-provided callback reaches the evaluation loop.
type ProgramConstraintAssessmentResultV1<Evaluation> = Result<
    HardDecision<
        <Evaluation as ProgramConstraintEvaluatorSetV1>::PassEvidence,
        <Evaluation as ProgramConstraintEvaluatorSetV1>::ViolationEvidence,
    >,
    ProgramPointAssessmentErrorV1<<Evaluation as ProgramConstraintEvaluatorSetV1>::Error>,
>;

pub(crate) trait ProgramConstraintEvaluatorSetV1: Sized {
    type Invocation: Copy;
    type PassEvidence;
    type ViolationEvidence;
    type Error;

    fn assess(
        &self,
        point: ProgramPointOccurrenceV1,
        invocation: Self::Invocation,
    ) -> ProgramConstraintAssessmentResultV1<Self>;

    /// A numeric hint for a proposed pigment on a frozen backdrop. The complete
    /// proposal still needs the ordinary assessment on every participating use.
    fn allows_source_hint(
        &self,
        _target: ProgramPointTargetV1,
        _invocation: Self::Invocation,
    ) -> Option<bool> {
        None
    }

    fn bind_backdrop_separation(_bounds: VisibleSeparationBoundsV1) -> Option<Self::Invocation> {
        None
    }

    /// An admitted numeric invocation depends only on its encoded point target.
    /// Other evaluator implementations must execute on every visit.
    fn reusable_point_verdict(_invocation: Self::Invocation) -> bool {
        false
    }

    fn pass_binding(evidence: &Self::PassEvidence) -> ProgramVisiblePointBindingV1;

    fn violation_binding(evidence: &Self::ViolationEvidence) -> ProgramVisiblePointBindingV1;

    fn copy_pass_evidence(_evidence: &Self::PassEvidence) -> Option<Self::PassEvidence> {
        None
    }

    fn copy_violation_evidence(
        _evidence: &Self::ViolationEvidence,
    ) -> Option<Self::ViolationEvidence> {
        None
    }

    fn supports_evidence_copy() -> bool {
        false
    }

    fn constraint_content(&self, invocation: Self::Invocation) -> ProgramConstraintContentV1;
}

fn allows_point_hint<E: ProgramPointEvaluatorV1>(
    evaluator: &E,
    target: ProgramPointTargetV1,
    invocation: ProgramPointInvocation<E>,
) -> Option<bool> {
    let measured =
        <E as Evaluator<ProgramPointTargetV1>>::evaluate(evaluator, &target, &invocation).ok()?;
    Some(matches!(
        evaluator.classify(&invocation, &measured),
        HardDecision::Pass(_)
    ))
}

impl<Evaluation> ProgramConstraintEvaluatorSetV1 for Evaluation
where
    Evaluation: ProgramPointEvaluatorV1,
    ProgramPointInvocation<Evaluation>: Copy,
{
    type Invocation = ProgramPointInvocation<Evaluation>;
    type PassEvidence = ProgramVisiblePointPassEvidence<Evaluation>;
    type ViolationEvidence = ProgramVisiblePointViolationEvidence<Evaluation>;
    type Error = <Evaluation as Evaluator<ProgramPointTargetV1>>::Error;

    fn assess(
        &self,
        point: ProgramPointOccurrenceV1,
        invocation: Self::Invocation,
    ) -> ProgramConstraintAssessmentResultV1<Self> {
        assess_program_point_hard(point, self, invocation)
    }

    fn pass_binding(evidence: &Self::PassEvidence) -> ProgramVisiblePointBindingV1 {
        *evidence.binding()
    }

    fn allows_source_hint(
        &self,
        target: ProgramPointTargetV1,
        invocation: Self::Invocation,
    ) -> Option<bool> {
        allows_point_hint(self, target, invocation)
    }

    fn violation_binding(evidence: &Self::ViolationEvidence) -> ProgramVisiblePointBindingV1 {
        *evidence.binding()
    }

    fn constraint_content(&self, invocation: Self::Invocation) -> ProgramConstraintContentV1 {
        self.program_constraint_content_v1(invocation)
    }
}

#[cfg(test)]
thread_local! {
    /// Counts the concrete production evaluator dispatch itself, so certificate
    /// projection cannot accidentally recompute a verdict while still reusing
    /// the stored physical witness and declared context.
    pub(crate) static CORE_PROGRAM_ASSESSMENT_CALLS: core::cell::Cell<u64> =
        const { core::cell::Cell::new(0) };
}

/// Generates the code-owned heterogeneous evaluator set as parallel closed
/// unions. Each evidence variant retains the concrete evaluator's physical +
/// declared-context binding, identity, release, capability, invocation,
/// measurement, and classifier payload. Adding a family therefore requires a
/// Core code change in this single declaration, not a client-extensible
/// semantic registry.
macro_rules! define_core_program_evaluators_v1 {
    ($(
        $variant:ident {
            evaluator: $evaluator:ty = $evaluator_value:expr,
            invocation: $invocation:ty
        }
    ),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum CoreProgramConstraintInvocationV1 {
            $($variant($invocation)),+
        }

        pub(crate) enum CoreProgramPassEvidenceV1 {
            $($variant(ProgramVisiblePointPassEvidence<$evaluator>)),+
        }

        pub(crate) enum CoreProgramViolationEvidenceV1 {
            $($variant(ProgramVisiblePointViolationEvidence<$evaluator>)),+
        }

        #[derive(Debug, PartialEq)]
        pub(crate) enum CoreProgramEvaluatorErrorV1 {
            $($variant(<$evaluator as Evaluator<ProgramPointTargetV1>>::Error)),+
        }

        /// The sole production evaluator set for this Program schema version.
        /// Dispatch compiles to a direct match over the generated invocation
        /// tag; it performs neither virtual dispatch nor lookup allocation.
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
        pub(crate) struct CoreProgramEvaluatorsV1;

        impl ProgramConstraintEvaluatorSetV1 for CoreProgramEvaluatorsV1 {
            type Invocation = CoreProgramConstraintInvocationV1;
            type PassEvidence = CoreProgramPassEvidenceV1;
            type ViolationEvidence = CoreProgramViolationEvidenceV1;
            type Error = CoreProgramEvaluatorErrorV1;

            fn assess(
                &self,
                point: ProgramPointOccurrenceV1,
                invocation: Self::Invocation,
            ) -> ProgramConstraintAssessmentResultV1<Self> {
                // Keep adaptation generic: an evaluator may use Infallible.
                fn map_error<Source, Target>(
                    map: impl FnOnce(Source) -> Target,
                ) -> impl FnOnce(ProgramPointAssessmentErrorV1<Source>) -> ProgramPointAssessmentErrorV1<Target> {
                    move |ProgramPointAssessmentErrorV1::Evaluator(source)| {
                        ProgramPointAssessmentErrorV1::Evaluator(map(source))
                    }
                }

                #[cfg(test)]
                CORE_PROGRAM_ASSESSMENT_CALLS.with(|calls| calls.set(calls.get() + 1));
                match invocation {
                    $(CoreProgramConstraintInvocationV1::$variant(invocation) => {
                        let evaluator: $evaluator = $evaluator_value;
                        match assess_program_point_hard(
                            point,
                            &evaluator,
                            invocation,
                        ).map_err(map_error(CoreProgramEvaluatorErrorV1::$variant)) {
                            Ok(HardDecision::Pass(evidence)) => Ok(HardDecision::Pass(
                                CoreProgramPassEvidenceV1::$variant(evidence),
                            )),
                            Ok(HardDecision::Violation(evidence)) => Ok(HardDecision::Violation(
                                CoreProgramViolationEvidenceV1::$variant(evidence),
                            )),
                            Err(error) => Err(error),
                        }
                    }),+
                }
            }

            fn pass_binding(evidence: &Self::PassEvidence) -> ProgramVisiblePointBindingV1 {
                match evidence {
                    $(CoreProgramPassEvidenceV1::$variant(evidence) => *evidence.binding()),+
                }
            }

            fn violation_binding(
                evidence: &Self::ViolationEvidence,
            ) -> ProgramVisiblePointBindingV1 {
                match evidence {
                    $(CoreProgramViolationEvidenceV1::$variant(evidence) => *evidence.binding()),+
                }
            }

            fn bind_backdrop_separation(bounds: VisibleSeparationBoundsV1) -> Option<Self::Invocation> {
                Some(CoreProgramConstraintInvocationV1::VisibleSeparation(bounds))
            }

            fn reusable_point_verdict(invocation: Self::Invocation) -> bool {
                matches!(invocation, CoreProgramConstraintInvocationV1::Wcag22Srgb8(_)
                    | CoreProgramConstraintInvocationV1::VisibleSeparation(_)
                    | CoreProgramConstraintInvocationV1::VisibleLpc(_))
            }

            fn allows_source_hint(&self, target: ProgramPointTargetV1, invocation: Self::Invocation) -> Option<bool> {
                match invocation {
                    $(CoreProgramConstraintInvocationV1::$variant(invocation) => {
                        let evaluator: $evaluator = $evaluator_value;
                        allows_point_hint(&evaluator, target, invocation)
                    }),+
                }
            }

            fn copy_pass_evidence(evidence: &Self::PassEvidence) -> Option<Self::PassEvidence> {
                Some(match evidence {
                    $(CoreProgramPassEvidenceV1::$variant(evidence) => {
                        CoreProgramPassEvidenceV1::$variant(evidence.clone())
                    }),+
                })
            }

            fn copy_violation_evidence(
                evidence: &Self::ViolationEvidence,
            ) -> Option<Self::ViolationEvidence> {
                Some(match evidence {
                    $(CoreProgramViolationEvidenceV1::$variant(evidence) => {
                        CoreProgramViolationEvidenceV1::$variant(evidence.clone())
                    }),+
                })
            }

            fn supports_evidence_copy() -> bool {
                true
            }

            fn constraint_content(&self, invocation: Self::Invocation) -> ProgramConstraintContentV1 {
                match invocation {
                    $(CoreProgramConstraintInvocationV1::$variant(invocation) => {
                        let evaluator: $evaluator = $evaluator_value;
                        <$evaluator as ProgramPointEvaluatorContentV1>::program_constraint_content_v1(
                            &evaluator,
                            invocation,
                        )
                    }),+
                }
            }
        }
    };
}

define_core_program_evaluators_v1! {
    NominalSrgb8Visible {
        evaluator: crate::constraints::NominalSrgb8VisibleV2 = crate::constraints::NominalSrgb8VisibleV2,
        invocation: ()
    },
    VisibleLpc {
        evaluator: crate::constraints::VisibleLpcV1 = crate::constraints::VisibleLpcV1,
        invocation: crate::constraints::VisibleLpcBoundsV1
    },
    VisibleSeparation {
        evaluator: VisibleSeparationV1 = VisibleSeparationV1,
        invocation: VisibleSeparationBoundsV1
    },
    ExactSrgb8 {
        evaluator: ExactSrgb8IdentityV1 = ExactSrgb8IdentityV1,
        invocation: Srgb8
    },
    Wcag22Srgb8 {
        evaluator: Wcag22Srgb8V1 = Wcag22Srgb8V1,
        invocation: Wcag22CriterionV1
    },
}

type ProgramConstraintInvocationOf<Evaluation> =
    <Evaluation as ProgramConstraintEvaluatorSetV1>::Invocation;

/// Compile-time binding from one terminal slot to one Paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputBinding {
    output: OutputSlotId,
    paint: PaintId,
}

/// One terminal field operator routed into the same opaque Program output
/// namespace as point Paint outputs. A slot can have exactly one authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProgramFieldOutputBindingV1 {
    output: OutputSlotId,
    operator: FieldOperatorInstanceIdV1,
}

impl ProgramFieldOutputBindingV1 {
    pub(crate) const fn new(output: OutputSlotId, operator: FieldOperatorInstanceIdV1) -> Self {
        Self { output, operator }
    }

    pub(crate) const fn output(self) -> OutputSlotId {
        self.output
    }

    pub(crate) const fn operator(self) -> FieldOperatorInstanceIdV1 {
        self.operator
    }
}

impl OutputBinding {
    pub const fn new(output: OutputSlotId, paint: PaintId) -> Self {
        Self { output, paint }
    }

    pub const fn output(self) -> OutputSlotId {
        self.output
    }

    pub const fn paint(self) -> PaintId {
        self.paint
    }
}

/// One compile-time atomic correlation boundary for this Program epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationGroup {
    id: ObservationGroupId,
    surface_input_ports: Vec<SurfaceInputPortId>,
}

impl ObservationGroup {
    pub const fn new(id: ObservationGroupId, surface_input_ports: Vec<SurfaceInputPortId>) -> Self {
        Self {
            id,
            surface_input_ports,
        }
    }

    pub const fn id(&self) -> ObservationGroupId {
        self.id
    }

    pub fn surface_input_ports(&self) -> &[SurfaceInputPortId] {
        &self.surface_input_ports
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ComputedSelectionPolicyV1 {
    Ordered(Vec<TargetId>),
    ReferenceComposition(Vec<TargetId>),
    AuthoredComposition {
        legacy_reference_order: Vec<TargetId>,
    },
}

impl ComputedSelectionPolicyV1 {
    pub(crate) fn legacy_order(&self) -> &[TargetId] {
        match self {
            Self::Ordered(order) | Self::ReferenceComposition(order) => order,
            Self::AuthoredComposition {
                legacy_reference_order,
            } => legacy_reference_order,
        }
    }

    pub(crate) fn authored_composition(&self) -> bool {
        matches!(
            self,
            Self::AuthoredComposition { .. } | Self::ReferenceComposition(_)
        )
    }
}

/// Immutable generic point Program.
pub struct Program<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    sources: Vec<Source>,
    targets: Vec<Target>,
    families: Vec<FamilyDeclarationV2>,
    joint_selection: Option<MaterialisedSelectionV1>,
    assignment: Option<ComputedSelectionPolicyV1>,
    reference_inputs: Option<Vec<(SurfaceInputPortId, Srgb8)>>,
    // Original physical paints for reference-derived requirements, independent of edited anchors.
    relation_reference_paints: Option<Vec<(TargetId, Srgb8)>>,
    /// For a renderer projection, each backdrop still belongs to one authored surface.
    authored_surfaces: Vec<SurfaceId>,
    projected_origins: Vec<(OccurrenceId, OccurrenceId)>,
    placed_coincidences: Vec<(ConstraintId, usize)>,
    /// Registered opacity port → sampled input column in the placed graph.
    pixel_material_columns: Vec<(OpacityInputId, usize)>,
    #[cfg(test)]
    computed_budget: Option<u64>,
    observation_group: ObservationGroup,
    opacities: Vec<OpacityInput>,
    paints: Vec<Paint>,
    surfaces: Vec<Surface>,
    occurrences: Vec<Occurrence>,
    presentation_roots: Vec<PointPresentationRootV1>,
    presentation_targets: Vec<PointPresentationTargetV1>,
    constraints: ConstraintSet<ProgramConstraintInvocationOf<Evaluation>>,
    outputs: Vec<OutputBinding>,
    field: FieldDeclarationsV1,
    field_outputs: Vec<ProgramFieldOutputBindingV1>,
    evaluator: Evaluation,
}

impl<Evaluation> Program<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        sources: Vec<Source>,
        targets: Vec<Target>,
        observation_group: ObservationGroup,
        opacities: Vec<OpacityInput>,
        paints: Vec<Paint>,
        surfaces: Vec<Surface>,
        occurrences: Vec<Occurrence>,
        constraints: ConstraintSet<ProgramConstraintInvocationOf<Evaluation>>,
        outputs: Vec<OutputBinding>,
        evaluator: Evaluation,
    ) -> Self {
        Self {
            sources,
            targets,
            families: Vec::new(),
            joint_selection: None,
            assignment: None,
            reference_inputs: None,
            relation_reference_paints: None,
            authored_surfaces: Vec::new(),
            projected_origins: Vec::new(),
            placed_coincidences: Vec::new(),
            pixel_material_columns: Vec::new(),
            #[cfg(test)]
            computed_budget: None,
            observation_group,
            opacities,
            paints,
            surfaces,
            occurrences,
            presentation_roots: Vec::new(),
            presentation_targets: Vec::new(),
            constraints,
            outputs,
            field: FieldDeclarationsV1::new(),
            field_outputs: Vec::new(),
            evaluator,
        }
    }

    /// Присоединяет полный порядок всех конечных Target, связанный с выпуском.
    pub(crate) fn with_materialised_joint_selection(
        mut self,
        selection: MaterialisedSelectionV1,
    ) -> Result<Self, CoreProgramDraftErrorV1> {
        if self.joint_selection.is_some() {
            return Err(CoreProgramDraftErrorV1::JointSelectionAlreadyDeclared);
        }
        self.joint_selection = Some(selection);
        Ok(self)
    }

    /// Шов совместимости для тестовых фикстур, созданных до `SelectionRelease`.
    #[cfg(test)]
    pub fn with_joint_selection(self, selection: DeclaredJointSelectionV1) -> Self {
        self.with_materialised_joint_selection(
            crate::selection_release::materialise_declared_joint_selection_for_test(selection),
        )
        .expect("test fixture must admit its joint selection exactly once")
    }

    #[cfg(test)]
    pub(crate) fn replace_materialised_joint_selection_for_test(
        mut self,
        selection: MaterialisedSelectionV1,
    ) -> Self {
        self.joint_selection = Some(selection);
        self
    }

    pub(crate) fn with_families(mut self, families: Vec<FamilyDeclarationV2>) -> Self {
        self.families = families;
        self
    }

    pub fn with_point_presentations(
        mut self,
        roots: Vec<PointPresentationRootV1>,
        targets: Vec<PointPresentationTargetV1>,
    ) -> Self {
        self.presentation_roots = roots;
        self.presentation_targets = targets;
        self
    }

    pub(crate) fn with_field_declarations(
        mut self,
        field: FieldDeclarationsV1,
        outputs: Vec<ProgramFieldOutputBindingV1>,
    ) -> Self {
        self.field = field;
        self.field_outputs = outputs;
        self
    }

    pub fn compile(self) -> Result<CompiledProgram<Evaluation>, ProgramCompileError> {
        self.compile_with_prior(None, false)
    }

    fn compile_with_prior(
        mut self,
        previous: Option<PriorCompilationV1<'_, Evaluation>>,
        expanded_material_rows: bool,
    ) -> Result<CompiledProgram<Evaluation>, ProgramCompileError> {
        computed_assignment::assign_preference(
            &mut self.targets,
            self.assignment
                .as_ref()
                .map(ComputedSelectionPolicyV1::legacy_order),
        )?;
        let epoch = prepare_program(self, expanded_material_rows, previous)?;
        Ok(CompiledProgram {
            owner_generation: Shared::new(epoch),
        })
    }

    fn assignment_budget(&self) -> u64 {
        #[cfg(test)]
        if let Some(budget) = self.computed_budget {
            return budget;
        }
        computed_assignment::EXECUTION_NODE_LIMIT_V1
    }
}

/// Concrete monomorphized Program boundary for package/WASM lowering. The
/// generic form remains an internal test seam; package code binds only this
/// code-owned evaluator union.
pub(crate) type CoreProgramV1 = Program<CoreProgramEvaluatorsV1>;

/// Mutable cold-edge builder for the one concrete Core Program IR.
///
/// Every pushed value is already an actual Program declaration type. This
/// builder owns no transport tags, names, client taxonomy, or second graph;
/// compilation moves the concrete Program directly into the existing atomic
/// compiler.
pub(crate) struct CoreProgramDraftV1 {
    program: CoreProgramV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoreProgramDraftErrorV1 {
    JointSelectionAlreadyDeclared,
}

impl CoreProgramDraftV1 {
    pub(crate) fn new() -> Self {
        Self {
            program: Program::new(
                Vec::new(),
                Vec::new(),
                ObservationGroup::new(ObservationGroupId::new(0), Vec::new()),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                ConstraintSet::new(Vec::new(), Vec::new()),
                Vec::new(),
                CoreProgramEvaluatorsV1,
            ),
        }
    }

    pub(crate) fn push_source(&mut self, source: Source) {
        self.program.sources.push(source);
    }

    pub(crate) fn push_target(&mut self, target: Target) {
        self.program.targets.push(target);
    }

    pub(crate) fn set_reference_inputs(&mut self, inputs: Vec<(SurfaceInputPortId, Srgb8)>) {
        self.program.reference_inputs = Some(inputs);
    }

    pub(crate) fn set_relation_reference_paints(&mut self, paints: Vec<(TargetId, Srgb8)>) {
        self.program.relation_reference_paints = Some(paints);
    }

    pub(crate) fn set_assignment(&mut self, order: Vec<TargetId>) {
        self.program.assignment = Some(ComputedSelectionPolicyV1::Ordered(order));
    }

    pub(crate) fn set_reference_composition(&mut self, targets: Vec<TargetId>) {
        self.program.assignment = Some(ComputedSelectionPolicyV1::ReferenceComposition(targets));
    }

    pub(crate) fn set_composition(&mut self, legacy_reference_order: Vec<TargetId>) {
        self.program.assignment = Some(ComputedSelectionPolicyV1::AuthoredComposition {
            legacy_reference_order,
        });
    }

    pub(crate) fn push_family(&mut self, family: FamilyDeclarationV2) {
        self.program.families.push(family);
    }

    pub(crate) fn set_materialised_joint_selection(
        &mut self,
        selection: MaterialisedSelectionV1,
    ) -> Result<(), CoreProgramDraftErrorV1> {
        if self.program.joint_selection.is_some() {
            return Err(CoreProgramDraftErrorV1::JointSelectionAlreadyDeclared);
        }
        self.program.joint_selection = Some(selection);
        Ok(())
    }

    pub(crate) fn push_surface_input_port(&mut self, input: SurfaceInputPortId) {
        self.program
            .observation_group
            .surface_input_ports
            .push(input);
    }

    pub(crate) fn push_opacity_input(&mut self, opacity: OpacityInput) {
        self.program.opacities.push(opacity);
    }

    pub(crate) fn push_paint(&mut self, paint: Paint) {
        self.program.paints.push(paint);
    }

    pub(crate) fn push_surface(&mut self, surface: Surface) {
        self.program.surfaces.push(surface);
    }

    pub(crate) fn push_occurrence(&mut self, occurrence: Occurrence) {
        self.program.occurrences.push(occurrence);
    }

    pub(crate) fn push_point_presentation_root(&mut self, root: PointPresentationRootV1) {
        self.program.presentation_roots.push(root);
    }

    pub(crate) fn push_point_presentation_target(&mut self, target: PointPresentationTargetV1) {
        self.program.presentation_targets.push(target);
    }

    #[expect(
        dead_code,
        reason = "V7 field capability staged infrastructure; consumed by the C7e field-effect lowering in the next slice"
    )]
    pub(crate) fn push_field_input(&mut self, input: FieldInputDeclarationV1) {
        self.program.field.push_input(input);
    }

    #[expect(
        dead_code,
        reason = "V7 field capability staged infrastructure; consumed by the C7e field-effect lowering in the next slice"
    )]
    pub(crate) fn push_field_operator(&mut self, operator: FieldOperatorDeclarationV1) {
        self.program.field.push_operator(operator);
    }

    #[expect(
        dead_code,
        reason = "V7 field capability staged infrastructure; consumed by the C7e field-effect lowering in the next slice"
    )]
    pub(crate) fn push_field_output(&mut self, output: ProgramFieldOutputBindingV1) {
        self.program.field_outputs.push(output);
    }

    pub(crate) fn push_hard_constraint(
        &mut self,
        constraint: ConstraintInvocation<CoreProgramConstraintInvocationV1, HardModeV1>,
    ) {
        self.program.constraints.hard.push(constraint);
    }

    pub(crate) fn push_exact_intrinsic_relation_hard(
        &mut self,
        id: ConstraintId,
        relation: DirectedRelationV1<TargetId>,
    ) {
        self.program
            .constraints
            .hard
            .push(ConstraintInvocation::exact_intrinsic_relation_hard(
                id, relation,
            ));
    }

    pub(crate) fn push_exact_intrinsic_unary_hard(
        &mut self,
        id: ConstraintId,
        target: TargetId,
        expected: Srgb8,
    ) {
        self.program
            .constraints
            .hard
            .push(ConstraintInvocation::exact_intrinsic_unary_hard(
                id, target, expected,
            ));
    }

    pub(crate) fn push_intrinsic_family_membership_hard(
        &mut self,
        id: ConstraintId,
        target: TargetId,
        family: FamilyId,
    ) {
        self.program
            .constraints
            .hard
            .push(ConstraintInvocation::intrinsic_family_membership_hard(
                id, target, family,
            ));
    }

    pub(crate) fn push_intrinsic_family_membership_report_only(
        &mut self,
        id: ConstraintId,
        target: TargetId,
        family: FamilyId,
    ) {
        self.program.constraints.report_only.push(
            ConstraintInvocation::intrinsic_family_membership_report_only(id, target, family),
        );
    }

    pub(crate) fn push_exact_visible_relation_hard(
        &mut self,
        id: ConstraintId,
        relation: DirectedRelationV1<OccurrenceId>,
    ) {
        self.program
            .constraints
            .hard
            .push(ConstraintInvocation::exact_visible_relation_hard(
                id, relation,
            ));
    }

    pub(crate) fn push_exact_intrinsic_distinction_hard(
        &mut self,
        id: ConstraintId,
        relation: DirectedRelationV1<TargetId>,
    ) {
        self.program
            .constraints
            .hard
            .push(ConstraintInvocation::exact_intrinsic_distinction_hard(
                id, relation,
            ));
    }

    pub(crate) fn push_exact_visible_distinction_hard(
        &mut self,
        id: ConstraintId,
        relation: DirectedRelationV1<OccurrenceId>,
    ) {
        self.program
            .constraints
            .hard
            .push(ConstraintInvocation::exact_visible_distinction_hard(
                id, relation,
            ));
    }

    pub(crate) fn push_intrinsic_family_category_relation_hard(
        &mut self,
        id: ConstraintId,
        relation: DirectedRelationV1<TargetId>,
        family: FamilyId,
    ) {
        self.program.constraints.hard.push(
            ConstraintInvocation::intrinsic_family_category_relation_hard(id, relation, family),
        );
    }

    pub(crate) fn push_report_constraint(
        &mut self,
        constraint: ConstraintInvocation<CoreProgramConstraintInvocationV1, ReportModeV1>,
    ) {
        self.program.constraints.report_only.push(constraint);
    }

    pub(crate) fn push_declared_srgb8_clean_set_hard(
        &mut self,
        id: ConstraintId,
        target: PointPresentationTargetV1,
    ) {
        self.program
            .constraints
            .hard
            .push(ConstraintInvocation::declared_srgb8_clean_set_hard(
                id, target,
            ));
    }

    pub(crate) fn push_declared_srgb8_clean_set_report_only(
        &mut self,
        id: ConstraintId,
        target: PointPresentationTargetV1,
    ) {
        self.program.constraints.report_only.push(
            ConstraintInvocation::declared_srgb8_clean_set_report_only(id, target),
        );
    }

    #[cfg(test)]
    pub(crate) fn push_declared_srgb8_clean_set_final_recheck_mutant(
        &mut self,
        id: ConstraintId,
        target: PointPresentationTargetV1,
    ) {
        self.program
            .constraints
            .hard
            .push(ConstraintInvocation::declared_srgb8_clean_set_final_recheck_mutant(id, target));
    }

    pub(crate) fn push_output(&mut self, output: OutputBinding) {
        self.program.outputs.push(output);
    }

    pub(crate) fn compile_after_anchor_change(
        self,
        previous: &CompiledCoreProgramV1,
        session: &Session<ProgramSessionPlan<CoreProgramEvaluatorsV1>>,
    ) -> Result<CompiledCoreProgramV1, ProgramCompileError> {
        let verified = match session.state().current_verified() {
            Some(ProgramVerifiedOutcomeV1::Computed(value)) if previous.owns_session(session) => {
                Some(value)
            }
            _ => None,
        };
        let previous = &previous.owner_generation;
        self.program
            .compile_with_prior(Some((previous, verified)), previous.expanded_material_rows)
    }

    pub(crate) fn compile_expanded_material_rows(
        self,
    ) -> Result<CompiledCoreProgramV1, ProgramCompileError> {
        self.program.compile_with_prior(None, true)
    }

    pub(crate) fn compile(self) -> Result<CompiledCoreProgramV1, ProgramCompileError> {
        self.program.compile()
    }
}

/// Atomic compile failure. No executable partial graph escapes.
#[derive(Debug, PartialEq, Eq)]
pub enum ProgramCompileError {
    InvalidComputedAssignment(computed_assignment::ComputedAdmissionErrorV1),
    DuplicateSource {
        source: SourceId,
    },
    DuplicateTarget {
        target: TargetId,
    },
    DuplicateFamily {
        family: FamilyId,
    },
    UnusedFamily {
        family: FamilyId,
    },
    MissingFixedSource {
        target: TargetId,
        source: SourceId,
    },
    DuplicateOpacityInput {
        input: OpacityInputId,
    },
    DuplicateSurfaceInputPort {
        input: SurfaceInputPortId,
    },
    UnusedSurfaceInputPort {
        input: SurfaceInputPortId,
    },
    DuplicateSurfaceInputBinding {
        input: SurfaceInputPortId,
        first: SurfaceId,
        duplicate: SurfaceId,
    },
    DuplicatePaint {
        paint: PaintId,
    },
    DuplicateSurface {
        surface: SurfaceId,
    },
    DuplicateOccurrence {
        occurrence: OccurrenceId,
    },
    MissingPaintTarget {
        paint: PaintId,
        target: TargetId,
    },
    MissingPaintSource {
        paint: PaintId,
        source: PaintId,
    },
    MissingPaintOpacityInput {
        paint: PaintId,
        input: OpacityInputId,
    },
    MissingSurfaceInputPort {
        surface: SurfaceId,
        input: SurfaceInputPortId,
    },
    MissingSurfaceOccurrence {
        surface: SurfaceId,
        occurrence: OccurrenceId,
    },
    MissingOccurrencePaint {
        occurrence: OccurrenceId,
        paint: PaintId,
    },
    MissingOccurrenceBackdrop {
        occurrence: OccurrenceId,
        surface: SurfaceId,
    },
    DuplicatePresentationRoot {
        root: PresentationRootId,
    },
    MissingPresentationRootOccurrence {
        root: PresentationRootId,
        occurrence: OccurrenceId,
    },
    PresentationRootConsumedDownstream {
        root: PresentationRootId,
        occurrence: OccurrenceId,
    },
    UnusedPresentationRoot {
        root: PresentationRootId,
    },
    DuplicatePointPresentationTarget {
        root: PresentationRootId,
        occurrence: OccurrenceId,
    },
    MissingPointPresentationRoot {
        root: PresentationRootId,
    },
    MissingPointPresentationOccurrence {
        root: PresentationRootId,
        occurrence: OccurrenceId,
    },
    PointPresentationOccurrenceOutsideRootAncestry {
        root: PresentationRootId,
        terminal: OccurrenceId,
        occurrence: OccurrenceId,
    },
    PaintCycle {
        paints: Vec<PaintId>,
    },
    RenderCycle {
        surfaces: Vec<SurfaceId>,
        occurrences: Vec<OccurrenceId>,
    },
    OpacityOutOfDomain {
        input: OpacityInputId,
    },
    DuplicateTargetCandidate {
        target: TargetId,
        candidate: TargetCandidateId,
    },
    DuplicateTargetCandidateValue {
        target: TargetId,
        first: TargetCandidateId,
        duplicate: TargetCandidateId,
        value: EncodedPointPaintValueV1,
    },
    UnconstrainedFiniteTarget {
        target: TargetId,
    },
    DisconnectedFiniteTargets,
    UnassessedOutput {
        output: OutputSlotId,
        paint: PaintId,
    },
    MissingJointSelection,
    JointSelectionWithoutTargets,
    JointStateDuplicateTarget {
        state: usize,
        target: TargetId,
    },
    JointStateMissingTarget {
        state: usize,
        target: TargetId,
    },
    JointStateUnknownTarget {
        state: usize,
        target: TargetId,
    },
    JointStateUnknownCandidate {
        state: usize,
        target: TargetId,
        candidate: TargetCandidateId,
    },
    InvalidJointOrder(FiniteJointOrderErrorV1),
    EmptyObservationGroup {
        group: ObservationGroupId,
    },
    EmptyOccurrenceSet,
    EmptyConstraintSet,
    EmptyOutputSet,
    DuplicateConstraint {
        constraint: ConstraintId,
    },
    MissingConstraintOccurrence {
        constraint: ConstraintId,
        occurrence: OccurrenceId,
    },
    MissingIntrinsicUnaryTarget {
        constraint: ConstraintId,
        target: TargetId,
    },
    MissingConstraintFamily {
        constraint: ConstraintId,
        family: FamilyId,
    },
    MissingIntrinsicRelationReference {
        constraint: ConstraintId,
        reference: TargetId,
    },
    MissingIntrinsicRelationCandidate {
        constraint: ConstraintId,
        candidate: TargetId,
    },
    MissingVisibleRelationReference {
        constraint: ConstraintId,
        reference: OccurrenceId,
    },
    MissingVisibleRelationCandidate {
        constraint: ConstraintId,
        candidate: OccurrenceId,
    },
    SolverDependentIntrinsicRelationReference {
        constraint: ConstraintId,
        reference: TargetId,
    },
    SolverDependentVisibleRelationReference {
        constraint: ConstraintId,
        reference: OccurrenceId,
        target: TargetId,
    },
    MissingConstraintPresentationTarget {
        constraint: ConstraintId,
        root: PresentationRootId,
        occurrence: OccurrenceId,
    },
    DuplicateOutputSlot {
        output: OutputSlotId,
    },
    MissingOutputPaint {
        output: OutputSlotId,
        paint: PaintId,
    },
    Field(FieldProgramCompileErrorV1),
    ResourceExhausted,
    InternalInvariant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompiledConstraintModeV1 {
    Hard,
    ReportOnly,
}

impl CompiledConstraintModeV1 {
    const fn rejects_candidate(self) -> bool {
        matches!(self, Self::Hard)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProgramEvaluationPhaseV1 {
    Hard,
    ReportOnly,
}

impl ProgramEvaluationPhaseV1 {
    /// Phase separation prevents diagnostics from mutating evaluator state
    /// before any hard decision in the same authority scope is frozen.
    const fn includes(self, mode: CompiledConstraintModeV1) -> bool {
        match self {
            Self::Hard => mode.rejects_candidate(),
            Self::ReportOnly => !mode.rejects_candidate(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompiledConstraintPhasesV1 {
    hard: bool,
    report_only: bool,
}

impl CompiledConstraintPhasesV1 {
    fn from_authored<Invocation>(constraints: &ConstraintSet<Invocation>) -> Self {
        Self {
            hard: !constraints.hard.is_empty(),
            report_only: !constraints.report_only.is_empty(),
        }
    }

    const fn contains(self, phase: ProgramEvaluationPhaseV1) -> bool {
        match phase {
            ProgramEvaluationPhaseV1::Hard => self.hard,
            ProgramEvaluationPhaseV1::ReportOnly => self.report_only,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DeclaredSrgb8CleanSetV1 {
    classifier: ExactNominalSrgb8CleanSetV2,
    #[cfg(test)]
    final_recheck_mutant: bool,
}

impl DeclaredSrgb8CleanSetV1 {
    const fn package_pinned() -> Self {
        Self {
            classifier: ExactNominalSrgb8CleanSetV2,
            #[cfg(test)]
            final_recheck_mutant: false,
        }
    }

    #[cfg(test)]
    const fn final_recheck_mutant() -> Self {
        Self {
            classifier: ExactNominalSrgb8CleanSetV2,
            final_recheck_mutant: true,
        }
    }

    fn forces_absent_mutation(self) -> bool {
        #[cfg(test)]
        if self.final_recheck_mutant {
            return CLEAN_SET_FINAL_RECHECK_MUTANT_CALLS.with(|calls| {
                let previous = calls.get();
                calls.set(previous + 1);
                previous != 0
            });
        }
        false
    }
}

#[cfg(test)]
std::thread_local! {
    static CLEAN_SET_FINAL_RECHECK_MUTANT_CALLS: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompiledIntrinsicRelationEndpointV1 {
    target_id: TargetId,
    target: CompiledPaintInputSlotV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompiledVisibleRelationEndpointV1 {
    occurrence: OccurrenceId,
    slot: CompiledOccurrenceSlotV1,
    occurrence_context_index: usize,
}

enum CompiledProgramConstraintBodyV1<Invocation> {
    VisibleUnary {
        occurrence: OccurrenceId,
        slot: CompiledOccurrenceSlotV1,
        occurrence_context_index: usize,
        invocation: Invocation,
    },
    IntrinsicUnary {
        target_id: TargetId,
        target: CompiledPaintInputSlotV1,
        invocation: CompiledCoreIntrinsicUnaryInvocationV1,
    },
    IntrinsicRelation {
        reference: CompiledIntrinsicRelationEndpointV1,
        candidates: Box<[CompiledIntrinsicRelationEndpointV1]>,
        invocation: CompiledCoreRelationInvocationV1,
    },
    VisibleRelation {
        reference: CompiledVisibleRelationEndpointV1,
        candidates: Box<[CompiledVisibleRelationEndpointV1]>,
        invocation: CompiledCoreRelationInvocationV1,
    },
    ComputedVisibleRelation {
        occurrences: Box<[CompiledVisibleRelationEndpointV1]>,
        hierarchy: CompiledTonalHierarchyV1,
    },
    PointPresentation {
        presentation_ordinal: usize,
        terminal: OccurrenceId,
        convention: DeclaredSrgb8CleanSetV1,
    },
}

struct CompiledPointConstraint<Invocation> {
    derived_from_reference: bool,
    same_pixel_input: Option<usize>,
    id: ConstraintId,
    mode: CompiledConstraintModeV1,
    body: CompiledProgramConstraintBodyV1<Invocation>,
}

fn compiled_relation_member_count<Invocation>(
    constraint: &CompiledPointConstraint<Invocation>,
) -> usize {
    match &constraint.body {
        CompiledProgramConstraintBodyV1::IntrinsicRelation { candidates, .. } => candidates.len(),
        CompiledProgramConstraintBodyV1::VisibleRelation { candidates, .. } => candidates.len(),
        CompiledProgramConstraintBodyV1::ComputedVisibleRelation { occurrences, .. } => {
            occurrences.len() - 1
        }
        CompiledProgramConstraintBodyV1::VisibleUnary { .. }
        | CompiledProgramConstraintBodyV1::IntrinsicUnary { .. }
        | CompiledProgramConstraintBodyV1::PointPresentation { .. } => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompiledOutputBinding {
    output: OutputSlotId,
    paint_id: PaintId,
    paint: CompiledPaintSlotV1,
}

/// Сминченная компилятором точная корреляция одного выхода Program и одной
/// моделируемой point-presentation цели.
///
/// Закрытые поля не дают подделать ordinal. Номинальные ID сохранены рядом,
/// чтобы hot path повторно проверял их без поиска. Само значение не доказывает
/// owner generation: enclosing owner обязан атомарно сминтить его и удержать
/// [`ProgramOwnerLeaseV1`] из той же [`CompiledProgram`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CompiledPointOutputPresentationV1 {
    output_ordinal: usize,
    output: OutputSlotId,
    paint: PaintId,
    presentation_ordinal: usize,
    root: PresentationRootId,
    terminal: OccurrenceId,
    occurrence: OccurrenceId,
    context: AppearanceContextId,
}

impl CompiledPointOutputPresentationV1 {
    pub(crate) const fn output_ordinal(self) -> usize {
        self.output_ordinal
    }

    pub(crate) const fn output(self) -> OutputSlotId {
        self.output
    }

    pub(crate) const fn paint(self) -> PaintId {
        self.paint
    }

    pub(crate) const fn presentation_ordinal(self) -> usize {
        self.presentation_ordinal
    }

    pub(crate) const fn root(self) -> PresentationRootId {
        self.root
    }

    pub(crate) const fn terminal(self) -> OccurrenceId {
        self.terminal
    }

    pub(crate) const fn occurrence(self) -> OccurrenceId {
        self.occurrence
    }

    pub(crate) const fn context(self) -> AppearanceContextId {
        self.context
    }
}

/// Cold-ошибка binding до допуска point output в hot path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointOutputPresentationBindErrorV1 {
    /// Авторский output отсутствует в compiled output table.
    MissingOutput {
        /// Неизвестный output ID.
        output: OutputSlotId,
    },
    /// Авторская point-presentation цель отсутствует в compiled graph.
    MissingPresentationTarget {
        /// Root, в котором ожидалась цель.
        root: PresentationRootId,
        /// Occurrence, который должен быть доступен из root.
        occurrence: OccurrenceId,
    },
    /// Output и point-presentation цель ссылаются на разные Paint.
    SubjectPaintMismatch {
        /// Авторский output ID.
        output: OutputSlotId,
        /// Paint, связанный с output.
        output_paint: PaintId,
        /// Авторский presentation root.
        root: PresentationRootId,
        /// Авторский presentation occurrence.
        occurrence: OccurrenceId,
        /// Paint, физически представленный occurrence.
        subject_paint: PaintId,
    },
    /// Нарушен закрытый compiled-инвариант после успешной валидации Draft.
    InternalInvariant,
    /// Публичный attachment запросил промежуточную, а не terminal occurrence.
    NonTerminalTarget {
        /// Root, относительно которого проверялась target.
        root: PresentationRootId,
        /// Терминальная occurrence этого root.
        terminal: OccurrenceId,
        /// Запрошенная промежуточная occurrence.
        occurrence: OccurrenceId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompiledOccurrenceContextV1 {
    occurrence: OccurrenceId,
    slot: CompiledOccurrenceSlotV1,
    context: AppearanceContextId,
}

fn coordinate_pair_matches<Left: PartialEq, Right: PartialEq>(
    expected_left: &Left,
    expected_right: &Right,
    actual_left: &Left,
    actual_right: &Right,
) -> bool {
    expected_left == actual_left && expected_right == actual_right
}

#[cfg(test)]
pub(crate) fn compiled_occurrence_coordinate_pair_matches_for_test<
    Left: PartialEq,
    Right: PartialEq,
>(
    expected_left: Left,
    expected_right: Right,
    actual_left: Left,
    actual_right: Right,
) -> bool {
    coordinate_pair_matches(&expected_left, &expected_right, &actual_left, &actual_right)
}

struct CompiledObservationGroupV1 {
    id: ObservationGroupId,
    schema: CanonicalObservationSchemaV1,
}

struct CompiledPointPresentationV1 {
    root: PresentationRootId,
    terminal: OccurrenceId,
    target: OccurrenceId,
    absence_release: PointOccurrenceAbsenceReleaseV1,
    path: CompiledPointPresentationPathV1,
}

struct CompiledPointPresentationsV1 {
    entries: Box<[CompiledPointPresentationV1]>,
    steps_per_case: usize,
}

impl CompiledPointPresentationsV1 {
    fn iter(&self) -> impl ExactSizeIterator<Item = &CompiledPointPresentationV1> {
        self.entries.iter()
    }

    const fn len(&self) -> usize {
        self.entries.len()
    }

    const fn steps_per_case(&self) -> usize {
        self.steps_per_case
    }
}

struct CompiledFiniteTargetV1 {
    binding: CompiledPaintInputSlotV1,
    candidates: Box<[EncodedPointPaintValueV1]>,
}

struct CompiledFiniteTargetsV1 {
    first: CompiledFiniteTargetV1,
    rest: Box<[CompiledFiniteTargetV1]>,
}

impl CompiledFiniteTargetsV1 {
    fn iter(&self) -> impl Iterator<Item = &CompiledFiniteTargetV1> {
        std::iter::once(&self.first).chain(self.rest.iter())
    }

    fn len(&self) -> usize {
        self.rest.len() + 1
    }
}

mod admitted_compiled_joint_space {
    use super::*;

    pub(super) enum AdmissionErrorV1 {
        Authored(FiniteJointOrderErrorV1),
        ResourceExhausted,
        InternalInvariant,
    }

    pub(super) struct AdmittedCompiledJointSpaceV1 {
        targets: CompiledFiniteTargetsV1,
        order: AdmittedFiniteJointOrderV1,
    }

    pub(super) struct AdmittedCompiledJointStateV1<'space> {
        index: usize,
        targets: &'space CompiledFiniteTargetsV1,
        tuple: &'space [FiniteDomainOrdinalV1],
    }

    impl AdmittedCompiledJointSpaceV1 {
        pub(super) fn admit(
            targets: CompiledFiniteTargetsV1,
            authored: Vec<Vec<FiniteDomainOrdinalV1>>,
        ) -> Result<Self, AdmissionErrorV1> {
            let remaining_target_count = targets.len() - 1;
            let mut target_dimensions = targets.iter();
            let first = target_dimensions
                .next()
                .and_then(|target| NonZeroUsize::new(target.candidates.len()))
                .ok_or(AdmissionErrorV1::InternalInvariant)?;
            let mut rest = Vec::new();
            rest.try_reserve_exact(remaining_target_count)
                .map_err(|_| AdmissionErrorV1::ResourceExhausted)?;
            for target in target_dimensions {
                rest.push(
                    NonZeroUsize::new(target.candidates.len())
                        .ok_or(AdmissionErrorV1::InternalInvariant)?,
                );
            }
            let cardinalities =
                NonEmptyFiniteDomainCardinalitiesV1::new(first, rest.into_boxed_slice());
            let order = match admit_finite_joint_order_v1(&cardinalities, authored) {
                Ok(order) => order,
                Err(FiniteJointOrderAdmissionErrorV1::Authored(error)) => {
                    return Err(AdmissionErrorV1::Authored(error));
                }
                Err(FiniteJointOrderAdmissionErrorV1::ResourceExhausted) => {
                    return Err(AdmissionErrorV1::ResourceExhausted);
                }
                Err(FiniteJointOrderAdmissionErrorV1::InternalInvariant) => {
                    return Err(AdmissionErrorV1::InternalInvariant);
                }
            };
            Ok(Self { targets, order })
        }

        pub(super) fn state_count(&self) -> usize {
            self.order.state_count()
        }

        pub(super) fn states(&self) -> impl Iterator<Item = AdmittedCompiledJointStateV1<'_>> {
            self.order
                .tuples()
                .enumerate()
                .map(|(index, tuple)| AdmittedCompiledJointStateV1 {
                    index,
                    targets: &self.targets,
                    tuple,
                })
        }
    }

    impl AdmittedCompiledJointStateV1<'_> {
        pub(super) fn index(&self) -> usize {
            self.index
        }

        pub(super) fn assignments(
            &self,
        ) -> impl Iterator<Item = (&CompiledFiniteTargetV1, EncodedPointPaintValueV1)> {
            self.targets
                .iter()
                .zip(self.tuple)
                .map(|(target, ordinal)| {
                    let candidate = target.candidates[ordinal.index()];
                    (target, candidate)
                })
        }
    }
}

use admitted_compiled_joint_space::{
    AdmissionErrorV1 as CompiledJointSpaceAdmissionErrorV1, AdmittedCompiledJointSpaceV1,
    AdmittedCompiledJointStateV1,
};

enum CompiledTargetSelectionV1 {
    FixedOnly,
    Computed(ComputedSelectionV1),
    Finite {
        release_identity: SelectionReleaseIdentityV1,
        space: AdmittedCompiledJointSpaceV1,
    },
}

impl CompiledTargetSelectionV1 {
    fn state_count(&self) -> usize {
        match self {
            Self::FixedOnly => 1,
            Self::Computed(_) => 1,
            Self::Finite { space, .. } => space.state_count(),
        }
    }

    const fn release_identity(&self) -> Option<SelectionReleaseIdentityV1> {
        match self {
            Self::FixedOnly => None,
            Self::Computed(_) => None,
            Self::Finite {
                release_identity, ..
            } => Some(*release_identity),
        }
    }
}

struct ProgramEpochV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    content_identity: ProgramOwnerIdentityV1,
    // The authoring compiler expanded a byte coordinate into ordinary V3 occurrences.
    // The request keeps the field-table budget even though observations now carry only x.
    expanded_material_rows: bool,
    evaluator: Evaluation,
    families: Box<[FamilyDeclarationV2]>,
    required_family_releases: Box<[crate::family::SemanticFamilyReleaseIdV2]>,
    graph: CompiledAppearanceGraph,
    binding_template: AdmittedAppearanceBindings,
    material_ports: Box<[OpacityInputId]>,
    projected_origins: Box<[(OccurrenceId, OccurrenceId)]>,
    // Retain authored canonical inputs for lazy private continuous preparation.
    // The established ordered path still evaluates only its byte reference.
    reference_inputs: Option<Box<[(SurfaceInputPortId, Srgb8)]>>,
    observation_group: CompiledObservationGroupV1,
    occurrence_contexts: Box<[CompiledOccurrenceContextV1]>,
    // Полная таблица контекстов Occurrence сохраняется для presentation binding;
    // расположенная выше `occurrence_contexts` уплотнена для индексации constraint-cell.
    presentation_occurrence_contexts: Box<[CompiledOccurrenceContextV1]>,
    constraints: Box<[CompiledPointConstraint<ProgramConstraintInvocationOf<Evaluation>>]>,
    constraint_phases: CompiledConstraintPhasesV1,
    relation_members_per_case: usize,
    tonal_hierarchy_pairs_per_case: usize,
    point_presentations: CompiledPointPresentationsV1,
    outputs: Box<[CompiledOutputBinding]>,
    #[expect(
        dead_code,
        reason = "V7 field capability staged infrastructure; consumed by the C7e field-effect lowering in the next slice"
    )]
    field: CompiledFieldProgramV1,
    target_selection: CompiledTargetSelectionV1,
}

impl<E: ProgramConstraintEvaluatorSetV1> ProgramEpochV1<E> {
    fn original_emission(&self, origin: OccurrenceId) -> OccurrenceId {
        self.projected_origins
            .binary_search_by_key(&origin, |entry| entry.0)
            .map_or(origin, |index| self.projected_origins[index].1)
    }

    fn relation_radii(
        &self,
        same_pixel: bool,
        a: &crate::appearance::ResolvedOccurrence,
        b: &crate::appearance::ResolvedOccurrence,
    ) -> [u8; 2] {
        if same_pixel
            && (self.projected_origins.is_empty()
                || self.original_emission(a.emission_origin())
                    == self.original_emission(b.emission_origin()))
        {
            [0; 2]
        } else {
            a.comparison_radii(b)
        }
    }

    fn bind_materials(
        &self,
        bindings: &mut AdmittedAppearanceBindings,
        observation: &RevisionBoundObservationV1,
    ) -> Result<(), BindingError> {
        let values = observation
            .materials()
            .map(AsRef::as_ref)
            .unwrap_or_default();
        if self.material_ports.len() != values.len() {
            return Err(BindingError::IncompatibleAdmittedBindings);
        }
        if let CompiledTargetSelectionV1::Computed(selection) = &self.target_selection {
            selection.bind_preferred_materials(bindings)?;
        }
        for (&port, &alpha) in self.material_ports.iter().zip(values) {
            bindings.set_opacity(port, alpha)?;
        }
        Ok(())
    }

    fn authored_materials(
        &self,
        observation: &RevisionBoundObservationV1,
        case: crate::observation::PhysicalValuesV1<'_>,
        inputs: &[usize],
    ) -> bool {
        let values = observation
            .materials()
            .map(AsRef::as_ref)
            .unwrap_or_default();
        inputs.iter().all(|&input| {
            let port = self.material_ports[input];
            let alpha = case.material.map_or(values[input], |material| {
                material.opacity(port, values[input])
            });
            self.binding_template.opacity_bits(port) == Some(alpha.bits())
        })
    }
}

/// Strong pin одной точной compiled generation Program. Транзакция получает
/// его через upgrade слабой связи Session plan; enclosing cold owner также
/// может клонировать его прямо из [`CompiledProgram`]. Вложенная эпоха никогда
/// не становится независимо распространяемым API.
pub(crate) struct ProgramOwnerLeaseV1<Evaluation>(Shared<ProgramEpochV1<Evaluation>>)
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy;

/// Fully validated immutable Program, not yet attached to runtime.
pub struct CompiledProgram<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    owner_generation: Shared<ProgramEpochV1<Evaluation>>,
}

pub(crate) type CompiledCoreProgramV1 = CompiledProgram<CoreProgramEvaluatorsV1>;

impl<Evaluation> Clone for CompiledProgram<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    fn clone(&self) -> Self {
        Self {
            owner_generation: Shared::clone(&self.owner_generation),
        }
    }
}

impl<Evaluation> CompiledProgram<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    pub fn observation_group_id(&self) -> ObservationGroupId {
        self.owner_generation.observation_group.id
    }

    /// Контентный адрес Program в границах текущей схемы identity.
    ///
    /// Opaque ID и порядок неупорядоченных объявлений исключены; явный joint
    /// order входит в адрес. Адрес не подтверждает поколение владельца и не
    /// заменяет revision-bound evidence.
    pub(crate) fn content_identity(&self) -> ProgramOwnerIdentityV1 {
        self.owner_generation.content_identity
    }

    /// Bind the validated, canonical port mappings before the epoch is shared with any session.
    /// Every subsequent verification then carries the address of the complete declaration.
    pub(crate) fn bind_material_coordinate_identity(
        &mut self,
        bindings: &[u8],
        bounded: bool,
    ) -> Result<(), ProgramCompileError> {
        let epoch = Shared::get_mut(&mut self.owner_generation)
            .ok_or(ProgramCompileError::InternalInvariant)?;
        let ProgramOwnerIdentityV1::Computed(identity) = &mut epoch.content_identity else {
            return Err(ProgramCompileError::InternalInvariant);
        };
        let mut digest = crate::sha256::Hasher::new();
        digest.update(if bounded {
            b"labcolors/material-field/v2\0"
        } else {
            b"labcolors/material-field/v1\0"
        });
        digest.update(&identity.0);
        digest.update(bindings);
        *identity = ComputedIdentityV1(*digest.finalize().as_bytes());
        Ok(())
    }

    pub(crate) fn raster_adjustable_uses(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let owner = &self.owner_generation;
        let sources = match &owner.target_selection {
            CompiledTargetSelectionV1::Computed(selection) => selection.raster_adjustable_sources(),
            _ => Default::default(),
        };
        owner
            .presentation_occurrence_contexts
            .iter()
            .filter_map(move |context| {
                let id = context.occurrence;
                let input = owner.graph.occurrence_source_input(id)?;
                sources.get(&input).map(|&target| (target, id.value()))
            })
    }

    pub(crate) fn raster_pigments(&self) -> Vec<(u32, std::sync::Arc<[crate::Srgb8]>)> {
        match &self.owner_generation.target_selection {
            CompiledTargetSelectionV1::Computed(selection) => selection.raster_pigments(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn raster_opacities(&self) -> crate::program_wire::RasterOpacityDomains {
        match &self.owner_generation.target_selection {
            CompiledTargetSelectionV1::Computed(selection) => selection.raster_opacities(),
            _ => Default::default(),
        }
    }

    pub(crate) fn material_ports(&self) -> &[OpacityInputId] {
        &self.owner_generation.material_ports
    }

    pub(crate) fn selection_release_identity(&self) -> Option<SelectionReleaseIdentityV1> {
        self.owner_generation.target_selection.release_identity()
    }

    pub(crate) fn accepts_material_coordinate(
        &self,
        varies: impl Fn(OpacityInputId) -> bool,
    ) -> bool {
        matches!(&self.owner_generation.target_selection, CompiledTargetSelectionV1::Computed(selection)
            if selection.supports_material_coordinate(&varies))
            && self.has_scalar_material_outputs(&varies)
    }

    pub(crate) fn accepts_registered_materials(
        &self,
        varies: impl Fn(OpacityInputId) -> bool,
    ) -> bool {
        let epoch = &self.owner_generation;
        // The authored reference is bound once. Each observed spatial case evaluates
        // the current backdrop and its A8 coat together. Only shared pigment exposure
        // still requires one opacity decision for the whole physical target.
        matches!(&epoch.target_selection, CompiledTargetSelectionV1::Computed(selection)
            if selection.supports_registered_exposure(&epoch.graph, &varies))
            && self.has_scalar_material_outputs(&varies)
    }

    fn has_scalar_material_outputs(&self, varies: &impl Fn(OpacityInputId) -> bool) -> bool {
        let epoch = &self.owner_generation;
        self.point_presentation_count() == 0
            && epoch
                .outputs
                .iter()
                .all(|output| !epoch.graph.paint_reads_opacity(output.paint, varies))
    }

    pub(crate) fn independent_material_surfaces(
        &self,
        spatial: impl Fn(usize) -> bool,
        byte: impl Fn(OpacityInputId) -> bool,
    ) -> bool {
        let epoch = &self.owner_generation;
        matches!(&epoch.target_selection, CompiledTargetSelectionV1::Computed(selection)
            if selection.independent_material_surfaces(spatial, |slot| byte(epoch.material_ports[slot])))
    }

    pub(crate) fn accepts_field_coordinates(
        &self,
        coordinate: impl Fn(usize) -> Option<usize>,
    ) -> bool {
        match &self.owner_generation.target_selection {
            CompiledTargetSelectionV1::Computed(selection) => {
                selection.accepts_field_coordinates(coordinate)
            }
            _ => false,
        }
    }

    pub(crate) fn sampling_dependencies(&self, visit: impl FnMut(&[usize], Option<[u32; 2]>)) {
        if let CompiledTargetSelectionV1::Computed(selection) =
            &self.owner_generation.target_selection
        {
            selection.placed_dependencies(&self.owner_generation.constraints, visit);
        }
    }

    pub fn surface_input_ports(&self) -> &[SurfaceInputPortId] {
        self.owner_generation.observation_group.schema.as_slice()
    }

    pub fn constraint_ids(&self) -> impl ExactSizeIterator<Item = ConstraintId> + '_ {
        self.owner_generation
            .constraints
            .iter()
            .map(|constraint| constraint.id)
    }

    pub fn outputs(&self) -> impl ExactSizeIterator<Item = (OutputSlotId, PaintId)> + '_ {
        self.owner_generation
            .outputs
            .iter()
            .map(|output| (output.output, output.paint_id))
    }

    /// Минтит закрытую ordinal-backed корреляцию, только если Paint выхода
    /// точно совпадает с объявленным subject выбранной presentation target.
    pub(crate) fn bind_point_output_presentation(
        &self,
        output: OutputSlotId,
        root: PresentationRootId,
        occurrence: OccurrenceId,
    ) -> Result<CompiledPointOutputPresentationV1, PointOutputPresentationBindErrorV1> {
        let output_ordinal = self
            .owner_generation
            .outputs
            .binary_search_by_key(&output, |candidate| candidate.output)
            .map_err(|_| PointOutputPresentationBindErrorV1::MissingOutput { output })?;
        let compiled_output = &self.owner_generation.outputs[output_ordinal];

        let target = (root, occurrence);
        let presentation_ordinal = self
            .owner_generation
            .point_presentations
            .entries
            .binary_search_by_key(&target, |candidate| (candidate.root, candidate.target))
            .map_err(
                |_| PointOutputPresentationBindErrorV1::MissingPresentationTarget {
                    root,
                    occurrence,
                },
            )?;
        let subject_paint = self
            .owner_generation
            .graph
            .occurrence_subject(occurrence)
            .ok_or(PointOutputPresentationBindErrorV1::InternalInvariant)?;
        if compiled_output.paint_id != subject_paint {
            return Err(PointOutputPresentationBindErrorV1::SubjectPaintMismatch {
                output,
                output_paint: compiled_output.paint_id,
                root,
                occurrence,
                subject_paint,
            });
        }

        let occurrence_context = self
            .owner_generation
            .presentation_occurrence_contexts
            .binary_search_by_key(&occurrence, |candidate| candidate.occurrence)
            .ok()
            .and_then(|index| {
                self.owner_generation
                    .presentation_occurrence_contexts
                    .get(index)
            })
            .ok_or(PointOutputPresentationBindErrorV1::InternalInvariant)?;
        Ok(CompiledPointOutputPresentationV1 {
            output_ordinal,
            output,
            paint: compiled_output.paint_id,
            presentation_ordinal,
            root,
            terminal: self.owner_generation.point_presentations.entries[presentation_ordinal]
                .terminal,
            occurrence,
            context: occurrence_context.context,
        })
    }

    /// Минтит только terminal point binding для публичного attachment seam.
    ///
    /// Внутренний generic binding намеренно сохраняет поддержку выбранной
    /// ancestor target; внешний attachment не может выдать её как terminal
    /// materialization.
    pub(crate) fn bind_terminal_point_output_presentation(
        &self,
        output: OutputSlotId,
        root: PresentationRootId,
        occurrence: OccurrenceId,
    ) -> Result<CompiledPointOutputPresentationV1, PointOutputPresentationBindErrorV1> {
        let binding = self.bind_point_output_presentation(output, root, occurrence)?;
        if binding.terminal() != binding.occurrence() {
            return Err(PointOutputPresentationBindErrorV1::NonTerminalTarget {
                root: binding.root,
                terminal: binding.terminal(),
                occurrence: binding.occurrence(),
            });
        }
        Ok(binding)
    }

    /// Удерживает точную owner generation независимо от `CompiledProgram`.
    pub(crate) fn pin_owner(&self) -> ProgramOwnerLeaseV1<Evaluation> {
        ProgramOwnerLeaseV1(Shared::clone(&self.owner_generation))
    }

    pub(crate) fn point_presentation_count(&self) -> usize {
        debug_assert!(
            self.owner_generation
                .point_presentations
                .entries
                .windows(2)
                .all(|pair| (pair[0].root, pair[0].target) < (pair[1].root, pair[1].target))
        );
        debug_assert!(
            self.owner_generation
                .point_presentations
                .entries
                .iter()
                .all(|presentation| {
                    presentation.path.belongs_to(&self.owner_generation.graph)
                        && presentation.path.root() == presentation.terminal
                        && presentation.path.target() == presentation.target
                        && presentation.path.len() != 0
                        && matches!(
                            presentation.absence_release,
                            PointOccurrenceAbsenceReleaseV1::BypassOwnBackdropV1
                        )
                })
        );
        self.owner_generation.point_presentations.len()
    }

    pub(crate) fn output_count(&self) -> usize {
        self.owner_generation.outputs.len()
    }

    /// Unique semantic artifacts required by this Program, in canonical order.
    /// A trusted host registry supplies the full certificate for each release;
    /// client-owned FamilyId never participates in that transport lookup.
    pub(crate) fn required_family_releases(&self) -> &[crate::family::SemanticFamilyReleaseIdV2] {
        &self.owner_generation.required_family_releases
    }

    pub(crate) fn tonal_hierarchy_pair_bound(&self, scenario_count: usize) -> Option<usize> {
        scenario_count.checked_mul(self.owner_generation.tonal_hierarchy_pairs_per_case)
    }

    pub(crate) fn evidence_cell_bounds(&self, scenario_count: usize) -> Option<(usize, usize)> {
        checked_program_epoch_evaluation_cell_counts(&self.owner_generation, scenario_count)
            .map(|counts| (counts.selected, counts.exhaustive_conflict))
    }

    #[cfg(test)]
    pub(crate) fn observation_schema_strong_count_for_test(&self) -> usize {
        self.owner_generation
            .observation_group
            .schema
            .strong_count_for_test()
    }

    /// Membership is the exact live owner allocation, never equivalent
    /// compiled content. The Session's `Weak` keeps the old control block
    /// address reserved until the Session itself is destroyed.
    pub(crate) fn owns_session(&self, session: &Session<ProgramSessionPlan<Evaluation>>) -> bool {
        core::ptr::eq(
            session.plan().owner_generation.as_ptr(),
            Shared::as_ptr(&self.owner_generation),
        )
    }

    #[cfg(test)]
    pub(crate) fn point_resolution_count_for_test(
        &self,
        session: &Session<ProgramSessionPlan<Evaluation>>,
    ) -> Option<(usize, usize)> {
        self.owns_session(session)
            .then(|| session.plan().presentation_cache.replay_counts())
    }

    /// Create one independent stream-affine Session for this exact compiled
    /// owner generation. Mutable bindings and workspace belong to the Session,
    /// while executable graph/evaluator state is reached only through a weak
    /// generation binding and expires when this owner is dropped or replaced.
    pub(crate) fn instantiate(
        &self,
        stream: ObservationStreamId,
    ) -> Result<Session<ProgramSessionPlan<Evaluation>>, ProgramSessionInstantiateError> {
        self.instantiate_with_family_artifacts(stream, FamilyArtifactBundleV2::empty())
            .map_err(|failure| failure.cause)
    }

    /// Создаёт Session и перемещает в неё exact artifact generation.
    ///
    /// Program остаётся semantic-only; при любом cold failure тот же loaded
    /// bundle возвращается вызывающему коду без reload/decode.
    pub(crate) fn instantiate_with_family_artifacts(
        &self,
        stream: ObservationStreamId,
        family_artifacts: FamilyArtifactBundleV2,
    ) -> Result<Session<ProgramSessionPlan<Evaluation>>, ProgramSessionInstantiateFailureV2> {
        let family_artifacts = match family_artifacts.bind(&self.owner_generation.families) {
            Ok(bound) => bound,
            Err(failure) => {
                let (cause, family_artifacts) = failure.into_parts();
                let cause = match cause {
                    FamilyArtifactBindErrorV2::Contract(cause) => {
                        ProgramSessionInstantiateError::FamilyArtifacts(cause)
                    }
                    FamilyArtifactBindErrorV2::ResourceExhausted => {
                        ProgramSessionInstantiateError::ResourceExhausted
                    }
                };
                return Err(ProgramSessionInstantiateFailureV2 {
                    cause,
                    family_artifacts,
                });
            }
        };
        let bindings = self
            .owner_generation
            .binding_template
            .try_clone_v1()
            .map_err(map_session_instantiate_error);
        let bindings = match bindings {
            Ok(bindings) => bindings,
            Err(cause) => {
                return Err(ProgramSessionInstantiateFailureV2 {
                    cause,
                    family_artifacts: family_artifacts.into_unbound(),
                });
            }
        };
        let workspace = self
            .owner_generation
            .graph
            .new_workspace()
            .map_err(map_session_instantiate_error);
        let workspace = match workspace {
            Ok(workspace) => workspace,
            Err(cause) => {
                return Err(ProgramSessionInstantiateFailureV2 {
                    cause,
                    family_artifacts: family_artifacts.into_unbound(),
                });
            }
        };
        let presentation_cache =
            ProgramPresentationCacheV1::try_new(&self.owner_generation.point_presentations);
        let presentation_cache = match presentation_cache {
            Ok(cache) => cache,
            Err(()) => {
                return Err(ProgramSessionInstantiateFailureV2 {
                    cause: ProgramSessionInstantiateError::ResourceExhausted,
                    family_artifacts: family_artifacts.into_unbound(),
                });
            }
        };
        let reuse_history = match computed_assignment::ComponentReuseHistoryV1::new() {
            Ok(history) => history,
            Err(()) => {
                return Err(ProgramSessionInstantiateFailureV2 {
                    cause: ProgramSessionInstantiateError::ResourceExhausted,
                    family_artifacts: family_artifacts.into_unbound(),
                });
            }
        };
        Ok(Session::new(
            stream,
            ProgramSessionPlan {
                goal: ProgramResolutionGoalV1::Quality,
                owner_generation: Shared::downgrade(&self.owner_generation),
                bindings,
                workspace,
                presentation_cache,
                evaluation_arenas: ProgramEvaluationArenaPoolV1::new(),
                reuse_history,
                reference_completion: computed_assignment::ReferenceCompletionScratchV1::empty(
                    &self.owner_generation,
                ),
                family_artifacts,
            },
        ))
    }
}

/// Failure while preparing mutable storage for one independent Session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramSessionInstantiateError {
    ResourceExhausted,
    InternalInvariant,
    FamilyArtifacts(FamilyArtifactContractErrorV2),
}

/// Failed Session construction returns the same admitted artifact storage.
pub(crate) struct ProgramSessionInstantiateFailureV2 {
    cause: ProgramSessionInstantiateError,
    family_artifacts: FamilyArtifactBundleV2,
}

impl ProgramSessionInstantiateFailureV2 {
    pub(crate) fn into_parts(self) -> (ProgramSessionInstantiateError, FamilyArtifactBundleV2) {
        (self.cause, self.family_artifacts)
    }
}

fn map_session_instantiate_error(error: BindingError) -> ProgramSessionInstantiateError {
    match error {
        BindingError::ResourceExhausted => ProgramSessionInstantiateError::ResourceExhausted,
        _ => ProgramSessionInstantiateError::InternalInvariant,
    }
}

/// Физический объект одной ячейки ограничения. Варианты не дают цели
/// представления доступ к API контекста, предназначенному только для
/// `Occurrence`, и тем самым не подменяют финальный корень внутренним цветом.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramConstraintSubjectV1 {
    ComputedVisibleRelation,
    VisibleUnary {
        occurrence: OccurrenceId,
        context: AppearanceContextId,
    },
    IntrinsicUnary {
        target: TargetId,
    },
    IntrinsicRelation {
        reference: TargetId,
    },
    VisibleRelation {
        reference: OccurrenceId,
        context: AppearanceContextId,
    },
    PointPresentation {
        target: PointPresentationTargetV1,
        terminal: OccurrenceId,
    },
}

/// Полная intrinsic-привязка Paint. Закон может читать только `source()`, но
/// для аудита сохраняется всё атомарное значение source+alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProgramIntrinsicPaintBindingV1 {
    target: TargetId,
    value: EncodedPointPaintValueV1,
}

impl ProgramIntrinsicPaintBindingV1 {
    pub(crate) const fn target(self) -> TargetId {
        self.target
    }

    pub(crate) const fn value(self) -> EncodedPointPaintValueV1 {
        self.value
    }
}

/// Полная final-visible привязка одного моделируемого физического сценария.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProgramVisibleRelationBindingV1 {
    occurrence: OccurrenceId,
    physical: ProgramVisiblePointBindingV1,
}

impl ProgramVisibleRelationBindingV1 {
    pub(crate) const fn occurrence(self) -> OccurrenceId {
        self.occurrence
    }

    pub(crate) const fn physical_ref(&self) -> &ProgramVisiblePointBindingV1 {
        &self.physical
    }
}

/// Вердикт участника хранится отдельно от сырого exact-измерения.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramRelationMemberDecisionV1 {
    Pass(CoreRelationPassV1),
    Violation(CoreRelationViolationV1),
}

/// Одно однородное свидетельство reference→candidate в плоском report arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramRelationMemberEvidenceV1 {
    TonalHierarchy {
        stronger: ProgramVisibleRelationBindingV1,
        weaker: ProgramVisibleRelationBindingV1,
        measurement: CoreRelationMeasurementV1,
        decision: ProgramRelationMemberDecisionV1,
    },
    Intrinsic {
        reference: ProgramIntrinsicPaintBindingV1,
        candidate: ProgramIntrinsicPaintBindingV1,
        measurement: CoreRelationMeasurementV1,
        decision: ProgramRelationMemberDecisionV1,
    },
    Visible {
        reference: ProgramVisibleRelationBindingV1,
        candidate: ProgramVisibleRelationBindingV1,
        measurement: CoreRelationMeasurementV1,
        decision: ProgramRelationMemberDecisionV1,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProgramIntrinsicUnaryPassEvidenceV1 {
    binding: ProgramIntrinsicPaintBindingV1,
    measurement: CoreIntrinsicUnaryMeasurementV1,
    proof: CoreIntrinsicUnaryPassV1,
}

impl ProgramIntrinsicUnaryPassEvidenceV1 {
    pub(crate) const fn binding(self) -> ProgramIntrinsicPaintBindingV1 {
        self.binding
    }

    pub(crate) const fn measurement(self) -> CoreIntrinsicUnaryMeasurementV1 {
        self.measurement
    }

    pub(crate) const fn proof(self) -> CoreIntrinsicUnaryPassV1 {
        self.proof
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProgramIntrinsicUnaryViolationEvidenceV1 {
    binding: ProgramIntrinsicPaintBindingV1,
    measurement: CoreIntrinsicUnaryMeasurementV1,
    proof: CoreIntrinsicUnaryViolationV1,
}

impl ProgramIntrinsicUnaryViolationEvidenceV1 {
    pub(crate) const fn binding(self) -> ProgramIntrinsicPaintBindingV1 {
        self.binding
    }

    pub(crate) const fn measurement(self) -> CoreIntrinsicUnaryMeasurementV1 {
        self.measurement
    }

    pub(crate) const fn proof(self) -> CoreIntrinsicUnaryViolationV1 {
        self.proof
    }
}

impl ProgramRelationMemberEvidenceV1 {
    pub(crate) const fn measurement(self) -> CoreRelationMeasurementV1 {
        match self {
            Self::Intrinsic { measurement, .. }
            | Self::Visible { measurement, .. }
            | Self::TonalHierarchy { measurement, .. } => measurement,
        }
    }

    pub(crate) const fn decision(self) -> ProgramRelationMemberDecisionV1 {
        match self {
            Self::Intrinsic { decision, .. }
            | Self::Visible { decision, .. }
            | Self::TonalHierarchy { decision, .. } => decision,
        }
    }

    pub(crate) const fn intrinsic_bindings(
        &self,
    ) -> Option<(
        &ProgramIntrinsicPaintBindingV1,
        &ProgramIntrinsicPaintBindingV1,
    )> {
        match self {
            Self::Intrinsic {
                reference,
                candidate,
                ..
            } => Some((reference, candidate)),
            Self::Visible { .. } | Self::TonalHierarchy { .. } => None,
        }
    }

    pub(crate) const fn visible_bindings(
        &self,
    ) -> Option<(
        &ProgramVisibleRelationBindingV1,
        &ProgramVisibleRelationBindingV1,
    )> {
        match self {
            Self::Visible {
                reference,
                candidate,
                ..
            } => Some((reference, candidate)),
            Self::Intrinsic { .. } | Self::TonalHierarchy { .. } => None,
        }
    }
}

/// Непустой диапазон в плоском relation-member arena отчёта.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NonEmptyRelationMemberSpanV1 {
    start: usize,
    len: NonZeroUsize,
}

impl NonEmptyRelationMemberSpanV1 {
    fn from_start_and_len(start: usize, len: usize) -> Option<Self> {
        start.checked_add(len)?;
        Some(Self {
            start,
            len: NonZeroUsize::new(len)?,
        })
    }

    fn get(
        self,
        storage: &[ProgramRelationMemberEvidenceV1],
    ) -> Option<&[ProgramRelationMemberEvidenceV1]> {
        let end = self.start.checked_add(self.len.get())?;
        storage.get(self.start..end)
    }
}

/// Точное положительное свидетельство закреплённого пакетом clean-set над
/// непустым финальным доменом точки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DeclaredSrgb8CleanSetPassV1 {
    visible: Srgb8,
}

impl DeclaredSrgb8CleanSetPassV1 {
    pub(crate) const fn visible(self) -> Srgb8 {
        self.visible
    }
}

/// Два взаимоисключающих способа нарушить предикат clean-set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeclaredSrgb8CleanSetViolationV1 {
    FinalOwnedDomainAbsent,
    Rejected {
        visible: Srgb8,
        rejected_blue_interval: ClosedRejectedBlueIntervalV1,
    },
}

impl DeclaredSrgb8CleanSetViolationV1 {
    pub(crate) const fn visible(self) -> Option<Srgb8> {
        match self {
            Self::FinalOwnedDomainAbsent => None,
            Self::Rejected { visible, .. } => Some(visible),
        }
    }

    pub(crate) const fn rejected_blue_interval(self) -> Option<ClosedRejectedBlueIntervalV1> {
        match self {
            Self::FinalOwnedDomainAbsent => None,
            Self::Rejected {
                rejected_blue_interval,
                ..
            } => Some(rejected_blue_interval),
        }
    }
}

pub(crate) enum ProgramConstraintPassEvidenceV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    VisibleUnary(Evaluation::PassEvidence),
    IntrinsicUnary(ProgramIntrinsicUnaryPassEvidenceV1),
    Relation(NonEmptyRelationMemberSpanV1),
    DeclaredSrgb8CleanSet(DeclaredSrgb8CleanSetPassV1),
}

impl<Evaluation> ProgramConstraintPassEvidenceV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    fn try_copy(&self) -> Option<Self> {
        Some(match self {
            Self::VisibleUnary(evidence) => {
                Self::VisibleUnary(Evaluation::copy_pass_evidence(evidence)?)
            }
            Self::IntrinsicUnary(evidence) => Self::IntrinsicUnary(*evidence),
            Self::Relation(span) => Self::Relation(*span),
            Self::DeclaredSrgb8CleanSet(evidence) => Self::DeclaredSrgb8CleanSet(*evidence),
        })
    }
}

pub(crate) enum ProgramConstraintViolationEvidenceV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    VisibleUnary(Evaluation::ViolationEvidence),
    IntrinsicUnary(ProgramIntrinsicUnaryViolationEvidenceV1),
    Relation(NonEmptyRelationMemberSpanV1),
    DeclaredSrgb8CleanSet(DeclaredSrgb8CleanSetViolationV1),
}

impl<Evaluation> ProgramConstraintViolationEvidenceV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    fn try_copy(&self) -> Option<Self> {
        Some(match self {
            Self::VisibleUnary(evidence) => {
                Self::VisibleUnary(Evaluation::copy_violation_evidence(evidence)?)
            }
            Self::IntrinsicUnary(evidence) => Self::IntrinsicUnary(*evidence),
            Self::Relation(span) => Self::Relation(*span),
            Self::DeclaredSrgb8CleanSet(evidence) => Self::DeclaredSrgb8CleanSet(*evidence),
        })
    }
}

/// One evaluator classification retained in the complete Program report.
pub enum ProgramConstraintResultV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    Pass(ProgramConstraintPassEvidenceV1<Evaluation>),
    Violation(ProgramConstraintViolationEvidenceV1<Evaluation>),
}

impl<Evaluation> ProgramConstraintResultV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    pub const fn is_violation(&self) -> bool {
        matches!(self, Self::Violation(_))
    }

    fn try_copy(&self) -> Option<Self> {
        match self {
            Self::Pass(evidence) => Some(Self::Pass(evidence.try_copy()?)),
            Self::Violation(evidence) => Some(Self::Violation(evidence.try_copy()?)),
        }
    }
}

/// One canonical `physical case × constraint` report cell.
pub struct ProgramConstraintCellV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    candidate_state_index: usize,
    case_index: usize,
    case_origin: crate::program_diagnostics::ProgramCaseOriginV1,
    constraint: ConstraintId,
    subject: ProgramConstraintSubjectV1,
    mode: CompiledConstraintModeV1,
    result: ProgramConstraintResultV1<Evaluation>,
}

impl<Evaluation> ProgramConstraintCellV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    fn try_copy(&self) -> Option<Self> {
        Some(Self {
            candidate_state_index: self.candidate_state_index,
            case_index: self.case_index,
            case_origin: self.case_origin,
            constraint: self.constraint,
            subject: self.subject,
            mode: self.mode,
            result: self.result.try_copy()?,
        })
    }
    pub const fn candidate_state_index(&self) -> usize {
        self.candidate_state_index
    }

    pub const fn case_index(&self) -> usize {
        self.case_index
    }

    pub(crate) const fn case_origin(&self) -> crate::program_diagnostics::ProgramCaseOriginV1 {
        self.case_origin
    }

    pub const fn constraint(&self) -> ConstraintId {
        self.constraint
    }

    pub(crate) const fn subject(&self) -> ProgramConstraintSubjectV1 {
        self.subject
    }

    pub const fn is_hard(&self) -> bool {
        self.mode.rejects_candidate()
    }

    pub const fn result(&self) -> &ProgramConstraintResultV1<Evaluation> {
        &self.result
    }
}

/// Непустой участок плоской истории пересчёта. Это диапазон индексов памяти,
/// не дискретизация непрерывной цветовой растяжки и не набор свотчей.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NonEmptyReplaySpanV1 {
    start: usize,
    len: NonZeroUsize,
}

impl NonEmptyReplaySpanV1 {
    fn from_bounds(start: usize, end: usize) -> Option<Self> {
        let len = NonZeroUsize::new(end.checked_sub(start)?)?;
        Some(Self { start, len })
    }

    fn get<T>(self, storage: &[T]) -> Option<&[T]> {
        let end = self.start.checked_add(self.len.get())?;
        storage.get(self.start..end)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ResolvedPointPresentationV1 {
    domain: ExactFinalOwnedPointDomainV1,
    replay: Option<NonEmptyReplaySpanV1>,
}

/// Принадлежащий сессии временный буфер одной фазы. Каждая фаза начинает с
/// пустого кеша, поэтому поиск, отчёт и финальная перепроверка не наследуют
/// полномочия друг друга.
struct ProgramPresentationCacheV1 {
    domains: Vec<Option<ExactFinalOwnedPointDomainV1>>,
    touched: Vec<usize>,
    scratch_steps: Vec<PointOccurrenceAbsenceStepV1>,
    #[cfg(test)]
    phase: ProgramEvaluationPhaseV1,
    #[cfg(test)]
    replay_counts: [usize; 2],
    #[cfg(test)]
    cleared_domains: usize,
}

impl ProgramPresentationCacheV1 {
    fn try_new(presentations: &CompiledPointPresentationsV1) -> Result<Self, ()> {
        let mut domains = Vec::new();
        domains
            .try_reserve_exact(presentations.len())
            .map_err(|_| ())?;
        domains.resize(presentations.len(), None);
        let mut touched = Vec::new();
        touched
            .try_reserve_exact(presentations.len())
            .map_err(|_| ())?;
        let mut scratch_steps = Vec::new();
        scratch_steps
            .try_reserve_exact(presentations.steps_per_case())
            .map_err(|_| ())?;
        Ok(Self {
            domains,
            touched,
            scratch_steps,
            #[cfg(test)]
            phase: ProgramEvaluationPhaseV1::Hard,
            #[cfg(test)]
            replay_counts: [0; 2],
            #[cfg(test)]
            cleared_domains: 0,
        })
    }

    fn begin_case(&mut self, _phase: ProgramEvaluationPhaseV1) {
        for index in self.touched.drain(..) {
            self.domains[index] = None;
            #[cfg(test)]
            {
                self.cleared_domains += 1;
            }
        }
        self.scratch_steps.clear();
        #[cfg(test)]
        {
            self.phase = _phase;
        }
    }

    fn resolve(
        &mut self,
        evaluation: &AppearanceEvaluationView<'_, '_>,
        presentation_ordinal: usize,
        presentation: &CompiledPointPresentationV1,
        destination: Option<&mut Vec<PointOccurrenceAbsenceStepV1>>,
    ) -> Result<ResolvedPointPresentationV1, ()> {
        let cached = *self.domains.get(presentation_ordinal).ok_or(())?;
        if let Some(domain) = cached {
            return Ok(ResolvedPointPresentationV1 {
                domain,
                replay: None,
            });
        }

        let steps = destination.unwrap_or(&mut self.scratch_steps);
        if steps.capacity().saturating_sub(steps.len()) < presentation.path.len() {
            return Err(());
        }
        let start = steps.len();
        let replay = evaluation
            .replay_point_occurrence_absence_into(
                &presentation.path,
                presentation.absence_release,
                steps,
            )
            .map_err(|_| ())?;
        let summary = replay.summary();
        if replay.release() != presentation.absence_release
            || summary.target() != presentation.target
            || summary.root() != presentation.terminal
            || replay.steps().len() != presentation.path.len()
        {
            return Err(());
        }
        let domain = summary.domain();
        let end = start.checked_add(replay.steps().len()).ok_or(())?;
        let span = NonEmptyReplaySpanV1::from_bounds(start, end).ok_or(())?;
        if self.touched.len() == self.touched.capacity() {
            return Err(());
        }
        self.domains[presentation_ordinal] = Some(domain);
        self.touched.push(presentation_ordinal);
        #[cfg(test)]
        {
            let phase_index = match self.phase {
                ProgramEvaluationPhaseV1::Hard => 0,
                ProgramEvaluationPhaseV1::ReportOnly => 1,
            };
            self.replay_counts[phase_index] += 1;
        }
        Ok(ResolvedPointPresentationV1 {
            domain,
            replay: Some(span),
        })
    }

    #[cfg(test)]
    const fn replay_counts(&self) -> (usize, usize) {
        (self.replay_counts[0], self.replay_counts[1])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProgramPointCausalRecordV1 {
    /// Только exhaustive conflict хранит рассмотренное состояние в строке.
    /// Selected/fixed authority берётся у владеющего типизированного отчёта.
    considered_state_index: Option<usize>,
    case_index: usize,
    presentation_root: PresentationRootId,
    release: PointOccurrenceAbsenceReleaseV1,
    replay: NonEmptyReplaySpanV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramPointCausalSelectedStateV1 {
    Fixed,
    Selected(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramPointCausalConsideredStateV1 {
    Fixed,
    Considered(usize),
}

/// Заимствованное revision-bound свидетельство о вкладе одной точки в байты
/// одного моделируемого terminal root. Оно ничего не утверждает о пикселе
/// браузера, восприятии или качестве цвета.
pub(crate) struct ProgramPointCausalEvidenceV1<'report, State> {
    content_identity: ProgramContentIdentityV9,
    observation: &'report RevisionBoundObservationV1,
    record: &'report ProgramPointCausalRecordV1,
    steps: &'report [PointOccurrenceAbsenceStepV1],
    state: State,
}

pub(crate) type ProgramPointCausalCertificateV1<'report> =
    ProgramPointCausalEvidenceV1<'report, ProgramPointCausalSelectedStateV1>;
pub(crate) type ProgramConsideredPointCausalEvidenceV1<'report> =
    ProgramPointCausalEvidenceV1<'report, ProgramPointCausalConsideredStateV1>;

impl<State> ProgramPointCausalEvidenceV1<'_, State>
where
    State: Copy,
{
    fn summary(&self) -> PointOccurrenceAbsenceSummaryV1 {
        PointOccurrenceAbsenceSummaryV1::from_nonempty_steps(self.steps)
            .unwrap_or_else(|| unreachable!("тип replay span запрещает пустой пересчёт"))
    }

    pub(crate) const fn content_identity(&self) -> ProgramContentIdentityV9 {
        self.content_identity
    }

    pub(crate) const fn observation(&self) -> &RevisionBoundObservationV1 {
        self.observation
    }

    pub(crate) const fn state(&self) -> State {
        self.state
    }

    pub(crate) const fn case_index(&self) -> usize {
        self.record.case_index
    }

    pub(crate) const fn presentation_root(&self) -> PresentationRootId {
        self.record.presentation_root
    }

    pub(crate) const fn release(&self) -> PointOccurrenceAbsenceReleaseV1 {
        self.record.release
    }

    pub(crate) fn target(&self) -> OccurrenceId {
        self.summary().target()
    }

    pub(crate) fn modeled_terminal_occurrence(&self) -> OccurrenceId {
        self.summary().root()
    }

    pub(crate) fn modeled_terminal_codes(&self) -> [u8; 3] {
        self.summary().normal_root()
    }

    pub(crate) fn modeled_terminal_without_target_codes(&self) -> [u8; 3] {
        self.summary().counterfactual_root()
    }

    pub(crate) fn domain(&self) -> ExactFinalOwnedPointDomainV1 {
        self.summary().domain()
    }

    pub(crate) fn steps(&self) -> &[PointOccurrenceAbsenceStepV1] {
        self.steps
    }
}

/// Полная оценка, привязанная к revision. Для выбранного или фиксированного
/// результата ячейки идут сначала по physical case, затем по constraint ID.
/// Исчерпывающий конфликт дополнительно упорядочен сначала по joint state.
/// Проекция причинного replay сохраняет порядок построения
/// `state × physical case × (root, target)` без сортировки.
pub struct ProgramReportV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    content_identity: ProgramContentIdentityV9,
    selection_release_identity: Option<SelectionReleaseIdentityV1>,
    observation: RevisionBoundObservationV1,
    arena: ProgramEvaluationArenaLeaseV1<Evaluation>,
}

impl<Evaluation> ProgramReportV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    /// Адрес содержимого Program, по которому построен report; это не
    /// идентификатор поколения и не runtime-authority.
    pub const fn content_identity(&self) -> ProgramContentIdentityV9 {
        self.content_identity
    }

    pub(crate) const fn selection_release_identity(&self) -> Option<SelectionReleaseIdentityV1> {
        self.selection_release_identity
    }

    pub const fn observation(&self) -> &RevisionBoundObservationV1 {
        &self.observation
    }

    pub fn cells(&self) -> &[ProgramConstraintCellV1<Evaluation>] {
        &self.arena.storage.cells
    }

    pub(crate) fn relation_members_for(
        &self,
        span: NonEmptyRelationMemberSpanV1,
    ) -> Option<&[ProgramRelationMemberEvidenceV1]> {
        span.get(&self.arena.storage.relation_members)
    }

    #[cfg(test)]
    pub(crate) fn storage_capacities_for_test(&self) -> [usize; 3] {
        [
            self.arena.storage.cells.capacity(),
            self.arena.storage.point_causal_records.capacity(),
            self.arena.storage.point_causal_steps.capacity(),
        ]
    }

    fn into_arena(self) -> ProgramEvaluationArenaReturnV1<Evaluation> {
        let Self {
            content_identity: _,
            selection_release_identity: _,
            observation,
            arena,
        } = self;
        let slot = observation.arena_slot();
        drop(observation);
        ProgramEvaluationArenaReturnV1 {
            slot,
            storage: arena.storage,
        }
    }
}

/// Один encoded Paint из Program, направленный в непрозрачный клиентский slot.
///
/// Это выбранный source с opacity до клиентского sink, attachment, renderer
/// и final-visible композиции.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramPaintOutputV1 {
    output: OutputSlotId,
    paint: EncodedPointPaintV1,
}

impl ProgramPaintOutputV1 {
    pub const fn output(self) -> OutputSlotId {
        self.output
    }

    pub const fn paint(self) -> EncodedPointPaintV1 {
        self.paint
    }

    pub const fn source_signal(self) -> ColorSignal {
        ColorSignal::from_srgb8(self.paint.source())
    }
}

/// Один результат общего Session. Legacy-сертификат и computed evidence
/// остаются разными доказательствами, даже когда имеют одинаковые outputs.
pub(crate) enum ProgramVerifiedOutcomeV1<E: ProgramConstraintEvaluatorSetV1> {
    Legacy(ProgramVerifiedV1<E>),
    Computed(ComputedVerifiedV1<E>),
}

pub(crate) enum ProgramViolationOutcomeV1<E: ProgramConstraintEvaluatorSetV1> {
    Legacy(ProgramConflictV1<E>),
    Computed(ComputedStoppedV1),
}

impl<E: ProgramConstraintEvaluatorSetV1> session_private::EvidenceSealed
    for ProgramVerifiedOutcomeV1<E>
{
}
impl<E: ProgramConstraintEvaluatorSetV1> session_private::EvidenceSealed
    for ProgramViolationOutcomeV1<E>
{
}
impl<E: ProgramConstraintEvaluatorSetV1> SessionEvidenceV1 for ProgramVerifiedOutcomeV1<E> {
    fn observation(&self) -> &RevisionBoundObservationV1 {
        match self {
            Self::Legacy(value) => value.observation(),
            Self::Computed(value) => value.observation(),
        }
    }
}
impl<E: ProgramConstraintEvaluatorSetV1> SessionEvidenceV1 for ProgramViolationOutcomeV1<E> {
    fn observation(&self) -> &RevisionBoundObservationV1 {
        match self {
            Self::Legacy(value) => value.observation(),
            Self::Computed(value) => value.observation(),
        }
    }
}

impl<E: ProgramConstraintEvaluatorSetV1> ProgramVerifiedOutcomeV1<E> {
    pub(crate) const fn legacy(&self) -> Option<&ProgramVerifiedV1<E>> {
        match self {
            Self::Legacy(value) => Some(value),
            Self::Computed(_) => None,
        }
    }
    pub(crate) fn content_identity(&self) -> ProgramOwnerIdentityV1 {
        match self {
            Self::Legacy(value) => ProgramOwnerIdentityV1::Legacy(value.report.content_identity),
            Self::Computed(value) => ProgramOwnerIdentityV1::Computed(value.identity),
        }
    }
    pub(crate) fn outputs(&self) -> &[ProgramPaintOutputV1] {
        &self.arena().storage.outputs
    }
    pub(crate) fn optimality(&self) -> Option<computed_assignment::ComputedOptimalityV1> {
        match self {
            Self::Legacy(_) => None,
            Self::Computed(value) => Some(value.optimality()),
        }
    }
    pub(crate) fn relation_members(
        &self,
        span: NonEmptyRelationMemberSpanV1,
    ) -> &[ProgramRelationMemberEvidenceV1] {
        span.get(&self.arena().storage.relation_members)
            .expect("admitted report span")
    }

    pub(crate) fn cells(&self) -> &[ProgramConstraintCellV1<E>] {
        &self.arena().storage.cells
    }
    fn arena(&self) -> &ProgramEvaluationArenaLeaseV1<E> {
        match self {
            Self::Legacy(value) => &value.report.arena,
            Self::Computed(value) => &value.arena,
        }
    }

    fn into_arena(self) -> Option<ProgramEvaluationArenaReturnV1<E>> {
        match self {
            Self::Legacy(value) => Some(value.into_arena()),
            Self::Computed(value) => crate::shared::Shared::into_inner(value.proof).map(|proof| {
                ProgramEvaluationArenaReturnV1 {
                    slot: value.observation.arena_slot(),
                    storage: proof.arena.storage,
                }
            }),
        }
    }
}

// Старые characterization tests явно проверяют только legacy evidence.
// Эти accessors не входят в исполняемую поверхность и отвергают computed.
#[cfg(test)]
impl<E: ProgramConstraintEvaluatorSetV1> ProgramVerifiedOutcomeV1<E> {
    pub(crate) fn report(&self) -> &ProgramReportV1<E> {
        self.legacy().expect("legacy test evidence").report()
    }
    pub(crate) fn selected_state_index(&self) -> Option<usize> {
        self.legacy()
            .expect("legacy test evidence")
            .selected_state_index()
    }
    pub(crate) fn point_causal_certificates(
        &self,
    ) -> impl ExactSizeIterator<Item = ProgramPointCausalCertificateV1<'_>> + '_ {
        self.legacy()
            .expect("legacy test evidence")
            .point_causal_certificates()
    }
    pub(crate) fn computed_for_test(&self) -> &ComputedVerifiedV1<E> {
        match self {
            Self::Computed(value) => value,
            Self::Legacy(_) => panic!("computed test evidence"),
        }
    }
}
#[cfg(test)]
impl<E: ProgramConstraintEvaluatorSetV1> ProgramViolationOutcomeV1<E> {
    pub(crate) fn legacy_for_test(&self) -> &ProgramConflictV1<E> {
        match self {
            Self::Legacy(value) => value,
            Self::Computed(_) => panic!("legacy test evidence"),
        }
    }
    pub(crate) fn report(&self) -> &ProgramReportV1<E> {
        self.legacy_for_test().report()
    }
    pub(crate) fn considered_state_count(&self) -> usize {
        self.legacy_for_test().considered_state_count()
    }
    pub(crate) fn retained_output_value_count_for_test(&self) -> usize {
        self.legacy_for_test()
            .retained_output_value_count_for_test()
    }
    pub(crate) fn considered_point_causal_evidence(
        &self,
    ) -> impl ExactSizeIterator<Item = ProgramConsideredPointCausalEvidenceV1<'_>> + '_ {
        self.legacy_for_test().considered_point_causal_evidence()
    }
}

/// All hard cells passed over the complete admitted physical support.
pub struct ProgramVerifiedV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    report: ProgramReportV1<Evaluation>,
    origin: CandidateOriginV1,
}

impl<Evaluation> session_private::EvidenceSealed for ProgramVerifiedV1<Evaluation> where
    Evaluation: ProgramConstraintEvaluatorSetV1
{
}

impl<Evaluation> SessionEvidenceV1 for ProgramVerifiedV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    fn observation(&self) -> &RevisionBoundObservationV1 {
        self.report().observation()
    }
}

impl<Evaluation> ProgramVerifiedV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    pub const fn report(&self) -> &ProgramReportV1<Evaluation> {
        &self.report
    }

    pub fn outputs(&self) -> &[ProgramPaintOutputV1] {
        &self.report.arena.storage.outputs
    }

    /// Index inside the authored total order. `None` means this Program has no
    /// finite targets and therefore performed validation only.
    pub const fn selected_state_index(&self) -> Option<usize> {
        self.origin.declared_state_index()
    }

    pub(crate) fn point_causal_certificates(
        &self,
    ) -> impl ExactSizeIterator<Item = ProgramPointCausalCertificateV1<'_>> + '_ {
        let state = self.selected_state_index().map_or(
            ProgramPointCausalSelectedStateV1::Fixed,
            ProgramPointCausalSelectedStateV1::Selected,
        );
        self.report
            .arena
            .storage
            .point_causal_records
            .iter()
            .map(move |record| {
                debug_assert!(record.considered_state_index.is_none());
                let steps = record
                    .replay
                    .get(&self.report.arena.storage.point_causal_steps)
                    .unwrap_or_else(|| unreachable!("report владеет каноническим replay span"));
                ProgramPointCausalEvidenceV1 {
                    content_identity: self.report.content_identity,
                    observation: &self.report.observation,
                    record,
                    steps,
                    state,
                }
            })
    }

    fn into_arena(self) -> ProgramEvaluationArenaReturnV1<Evaluation> {
        self.report.into_arena()
    }
}

/// Exhaustive hard-infeasibility report. Outputs are absent by construction
/// and therefore cannot be mistaken for committed Paints.
pub struct ProgramConflictV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    report: ProgramReportV1<Evaluation>,
    considered_state_count: usize,
}

impl<Evaluation> session_private::EvidenceSealed for ProgramConflictV1<Evaluation> where
    Evaluation: ProgramConstraintEvaluatorSetV1
{
}

impl<Evaluation> SessionEvidenceV1 for ProgramConflictV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    fn observation(&self) -> &RevisionBoundObservationV1 {
        self.report().observation()
    }
}

impl<Evaluation> ProgramConflictV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    pub const fn report(&self) -> &ProgramReportV1<Evaluation> {
        &self.report
    }

    pub const fn considered_state_count(&self) -> usize {
        self.considered_state_count
    }

    #[cfg(test)]
    pub(crate) fn retained_output_value_count_for_test(&self) -> usize {
        self.report.arena.storage.outputs.len()
    }

    pub(crate) fn considered_point_causal_evidence(
        &self,
    ) -> impl ExactSizeIterator<Item = ProgramConsideredPointCausalEvidenceV1<'_>> + '_ {
        self.report
            .arena
            .storage
            .point_causal_records
            .iter()
            .map(move |record| {
                let state = record.considered_state_index.map_or(
                    ProgramPointCausalConsideredStateV1::Fixed,
                    ProgramPointCausalConsideredStateV1::Considered,
                );
                let steps = record
                    .replay
                    .get(&self.report.arena.storage.point_causal_steps)
                    .unwrap_or_else(|| unreachable!("report владеет каноническим replay span"));
                ProgramPointCausalEvidenceV1 {
                    content_identity: self.report.content_identity,
                    observation: &self.report.observation,
                    record,
                    steps,
                    state,
                }
            })
    }

    fn into_arena(self) -> ProgramEvaluationArenaReturnV1<Evaluation> {
        self.report.into_arena()
    }
}

/// Program execution failure before Session commit.
#[derive(Debug, PartialEq, Eq)]
pub enum ProgramSessionEvaluationError<EvaluationError> {
    ObservationSchemaMismatch(ObservationSchemaMismatchV1),
    ResourceExhausted,
    Evaluator {
        case_index: usize,
        constraint: ConstraintId,
        occurrence: OccurrenceId,
        context: AppearanceContextId,
        source: EvaluationError,
    },
    OutputVariesAcrossCases {
        output: OutputSlotId,
        first_case: usize,
        actual_case: usize,
    },
    FinalRecheckViolation {
        state_index: usize,
        case_index: usize,
        constraint: ConstraintId,
        subject: ProgramConstraintSubjectV1,
        hard_violation_count: usize,
    },
    InternalInvariant,
}

type ProgramEvaluatorError<Evaluation> = <Evaluation as ProgramConstraintEvaluatorSetV1>::Error;

type ProgramSessionEvaluationResult<Evaluation> = Result<
    SessionDecision<
        ProgramVerifiedOutcomeV1<Evaluation>,
        ProgramViolationOutcomeV1<Evaluation>,
        ComputedStoppedV1,
    >,
    ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>,
>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProgramEvaluationCellCountsV1 {
    selected: usize,
    exhaustive_conflict: usize,
}

fn checked_program_evaluation_cell_counts(
    physical_case_count: usize,
    constraint_count: usize,
    state_count: usize,
    can_conflict: bool,
) -> Option<ProgramEvaluationCellCountsV1> {
    let selected = physical_case_count.checked_mul(constraint_count)?;
    let exhaustive_conflict = if can_conflict {
        selected.checked_mul(state_count)?
    } else {
        0
    };
    Some(ProgramEvaluationCellCountsV1 {
        selected,
        exhaustive_conflict,
    })
}

fn checked_program_epoch_evaluation_cell_counts<Evaluation>(
    epoch: &ProgramEpochV1<Evaluation>,
    physical_case_count: usize,
) -> Option<ProgramEvaluationCellCountsV1>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let state_count = epoch.target_selection.state_count();
    let can_conflict = epoch
        .constraint_phases
        .contains(ProgramEvaluationPhaseV1::Hard);
    checked_program_evaluation_cell_counts(
        physical_case_count,
        epoch.constraints.len(),
        state_count,
        can_conflict,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProgramEvaluationCardinalityV1 {
    selected: usize,
    exhaustive_conflict: usize,
    selected_relation_members: usize,
    exhaustive_relation_members: usize,
    selected_point_records: usize,
    exhaustive_point_records: usize,
    selected_replay_steps: usize,
    exhaustive_replay_steps: usize,
}

fn checked_program_evaluation_cardinality(
    physical_case_count: usize,
    constraint_count: usize,
    point_presentation_count: usize,
    replay_steps_per_case: usize,
    relation_members_per_case: usize,
    state_count: usize,
    can_conflict: bool,
) -> Option<ProgramEvaluationCardinalityV1> {
    let cells = checked_program_evaluation_cell_counts(
        physical_case_count,
        constraint_count,
        state_count,
        can_conflict,
    )?;
    let selected_point_records = physical_case_count.checked_mul(point_presentation_count)?;
    let selected_relation_members = physical_case_count.checked_mul(relation_members_per_case)?;
    let selected_replay_steps = physical_case_count.checked_mul(replay_steps_per_case)?;
    let exhaustive_point_records = if can_conflict {
        selected_point_records.checked_mul(state_count)?
    } else {
        0
    };
    let exhaustive_relation_members = if can_conflict {
        selected_relation_members.checked_mul(state_count)?
    } else {
        0
    };
    let exhaustive_replay_steps = if can_conflict {
        selected_replay_steps.checked_mul(state_count)?
    } else {
        0
    };
    Some(ProgramEvaluationCardinalityV1 {
        selected: cells.selected,
        exhaustive_conflict: cells.exhaustive_conflict,
        selected_relation_members,
        exhaustive_relation_members,
        selected_point_records,
        exhaustive_point_records,
        selected_replay_steps,
        exhaustive_replay_steps,
    })
}

fn checked_program_epoch_evaluation_cardinality<Evaluation>(
    epoch: &ProgramEpochV1<Evaluation>,
    physical_case_count: usize,
) -> Option<ProgramEvaluationCardinalityV1>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let state_count = epoch.target_selection.state_count();
    let can_conflict = epoch
        .constraint_phases
        .contains(ProgramEvaluationPhaseV1::Hard);
    checked_program_evaluation_cardinality(
        physical_case_count,
        epoch.constraints.len(),
        epoch.point_presentations.len(),
        epoch.point_presentations.steps_per_case(),
        epoch.relation_members_per_case,
        state_count,
        can_conflict,
    )
}

#[cfg(test)]
pub(crate) fn checked_program_evaluation_cell_counts_for_test(
    physical_case_count: usize,
    constraint_count: usize,
    state_count: usize,
) -> Option<(usize, usize)> {
    checked_program_evaluation_cell_counts(physical_case_count, constraint_count, state_count, true)
        .map(|counts| (counts.selected, counts.exhaustive_conflict))
}

#[cfg(test)]
pub(crate) fn checked_program_point_causal_cardinality_for_test(
    physical_case_count: usize,
    constraint_count: usize,
    point_presentation_count: usize,
    replay_steps_per_case: usize,
    state_count: usize,
    can_conflict: bool,
) -> Option<(usize, usize, usize, usize)> {
    checked_program_evaluation_cardinality(
        physical_case_count,
        constraint_count,
        point_presentation_count,
        replay_steps_per_case,
        0,
        state_count,
        can_conflict,
    )
    .map(|cardinality| {
        (
            cardinality.selected_point_records,
            cardinality.exhaustive_point_records,
            cardinality.selected_replay_steps,
            cardinality.exhaustive_replay_steps,
        )
    })
}

#[cfg(test)]
std::thread_local! {
    static PROGRAM_PREFLIGHT_FAILURE_AT: std::cell::Cell<Option<usize>> = const {
        std::cell::Cell::new(None)
    };
    static PROGRAM_PREFLIGHT_FAILURE_ACTIVE: std::cell::Cell<bool> = const {
        std::cell::Cell::new(false)
    };
}

#[cfg(test)]
pub(crate) struct ProgramPreflightFailureGuardV1 {
    _not_send: PhantomData<std::rc::Rc<()>>,
}

#[cfg(test)]
impl Drop for ProgramPreflightFailureGuardV1 {
    fn drop(&mut self) {
        PROGRAM_PREFLIGHT_FAILURE_AT.with(|failure| failure.set(None));
        PROGRAM_PREFLIGHT_FAILURE_ACTIVE.with(|active| active.set(false));
    }
}

#[cfg(test)]
pub(crate) fn fail_program_preflight_reservation_for_test(
    reservation_index: usize,
) -> ProgramPreflightFailureGuardV1 {
    PROGRAM_PREFLIGHT_FAILURE_ACTIVE.with(|active| {
        assert!(
            !active.replace(true),
            "a preflight failure is already armed"
        );
    });
    PROGRAM_PREFLIGHT_FAILURE_AT.with(|failure| failure.set(Some(reservation_index)));
    ProgramPreflightFailureGuardV1 {
        _not_send: PhantomData,
    }
}

#[cfg(test)]
pub(crate) fn program_preflight_failure_remaining_for_test() -> Option<usize> {
    PROGRAM_PREFLIGHT_FAILURE_AT.with(std::cell::Cell::get)
}

#[cfg(test)]
fn injected_program_preflight_failure() -> bool {
    PROGRAM_PREFLIGHT_FAILURE_AT.with(|failure| match failure.get() {
        Some(0) => {
            failure.set(None);
            true
        }
        Some(remaining) => {
            failure.set(Some(remaining - 1));
            false
        }
        None => false,
    })
}

fn try_reserve_program_evaluation_buffer<T>(
    buffer: &mut Vec<T>,
    capacity: usize,
) -> Result<(), ()> {
    // Нулевая координата не является резервированием и не сдвигает индекс
    // fault injection; любая непустая координата учитывается и после прогрева.
    if capacity == 0 {
        return Ok(());
    }
    #[cfg(test)]
    let fail_this_coordinate = injected_program_preflight_failure();
    if buffer.capacity() >= capacity {
        return Ok(());
    }
    #[cfg(test)]
    if fail_this_coordinate {
        return Err(());
    }
    buffer.try_reserve_exact(capacity).map_err(|_| ())
}

#[cfg(test)]
mod program_preflight_reservation_tests {
    use super::*;

    #[test]
    fn mixed_warm_and_cold_coordinates_keep_stable_failure_indices() {
        let mut warm = Vec::<u8>::with_capacity(1);
        let mut cold = Vec::<u8>::new();
        let _failure = fail_program_preflight_reservation_for_test(1);

        assert_eq!(try_reserve_program_evaluation_buffer(&mut warm, 1), Ok(()));
        assert_eq!(try_reserve_program_evaluation_buffer(&mut cold, 1), Err(()));
    }

    #[test]
    fn a_warm_coordinate_consumes_but_cannot_realize_an_allocation_failure() {
        let mut warm = Vec::<u8>::with_capacity(1);
        let mut cold = Vec::<u8>::new();
        let _failure = fail_program_preflight_reservation_for_test(0);

        assert_eq!(try_reserve_program_evaluation_buffer(&mut warm, 1), Ok(()));
        assert_eq!(try_reserve_program_evaluation_buffer(&mut cold, 1), Ok(()));
        assert!(cold.capacity() >= 1);
    }

    #[test]
    fn an_empty_coordinate_does_not_consume_a_failure_index() {
        let mut empty = Vec::<u8>::new();
        let mut cold = Vec::<u8>::new();
        let _failure = fail_program_preflight_reservation_for_test(0);

        assert_eq!(try_reserve_program_evaluation_buffer(&mut empty, 0), Ok(()));
        assert_eq!(try_reserve_program_evaluation_buffer(&mut cold, 1), Err(()));
    }
}

struct ProgramEvaluationArenaV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    cells: Vec<ProgramConstraintCellV1<Evaluation>>,
    relation_members: Vec<ProgramRelationMemberEvidenceV1>,
    point_causal_records: Vec<ProgramPointCausalRecordV1>,
    point_causal_steps: Vec<PointOccurrenceAbsenceStepV1>,
    outputs: Vec<ProgramPaintOutputV1>,
}

impl<Evaluation> ProgramEvaluationArenaV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    const fn empty() -> Self {
        Self {
            cells: Vec::new(),
            relation_members: Vec::new(),
            point_causal_records: Vec::new(),
            point_causal_steps: Vec::new(),
            outputs: Vec::new(),
        }
    }

    fn clear(&mut self) {
        self.cells.clear();
        self.relation_members.clear();
        self.point_causal_records.clear();
        self.point_causal_steps.clear();
        self.outputs.clear();
    }
}

/// Move-only storage половина логического arena-слота Session. Return-route
/// остаётся только в observation, поэтому report нельзя привязать к чужому slot.
struct ProgramEvaluationArenaLeaseV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    storage: ProgramEvaluationArenaV1<Evaluation>,
}

/// Единственный return-route появляется при retirement из observation,
/// которая остаётся SSOT общей arena identity на всём lifetime report.
struct ProgramEvaluationArenaReturnV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    slot: ObservationArenaSlotV1,
    storage: ProgramEvaluationArenaV1<Evaluation>,
}

struct ProgramEvaluationArenaPoolV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    slots: [Option<ProgramEvaluationArenaV1<Evaluation>>; OBSERVATION_ARENA_SLOT_COUNT_V1],
}

/// Возвращает arena в точный pool-слот при любом выходе, включая unwind из
/// зарегистрированного evaluator или деструктора evidence.
struct ProgramEvaluationArenaGuardV1<'pool, Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    destination: &'pool mut Option<ProgramEvaluationArenaV1<Evaluation>>,
    lease: Option<ProgramEvaluationArenaLeaseV1<Evaluation>>,
}

impl<Evaluation> ProgramEvaluationArenaGuardV1<'_, Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    fn storage_mut(&mut self) -> &mut ProgramEvaluationArenaV1<Evaluation> {
        &mut self
            .lease
            .as_mut()
            .unwrap_or_else(|| unreachable!("an active guard owns one arena lease"))
            .storage
    }

    fn into_lease(mut self) -> ProgramEvaluationArenaLeaseV1<Evaluation> {
        self.lease
            .take()
            .unwrap_or_else(|| unreachable!("an active guard owns one arena lease"))
    }
}

impl<Evaluation> Drop for ProgramEvaluationArenaGuardV1<'_, Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    fn drop(&mut self) {
        let Some(lease) = self.lease.take() else {
            return;
        };
        // Эксклюзивное заимствование указывает ровно на слот, из которого
        // guard забрал storage. Drop не проверяет этот структурный инвариант
        // паникой: evaluator unwind иначе мог бы превратиться в abort.
        *self.destination = Some(lease.storage);
    }
}

impl<Evaluation> ProgramEvaluationArenaPoolV1<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| Some(ProgramEvaluationArenaV1::empty())),
        }
    }

    fn guard(
        &mut self,
        slot: ObservationArenaSlotV1,
    ) -> Option<ProgramEvaluationArenaGuardV1<'_, Evaluation>> {
        let destination = self.slots.get_mut(slot.index())?;
        let storage = destination.take()?;
        Some(ProgramEvaluationArenaGuardV1 {
            destination,
            lease: Some(ProgramEvaluationArenaLeaseV1 { storage }),
        })
    }

    fn restore(&mut self, returned: ProgramEvaluationArenaReturnV1<Evaluation>) {
        // Маршрут возврата минтится тем же observation, который выбрал слот
        // ограниченной арены; внешнего конструктора для такого слота нет.
        let destination = self
            .slots
            .get_mut(returned.slot.index())
            .unwrap_or_else(|| unreachable!("observation minted a bounded arena slot"));
        // Move-only lease удерживает storage до единственного retirement, поэтому
        // занятый destination означал бы повторный возврат одного владения.
        if destination.is_some() {
            unreachable!("a move-only Program arena cannot be returned twice");
        }
        *destination = Some(returned.storage);
    }
}

// Порядок координат совпадает с физическим владением отчёта: constraint cells,
// relation members, causal records и плоские replay steps.
fn program_report_cardinality_is_exact(actual: [usize; 4], expected: [usize; 4]) -> bool {
    actual == expected
}

#[cfg(test)]
pub(crate) fn program_report_cardinality_is_exact_for_test(
    actual: [usize; 4],
    expected: [usize; 4],
) -> bool {
    program_report_cardinality_is_exact(actual, expected)
}

fn storage_has_spare_capacity<const N: usize>(
    lengths: [usize; N],
    capacities: [usize; N],
    additional: [usize; N],
) -> bool {
    lengths
        .into_iter()
        .zip(capacities)
        .zip(additional)
        .all(|((length, capacity), additional)| {
            capacity
                .checked_sub(length)
                .is_some_and(|spare| spare >= additional)
        })
}

#[cfg(test)]
pub(crate) fn storage_has_spare_capacity_for_test<const N: usize>(
    lengths: [usize; N],
    capacities: [usize; N],
    additional: [usize; N],
) -> bool {
    storage_has_spare_capacity(lengths, capacities, additional)
}

// Пятая координата — output arena. Избыточная ёмкость допустима, но все арены
// обязаны быть пусты и независимо покрывать заранее рассчитанный объём.
fn selected_program_storage_is_prepared(
    lengths: [usize; 5],
    capacities: [usize; 5],
    required: [usize; 5],
) -> bool {
    lengths == [0; 5] && storage_has_spare_capacity(lengths, capacities, required)
}

#[cfg(test)]
pub(crate) fn selected_program_storage_is_prepared_for_test(
    lengths: [usize; 5],
    capacities: [usize; 5],
    required: [usize; 5],
) -> bool {
    selected_program_storage_is_prepared(lengths, capacities, required)
}

struct ProgramPointCausalBuffersV1<'buffers> {
    considered_state_index: Option<usize>,
    records: &'buffers mut Vec<ProgramPointCausalRecordV1>,
    steps: &'buffers mut Vec<PointOccurrenceAbsenceStepV1>,
}

enum ProgramConstraintEvidenceCaptureV1<'buffers, Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    None,
    Search(&'buffers mut SearchProbe),
    Report {
        cells: &'buffers mut Vec<ProgramConstraintCellV1<Evaluation>>,
        relation_members: &'buffers mut Vec<ProgramRelationMemberEvidenceV1>,
    },
}

/// Единственный accumulator плоской relation-arena. Физическая семья
/// endpoint-ов влияет только на member payload; capacity, span и verdict едины.
struct ProgramRelationEvidenceAccumulatorV1<'capture> {
    relation_members: Option<&'capture mut Vec<ProgramRelationMemberEvidenceV1>>,
    start: usize,
    expected: NonZeroUsize,
    written: usize,
    has_violation: bool,
}

impl<'capture> ProgramRelationEvidenceAccumulatorV1<'capture> {
    fn try_begin<'buffers, Evaluation>(
        capture: &'capture mut ProgramConstraintEvidenceCaptureV1<'buffers, Evaluation>,
        candidate_count: usize,
    ) -> Result<Self, ()>
    where
        Evaluation: ProgramConstraintEvaluatorSetV1,
    {
        let expected = NonZeroUsize::new(candidate_count).ok_or(())?;
        let relation_members = match capture {
            ProgramConstraintEvidenceCaptureV1::None
            | ProgramConstraintEvidenceCaptureV1::Search(_) => None,
            ProgramConstraintEvidenceCaptureV1::Report {
                relation_members, ..
            } => {
                if !storage_has_spare_capacity(
                    [relation_members.len()],
                    [relation_members.capacity()],
                    [candidate_count],
                ) {
                    return Err(());
                }
                Some(&mut **relation_members)
            }
        };
        let start = relation_members.as_ref().map_or(0, |members| members.len());
        Ok(Self {
            relation_members,
            start,
            expected,
            written: 0,
            has_violation: false,
        })
    }

    fn push(&mut self, member: ProgramRelationMemberEvidenceV1) -> Result<(), ()> {
        if self.written >= self.expected.get() {
            return Err(());
        }
        self.has_violation |= matches!(
            member.decision(),
            ProgramRelationMemberDecisionV1::Violation(_)
        );
        if let Some(relation_members) = self.relation_members.as_mut() {
            relation_members.push(member);
        }
        self.written = self.written.checked_add(1).ok_or(())?;
        Ok(())
    }

    fn finish(self) -> Option<(Option<NonEmptyRelationMemberSpanV1>, bool)> {
        if self.written != self.expected.get() {
            return None;
        }
        let span = match self.relation_members {
            None => None,
            Some(relation_members) => {
                let expected_end = self.start.checked_add(self.expected.get())?;
                if relation_members.len() != expected_end {
                    return None;
                }
                Some(NonEmptyRelationMemberSpanV1::from_start_and_len(
                    self.start,
                    self.expected.get(),
                )?)
            }
        };
        Some((span, self.has_violation))
    }
}

fn project_relation_result<Evaluation>(
    span: Option<NonEmptyRelationMemberSpanV1>,
    has_violation: bool,
) -> Option<ProgramConstraintResultV1<Evaluation>>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    span.map(|span| {
        if has_violation {
            ProgramConstraintResultV1::Violation(ProgramConstraintViolationEvidenceV1::Relation(
                span,
            ))
        } else {
            ProgramConstraintResultV1::Pass(ProgramConstraintPassEvidenceV1::Relation(span))
        }
    })
}

/// A borrowed consumer shares the already resolved physical case. It cannot
/// change bindings or retain a workspace view across cases.
trait ProgramPhysicalCaseObserverV1 {
    fn observe(
        &mut self,
        case_index: usize,
        evaluation: &AppearanceEvaluationView<'_, '_>,
    ) -> Result<(), ProgramPhysicalCaseObserverErrorV1>;
}

enum ProgramPhysicalCaseObserverErrorV1 {
    ResourceExhausted,
    InternalInvariant,
}

fn map_physical_case_error<E>(
    error: ProgramPhysicalCaseObserverErrorV1,
) -> ProgramSessionEvaluationError<E> {
    match error {
        ProgramPhysicalCaseObserverErrorV1::ResourceExhausted => {
            ProgramSessionEvaluationError::ResourceExhausted
        }
        ProgramPhysicalCaseObserverErrorV1::InternalInvariant => {
            ProgramSessionEvaluationError::InternalInvariant
        }
    }
}

struct ProgramCandidateCollectionV1<'buffers, Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    evidence: ProgramConstraintEvidenceCaptureV1<'buffers, Evaluation>,
    outputs: Option<&'buffers mut Vec<ProgramPaintOutputV1>>,
    point_causal: Option<ProgramPointCausalBuffersV1<'buffers>>,
    physical_case: Option<&'buffers mut dyn ProgramPhysicalCaseObserverV1>,
}

impl<Evaluation> ProgramCandidateCollectionV1<'_, Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    const fn none() -> Self {
        Self {
            evidence: ProgramConstraintEvidenceCaptureV1::None,
            outputs: None,
            point_causal: None,
            physical_case: None,
        }
    }
}

fn prepare_program_evaluation_arena<Evaluation>(
    epoch: &ProgramEpochV1<Evaluation>,
    scenario_set: NonEmptyScenarioSetV1<'_>,
    arena: &mut ProgramEvaluationArenaV1<Evaluation>,
) -> Result<
    ProgramEvaluationCardinalityV1,
    ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>,
>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let counts = checked_program_epoch_evaluation_cardinality(epoch, scenario_set.len().get())
        .ok_or(ProgramSessionEvaluationError::ResourceExhausted)?;

    // The full report retains one cell per physical case and constraint.
    // Bound its product and the objective tables before reserving any of them.
    // Scalar fields and point observations keep their original budgets.
    if scenario_set.observation().declared_field().is_some()
        && (epoch.expanded_material_rows || scenario_set.observation().material_cases().is_some())
    {
        // One budget for the large, directly sized tables on native and WASM.
        // Keep two full grayscale axes with a unary report within a mobile
        // working set, and preserve room for the installed frame on rejection.
        const MAX_FIELD_TABLE_BYTES: usize = 64 * 1024 * 1024;
        let CompiledTargetSelectionV1::Computed(selection) = &epoch.target_selection else {
            return Err(ProgramSessionEvaluationError::InternalInvariant);
        };
        let rows = scenario_set.len().get();
        let targets_per_component = selection.largest_component();
        let tables = [
            (
                rows,
                size_of::<Vec<u32>>()
                    + size_of::<crate::program_wire::ProgramScenarioProvenanceV1>()
                    + 2 * size_of::<usize>(),
            ),
            (
                rows.saturating_mul(targets_per_component),
                size_of::<[f64; 3]>() + size_of::<Srgb8>(),
            ),
            (
                counts.selected,
                size_of::<ProgramConstraintCellV1<Evaluation>>()
                    + size_of::<crate::program_wire::ProgramAssessmentCellV1>(),
            ),
            (
                counts.selected_relation_members,
                size_of::<ProgramRelationMemberEvidenceV1>(),
            ),
            (
                counts.selected_point_records,
                size_of::<ProgramPointCausalRecordV1>(),
            ),
            (
                counts.selected_replay_steps,
                size_of::<PointOccurrenceAbsenceStepV1>(),
            ),
        ];
        let bytes = tables.into_iter().fold(0usize, |sum, (len, item)| {
            sum.saturating_add(len.saturating_mul(item))
        });
        if bytes > MAX_FIELD_TABLE_BYTES {
            return Err(ProgramSessionEvaluationError::ResourceExhausted);
        }
    }

    // Search и exhaustive conflict взаимоисключают друг друга в одном update.
    // Покомпонентный максимум резервируется до evaluator work: старые два
    // владельца буферов исчезают без ослабления fail-before-work.
    arena.clear();
    try_reserve_program_evaluation_buffer(
        &mut arena.cells,
        counts.selected.max(counts.exhaustive_conflict),
    )
    .map_err(|()| ProgramSessionEvaluationError::ResourceExhausted)?;
    try_reserve_program_evaluation_buffer(
        &mut arena.relation_members,
        counts
            .selected_relation_members
            .max(counts.exhaustive_relation_members),
    )
    .map_err(|()| ProgramSessionEvaluationError::ResourceExhausted)?;
    try_reserve_program_evaluation_buffer(
        &mut arena.point_causal_records,
        counts
            .selected_point_records
            .max(counts.exhaustive_point_records),
    )
    .map_err(|()| ProgramSessionEvaluationError::ResourceExhausted)?;
    try_reserve_program_evaluation_buffer(
        &mut arena.point_causal_steps,
        counts
            .selected_replay_steps
            .max(counts.exhaustive_replay_steps),
    )
    .map_err(|()| ProgramSessionEvaluationError::ResourceExhausted)?;
    // До verdict любой из трёх logical slots может стать новым Ready и потому
    // заранее покрывает outputs. Conflict очистит значения; перенос capacity
    // потребовал бы второго pool/lease authority вместо одной связанной arena.
    try_reserve_program_evaluation_buffer(&mut arena.outputs, epoch.outputs.len())
        .map_err(|()| ProgramSessionEvaluationError::ResourceExhausted)?;
    Ok(counts)
}

/// Per-Session mutable execution state bound weakly to one immutable compiled
/// owner generation. A transaction pins the generation before raw admission;
/// the Session itself cannot prolong the owner lifetime.
pub(crate) struct ProgramSessionPlan<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    goal: ProgramResolutionGoalV1,
    owner_generation: Weak<ProgramEpochV1<Evaluation>>,
    bindings: AdmittedAppearanceBindings,
    workspace: AppearanceWorkspace,
    presentation_cache: ProgramPresentationCacheV1,
    evaluation_arenas: ProgramEvaluationArenaPoolV1<Evaluation>,
    // Bounded exact-support history for committed field changes. It owns no
    // observation or epoch lease and only seeds the full final recheck.
    reuse_history: computed_assignment::ComponentReuseHistoryV1,
    // Initialized only by the private incoming continuous operation.
    // This scratch retains no epoch lease and does not affect ordinary search.
    reference_completion: computed_assignment::ReferenceCompletionScratchV1<Evaluation>,
    // Последнее owning-поле Plan: Session сначала уничтожает evidence/arenas,
    // затем executable artifact storage этой generation.
    family_artifacts: BoundFamilyArtifactBundleV2,
}

impl<Evaluation> Session<ProgramSessionPlan<Evaluation>>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    pub(crate) fn family_execution_bindings(&self) -> FamilyExecutionBindingsV2<'_> {
        self.plan().family_artifacts.execution_bindings()
    }
}

/// Mutable execution state не владеет arena: guard удерживает непересекающееся
/// заимствование pool на всём fallible evaluator work.
struct ProgramEvaluationRuntimeV1<'plan> {
    goal: ProgramResolutionGoalV1,
    bindings: &'plan mut AdmittedAppearanceBindings,
    workspace: &'plan mut AppearanceWorkspace,
    presentation_cache: &'plan mut ProgramPresentationCacheV1,
    family_artifacts: &'plan BoundFamilyArtifactBundleV2,
}

impl<Evaluation> ProgramSessionPlan<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    pub(crate) fn begin_update_with_goal(&mut self, goal: ProgramResolutionGoalV1) {
        self.goal = goal;
        self.reuse_history.begin_update();
    }
}

impl<Evaluation> session_private::PlanSealed for ProgramSessionPlan<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
}

impl<Evaluation> SessionPlanV1 for ProgramSessionPlan<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    type OwnerLease = ProgramOwnerLeaseV1<Evaluation>;
    type Verified = ProgramVerifiedOutcomeV1<Evaluation>;
    type Violation = ProgramViolationOutcomeV1<Evaluation>;
    type Incomplete = ComputedStoppedV1;
    type Error = ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>;

    fn try_acquire_owner(&self) -> Option<Self::OwnerLease> {
        self.owner_generation.upgrade().map(ProgramOwnerLeaseV1)
    }

    fn observation_schema<'a>(
        &'a self,
        owner: &'a Self::OwnerLease,
    ) -> &'a CanonicalObservationSchemaV1 {
        &owner.0.observation_group.schema
    }

    fn evaluate(
        &mut self,
        owner: &Self::OwnerLease,
        observation: RevisionBoundObservationV1,
        previous: Option<&Self::Verified>,
        _permit: SessionObservationBindingPermitV1,
    ) -> Result<SessionDecision<Self::Verified, Self::Violation, Self::Incomplete>, Self::Error>
    {
        #[cfg(test)]
        computed_assignment::reference_completion_incoming_test_hook(self, &owner.0, &observation);
        if matches!(
            owner.0.target_selection,
            CompiledTargetSelectionV1::Computed(_)
        ) {
            computed_assignment::evaluate(
                self,
                &owner.0,
                observation,
                previous.and_then(|value| match value {
                    ProgramVerifiedOutcomeV1::Computed(value) => Some(value),
                    ProgramVerifiedOutcomeV1::Legacy(_) => None,
                }),
            )
        } else {
            evaluate_program_session(
                self,
                &owner.0,
                observation,
                previous.and_then(ProgramVerifiedOutcomeV1::legacy),
            )
        }
    }

    fn begin_update(&mut self) {
        self.begin_update_with_goal(ProgramResolutionGoalV1::Quality);
    }

    fn commit_update(&mut self) {
        self.reuse_history.commit_update();
    }

    fn abort_update(&mut self) {
        self.reuse_history.abort_update();
    }

    fn retire_verified(&mut self, evidence: Self::Verified) {
        if let Some(arena) = evidence.into_arena() {
            self.evaluation_arenas.restore(arena);
        }
    }

    fn retire_violation(&mut self, evidence: Self::Violation) {
        if let ProgramViolationOutcomeV1::Legacy(evidence) = evidence {
            self.evaluation_arenas.restore(evidence.into_arena());
        }
    }
}

enum ProgramEvaluationOutcomeV1 {
    Verified { origin: CandidateOriginV1 },
    Conflict { considered_state_count: usize },
}

fn evaluate_program_session<Evaluation>(
    plan: &mut ProgramSessionPlan<Evaluation>,
    epoch: &ProgramEpochV1<Evaluation>,
    observation: RevisionBoundObservationV1,
    previous: Option<&ProgramVerifiedV1<Evaluation>>,
) -> ProgramSessionEvaluationResult<Evaluation>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let slot = observation.arena_slot();
    let ProgramSessionPlan {
        owner_generation: _,
        goal,
        bindings,
        workspace,
        presentation_cache,
        evaluation_arenas,
        reuse_history: _,
        reference_completion: _,
        family_artifacts,
    } = plan;
    let mut arena = evaluation_arenas
        .guard(slot)
        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    let mut runtime = ProgramEvaluationRuntimeV1 {
        goal: *goal,
        bindings,
        workspace,
        presentation_cache,
        family_artifacts,
    };
    let scenario_set = NonEmptyScenarioSetV1::from_admitted(&observation)
        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    let counts = prepare_program_evaluation_arena(epoch, scenario_set, arena.storage_mut())?;
    let outcome = evaluate_program_session_into(
        &mut runtime,
        epoch,
        scenario_set,
        arena.storage_mut(),
        counts,
        previous,
    )?;
    if matches!(&outcome, ProgramEvaluationOutcomeV1::Conflict { .. }) {
        // Conflict не имеет output-authority: сохраняется только capacity для
        // следующего prospective update, но ни одно значение не переживает verdict.
        arena.storage_mut().outputs.clear();
    }
    let content_identity = epoch
        .content_identity
        .legacy()
        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
    let report = ProgramReportV1 {
        content_identity,
        selection_release_identity: epoch.target_selection.release_identity(),
        observation,
        arena: arena.into_lease(),
    };
    Ok(match outcome {
        ProgramEvaluationOutcomeV1::Verified { origin } => {
            SessionDecision::Verified(ProgramVerifiedOutcomeV1::Legacy(ProgramVerifiedV1 {
                report,
                origin,
            }))
        }
        ProgramEvaluationOutcomeV1::Conflict {
            considered_state_count,
        } => SessionDecision::Violation(ProgramViolationOutcomeV1::Legacy(ProgramConflictV1 {
            report,
            considered_state_count,
        })),
    })
}

fn evaluate_program_session_into<Evaluation>(
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<Evaluation>,
    scenario_set: NonEmptyScenarioSetV1<'_>,
    arena: &mut ProgramEvaluationArenaV1<Evaluation>,
    counts: ProgramEvaluationCardinalityV1,
    previous: Option<&ProgramVerifiedV1<Evaluation>>,
) -> Result<
    ProgramEvaluationOutcomeV1,
    ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>,
>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let space = match &epoch.target_selection {
        CompiledTargetSelectionV1::FixedOnly => {
            return collect_program_candidate_into(
                runtime,
                epoch,
                scenario_set,
                CandidateOriginV1::Fixed,
                1,
                arena,
                counts,
                previous
                    .filter(|verified| {
                        matches!(verified.origin, CandidateOriginV1::Fixed)
                            && ProgramOwnerIdentityV1::Legacy(verified.report().content_identity())
                                == epoch.content_identity
                            && verified.report().selection_release_identity()
                                == epoch.target_selection.release_identity()
                    })
                    .map(|verified| (&verified.report.observation, &verified.report.arena.storage)),
            );
        }
        CompiledTargetSelectionV1::Finite { space, .. } => space,
        CompiledTargetSelectionV1::Computed(_) => {
            return Err(ProgramSessionEvaluationError::InternalInvariant);
        }
    };

    let state_count = space.state_count();
    for state in space.states() {
        let state_index = state.index();
        apply_joint_candidate::<Evaluation>(runtime, &state)?;
        if !scan_program_candidate(
            runtime,
            epoch,
            scenario_set,
            state_index,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1::none(),
            None,
        )? {
            // A selected tuple is never certified from its allocation-free
            // search pass. Re-apply and collect fresh terminal evidence.
            apply_joint_candidate::<Evaluation>(runtime, &state)?;
            match collect_program_candidate_into(
                runtime,
                epoch,
                scenario_set,
                CandidateOriginV1::DeclaredFinite(state_index),
                state_index + 1,
                arena,
                counts,
                None,
            )? {
                ProgramEvaluationOutcomeV1::Verified { .. } => {
                    return Ok(ProgramEvaluationOutcomeV1::Verified {
                        origin: CandidateOriginV1::DeclaredFinite(state_index),
                    });
                }
                ProgramEvaluationOutcomeV1::Conflict { .. } => {
                    // A selected finite state converts every fresh hard failure
                    // into FinalRecheckViolation inside collect_*. Reaching a
                    // plain Violation here means that contract was broken.
                    return Err(ProgramSessionEvaluationError::InternalInvariant);
                }
            }
        }
    }

    if !selected_program_storage_is_prepared(
        [
            arena.cells.len(),
            arena.relation_members.len(),
            arena.point_causal_records.len(),
            arena.point_causal_steps.len(),
            arena.outputs.len(),
        ],
        [
            arena.cells.capacity(),
            arena.relation_members.capacity(),
            arena.point_causal_records.capacity(),
            arena.point_causal_steps.capacity(),
            arena.outputs.capacity(),
        ],
        [
            counts.exhaustive_conflict,
            counts.exhaustive_relation_members,
            counts.exhaustive_point_records,
            counts.exhaustive_replay_steps,
            0,
        ],
    ) {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }

    for state in space.states() {
        let state_index = state.index();
        apply_joint_candidate::<Evaluation>(runtime, &state)?;
        if !scan_program_candidate(
            runtime,
            epoch,
            scenario_set,
            state_index,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1 {
                evidence: ProgramConstraintEvidenceCaptureV1::Report {
                    cells: &mut arena.cells,
                    relation_members: &mut arena.relation_members,
                },
                outputs: None,
                point_causal: Some(ProgramPointCausalBuffersV1 {
                    considered_state_index: Some(state_index),
                    records: &mut arena.point_causal_records,
                    steps: &mut arena.point_causal_steps,
                }),
                physical_case: None,
            },
            None,
        )? {
            return Err(ProgramSessionEvaluationError::InternalInvariant);
        }
    }
    if epoch
        .constraint_phases
        .contains(ProgramEvaluationPhaseV1::ReportOnly)
    {
        for state in space.states() {
            let state_index = state.index();
            apply_joint_candidate::<Evaluation>(runtime, &state)?;
            if scan_program_candidate(
                runtime,
                epoch,
                scenario_set,
                state_index,
                ProgramEvaluationPhaseV1::ReportOnly,
                ProgramCandidateCollectionV1 {
                    evidence: ProgramConstraintEvidenceCaptureV1::Report {
                        cells: &mut arena.cells,
                        relation_members: &mut arena.relation_members,
                    },
                    outputs: None,
                    point_causal: None,
                    physical_case: None,
                },
                None,
            )? {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            }
        }
    }
    if !program_report_cardinality_is_exact(
        [
            arena.cells.len(),
            arena.relation_members.len(),
            arena.point_causal_records.len(),
            arena.point_causal_steps.len(),
        ],
        [
            counts.exhaustive_conflict,
            counts.exhaustive_relation_members,
            counts.exhaustive_point_records,
            counts.exhaustive_replay_steps,
        ],
    ) {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }
    canonicalize_program_report_cells(&mut arena.cells, epoch.constraint_phases);

    Ok(ProgramEvaluationOutcomeV1::Conflict {
        considered_state_count: state_count,
    })
}

fn apply_joint_candidate<Evaluation>(
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    state: &AdmittedCompiledJointStateV1<'_>,
) -> Result<(), ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    for (target, candidate) in state.assignments() {
        runtime
            .bindings
            .overwrite_paint_input_at(target.binding, candidate)
            .map_err(map_program_execution_binding_error)?;
    }
    Ok(())
}

// Both paths establish the same selected physical assignment before providing these rows.
type ProgramPreviousRowsV1<'a, E> = (
    &'a RevisionBoundObservationV1,
    &'a ProgramEvaluationArenaV1<E>,
);

#[allow(
    clippy::too_many_arguments,
    reason = "the terminal candidate transaction carries one typed coordinate per bounded arena and baseline"
)]
fn collect_program_candidate_into<Evaluation>(
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<Evaluation>,
    scenario_set: NonEmptyScenarioSetV1<'_>,
    origin: CandidateOriginV1,
    considered_state_count: usize,
    arena: &mut ProgramEvaluationArenaV1<Evaluation>,
    counts: ProgramEvaluationCardinalityV1,
    previous: Option<ProgramPreviousRowsV1<'_, Evaluation>>,
) -> Result<
    ProgramEvaluationOutcomeV1,
    ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>,
>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let expected_cell_count = counts.selected;
    let expected_relation_member_count = counts.selected_relation_members;
    let expected_point_record_count = counts.selected_point_records;
    let expected_replay_step_count = counts.selected_replay_steps;
    if !selected_program_storage_is_prepared(
        [
            arena.cells.len(),
            arena.relation_members.len(),
            arena.point_causal_records.len(),
            arena.point_causal_steps.len(),
            arena.outputs.len(),
        ],
        [
            arena.cells.capacity(),
            arena.relation_members.capacity(),
            arena.point_causal_records.capacity(),
            arena.point_causal_steps.capacity(),
            arena.outputs.capacity(),
        ],
        [
            expected_cell_count,
            expected_relation_member_count,
            expected_point_record_count,
            expected_replay_step_count,
            epoch.outputs.len(),
        ],
    ) {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }
    let candidate_state_index = origin.declared_state_index().unwrap_or(0);
    let has_hard_constraints = epoch
        .constraint_phases
        .contains(ProgramEvaluationPhaseV1::Hard);
    let has_report_constraints = epoch
        .constraint_phases
        .contains(ProgramEvaluationPhaseV1::ReportOnly);
    let has_hard_violation = if has_hard_constraints {
        scan_program_candidate(
            runtime,
            epoch,
            scenario_set,
            candidate_state_index,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1 {
                evidence: ProgramConstraintEvidenceCaptureV1::Report {
                    cells: &mut arena.cells,
                    relation_members: &mut arena.relation_members,
                },
                outputs: Some(&mut arena.outputs),
                point_causal: Some(ProgramPointCausalBuffersV1 {
                    considered_state_index: None,
                    records: &mut arena.point_causal_records,
                    steps: &mut arena.point_causal_steps,
                }),
                physical_case: None,
            },
            previous,
        )?
    } else {
        false
    };
    if has_hard_violation && !matches!(origin, CandidateOriginV1::Fixed) {
        let state_index = candidate_state_index;
        // Search only nominates a finite state. Its fresh hard recheck owns the
        // terminal verdict, so diagnostics cannot mask or mutate that failure.
        if arena.cells.iter().any(|cell| !cell.is_hard()) {
            return Err(ProgramSessionEvaluationError::InternalInvariant);
        }
        let mut violations = arena
            .cells
            .iter()
            .filter(|cell| cell.result().is_violation());
        let first = violations
            .next()
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        let hard_violation_count = 1 + violations.count();
        return Err(ProgramSessionEvaluationError::FinalRecheckViolation {
            state_index,
            case_index: first.case_index,
            constraint: first.constraint,
            subject: first.subject,
            hard_violation_count,
        });
    }
    if has_report_constraints {
        let point_causal = (!has_hard_constraints).then_some(ProgramPointCausalBuffersV1 {
            considered_state_index: None,
            records: &mut arena.point_causal_records,
            steps: &mut arena.point_causal_steps,
        });
        if scan_program_candidate(
            runtime,
            epoch,
            scenario_set,
            candidate_state_index,
            ProgramEvaluationPhaseV1::ReportOnly,
            ProgramCandidateCollectionV1 {
                evidence: ProgramConstraintEvidenceCaptureV1::Report {
                    cells: &mut arena.cells,
                    relation_members: &mut arena.relation_members,
                },
                outputs: (!has_hard_constraints).then_some(&mut arena.outputs),
                point_causal,
                physical_case: None,
            },
            None,
        )? {
            return Err(ProgramSessionEvaluationError::InternalInvariant);
        }
    }
    if !has_hard_constraints && !has_report_constraints {
        scan_program_candidate(
            runtime,
            epoch,
            scenario_set,
            candidate_state_index,
            ProgramEvaluationPhaseV1::Hard,
            ProgramCandidateCollectionV1 {
                evidence: ProgramConstraintEvidenceCaptureV1::None,
                outputs: Some(&mut arena.outputs),
                point_causal: Some(ProgramPointCausalBuffersV1 {
                    considered_state_index: None,
                    records: &mut arena.point_causal_records,
                    steps: &mut arena.point_causal_steps,
                }),
                physical_case: None,
            },
            None,
        )?;
    }
    if !program_report_cardinality_is_exact(
        [
            arena.cells.len(),
            arena.relation_members.len(),
            arena.point_causal_records.len(),
            arena.point_causal_steps.len(),
        ],
        [
            expected_cell_count,
            expected_relation_member_count,
            expected_point_record_count,
            expected_replay_step_count,
        ],
    ) {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }
    canonicalize_program_report_cells(&mut arena.cells, epoch.constraint_phases);
    if has_hard_violation {
        Ok(ProgramEvaluationOutcomeV1::Conflict {
            considered_state_count,
        })
    } else {
        Ok(ProgramEvaluationOutcomeV1::Verified { origin })
    }
}

/// Each phase emits `state × physical case × ConstraintId` in order.
/// Only the concatenation of both phases needs to be reordered.
fn canonicalize_program_report_cells<Evaluation>(
    cells: &mut [ProgramConstraintCellV1<Evaluation>],
    phases: CompiledConstraintPhasesV1,
) where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    if !(phases.hard && phases.report_only) {
        return;
    }
    cells.sort_unstable_by_key(|cell| {
        (cell.candidate_state_index, cell.case_index, cell.constraint)
    });
}

fn resolve_visible_relation_endpoint<'view>(
    evaluation: &'view AppearanceEvaluationView<'_, '_>,
    contexts: &[CompiledOccurrenceContextV1],
    endpoint: CompiledVisibleRelationEndpointV1,
) -> Option<(
    &'view crate::appearance::ResolvedOccurrence,
    ProgramVisibleRelationBindingV1,
)> {
    let source = evaluation.occurrence_at(endpoint.slot)?;
    let context = contexts.get(endpoint.occurrence_context_index)?;
    if !coordinate_pair_matches(
        &context.occurrence,
        &context.slot,
        &endpoint.occurrence,
        &endpoint.slot,
    ) {
        return None;
    }
    let point = ProgramPointOccurrenceV1::from_resolved(source, context.context);
    Some((
        source,
        ProgramVisibleRelationBindingV1 {
            occurrence: endpoint.occurrence,
            physical: point.binding(),
        },
    ))
}

fn scan_program_candidate<Evaluation>(
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<Evaluation>,
    scenario_set: NonEmptyScenarioSetV1<'_>,
    candidate_state_index: usize,
    phase: ProgramEvaluationPhaseV1,
    collection: ProgramCandidateCollectionV1<'_, Evaluation>,
    previous: Option<ProgramPreviousRowsV1<'_, Evaluation>>,
) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    scan_program_candidate_scoped(
        runtime,
        epoch,
        scenario_set,
        candidate_state_index,
        phase,
        collection,
        ProgramCandidateScanV1::Full { previous },
    )
}

enum ProgramCandidateScanV1<'a, Evaluation: ProgramConstraintEvaluatorSetV1> {
    Full {
        previous: Option<ProgramPreviousRowsV1<'a, Evaluation>>,
    },
    // A component search cannot reuse a previous full-frame certificate.
    Constraints {
        indices: &'a [usize],
        physical: Option<&'a CompiledAppearanceConeV1>,
    },
    // A search probe retains original case ordinals. It may reject a tuple,
    // but cannot materialize outputs or stand in for a complete-frame scan.
    Cases {
        indices: Option<&'a [usize]>,
        physical: Option<&'a CompiledAppearanceConeV1>,
        cases: &'a [usize],
    },
}

fn prepare_candidate_paints<'program, 'bindings, 'workspace>(
    graph: &'program CompiledAppearanceGraph,
    physical: Option<&'program CompiledAppearanceConeV1>,
    bindings: &'bindings AdmittedAppearanceBindings,
    schema: &[SurfaceInputPortId],
    workspace: &'workspace mut AppearanceWorkspace,
) -> Result<PreparedAppearancePaints<'program, 'bindings, 'workspace>, BindingError> {
    match physical {
        Some(cone) => graph.prepare_scoped_surface_cases(cone, bindings, workspace),
        None => graph.prepare_paints_for_surface_cases(bindings, schema.iter().copied(), workspace),
    }
}

/// Search can assess one compiled independent component. The final candidate
/// still uses the unfiltered scan above, including every required constraint.
fn scan_program_candidate_scoped<Evaluation>(
    runtime: &mut ProgramEvaluationRuntimeV1<'_>,
    epoch: &ProgramEpochV1<Evaluation>,
    scenario_set: NonEmptyScenarioSetV1<'_>,
    candidate_state_index: usize,
    phase: ProgramEvaluationPhaseV1,
    collection: ProgramCandidateCollectionV1<'_, Evaluation>,
    scope: ProgramCandidateScanV1<'_, Evaluation>,
) -> Result<bool, ProgramSessionEvaluationError<ProgramEvaluatorError<Evaluation>>>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let (previous, constraint_indices, physical, case_indices) = match scope {
        ProgramCandidateScanV1::Full { previous } => (previous, None, None, None),
        ProgramCandidateScanV1::Constraints { indices, physical } => {
            (None, Some(indices), physical, None)
        }
        ProgramCandidateScanV1::Cases {
            indices,
            physical,
            cases,
        } => (None, indices, physical, Some(cases)),
    };
    let ProgramCandidateCollectionV1 {
        mut evidence,
        mut outputs,
        mut point_causal,
        mut physical_case,
    } = collection;
    if case_indices.is_some() && (outputs.is_some() || point_causal.is_some()) {
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }
    let observation = scenario_set.observation();
    let schema = &epoch.observation_group.schema;
    if !observation.shares_schema_backing_with(schema) {
        observation
            .validate_surface_schema(schema.as_slice())
            .map_err(ProgramSessionEvaluationError::ObservationSchemaMismatch)?;
        return Err(ProgramSessionEvaluationError::InternalInvariant);
    }

    let case_count = scenario_set.len().get();
    let previous_storage = previous.filter(|(observation, _)| {
        physical_case.is_none()
            && Evaluation::supports_evidence_copy()
            && !epoch
                .constraint_phases
                .contains(ProgramEvaluationPhaseV1::ReportOnly)
            && observation.shares_schema_backing_with(schema)
            && observation.materials() == scenario_set.observation().materials()
            && (observation.physical_case_count() == case_count
                || scenario_set
                    .observation()
                    .added_pixel_cases_since(observation)
                    .is_some())
    });
    let previous_strides = previous_storage
        .map(|(previous_observation, storage)| {
            // Размер строки уже задан неизменяемой программой. Не выводим его
            // заново делением длины отчёта на число физических сценариев.
            let strides = [
                epoch.constraints.len(),
                epoch.relation_members_per_case,
                epoch.point_presentations.len(),
                epoch.point_presentations.steps_per_case(),
            ];
            let lengths = [
                storage.cells.len(),
                storage.relation_members.len(),
                storage.point_causal_records.len(),
                storage.point_causal_steps.len(),
            ];
            if lengths.into_iter().zip(strides).any(|(length, stride)| {
                stride.checked_mul(previous_observation.physical_case_count()) != Some(length)
            }) {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            }
            Ok(strides)
        })
        .transpose()?;
    if let (Some(outputs), Some((_, storage))) = (outputs.as_deref_mut(), previous_storage) {
        if outputs.is_empty() {
            outputs.extend_from_slice(&storage.outputs);
        }
    }
    let remap_pixels = previous_storage
        .is_some_and(|(accepted, _)| observation.added_pixel_cases_since(accepted).is_some());
    let mut previous_cursor = 0;
    let mut has_hard_violation = false;
    let mut output_mismatch = None;
    // Paint/opacity stay fixed throughout this candidate and phase. Borrow
    // the workspace once, but defer physical preparation until a case cannot
    // reuse exact evidence. A fully unchanged update performs no Paint work.
    let mut workspace = Some(&mut *runtime.workspace);
    let mut prepared_paints = None;
    let scan_count = case_indices.map_or(case_count, <[usize]>::len);
    let constraint_count = constraint_indices.map_or(epoch.constraints.len(), <[usize]>::len);
    if let ProgramConstraintEvidenceCaptureV1::Search(probe) = &mut evidence {
        probe
            .begin(scan_count, constraint_count)
            .map_err(|()| ProgramSessionEvaluationError::ResourceExhausted)?;
    }
    for ordinal in 0..scan_count {
        let case_index = case_indices.map_or(ordinal, |cases| cases[ordinal]);
        let values = scenario_set
            .physical_values(case_index)
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
        if values.len() != schema.as_slice().len() {
            let binding_index = values.len().min(schema.as_slice().len());
            return Err(ProgramSessionEvaluationError::ObservationSchemaMismatch(
                ObservationSchemaMismatchV1::new(
                    case_index,
                    binding_index,
                    schema.as_slice().get(binding_index).copied(),
                    None,
                ),
            ));
        }
        if let (Some((previous_observation, storage)), Some(strides)) =
            (previous_storage, previous_strides)
        {
            // Cases in related registered frames have a strict shared tuple order.
            // Advance both sorted projections once, even when insertion shifts every later rank.
            let previous_index = if remap_pixels {
                loop {
                    let Some(prior) = previous_observation.physical_values(previous_cursor) else {
                        break None;
                    };
                    match prior.iter().cmp(values.iter()) {
                        std::cmp::Ordering::Less => previous_cursor += 1,
                        std::cmp::Ordering::Equal => {
                            let matched = previous_cursor;
                            previous_cursor += 1;
                            break Some(matched);
                        }
                        std::cmp::Ordering::Greater => break None,
                    }
                }
            } else {
                (previous_observation.physical_values(case_index) == Some(values))
                    .then_some(case_index)
            };
            if let Some(previous_index) = previous_index {
                if let ProgramConstraintEvidenceCaptureV1::Report {
                    cells,
                    relation_members,
                } = &mut evidence
                {
                    let cell_start = previous_index * strides[0];
                    let relation_start = previous_index * strides[1];
                    let previous_cells = storage
                        .cells
                        .get(cell_start..cell_start + strides[0])
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    let previous_relations = storage
                        .relation_members
                        .get(relation_start..relation_start + strides[1])
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    if !storage_has_spare_capacity(
                        [cells.len(), relation_members.len()],
                        [cells.capacity(), relation_members.capacity()],
                        [previous_cells.len(), previous_relations.len()],
                    ) {
                        return Err(ProgramSessionEvaluationError::InternalInvariant);
                    }
                    has_hard_violation |= previous_cells
                        .iter()
                        .any(|cell| cell.result().is_violation());
                    for cell in previous_cells {
                        let mut copied = cell
                            .try_copy()
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        copied.case_index = case_index;
                        match &mut copied.result {
                            ProgramConstraintResultV1::Pass(
                                ProgramConstraintPassEvidenceV1::Relation(span),
                            )
                            | ProgramConstraintResultV1::Violation(
                                ProgramConstraintViolationEvidenceV1::Relation(span),
                            ) => {
                                let within_row = span
                                    .start
                                    .checked_sub(relation_start)
                                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                                span.start = relation_members.len() + within_row;
                            }
                            _ => {}
                        }
                        cells.push(copied);
                    }
                    relation_members.extend_from_slice(previous_relations);
                }
                if let Some(point_causal) = point_causal.as_mut() {
                    let record_start = previous_index * strides[2];
                    let step_start = previous_index * strides[3];
                    let previous_records = storage
                        .point_causal_records
                        .get(record_start..record_start + strides[2])
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    let previous_steps = storage
                        .point_causal_steps
                        .get(step_start..step_start + strides[3])
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    if !storage_has_spare_capacity(
                        [point_causal.records.len(), point_causal.steps.len()],
                        [
                            point_causal.records.capacity(),
                            point_causal.steps.capacity(),
                        ],
                        [previous_records.len(), previous_steps.len()],
                    ) {
                        return Err(ProgramSessionEvaluationError::InternalInvariant);
                    }
                    for record in previous_records {
                        let mut record = *record;
                        record.case_index = case_index;
                        let within_row = record
                            .replay
                            .start
                            .checked_sub(step_start)
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        record.replay.start = point_causal.steps.len() + within_row;
                        point_causal.records.push(record);
                    }
                    point_causal.steps.extend_from_slice(previous_steps);
                }
                continue;
            }
        }
        if prepared_paints.is_none() {
            prepared_paints = Some(
                prepare_candidate_paints(
                    &epoch.graph,
                    physical,
                    runtime.bindings,
                    schema.as_slice(),
                    workspace
                        .take()
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?,
                )
                .map_err(map_program_execution_binding_error)?,
            );
        }
        let evaluation = prepared_paints
            .as_mut()
            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?
            .evaluate_physical_case(values);
        if let Some(observer) = physical_case.as_mut() {
            observer
                .observe(case_index, &evaluation)
                .map_err(map_physical_case_error)?;
        }
        runtime.presentation_cache.begin_case(phase);

        if let Some(point_causal) = point_causal.as_mut() {
            // Предварительный расчёт зарезервировал арены целиком. Локальная
            // проверка не даёт причинному replay незаметно начать аллоцировать.
            if !storage_has_spare_capacity(
                [point_causal.records.len(), point_causal.steps.len()],
                [
                    point_causal.records.capacity(),
                    point_causal.steps.capacity(),
                ],
                [
                    epoch.point_presentations.len(),
                    epoch.point_presentations.steps_per_case(),
                ],
            ) {
                return Err(ProgramSessionEvaluationError::InternalInvariant);
            }
            for (presentation_ordinal, presentation) in epoch.point_presentations.iter().enumerate()
            {
                let resolved = runtime
                    .presentation_cache
                    .resolve(
                        &evaluation,
                        presentation_ordinal,
                        presentation,
                        Some(point_causal.steps),
                    )
                    .map_err(|()| ProgramSessionEvaluationError::InternalInvariant)?;
                let replay = resolved
                    .replay
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                point_causal.records.push(ProgramPointCausalRecordV1 {
                    considered_state_index: point_causal.considered_state_index,
                    case_index,
                    presentation_root: presentation.root,
                    release: presentation.absence_release,
                    replay,
                });
            }
        }

        for ordinal in 0..constraint_count {
            let index = constraint_indices.map_or(ordinal, |indices| indices[ordinal]);
            let constraint = &epoch.constraints[index];
            if !phase.includes(constraint.mode) {
                continue;
            }
            let (subject, result, is_violation) = match &constraint.body {
                CompiledProgramConstraintBodyV1::VisibleUnary {
                    occurrence,
                    slot,
                    occurrence_context_index,
                    invocation,
                } => {
                    let source = evaluation
                        .occurrence_at(*slot)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    let binding = epoch
                        .occurrence_contexts
                        .get(*occurrence_context_index)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    if !coordinate_pair_matches(
                        &binding.occurrence,
                        &binding.slot,
                        occurrence,
                        slot,
                    ) {
                        return Err(ProgramSessionEvaluationError::InternalInvariant);
                    }
                    let point = ProgramPointOccurrenceV1::from_resolved(source, binding.context);
                    let assess = || {
                        Evaluation::assess(&epoch.evaluator, point, *invocation).map_err(
                            |ProgramPointAssessmentErrorV1::Evaluator(source)| {
                                ProgramSessionEvaluationError::Evaluator {
                                    case_index,
                                    constraint: constraint.id,
                                    occurrence: *occurrence,
                                    context: binding.context,
                                    source,
                                }
                            },
                        )
                    };
                    let subject = ProgramConstraintSubjectV1::VisibleUnary {
                        occurrence: *occurrence,
                        context: binding.context,
                    };
                    if let ProgramConstraintEvidenceCaptureV1::Search(probe) = &mut evidence {
                        let verdict = || {
                            assess().map(|decision| matches!(decision, HardDecision::Violation(_)))
                        };
                        let violation = if Evaluation::reusable_point_verdict(*invocation) {
                            probe.point_verdict(index, point.target(), verdict)?
                        } else {
                            verdict()?
                        };
                        (subject, None, violation)
                    } else {
                        let (result, is_violation) = match assess()? {
                            HardDecision::Pass(evidence) => {
                                debug_assert_eq!(
                                    Evaluation::pass_binding(&evidence).physical(),
                                    source.visible_point_binding(),
                                );
                                debug_assert_eq!(
                                    Evaluation::pass_binding(&evidence).context(),
                                    binding.context,
                                );
                                (
                                    ProgramConstraintResultV1::Pass(
                                        ProgramConstraintPassEvidenceV1::VisibleUnary(evidence),
                                    ),
                                    false,
                                )
                            }
                            HardDecision::Violation(evidence) => {
                                debug_assert_eq!(
                                    Evaluation::violation_binding(&evidence).physical(),
                                    source.visible_point_binding(),
                                );
                                debug_assert_eq!(
                                    Evaluation::violation_binding(&evidence).context(),
                                    binding.context,
                                );
                                (
                                    ProgramConstraintResultV1::Violation(
                                        ProgramConstraintViolationEvidenceV1::VisibleUnary(
                                            evidence,
                                        ),
                                    ),
                                    true,
                                )
                            }
                        };
                        (subject, Some(result), is_violation)
                    }
                }
                CompiledProgramConstraintBodyV1::IntrinsicUnary {
                    target_id,
                    target,
                    invocation,
                } => {
                    let value = runtime
                        .bindings
                        .paint_input_at(*target)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    let binding = ProgramIntrinsicPaintBindingV1 {
                        target: *target_id,
                        value,
                    };
                    let (measurement, decision) = invocation
                        .assess(value.source(), runtime.family_artifacts)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    let (result, is_violation) = match decision {
                        HardDecision::Pass(proof) => (
                            ProgramConstraintResultV1::Pass(
                                ProgramConstraintPassEvidenceV1::IntrinsicUnary(
                                    ProgramIntrinsicUnaryPassEvidenceV1 {
                                        binding,
                                        measurement,
                                        proof,
                                    },
                                ),
                            ),
                            false,
                        ),
                        HardDecision::Violation(proof) => (
                            ProgramConstraintResultV1::Violation(
                                ProgramConstraintViolationEvidenceV1::IntrinsicUnary(
                                    ProgramIntrinsicUnaryViolationEvidenceV1 {
                                        binding,
                                        measurement,
                                        proof,
                                    },
                                ),
                            ),
                            true,
                        ),
                    };
                    (
                        ProgramConstraintSubjectV1::IntrinsicUnary { target: *target_id },
                        Some(result),
                        is_violation,
                    )
                }
                CompiledProgramConstraintBodyV1::IntrinsicRelation {
                    reference,
                    candidates,
                    invocation,
                } => {
                    let mut relation_evidence = ProgramRelationEvidenceAccumulatorV1::try_begin(
                        &mut evidence,
                        candidates.len(),
                    )
                    .map_err(|()| ProgramSessionEvaluationError::InternalInvariant)?;
                    let reference_value = runtime
                        .bindings
                        .paint_input_at(reference.target)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    let reference_binding = ProgramIntrinsicPaintBindingV1 {
                        target: reference.target_id,
                        value: reference_value,
                    };
                    for candidate in candidates.iter() {
                        let candidate_value = runtime
                            .bindings
                            .paint_input_at(candidate.target)
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        let candidate_binding = ProgramIntrinsicPaintBindingV1 {
                            target: candidate.target_id,
                            value: candidate_value,
                        };
                        let (measurement, decision) = invocation
                            .assess(
                                reference_value.source(),
                                candidate_value.source(),
                                [0; 2],
                                runtime.family_artifacts,
                            )
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        let decision = match decision {
                            HardDecision::Pass(pass) => ProgramRelationMemberDecisionV1::Pass(pass),
                            HardDecision::Violation(evidence) => {
                                ProgramRelationMemberDecisionV1::Violation(evidence)
                            }
                        };
                        relation_evidence
                            .push(ProgramRelationMemberEvidenceV1::Intrinsic {
                                reference: reference_binding,
                                candidate: candidate_binding,
                                measurement,
                                decision,
                            })
                            .map_err(|()| ProgramSessionEvaluationError::InternalInvariant)?;
                    }
                    let (span, has_violation) = relation_evidence
                        .finish()
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    (
                        ProgramConstraintSubjectV1::IntrinsicRelation {
                            reference: reference.target_id,
                        },
                        project_relation_result(span, has_violation),
                        has_violation,
                    )
                }
                CompiledProgramConstraintBodyV1::VisibleRelation {
                    reference,
                    candidates,
                    invocation,
                } => {
                    let mut relation_evidence = ProgramRelationEvidenceAccumulatorV1::try_begin(
                        &mut evidence,
                        candidates.len(),
                    )
                    .map_err(|()| ProgramSessionEvaluationError::InternalInvariant)?;
                    let (reference_pixel, reference_binding) = resolve_visible_relation_endpoint(
                        &evaluation,
                        &epoch.occurrence_contexts,
                        *reference,
                    )
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    for candidate in candidates.iter().copied() {
                        let (candidate_pixel, candidate_binding) =
                            resolve_visible_relation_endpoint(
                                &evaluation,
                                &epoch.occurrence_contexts,
                                candidate,
                            )
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        let same_pixel = constraint
                            .same_pixel_input
                            .is_some_and(|slot| values[slot].srgb8() == Srgb8::new([1; 3]));
                        // Contrast placement binds the coincidence input only for uses
                        // of one original surface, even if their projected slots differ.
                        let shared_backdrop = epoch
                            .graph
                            .share_backdrop(reference.slot, candidate.slot)
                            || same_pixel
                                && matches!(
                                    invocation,
                                    CompiledCoreRelationInvocationV1::VisibleContrastOrder { .. }
                                );
                        let (measurement, decision) = invocation
                            .assess_visible(
                                [reference_pixel, candidate_pixel],
                                epoch.relation_radii(same_pixel, reference_pixel, candidate_pixel),
                                shared_backdrop,
                                runtime.family_artifacts,
                            )
                            .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        let decision = match decision {
                            HardDecision::Pass(pass) => ProgramRelationMemberDecisionV1::Pass(pass),
                            HardDecision::Violation(evidence) => {
                                ProgramRelationMemberDecisionV1::Violation(evidence)
                            }
                        };
                        relation_evidence
                            .push(ProgramRelationMemberEvidenceV1::Visible {
                                reference: reference_binding,
                                candidate: candidate_binding,
                                measurement,
                                decision,
                            })
                            .map_err(|()| ProgramSessionEvaluationError::InternalInvariant)?;
                    }
                    let (span, has_violation) = relation_evidence
                        .finish()
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    (
                        ProgramConstraintSubjectV1::VisibleRelation {
                            reference: reference.occurrence,
                            context: reference_binding.physical.context(),
                        },
                        project_relation_result(span, has_violation),
                        has_violation,
                    )
                }
                CompiledProgramConstraintBodyV1::ComputedVisibleRelation {
                    occurrences,
                    hierarchy,
                } => {
                    let mut relation_evidence = ProgramRelationEvidenceAccumulatorV1::try_begin(
                        &mut evidence,
                        occurrences.len() - 1,
                    )
                    .map_err(|()| ProgramSessionEvaluationError::InternalInvariant)?;
                    for (index, pair) in occurrences.windows(2).enumerate() {
                        let (stronger, stronger_binding) = resolve_visible_relation_endpoint(
                            &evaluation,
                            &epoch.occurrence_contexts,
                            pair[0],
                        )
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        let (weaker, weaker_binding) = resolve_visible_relation_endpoint(
                            &evaluation,
                            &epoch.occurrence_contexts,
                            pair[1],
                        )
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                        let measurement = hierarchy.measure_local_pair(
                            index,
                            Srgb8::new(stronger.visible()),
                            Srgb8::new(weaker.visible()),
                            Srgb8::new(stronger.certificate().backdrop_rgb()),
                            Srgb8::new(weaker.certificate().backdrop_rgb()),
                        );
                        let decision = if measurement.satisfied() {
                            ProgramRelationMemberDecisionV1::Pass(
                                CoreRelationPassV1::TonalHierarchy,
                            )
                        } else {
                            ProgramRelationMemberDecisionV1::Violation(
                                CoreRelationViolationV1::TonalHierarchy,
                            )
                        };
                        relation_evidence
                            .push(ProgramRelationMemberEvidenceV1::TonalHierarchy {
                                stronger: stronger_binding,
                                weaker: weaker_binding,
                                measurement: CoreRelationMeasurementV1::TonalHierarchy(measurement),
                                decision,
                            })
                            .map_err(|()| ProgramSessionEvaluationError::InternalInvariant)?;
                    }
                    let (span, has_violation) = relation_evidence
                        .finish()
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    (
                        ProgramConstraintSubjectV1::ComputedVisibleRelation,
                        project_relation_result(span, has_violation),
                        has_violation,
                    )
                }
                CompiledProgramConstraintBodyV1::PointPresentation {
                    presentation_ordinal,
                    terminal,
                    convention,
                } => {
                    let presentation = epoch
                        .point_presentations
                        .entries
                        .get(*presentation_ordinal)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    if presentation.terminal != *terminal {
                        return Err(ProgramSessionEvaluationError::InternalInvariant);
                    }
                    let resolved = runtime
                        .presentation_cache
                        .resolve(&evaluation, *presentation_ordinal, presentation, None)
                        .map_err(|()| ProgramSessionEvaluationError::InternalInvariant)?;
                    let result = if convention.forces_absent_mutation() {
                        ProgramConstraintResultV1::Violation(
                            ProgramConstraintViolationEvidenceV1::DeclaredSrgb8CleanSet(
                                DeclaredSrgb8CleanSetViolationV1::FinalOwnedDomainAbsent,
                            ),
                        )
                    } else {
                        match resolved.domain {
                            ExactFinalOwnedPointDomainV1::Empty => {
                                ProgramConstraintResultV1::Violation(
                                    ProgramConstraintViolationEvidenceV1::DeclaredSrgb8CleanSet(
                                        DeclaredSrgb8CleanSetViolationV1::FinalOwnedDomainAbsent,
                                    ),
                                )
                            }
                            ExactFinalOwnedPointDomainV1::Singleton { visible } => {
                                let visible = Srgb8::new(visible);
                                match convention.classifier.classify(visible) {
                                ExactNominalSrgb8CleanSetDecisionV1::Accepted => {
                                    ProgramConstraintResultV1::Pass(
                                        ProgramConstraintPassEvidenceV1::DeclaredSrgb8CleanSet(
                                            DeclaredSrgb8CleanSetPassV1 { visible },
                                        ),
                                    )
                                }
                                ExactNominalSrgb8CleanSetDecisionV1::Rejected(interval) => {
                                    ProgramConstraintResultV1::Violation(
                                        ProgramConstraintViolationEvidenceV1::DeclaredSrgb8CleanSet(
                                            DeclaredSrgb8CleanSetViolationV1::Rejected {
                                                visible,
                                                rejected_blue_interval: interval,
                                            },
                                        ),
                                    )
                                }
                            }
                            }
                        }
                    };
                    let is_violation = result.is_violation();
                    (
                        ProgramConstraintSubjectV1::PointPresentation {
                            target: PointPresentationTargetV1 {
                                root: presentation.root,
                                occurrence: presentation.target,
                                absence_release: presentation.absence_release,
                            },
                            terminal: *terminal,
                        },
                        Some(result),
                        is_violation,
                    )
                }
            };
            if constraint.mode.rejects_candidate() && is_violation {
                has_hard_violation = true;
            }
            if let ProgramConstraintEvidenceCaptureV1::Search(probe) = &mut evidence {
                probe.cells.push(SearchCell {
                    case: case_index,
                    violation: is_violation,
                });
            }
            if let ProgramConstraintEvidenceCaptureV1::Report { cells, .. } = &mut evidence {
                let result = result.ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                let case_origin = if observation.declared_field().is_some()
                    || observation.material_cases().is_some()
                {
                    let CompiledTargetSelectionV1::Computed(selection) = &epoch.target_selection
                    else {
                        return Err(ProgramSessionEvaluationError::InternalInvariant);
                    };
                    let (inputs, materials) = selection
                        .constraint_inputs(index)
                        .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                    observation
                        .case_origin(
                            inputs,
                            observation.reads_byte(materials, &epoch.material_ports),
                            case_index,
                        )
                        .map_err(|()| ProgramSessionEvaluationError::InternalInvariant)?
                } else {
                    crate::program_diagnostics::ProgramCaseOriginV1::Observed
                };
                cells.push(ProgramConstraintCellV1 {
                    candidate_state_index,
                    case_index,
                    case_origin,
                    constraint: constraint.id,
                    subject,
                    mode: constraint.mode,
                    result,
                });
            }
        }

        if let Some(outputs) = outputs.as_deref_mut() {
            for (output_index, output) in epoch.outputs.iter().enumerate() {
                let paint = evaluation
                    .paint_at(output.paint)
                    .copied()
                    .ok_or(ProgramSessionEvaluationError::InternalInvariant)?;
                if paint.id() != output.paint_id {
                    return Err(ProgramSessionEvaluationError::InternalInvariant);
                }
                let routed = ProgramPaintOutputV1 {
                    output: output.output,
                    paint,
                };
                if outputs.len() == output_index {
                    outputs.push(routed);
                } else if outputs.get(output_index).copied() != Some(routed)
                    && output_mismatch.is_none()
                {
                    output_mismatch =
                        Some(ProgramSessionEvaluationError::OutputVariesAcrossCases {
                            output: output.output,
                            first_case: 0,
                            actual_case: case_index,
                        });
                }
            }
        }
    }

    if let Some(error) = output_mismatch {
        Err(error)
    } else {
        Ok(has_hard_violation)
    }
}

fn map_program_execution_binding_error<EvaluationError>(
    error: BindingError,
) -> ProgramSessionEvaluationError<EvaluationError> {
    match error {
        BindingError::ResourceExhausted => ProgramSessionEvaluationError::ResourceExhausted,
        _ => ProgramSessionEvaluationError::InternalInvariant,
    }
}

fn validate_surface_input_bijection<Evaluation>(
    program: &Program<Evaluation>,
) -> Result<(), ProgramCompileError>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let mut bindings = Vec::new();
    bindings
        .try_reserve_exact(program.surfaces.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for surface in &program.surfaces {
        if let Surface::Input { id, input } = *surface {
            bindings.push((input, id));
        }
    }
    bindings.sort_unstable();

    for pair in bindings.windows(2) {
        if let [
            (first_input, first_surface),
            (duplicate_input, duplicate_surface),
        ] = pair
        {
            if first_input == duplicate_input {
                return Err(ProgramCompileError::DuplicateSurfaceInputBinding {
                    input: *first_input,
                    first: *first_surface,
                    duplicate: *duplicate_surface,
                });
            }
        }
    }

    for input in &program.observation_group.surface_input_ports {
        if bindings
            .binary_search_by_key(input, |(bound, _surface)| *bound)
            .is_err()
        {
            return Err(ProgramCompileError::UnusedSurfaceInputPort { input: *input });
        }
    }
    Ok(())
}

type PriorCompilationV1<'a, E> = (&'a ProgramEpochV1<E>, Option<&'a ComputedVerifiedV1<E>>);

fn prepare_program<Evaluation>(
    mut program: Program<Evaluation>,
    expanded_material_rows: bool,
    prior: Option<PriorCompilationV1<'_, Evaluation>>,
) -> Result<ProgramEpochV1<Evaluation>, ProgramCompileError>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    if program.observation_group.surface_input_ports.is_empty() {
        return Err(ProgramCompileError::EmptyObservationGroup {
            group: program.observation_group.id,
        });
    }
    if program.occurrences.is_empty() {
        return Err(ProgramCompileError::EmptyOccurrenceSet);
    }
    if program.constraints.is_empty() && program.assignment.is_none() {
        return Err(ProgramCompileError::EmptyConstraintSet);
    }
    if program.outputs.is_empty() && program.field_outputs.is_empty() {
        return Err(ProgramCompileError::EmptyOutputSet);
    }
    check_render_node_count(program.surfaces.len(), program.occurrences.len())?;
    program
        .constraints
        .checked_len()
        .ok_or(ProgramCompileError::ResourceExhausted)?;
    canonicalize_sources_and_targets(&mut program)?;
    canonicalize_families(&mut program.families)?;
    let required_family_releases = canonical_required_family_releases(&program.families)?;

    let mut graph = lower_graph(&program)?
        .compile()
        .map_err(map_compile_error)?;
    for occurrence in &program.occurrences {
        if occurrence.composition == CompositionProfile::RasterSrgb8SourceOverV1
            && !graph.set_raster_precision(occurrence.id)
        {
            return Err(ProgramCompileError::InternalInvariant);
        }
    }
    validate_surface_input_bijection(&program)?;
    let binding_template = graph
        .admit_bindings(&lower_bindings(&program, None)?)
        .map_err(map_binding_compile_error)?;

    let mut surface_input_ports = Vec::new();
    surface_input_ports
        .try_reserve_exact(program.observation_group.surface_input_ports.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    surface_input_ports.extend_from_slice(&program.observation_group.surface_input_ports);
    surface_input_ports.sort_unstable();
    if !canonical_surface_input_port_sequence_matches(
        graph.surface_input_ports(),
        &surface_input_ports,
    ) {
        return Err(ProgramCompileError::InternalInvariant);
    }
    let observation_schema = canonicalize_observation_schema(surface_input_ports)
        .map_err(map_observation_schema_compile_error)?;

    // Measure hard bounds only on the immutable relation paints. Before a
    // rebrand the same render also supplies the current palette's preferences.
    let distinct = reference::distinct_relation_bindings(&mut program, &graph, &binding_template)?;
    let authored = reference::compile(&mut program, &graph, &binding_template, distinct.is_none())?;
    let relation_reference = match distinct {
        Some(bindings) => reference::compile(&mut program, &graph, &bindings, true)?,
        None => None,
    };
    let computed_budget = program.assignment_budget();
    let mut target_selection = compile_targets(
        &graph,
        &mut program.targets,
        program.joint_selection.as_ref(),
        program
            .assignment
            .as_ref()
            .map(ComputedSelectionPolicyV1::legacy_order),
        computed_budget,
    )?;
    if let CompiledTargetSelectionV1::Computed(selection) = &mut target_selection {
        selection.compile_reference(authored.as_ref())?;
    }
    let reference = relation_reference.or(authored);
    let all_occurrence_contexts = compile_occurrence_contexts(&graph, &program.occurrences)?;
    let point_presentations = compile_point_presentations(
        &graph,
        &mut program.presentation_roots,
        &mut program.presentation_targets,
    )?;
    let dependency_index = index_program_dependencies(&program)?;
    let mut dependency_scratch = ProgramDependencyScratchV1::new(&program)?;
    let mut constraints = compile_constraints::<Evaluation>(
        &program,
        &graph,
        &dependency_index,
        &mut dependency_scratch,
        &all_occurrence_contexts,
        &point_presentations,
        reference.as_ref(),
    )?;
    let mut material_ports = Vec::new();
    material_ports
        .try_reserve_exact(
            program
                .opacities
                .iter()
                .filter(|input| input.source == OpacitySourceV1::Observed)
                .count(),
        )
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    material_ports.extend(
        program
            .opacities
            .iter()
            .filter(|input| input.source == OpacitySourceV1::Observed)
            .map(|input| input.id),
    );
    material_ports.sort_unstable();
    let partition = if let CompiledTargetSelectionV1::Computed(selection) = &mut target_selection {
        Some(computed_assignment::partition_components(
            selection,
            &program,
            &graph,
            &binding_template,
            &material_ports,
            &constraints,
            &dependency_index,
            &mut dependency_scratch,
        )?)
    } else {
        None
    };
    validate_compiled_family_usage(&program.families, &constraints)?;
    validate_terminal_dependency_cone(
        &program,
        &constraints,
        &dependency_index,
        &mut dependency_scratch,
        &target_selection,
    )?;
    let constraint_phases = CompiledConstraintPhasesV1::from_authored(&program.constraints);
    // Арены каждой ревизии имеют ту же неизменяемую структуру отношений.
    let mut relation_members_per_case = 0_usize;
    let mut tonal_hierarchy_pairs_per_case = 0;
    for constraint in &constraints {
        let members = compiled_relation_member_count(constraint);
        relation_members_per_case = relation_members_per_case
            .checked_add(members)
            .ok_or(ProgramCompileError::ResourceExhausted)?;
        if matches!(
            constraint.body,
            CompiledProgramConstraintBodyV1::ComputedVisibleRelation { .. }
        ) {
            // В отдельную таблицу отчёта попадают только соседние пары иерархии.
            tonal_hierarchy_pairs_per_case += members;
        }
    }
    let occurrence_contexts =
        compact_constraint_contexts(&all_occurrence_contexts, &mut constraints)?;
    let outputs = compile_outputs(&graph, &mut program.outputs)?;
    admit_field_output_slots(&program.outputs, &mut program.field_outputs)?;
    let field = compile_field_program_v1(
        &mut program.field,
        program
            .field_outputs
            .iter()
            .map(|output| (output.output(), output.operator())),
    )
    .map_err(|error| match error {
        FieldProgramCompileErrorV1::ResourceExhausted => ProgramCompileError::ResourceExhausted,
        _ => ProgramCompileError::Field(error),
    })?;
    let preferences = match (&target_selection, &partition) {
        (CompiledTargetSelectionV1::Computed(selection), Some(partition))
            if program
                .assignment
                .as_ref()
                .is_some_and(ComputedSelectionPolicyV1::authored_composition) =>
        {
            selection.identity_preferences(partition)?
        }
        _ => Vec::new(),
    };
    // The partition already knows which sources and backdrops can ever be visible,
    // including every admissible opacity. Use it while compiling the edit, then drop it.
    let previous = match (prior, &partition) {
        (Some(prior), Some(partition)) => Some((
            prior,
            partition.changed_appearance_inputs(
                &graph,
                &dependency_index,
                &prior.0.binding_template,
                &binding_template,
            )?,
        )),
        _ => None,
    };
    let joint_opacities = partition.as_ref().is_some_and(|p| p.has_joint_opacities());
    let compiled_identity =
        identity::compile_owner_identity_and_layout(&program, &preferences, joint_opacities)?;
    let content_identity = compiled_identity.content;
    if let (CompiledTargetSelectionV1::Computed(selection), Some(mut partition)) =
        (&mut target_selection, partition)
    {
        if let Some(layout) = &compiled_identity.execution {
            selection.canonicalize_execution(layout, &mut partition)?;
        }
        computed_assignment::compile_components(
            selection,
            partition,
            compiled_identity.selection_topology.as_ref(),
            &program,
            &graph,
            &constraints,
            &dependency_index,
            &mut dependency_scratch,
        )?;
        if let Some(layout) = &compiled_identity.execution {
            selection.canonicalize_inputs(layout, &graph)?;
        }
        if let Some(topology) = &compiled_identity.selection_topology {
            selection.compile_peer_schedules(topology, &graph, &constraints)?;
        }
    }
    let families = program.families.into_boxed_slice();
    let mut epoch = ProgramEpochV1 {
        content_identity,
        expanded_material_rows,
        evaluator: program.evaluator,
        families,
        required_family_releases,
        graph,
        binding_template,
        material_ports: material_ports.into_boxed_slice(),
        projected_origins: program.projected_origins.into_boxed_slice(),
        reference_inputs: program.reference_inputs.map(Vec::into_boxed_slice),
        observation_group: CompiledObservationGroupV1 {
            id: program.observation_group.id,
            schema: observation_schema,
        },
        occurrence_contexts,
        presentation_occurrence_contexts: all_occurrence_contexts,
        constraints,
        constraint_phases,
        relation_members_per_case,
        tonal_hierarchy_pairs_per_case,
        point_presentations,
        outputs,
        field,
        target_selection,
    };
    computed_assignment::prepare_point_anchors(&mut epoch, previous)?;
    Ok(epoch)
}

fn canonical_required_family_releases(
    families: &[FamilyDeclarationV2],
) -> Result<Box<[crate::family::SemanticFamilyReleaseIdV2]>, ProgramCompileError> {
    let mut releases = Vec::new();
    releases
        .try_reserve_exact(families.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    releases.extend(families.iter().map(|family| family.semantic()));
    releases.sort_unstable();
    releases.dedup();
    Ok(releases.into_boxed_slice())
}

fn canonicalize_families(families: &mut [FamilyDeclarationV2]) -> Result<(), ProgramCompileError> {
    families.sort_unstable_by_key(|family| family.id());
    if let Some(family) = families
        .windows(2)
        .find(|pair| pair[0].id() == pair[1].id())
        .map(|pair| pair[0].id())
    {
        return Err(ProgramCompileError::DuplicateFamily { family });
    }
    Ok(())
}

/// Разрешает семантический family ordinal directional-профиля на компиляции.
/// Runtime после этого не читает opaque FamilyId.
fn compile_core_relation_invocation<Evaluation>(
    program: &Program<Evaluation>,
    constraint: ConstraintId,
    invocation: CoreRelationInvocationV1,
    reference: Option<&reference::ReferenceCompositionV1>,
) -> Result<CompiledCoreRelationInvocationV1, ProgramCompileError>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
{
    Ok(match invocation {
        CoreRelationInvocationV1::ExactSrgb8 => CompiledCoreRelationInvocationV1::ExactSrgb8,
        CoreRelationInvocationV1::VisibleLightnessOrder { allow_ties } => {
            CompiledCoreRelationInvocationV1::VisibleLightnessOrder { allow_ties }
        }
        CoreRelationInvocationV1::VisibleContrastOrder { allow_ties } => {
            CompiledCoreRelationInvocationV1::VisibleContrastOrder { allow_ties }
        }
        CoreRelationInvocationV1::PairSeparation(bounds) => {
            CompiledCoreRelationInvocationV1::PairSeparation(bounds)
        }
        CoreRelationInvocationV1::ReferencePairSeparation => {
            let bounds = reference.and_then(|r| r.separation(constraint)).ok_or(
                ProgramCompileError::InvalidComputedAssignment(
                    computed_assignment::ComputedAdmissionErrorV1::InvalidReferenceComposition,
                ),
            )?;
            CompiledCoreRelationInvocationV1::PairSeparation(bounds)
        }
        CoreRelationInvocationV1::ExactSrgb8Distinction => {
            CompiledCoreRelationInvocationV1::ExactSrgb8Distinction
        }
        CoreRelationInvocationV1::FamilyCategory { family } => {
            let family_index = program
                .families
                .binary_search_by_key(&family, |declaration| declaration.id())
                .map_err(|_| ProgramCompileError::MissingConstraintFamily { constraint, family })?;
            CompiledCoreRelationInvocationV1::FamilyCategory {
                family,
                family_index,
            }
        }
    })
}

fn validate_compiled_family_usage<Invocation>(
    families: &[FamilyDeclarationV2],
    constraints: &[CompiledPointConstraint<Invocation>],
) -> Result<(), ProgramCompileError> {
    let mut used = false_slots(families.len())?;
    for constraint in constraints {
        let (family, family_index) = match &constraint.body {
            CompiledProgramConstraintBodyV1::IntrinsicUnary {
                invocation:
                    CompiledCoreIntrinsicUnaryInvocationV1::FamilyMembership {
                        family,
                        family_index,
                    },
                ..
            } => (family, family_index),
            CompiledProgramConstraintBodyV1::IntrinsicRelation {
                invocation:
                    CompiledCoreRelationInvocationV1::FamilyCategory {
                        family,
                        family_index,
                    },
                ..
            }
            | CompiledProgramConstraintBodyV1::VisibleRelation {
                invocation:
                    CompiledCoreRelationInvocationV1::FamilyCategory {
                        family,
                        family_index,
                    },
                ..
            } => (family, family_index),
            _ => continue,
        };
        let declaration = families
            .get(*family_index)
            .ok_or(ProgramCompileError::InternalInvariant)?;
        if declaration.id() != *family {
            return Err(ProgramCompileError::InternalInvariant);
        }
        used[*family_index] = true;
    }
    if let Some(family) = families
        .iter()
        .zip(used)
        .find_map(|(family, used)| (!used).then_some(family.id()))
    {
        return Err(ProgramCompileError::UnusedFamily { family });
    }
    Ok(())
}

fn canonicalize_sources_and_targets<Evaluation>(
    program: &mut Program<Evaluation>,
) -> Result<(), ProgramCompileError>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    program.opacities.sort_unstable_by_key(|input| input.id);
    program.sources.sort_unstable_by_key(|source| source.id);
    if let Some(source) = program
        .sources
        .windows(2)
        .find(|pair| pair[0].id == pair[1].id)
        .map(|pair| pair[0].id)
    {
        return Err(ProgramCompileError::DuplicateSource { source });
    }

    program.targets.sort_unstable_by_key(|target| target.id);
    if let Some(target) = program
        .targets
        .windows(2)
        .find(|pair| pair[0].id == pair[1].id)
        .map(|pair| pair[0].id)
    {
        return Err(ProgramCompileError::DuplicateTarget { target });
    }
    for target in &program.targets {
        let TargetIntentV1::FixedSource(source) = target.intent else {
            continue;
        };
        if program
            .sources
            .binary_search_by_key(&source, |candidate| candidate.id)
            .is_err()
        {
            return Err(ProgramCompileError::MissingFixedSource {
                target: target.id,
                source,
            });
        }
    }
    for paint in &program.paints {
        if let Paint::Solid { id, target } = *paint {
            if program
                .targets
                .binary_search_by_key(&target, |candidate| candidate.id)
                .is_err()
            {
                return Err(ProgramCompileError::MissingPaintTarget { paint: id, target });
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
enum IndexedPaintDependencyV1 {
    Target(usize),
    Paint(usize),
}

#[derive(Debug, Clone, Copy)]
enum IndexedDependencyNodeV1 {
    Target(usize),
    Paint(usize),
    Surface(usize),
    Occurrence(usize),
}

struct IndexedProgramDependenciesV1 {
    paint_ids: Vec<(PaintId, usize)>,
    occurrence_ids: Vec<(OccurrenceId, usize)>,
    paint_dependencies: Vec<IndexedPaintDependencyV1>,
    surface_occurrences: Vec<Option<usize>>,
    occurrence_paints: Vec<usize>,
    occurrence_surfaces: Vec<usize>,
}

impl IndexedProgramDependenciesV1 {
    fn occurrence_target(&self, occurrence: usize) -> usize {
        let mut paint = self.occurrence_paints[occurrence];
        loop {
            match self.paint_dependencies[paint] {
                IndexedPaintDependencyV1::Target(target) => return target,
                IndexedPaintDependencyV1::Paint(source) => paint = source,
            }
        }
    }

    fn paint(&self, id: PaintId) -> Option<usize> {
        self.paint_ids
            .binary_search_by_key(&id, |(candidate, _)| *candidate)
            .ok()
            .map(|index| self.paint_ids[index].1)
    }

    fn occurrence(&self, id: OccurrenceId) -> Option<usize> {
        self.occurrence_ids
            .binary_search_by_key(&id, |(candidate, _)| *candidate)
            .ok()
            .map(|index| self.occurrence_ids[index].1)
    }
}

fn index_program_dependencies<Evaluation>(
    program: &Program<Evaluation>,
) -> Result<IndexedProgramDependenciesV1, ProgramCompileError>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let mut paint_ids = Vec::new();
    paint_ids
        .try_reserve_exact(program.paints.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    paint_ids.extend(program.paints.iter().enumerate().map(|(index, paint)| {
        let id = match *paint {
            Paint::Solid { id, .. } | Paint::Opacity { id, .. } => id,
        };
        (id, index)
    }));
    paint_ids.sort_unstable_by_key(|(id, _)| *id);

    let mut surface_ids = Vec::new();
    surface_ids
        .try_reserve_exact(program.surfaces.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    surface_ids.extend(program.surfaces.iter().enumerate().map(|(index, surface)| {
        let id = match *surface {
            Surface::Input { id, .. } | Surface::FromOccurrence { id, .. } => id,
        };
        (id, index)
    }));
    surface_ids.sort_unstable_by_key(|(id, _)| *id);

    let mut occurrence_ids = Vec::new();
    occurrence_ids
        .try_reserve_exact(program.occurrences.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    occurrence_ids.extend(
        program
            .occurrences
            .iter()
            .enumerate()
            .map(|(index, occurrence)| (occurrence.id, index)),
    );
    occurrence_ids.sort_unstable_by_key(|(id, _)| *id);

    let paint_ordinal = |id: PaintId| {
        paint_ids
            .binary_search_by_key(&id, |(candidate, _)| *candidate)
            .ok()
            .map(|index| paint_ids[index].1)
            .ok_or(ProgramCompileError::InternalInvariant)
    };
    let surface_ordinal = |id: SurfaceId| {
        surface_ids
            .binary_search_by_key(&id, |(candidate, _)| *candidate)
            .ok()
            .map(|index| surface_ids[index].1)
            .ok_or(ProgramCompileError::InternalInvariant)
    };
    let occurrence_ordinal = |id: OccurrenceId| {
        occurrence_ids
            .binary_search_by_key(&id, |(candidate, _)| *candidate)
            .ok()
            .map(|index| occurrence_ids[index].1)
            .ok_or(ProgramCompileError::InternalInvariant)
    };

    let mut paint_dependencies = Vec::new();
    paint_dependencies
        .try_reserve_exact(program.paints.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for paint in &program.paints {
        paint_dependencies.push(match *paint {
            Paint::Solid { target, .. } => IndexedPaintDependencyV1::Target(
                program
                    .targets
                    .binary_search_by_key(&target, |candidate| candidate.id)
                    .map_err(|_| ProgramCompileError::InternalInvariant)?,
            ),
            Paint::Opacity { source, .. } => {
                IndexedPaintDependencyV1::Paint(paint_ordinal(source)?)
            }
        });
    }
    let mut surface_occurrences = Vec::new();
    surface_occurrences
        .try_reserve_exact(program.surfaces.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for surface in &program.surfaces {
        surface_occurrences.push(match *surface {
            Surface::Input { .. } => None,
            Surface::FromOccurrence { occurrence, .. } => Some(occurrence_ordinal(occurrence)?),
        });
    }
    let mut occurrence_paints = Vec::new();
    let mut occurrence_surfaces = Vec::new();
    occurrence_paints
        .try_reserve_exact(program.occurrences.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    occurrence_surfaces
        .try_reserve_exact(program.occurrences.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for occurrence in &program.occurrences {
        occurrence_paints.push(paint_ordinal(occurrence.subject)?);
        occurrence_surfaces.push(surface_ordinal(occurrence.against)?);
    }
    Ok(IndexedProgramDependenciesV1 {
        paint_ids,
        occurrence_ids,
        paint_dependencies,
        surface_occurrences,
        occurrence_paints,
        occurrence_surfaces,
    })
}

struct ProgramDependencyScratchV1 {
    targets: Vec<bool>,
    paints: Vec<bool>,
    surfaces: Vec<bool>,
    occurrences: Vec<bool>,
    queue: Vec<IndexedDependencyNodeV1>,
}

impl ProgramDependencyScratchV1 {
    fn new<Evaluation>(program: &Program<Evaluation>) -> Result<Self, ProgramCompileError>
    where
        Evaluation: ProgramConstraintEvaluatorSetV1,
        ProgramConstraintInvocationOf<Evaluation>: Copy,
    {
        let node_count = program
            .targets
            .len()
            .checked_add(program.paints.len())
            .and_then(|count| count.checked_add(program.surfaces.len()))
            .and_then(|count| count.checked_add(program.occurrences.len()))
            .ok_or(ProgramCompileError::ResourceExhausted)?;
        let mut queue = Vec::new();
        queue
            .try_reserve_exact(node_count)
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        Ok(Self {
            targets: false_slots(program.targets.len())?,
            paints: false_slots(program.paints.len())?,
            surfaces: false_slots(program.surfaces.len())?,
            occurrences: false_slots(program.occurrences.len())?,
            queue,
        })
    }

    fn scan(
        &mut self,
        index: &IndexedProgramDependenciesV1,
        roots: impl IntoIterator<Item = OccurrenceId>,
    ) -> Result<(), ProgramCompileError> {
        // Очередь содержит каждый посещённый узел ровно один раз. Сброс
        // ограничен прошлым конусом, поэтому независимые ограничения не
        // оплачивают очистку всего графа перед каждым обходом.
        for node in self.queue.drain(..) {
            match node {
                IndexedDependencyNodeV1::Target(target) => self.targets[target] = false,
                IndexedDependencyNodeV1::Paint(paint) => self.paints[paint] = false,
                IndexedDependencyNodeV1::Surface(surface) => self.surfaces[surface] = false,
                IndexedDependencyNodeV1::Occurrence(occurrence) => {
                    self.occurrences[occurrence] = false;
                }
            }
        }
        for root in roots {
            let occurrence = index
                .occurrence(root)
                .ok_or(ProgramCompileError::InternalInvariant)?;
            if !self.occurrences[occurrence] {
                self.occurrences[occurrence] = true;
                self.queue
                    .push(IndexedDependencyNodeV1::Occurrence(occurrence));
            }
        }

        let mut cursor = 0usize;
        while let Some(node) = self.queue.get(cursor).copied() {
            cursor += 1;
            match node {
                IndexedDependencyNodeV1::Target(_) => {}
                IndexedDependencyNodeV1::Occurrence(occurrence) => {
                    let paint = index.occurrence_paints[occurrence];
                    if !self.paints[paint] {
                        self.paints[paint] = true;
                        self.queue.push(IndexedDependencyNodeV1::Paint(paint));
                    }
                    let surface = index.occurrence_surfaces[occurrence];
                    if !self.surfaces[surface] {
                        self.surfaces[surface] = true;
                        self.queue.push(IndexedDependencyNodeV1::Surface(surface));
                    }
                }
                IndexedDependencyNodeV1::Surface(surface) => {
                    if let Some(occurrence) = index.surface_occurrences[surface] {
                        if !self.occurrences[occurrence] {
                            self.occurrences[occurrence] = true;
                            self.queue
                                .push(IndexedDependencyNodeV1::Occurrence(occurrence));
                        }
                    }
                }
                IndexedDependencyNodeV1::Paint(paint) => match index.paint_dependencies[paint] {
                    IndexedPaintDependencyV1::Target(target) => {
                        if !self.targets[target] {
                            self.targets[target] = true;
                            self.queue.push(IndexedDependencyNodeV1::Target(target));
                        }
                    }
                    IndexedPaintDependencyV1::Paint(source) => {
                        if !self.paints[source] {
                            self.paints[source] = true;
                            self.queue.push(IndexedDependencyNodeV1::Paint(source));
                        }
                    }
                },
            }
        }
        Ok(())
    }
}

fn false_slots(len: usize) -> Result<Vec<bool>, ProgramCompileError> {
    let mut slots = Vec::new();
    slots
        .try_reserve_exact(len)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    slots.resize(len, false);
    Ok(slots)
}

fn validate_terminal_dependency_cone<Evaluation>(
    program: &Program<Evaluation>,
    constraints: &[CompiledPointConstraint<ProgramConstraintInvocationOf<Evaluation>>],
    index: &IndexedProgramDependenciesV1,
    scratch: &mut ProgramDependencyScratchV1,
    target_selection: &CompiledTargetSelectionV1,
) -> Result<(), ProgramCompileError>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    // Computed assignment уже имеет собственный domain и preference, а color
    // target дополнительно проверяет характер видимого применения. Отдельный
    // readability/evaluator закон не требуется для существования цвета.
    // Fixed inputs в том же Program — явные физические значения клиента.
    if matches!(target_selection, CompiledTargetSelectionV1::Computed(_)) {
        return Ok(());
    }
    // Объекты ограничений здесь уже скомпилированы, поэтому более точная
    // диагностика отсутствующей ссылки ещё может принадлежать только выходу.
    if program
        .outputs
        .iter()
        .any(|output| index.paint(output.paint).is_none())
    {
        return Ok(());
    }

    let mut constrained_targets = false_slots(program.targets.len())?;
    let mut assessed_paints = false_slots(program.paints.len())?;
    for constraint in constraints {
        mark_constraint_coverage(
            program,
            index,
            scratch,
            constraint,
            &mut |target| constrained_targets[target] = true,
            Some(&mut assessed_paints),
        )?;
    }
    for (target_index, target) in program.targets.iter().enumerate() {
        if target.intent.is_solver_dependent() && !constrained_targets[target_index] {
            return Err(ProgramCompileError::UnconstrainedFiniteTarget { target: target.id });
        }
    }
    for output in &program.outputs {
        let paint_index = index
            .paint(output.paint)
            .ok_or(ProgramCompileError::InternalInvariant)?;
        if !assessed_paints[paint_index] {
            return Err(ProgramCompileError::UnassessedOutput {
                output: output.output,
                paint: output.paint,
            });
        }
    }

    let finite_count = program
        .targets
        .iter()
        .filter(|target| target.intent.is_solver_dependent())
        .count();
    // Дополнительное условие конечного выбора V1/V2 сохраняет прежний контракт.
    if finite_count > 1 && !matches!(target_selection, CompiledTargetSelectionV1::Computed(_)) {
        let mut has_common_assessment = false;
        let mut per_constraint_targets = false_slots(program.targets.len())?;
        for constraint in constraints {
            per_constraint_targets.fill(false);
            mark_constraint_coverage(
                program,
                index,
                scratch,
                constraint,
                &mut |target| per_constraint_targets[target] = true,
                None,
            )?;
            if program.targets.iter().enumerate().all(|(index, target)| {
                !target.intent.is_solver_dependent() || per_constraint_targets[index]
            }) {
                has_common_assessment = true;
                break;
            }
        }
        if !has_common_assessment {
            return Err(ProgramCompileError::DisconnectedFiniteTargets);
        }
    }
    Ok(())
}

fn mark_constraint_coverage<Invocation, Evaluation>(
    program: &Program<Evaluation>,
    index: &IndexedProgramDependenciesV1,
    scratch: &mut ProgramDependencyScratchV1,
    constraint: &CompiledPointConstraint<Invocation>,
    mark_target: &mut impl FnMut(usize),
    assessed_paints: Option<&mut [bool]>,
) -> Result<(), ProgramCompileError>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    match &constraint.body {
        CompiledProgramConstraintBodyV1::IntrinsicUnary { target_id, .. } => {
            let ordinal = program
                .targets
                .binary_search_by_key(target_id, |candidate| candidate.id)
                .map_err(|_| ProgramCompileError::InternalInvariant)?;
            mark_target(ordinal);
            Ok(())
        }
        CompiledProgramConstraintBodyV1::IntrinsicRelation {
            reference,
            candidates,
            ..
        } => {
            for target in std::iter::once(reference.target_id)
                .chain(candidates.iter().map(|candidate| candidate.target_id))
            {
                let ordinal = program
                    .targets
                    .binary_search_by_key(&target, |candidate| candidate.id)
                    .map_err(|_| ProgramCompileError::InternalInvariant)?;
                mark_target(ordinal);
            }
            Ok(())
        }
        CompiledProgramConstraintBodyV1::VisibleUnary { occurrence, .. } => {
            merge_visible_constraint_coverage(
                index,
                scratch,
                [*occurrence],
                mark_target,
                assessed_paints,
            )
        }
        CompiledProgramConstraintBodyV1::VisibleRelation {
            reference,
            candidates,
            ..
        } => merge_visible_constraint_coverage(
            index,
            scratch,
            std::iter::once(reference.occurrence)
                .chain(candidates.iter().map(|candidate| candidate.occurrence)),
            mark_target,
            assessed_paints,
        ),
        CompiledProgramConstraintBodyV1::ComputedVisibleRelation { occurrences, .. } => {
            merge_visible_constraint_coverage(
                index,
                scratch,
                occurrences.iter().map(|endpoint| endpoint.occurrence),
                mark_target,
                assessed_paints,
            )
        }
        CompiledProgramConstraintBodyV1::PointPresentation { terminal, .. } => {
            merge_visible_constraint_coverage(
                index,
                scratch,
                [*terminal],
                mark_target,
                assessed_paints,
            )
        }
    }
}

fn merge_visible_constraint_coverage(
    index: &IndexedProgramDependenciesV1,
    scratch: &mut ProgramDependencyScratchV1,
    roots: impl IntoIterator<Item = OccurrenceId>,
    mark_target: &mut impl FnMut(usize),
    assessed_paints: Option<&mut [bool]>,
) -> Result<(), ProgramCompileError> {
    scratch.scan(index, roots)?;
    if assessed_paints
        .as_ref()
        .is_some_and(|paints| scratch.paints.len() != paints.len())
    {
        return Err(ProgramCompileError::InternalInvariant);
    }
    let mut assessed_paints = assessed_paints;
    for node in &scratch.queue {
        match *node {
            IndexedDependencyNodeV1::Target(target) => mark_target(target),
            IndexedDependencyNodeV1::Paint(paint) => {
                if let Some(paints) = assessed_paints.as_deref_mut() {
                    paints[paint] = true;
                }
            }
            IndexedDependencyNodeV1::Surface(_) | IndexedDependencyNodeV1::Occurrence(_) => {}
        }
    }
    Ok(())
}

fn map_observation_schema_compile_error(error: ObservationError) -> ProgramCompileError {
    match error {
        ObservationError::ResourceExhausted => ProgramCompileError::ResourceExhausted,
        _ => ProgramCompileError::InternalInvariant,
    }
}

struct LoweredConstraint<'a, Invocation> {
    id: ConstraintId,
    mode: CompiledConstraintModeV1,
    body: &'a ProgramConstraintBodyV1<Invocation>,
}

fn compile_targets(
    graph: &CompiledAppearanceGraph,
    authored_targets: &mut [Target],
    authored_selection: Option<&MaterialisedSelectionV1>,
    assignment: Option<&[TargetId]>,
    computed_budget: u64,
) -> Result<CompiledTargetSelectionV1, ProgramCompileError> {
    if assignment.is_some() {
        return computed_assignment::compile_selection(
            graph,
            authored_targets,
            authored_selection,
            computed_budget,
        )
        .map(CompiledTargetSelectionV1::Computed);
    }
    if authored_targets
        .iter()
        .any(|target| matches!(target.intent, TargetIntentV1::Computed(_)))
    {
        return Err(ProgramCompileError::InvalidComputedAssignment(
            computed_assignment::ComputedAdmissionErrorV1::InvalidPreferenceOrder,
        ));
    }
    struct CanonicalFiniteTargetV1<'a> {
        id: TargetId,
        binding: CompiledPaintInputSlotV1,
        domain: &'a FinitePaintDomainV1,
    }

    let mut compiled = Vec::new();
    compiled
        .try_reserve_exact(authored_targets.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for target in authored_targets {
        let TargetIntentV1::Finite(domain) = &mut target.intent else {
            continue;
        };
        let candidates = domain.candidates_mut();
        let binding = graph
            .bind_paint_input(target_paint_input_id(target.id))
            .ok_or(ProgramCompileError::InternalInvariant)?;
        candidates.sort_unstable_by_key(|candidate| candidate.id);
        if let Some(candidate) = candidates
            .windows(2)
            .find(|pair| pair[0].id == pair[1].id)
            .map(|pair| pair[0].id)
        {
            return Err(ProgramCompileError::DuplicateTargetCandidate {
                target: target.id,
                candidate,
            });
        }
        let mut physical = Vec::new();
        physical
            .try_reserve_exact(candidates.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        physical.extend(candidates.iter().map(|candidate| {
            (
                candidate.value.source(),
                candidate.value.opacity_bits(),
                candidate.id,
                candidate.value,
            )
        }));
        physical
            .sort_unstable_by_key(|(source, opacity_bits, id, _)| (*source, *opacity_bits, *id));
        if let Some(pair) = physical
            .windows(2)
            .find(|pair| pair[0].0 == pair[1].0 && pair[0].1 == pair[1].1)
        {
            return Err(ProgramCompileError::DuplicateTargetCandidateValue {
                target: target.id,
                first: pair[0].2,
                duplicate: pair[1].2,
                value: pair[0].3,
            });
        }
        compiled.push(CanonicalFiniteTargetV1 {
            id: target.id,
            binding,
            domain,
        });
    }

    if compiled.is_empty() {
        return match authored_selection {
            None => Ok(CompiledTargetSelectionV1::FixedOnly),
            Some(_) => Err(ProgramCompileError::JointSelectionWithoutTargets),
        };
    }
    let Some(authored_selection) = authored_selection else {
        return Err(ProgramCompileError::MissingJointSelection);
    };

    let authored_order = authored_selection.order();
    let mut authored_tuples = Vec::new();
    authored_tuples
        .try_reserve_exact(authored_order.states.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for (state_index, authored_state) in authored_order.states.iter().enumerate() {
        if authored_state
            .choices
            .windows(2)
            .any(|pair| pair[0].target > pair[1].target)
        {
            return Err(ProgramCompileError::InternalInvariant);
        }
        if let Some(target) = authored_state
            .choices
            .windows(2)
            .find(|pair| pair[0].target == pair[1].target)
            .map(|pair| pair[0].target)
        {
            return Err(ProgramCompileError::JointStateDuplicateTarget {
                state: state_index,
                target,
            });
        }
        if let Some(choice) = authored_state.choices.iter().find(|choice| {
            compiled
                .binary_search_by_key(&choice.target, |target| target.id)
                .is_err()
        }) {
            return Err(ProgramCompileError::JointStateUnknownTarget {
                state: state_index,
                target: choice.target,
            });
        }

        let mut tuple = Vec::new();
        tuple
            .try_reserve_exact(compiled.len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        for target in &compiled {
            let choice_index = authored_state
                .choices
                .binary_search_by_key(&target.id, |choice| choice.target)
                .map_err(|_| ProgramCompileError::JointStateMissingTarget {
                    state: state_index,
                    target: target.id,
                })?;
            let choice = authored_state.choices[choice_index];
            let candidate_index = target
                .domain
                .candidates()
                .binary_search_by_key(&choice.candidate, |candidate| candidate.id)
                .map_err(|_| ProgramCompileError::JointStateUnknownCandidate {
                    state: state_index,
                    target: target.id,
                    candidate: choice.candidate,
                })?;
            tuple.push(FiniteDomainOrdinalV1::new(candidate_index));
        }
        authored_tuples.push(tuple);
    }

    let lower_target = |target: CanonicalFiniteTargetV1<'_>| {
        let mut candidates = Vec::new();
        candidates
            .try_reserve_exact(target.domain.candidates().len())
            .map_err(|_| ProgramCompileError::ResourceExhausted)?;
        candidates.extend(
            target
                .domain
                .candidates()
                .iter()
                .map(|candidate| candidate.value()),
        );
        Ok(CompiledFiniteTargetV1 {
            binding: target.binding,
            candidates: candidates.into_boxed_slice(),
        })
    };
    let mut compiled = compiled.into_iter();
    let first = lower_target(
        compiled
            .next()
            .ok_or(ProgramCompileError::InternalInvariant)?,
    )?;
    let mut rest = Vec::new();
    rest.try_reserve_exact(compiled.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for target in compiled {
        rest.push(lower_target(target)?);
    }
    let targets = CompiledFiniteTargetsV1 {
        first,
        rest: rest.into_boxed_slice(),
    };
    let space =
        AdmittedCompiledJointSpaceV1::admit(targets, authored_tuples).map_err(
            |error| match error {
                CompiledJointSpaceAdmissionErrorV1::Authored(error) => {
                    ProgramCompileError::InvalidJointOrder(error)
                }
                CompiledJointSpaceAdmissionErrorV1::ResourceExhausted => {
                    ProgramCompileError::ResourceExhausted
                }
                CompiledJointSpaceAdmissionErrorV1::InternalInvariant => {
                    ProgramCompileError::InternalInvariant
                }
            },
        )?;
    Ok(CompiledTargetSelectionV1::Finite {
        release_identity: authored_selection.release_identity(),
        space,
    })
}

fn compile_occurrence_contexts(
    graph: &CompiledAppearanceGraph,
    authored: &[Occurrence],
) -> Result<Box<[CompiledOccurrenceContextV1]>, ProgramCompileError> {
    let mut contexts = Vec::new();
    contexts
        .try_reserve_exact(authored.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    contexts.extend(
        authored
            .iter()
            .map(|occurrence| (occurrence.id(), occurrence.context())),
    );
    contexts.sort_unstable_by_key(|(occurrence, _)| *occurrence);

    let mut compiled = Vec::new();
    compiled
        .try_reserve_exact(authored.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for occurrence in graph.occurrence_ids() {
        let index = contexts
            .binary_search_by_key(&occurrence, |(declared, _)| *declared)
            .map_err(|_| ProgramCompileError::InternalInvariant)?;
        let slot = graph
            .bind_occurrence(occurrence)
            .ok_or(ProgramCompileError::InternalInvariant)?;
        compiled.push(CompiledOccurrenceContextV1 {
            occurrence,
            slot,
            context: contexts[index].1,
        });
    }
    if compiled.len() != authored.len() {
        return Err(ProgramCompileError::InternalInvariant);
    }
    Ok(compiled.into_boxed_slice())
}

fn compile_declared_clean_set_body<Invocation>(
    presentations: &CompiledPointPresentationsV1,
    constraint: ConstraintId,
    target: PointPresentationTargetV1,
    convention: DeclaredSrgb8CleanSetV1,
) -> Result<CompiledProgramConstraintBodyV1<Invocation>, ProgramCompileError> {
    let missing = || ProgramCompileError::MissingConstraintPresentationTarget {
        constraint,
        root: target.root(),
        occurrence: target.occurrence(),
    };
    let key = (target.root(), target.occurrence());
    let presentation_ordinal = presentations
        .entries
        .binary_search_by_key(&key, |presentation| {
            (presentation.root, presentation.target)
        })
        .map_err(|_| missing())?;
    let presentation = &presentations.entries[presentation_ordinal];
    if presentation.absence_release != target.absence_release() {
        return Err(missing());
    }
    Ok(CompiledProgramConstraintBodyV1::PointPresentation {
        presentation_ordinal,
        terminal: presentation.terminal,
        convention,
    })
}

fn compile_constraints<Evaluation>(
    program: &Program<Evaluation>,
    graph: &CompiledAppearanceGraph,
    dependency_index: &IndexedProgramDependenciesV1,
    dependency_scratch: &mut ProgramDependencyScratchV1,
    occurrence_contexts: &[CompiledOccurrenceContextV1],
    presentations: &CompiledPointPresentationsV1,
    reference: Option<&reference::ReferenceCompositionV1>,
) -> Result<
    Box<[CompiledPointConstraint<ProgramConstraintInvocationOf<Evaluation>>]>,
    ProgramCompileError,
>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let authored = &program.constraints;
    let total = authored
        .hard
        .len()
        .checked_add(authored.report_only.len())
        .ok_or(ProgramCompileError::ResourceExhausted)?;
    let mut lowered = Vec::new();
    lowered
        .try_reserve_exact(total)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    lowered.extend(authored.hard.iter().map(|constraint| LoweredConstraint {
        id: constraint.id,
        mode: CompiledConstraintModeV1::Hard,
        body: constraint.body(),
    }));
    lowered.extend(
        authored
            .report_only
            .iter()
            .map(|constraint| LoweredConstraint {
                id: constraint.id,
                mode: CompiledConstraintModeV1::ReportOnly,
                body: constraint.body(),
            }),
    );
    lowered.sort_unstable_by_key(|constraint| constraint.id);
    if let Some(duplicate) = lowered
        .windows(2)
        .find(|pair| pair[0].id == pair[1].id)
        .map(|pair| pair[0].id)
    {
        return Err(ProgramCompileError::DuplicateConstraint {
            constraint: duplicate,
        });
    }
    let mut compiled = Vec::new();
    compiled
        .try_reserve_exact(total)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for constraint in lowered {
        let body = match constraint.body {
            ProgramConstraintBodyV1::ComputedVisibleRelation {
                occurrences,
                invocation: CoreComputedVisibleRelationInvocationV1::PreserveTonalHierarchy,
            } => {
                let invalid = || {
                    ProgramCompileError::InvalidComputedAssignment(
                        computed_assignment::ComputedAdmissionErrorV1::InvalidTonalHierarchy,
                    )
                };
                let reference = reference.ok_or_else(invalid)?;
                if occurrences.len() < 2 {
                    return Err(invalid());
                }
                let mut endpoints = Vec::new();
                let mut reference_visible = Vec::new();
                endpoints
                    .try_reserve_exact(occurrences.len())
                    .map_err(|_| ProgramCompileError::ResourceExhausted)?;
                reference_visible
                    .try_reserve_exact(occurrences.len())
                    .map_err(|_| ProgramCompileError::ResourceExhausted)?;
                let mut common_surface = None;
                let mut backdrop = None;
                for (ordinal, &occurrence) in occurrences.iter().enumerate() {
                    if occurrences[..ordinal].contains(&occurrence) {
                        return Err(invalid());
                    }
                    let declared = program
                        .occurrences
                        .iter()
                        .find(|entry| entry.id == occurrence)
                        .ok_or(ProgramCompileError::MissingConstraintOccurrence {
                            constraint: constraint.id,
                            occurrence,
                        })?;
                    let authored = program
                        .authored_surfaces
                        .get(declared.against.value() as usize)
                        .copied()
                        .unwrap_or(declared.against);
                    if common_surface.is_some_and(|surface| surface != authored) {
                        return Err(invalid());
                    }
                    common_surface = Some(authored);
                    let (visible, background) =
                        reference.occurrence(occurrence).ok_or_else(invalid)?;
                    backdrop = Some(background);
                    reference_visible.push(visible);
                    let slot = graph.bind_occurrence(occurrence).ok_or_else(invalid)?;
                    let occurrence_context_index = occurrence_contexts
                        .binary_search_by_key(&occurrence, |entry| entry.occurrence)
                        .map_err(|_| ProgramCompileError::InternalInvariant)?;
                    endpoints.push(CompiledVisibleRelationEndpointV1 {
                        occurrence,
                        slot,
                        occurrence_context_index,
                    });
                }
                let hierarchy = CompiledTonalHierarchyV1::compile(
                    &reference_visible,
                    backdrop.ok_or_else(invalid)?,
                )
                .map_err(|error| match error {
                    crate::constraints::TonalHierarchyReferenceErrorV1::ResourceExhausted => {
                        ProgramCompileError::ResourceExhausted
                    }
                    _ => invalid(),
                })?;
                CompiledProgramConstraintBodyV1::ComputedVisibleRelation {
                    occurrences: endpoints.into_boxed_slice(),
                    hierarchy,
                }
            }

            ProgramConstraintBodyV1::VisibleUnary { occurrence, .. }
            | ProgramConstraintBodyV1::ReferenceBackdropSeparation { occurrence, .. } => {
                let slot = graph.bind_occurrence(*occurrence).ok_or(
                    ProgramCompileError::MissingConstraintOccurrence {
                        constraint: constraint.id,
                        occurrence: *occurrence,
                    },
                )?;
                let occurrence_context_index = occurrence_contexts
                    .binary_search_by_key(occurrence, |binding| binding.occurrence)
                    .map_err(|_| ProgramCompileError::InternalInvariant)?;
                if occurrence_contexts[occurrence_context_index].slot != slot {
                    return Err(ProgramCompileError::InternalInvariant);
                }
                let invocation = match constraint.body {
                    ProgramConstraintBodyV1::VisibleUnary { invocation, .. } => *invocation,
                    ProgramConstraintBodyV1::ReferenceBackdropSeparation { .. } => reference
                        .and_then(|r| r.separation(constraint.id))
                        .and_then(Evaluation::bind_backdrop_separation)
                        .ok_or(ProgramCompileError::InvalidComputedAssignment(
                            computed_assignment::ComputedAdmissionErrorV1::InvalidReferenceComposition,
                        ))?,
                    _ => unreachable!("matched unary point body"),
                };
                CompiledProgramConstraintBodyV1::VisibleUnary {
                    occurrence: *occurrence,
                    slot,
                    occurrence_context_index,
                    invocation,
                }
            }
            ProgramConstraintBodyV1::IntrinsicUnary { target, invocation } => {
                if program
                    .targets
                    .binary_search_by_key(target, |candidate| candidate.id)
                    .is_err()
                {
                    return Err(ProgramCompileError::MissingIntrinsicUnaryTarget {
                        constraint: constraint.id,
                        target: *target,
                    });
                }
                let invocation = match *invocation {
                    CoreIntrinsicUnaryInvocationV1::ExactSrgb8 { expected } => {
                        CompiledCoreIntrinsicUnaryInvocationV1::ExactSrgb8 { expected }
                    }
                    CoreIntrinsicUnaryInvocationV1::FamilyMembership { family } => {
                        let family_index = program
                            .families
                            .binary_search_by_key(&family, |declaration| declaration.id())
                            .map_err(|_| ProgramCompileError::MissingConstraintFamily {
                                constraint: constraint.id,
                                family,
                            })?;
                        CompiledCoreIntrinsicUnaryInvocationV1::FamilyMembership {
                            family,
                            family_index,
                        }
                    }
                };
                CompiledProgramConstraintBodyV1::IntrinsicUnary {
                    target_id: *target,
                    target: graph
                        .bind_paint_input(target_paint_input_id(*target))
                        .ok_or(ProgramCompileError::InternalInvariant)?,
                    invocation,
                }
            }
            ProgramConstraintBodyV1::IntrinsicRelation {
                relation,
                invocation,
            } => {
                let invocation = compile_core_relation_invocation(
                    program,
                    constraint.id,
                    *invocation,
                    reference,
                )?;
                let reference_id = relation.reference();
                let reference_index = program
                    .targets
                    .binary_search_by_key(&reference_id, |target| target.id)
                    .map_err(|_| ProgramCompileError::MissingIntrinsicRelationReference {
                        constraint: constraint.id,
                        reference: reference_id,
                    })?;
                if program.targets[reference_index]
                    .intent
                    .is_solver_dependent()
                {
                    return Err(
                        ProgramCompileError::SolverDependentIntrinsicRelationReference {
                            constraint: constraint.id,
                            reference: reference_id,
                        },
                    );
                }
                let reference = CompiledIntrinsicRelationEndpointV1 {
                    target_id: reference_id,
                    target: graph
                        .bind_paint_input(target_paint_input_id(reference_id))
                        .ok_or(ProgramCompileError::InternalInvariant)?,
                };
                let mut candidates = Vec::new();
                candidates
                    .try_reserve_exact(relation.candidates().len())
                    .map_err(|_| ProgramCompileError::ResourceExhausted)?;
                for candidate_id in relation.candidates().iter().copied() {
                    if program
                        .targets
                        .binary_search_by_key(&candidate_id, |target| target.id)
                        .is_err()
                    {
                        return Err(ProgramCompileError::MissingIntrinsicRelationCandidate {
                            constraint: constraint.id,
                            candidate: candidate_id,
                        });
                    }
                    candidates.push(CompiledIntrinsicRelationEndpointV1 {
                        target_id: candidate_id,
                        target: graph
                            .bind_paint_input(target_paint_input_id(candidate_id))
                            .ok_or(ProgramCompileError::InternalInvariant)?,
                    });
                }
                CompiledProgramConstraintBodyV1::IntrinsicRelation {
                    reference,
                    candidates: candidates.into_boxed_slice(),
                    invocation,
                }
            }
            ProgramConstraintBodyV1::VisibleRelation {
                relation,
                invocation,
            } => {
                let invocation = compile_core_relation_invocation(
                    program,
                    constraint.id,
                    *invocation,
                    reference,
                )?;
                let compile_endpoint = |occurrence: OccurrenceId,
                                        missing: ProgramCompileError|
                 -> Result<
                    CompiledVisibleRelationEndpointV1,
                    ProgramCompileError,
                > {
                    let slot = graph.bind_occurrence(occurrence).ok_or(missing)?;
                    let occurrence_context_index = occurrence_contexts
                        .binary_search_by_key(&occurrence, |binding| binding.occurrence)
                        .map_err(|_| ProgramCompileError::InternalInvariant)?;
                    if occurrence_contexts[occurrence_context_index].slot != slot {
                        return Err(ProgramCompileError::InternalInvariant);
                    }
                    Ok(CompiledVisibleRelationEndpointV1 {
                        occurrence,
                        slot,
                        occurrence_context_index,
                    })
                };
                let reference_id = relation.reference();
                let reference = compile_endpoint(
                    reference_id,
                    ProgramCompileError::MissingVisibleRelationReference {
                        constraint: constraint.id,
                        reference: reference_id,
                    },
                )?;
                let mut candidates = Vec::new();
                candidates
                    .try_reserve_exact(relation.candidates().len())
                    .map_err(|_| ProgramCompileError::ResourceExhausted)?;
                for candidate_id in relation.candidates().iter().copied() {
                    candidates.push(compile_endpoint(
                        candidate_id,
                        ProgramCompileError::MissingVisibleRelationCandidate {
                            constraint: constraint.id,
                            candidate: candidate_id,
                        },
                    )?);
                }
                // Directed legacy relations bind an immutable reference. Geometric
                // pair constraints compare two outputs of the same proposed assignment.
                if !matches!(
                    invocation,
                    CompiledCoreRelationInvocationV1::PairSeparation(_)
                        | CompiledCoreRelationInvocationV1::VisibleLightnessOrder { .. }
                        | CompiledCoreRelationInvocationV1::VisibleContrastOrder { .. }
                ) {
                    dependency_scratch.scan(dependency_index, [reference_id])?;
                    if let Some(target) = dependency_scratch
                        .queue
                        .iter()
                        .filter_map(|node| match *node {
                            IndexedDependencyNodeV1::Target(index) => {
                                let target = &program.targets[index];
                                target.intent.is_solver_dependent().then_some(target.id)
                            }
                            _ => None,
                        })
                        .min()
                    {
                        return Err(
                            ProgramCompileError::SolverDependentVisibleRelationReference {
                                constraint: constraint.id,
                                reference: reference_id,
                                target,
                            },
                        );
                    }
                }
                CompiledProgramConstraintBodyV1::VisibleRelation {
                    reference,
                    candidates: candidates.into_boxed_slice(),
                    invocation,
                }
            }
            ProgramConstraintBodyV1::DeclaredSrgb8CleanSet { target } => {
                compile_declared_clean_set_body(
                    presentations,
                    constraint.id,
                    *target,
                    DeclaredSrgb8CleanSetV1::package_pinned(),
                )?
            }
            #[cfg(test)]
            ProgramConstraintBodyV1::DeclaredSrgb8CleanSetFinalRecheckMutant { target } => {
                compile_declared_clean_set_body(
                    presentations,
                    constraint.id,
                    *target,
                    DeclaredSrgb8CleanSetV1::final_recheck_mutant(),
                )?
            }
        };
        compiled.push(CompiledPointConstraint {
            derived_from_reference: matches!(
                constraint.body,
                ProgramConstraintBodyV1::ComputedVisibleRelation { .. }
                    | ProgramConstraintBodyV1::ReferenceBackdropSeparation { .. }
                    | ProgramConstraintBodyV1::VisibleRelation {
                        invocation: CoreRelationInvocationV1::ReferencePairSeparation,
                        ..
                    }
            ),
            same_pixel_input: program
                .placed_coincidences
                .iter()
                .find_map(|&(id, slot)| (id == constraint.id).then_some(slot)),
            id: constraint.id,
            mode: constraint.mode,
            body,
        });
    }
    Ok(compiled.into_boxed_slice())
}

fn compact_constraint_contexts<Invocation>(
    all: &[CompiledOccurrenceContextV1],
    constraints: &mut [CompiledPointConstraint<Invocation>],
) -> Result<Box<[CompiledOccurrenceContextV1]>, ProgramCompileError> {
    let target_count = constraints
        .iter()
        .try_fold(0_usize, |count, constraint| {
            count.checked_add(match &constraint.body {
                CompiledProgramConstraintBodyV1::VisibleUnary { .. } => 1,
                CompiledProgramConstraintBodyV1::ComputedVisibleRelation {
                    occurrences, ..
                } => occurrences.len(),
                CompiledProgramConstraintBodyV1::VisibleRelation { candidates, .. } => {
                    candidates.len().checked_add(1)?
                }
                CompiledProgramConstraintBodyV1::IntrinsicUnary { .. }
                | CompiledProgramConstraintBodyV1::IntrinsicRelation { .. }
                | CompiledProgramConstraintBodyV1::PointPresentation { .. } => 0,
            })
        })
        .ok_or(ProgramCompileError::ResourceExhausted)?;
    let mut targets = Vec::new();
    targets
        .try_reserve_exact(target_count)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for constraint in constraints.iter() {
        match &constraint.body {
            CompiledProgramConstraintBodyV1::ComputedVisibleRelation { occurrences, .. } => {
                targets.extend(occurrences.iter().map(|endpoint| endpoint.occurrence))
            }
            CompiledProgramConstraintBodyV1::VisibleUnary { occurrence, .. } => {
                targets.push(*occurrence);
            }
            CompiledProgramConstraintBodyV1::VisibleRelation {
                reference,
                candidates,
                ..
            } => {
                targets.push(reference.occurrence);
                targets.extend(candidates.iter().map(|candidate| candidate.occurrence));
            }
            CompiledProgramConstraintBodyV1::IntrinsicUnary { .. }
            | CompiledProgramConstraintBodyV1::IntrinsicRelation { .. }
            | CompiledProgramConstraintBodyV1::PointPresentation { .. } => {}
        }
    }
    targets.sort_unstable();
    targets.dedup();

    let mut compact = Vec::new();
    compact
        .try_reserve_exact(targets.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for occurrence in targets {
        let index = all
            .binary_search_by_key(&occurrence, |binding| binding.occurrence)
            .map_err(|_| ProgramCompileError::InternalInvariant)?;
        compact.push(all[index]);
    }

    for constraint in constraints {
        if let CompiledProgramConstraintBodyV1::ComputedVisibleRelation { occurrences, .. } =
            &mut constraint.body
        {
            for endpoint in occurrences.iter_mut() {
                endpoint.occurrence_context_index = compact
                    .binary_search_by_key(&endpoint.occurrence, |binding| binding.occurrence)
                    .map_err(|_| ProgramCompileError::InternalInvariant)?;
            }
        }
        if let CompiledProgramConstraintBodyV1::VisibleUnary {
            occurrence,
            slot,
            occurrence_context_index,
            ..
        } = &mut constraint.body
        {
            let index = compact
                .binary_search_by_key(occurrence, |binding| binding.occurrence)
                .map_err(|_| ProgramCompileError::InternalInvariant)?;
            if compact[index].slot != *slot {
                return Err(ProgramCompileError::InternalInvariant);
            }
            *occurrence_context_index = index;
        }
        if let CompiledProgramConstraintBodyV1::VisibleRelation {
            reference,
            candidates,
            ..
        } = &mut constraint.body
        {
            for endpoint in std::iter::once(reference).chain(candidates.iter_mut()) {
                let index = compact
                    .binary_search_by_key(&endpoint.occurrence, |binding| binding.occurrence)
                    .map_err(|_| ProgramCompileError::InternalInvariant)?;
                if compact[index].slot != endpoint.slot {
                    return Err(ProgramCompileError::InternalInvariant);
                }
                endpoint.occurrence_context_index = index;
            }
        }
    }
    Ok(compact.into_boxed_slice())
}

fn compile_point_presentations(
    graph: &CompiledAppearanceGraph,
    roots: &mut [PointPresentationRootV1],
    targets: &mut [PointPresentationTargetV1],
) -> Result<CompiledPointPresentationsV1, ProgramCompileError> {
    roots.sort_unstable_by_key(|root| root.id);
    if let Some(root) = roots
        .windows(2)
        .find(|pair| pair[0].id == pair[1].id)
        .map(|pair| pair[0].id)
    {
        return Err(ProgramCompileError::DuplicatePresentationRoot { root });
    }

    let mut compiled_roots = Vec::new();
    compiled_roots
        .try_reserve_exact(roots.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for root in roots.iter().copied() {
        let compiled = graph
            .compile_point_presentation_root(root.terminal)
            .map_err(|error| match error {
                PointPresentationPathErrorV1::MissingRoot => {
                    ProgramCompileError::MissingPresentationRootOccurrence {
                        root: root.id,
                        occurrence: root.terminal,
                    }
                }
                PointPresentationPathErrorV1::RootConsumedDownstream => {
                    ProgramCompileError::PresentationRootConsumedDownstream {
                        root: root.id,
                        occurrence: root.terminal,
                    }
                }
                PointPresentationPathErrorV1::ResourceExhausted => {
                    ProgramCompileError::ResourceExhausted
                }
                PointPresentationPathErrorV1::MissingTarget
                | PointPresentationPathErrorV1::TargetOutsideRootAncestry
                | PointPresentationPathErrorV1::IncompatibleRoot
                | PointPresentationPathErrorV1::InternalInvariant => {
                    ProgramCompileError::InternalInvariant
                }
            })?;
        compiled_roots.push((root.id, compiled));
    }

    targets.sort_unstable_by_key(|target| (target.root, target.occurrence));
    if let Some(duplicate) = targets
        .windows(2)
        .find(|pair| pair[0] == pair[1])
        .map(|pair| pair[0])
    {
        return Err(ProgramCompileError::DuplicatePointPresentationTarget {
            root: duplicate.root,
            occurrence: duplicate.occurrence,
        });
    }

    let mut compiled = Vec::new();
    let mut steps_per_case = 0_usize;
    compiled
        .try_reserve_exact(targets.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for target in targets.iter().copied() {
        let root_index = compiled_roots
            .binary_search_by_key(&target.root, |(root, _)| *root)
            .map_err(|_| ProgramCompileError::MissingPointPresentationRoot { root: target.root })?;
        let compiled_root = &compiled_roots[root_index].1;
        let terminal = compiled_root.terminal();
        let path = graph
            .compile_point_presentation_path(target.occurrence, compiled_root)
            .map_err(|error| match error {
                PointPresentationPathErrorV1::MissingTarget => {
                    ProgramCompileError::MissingPointPresentationOccurrence {
                        root: target.root,
                        occurrence: target.occurrence,
                    }
                }
                PointPresentationPathErrorV1::TargetOutsideRootAncestry => {
                    ProgramCompileError::PointPresentationOccurrenceOutsideRootAncestry {
                        root: target.root,
                        terminal,
                        occurrence: target.occurrence,
                    }
                }
                PointPresentationPathErrorV1::ResourceExhausted => {
                    ProgramCompileError::ResourceExhausted
                }
                PointPresentationPathErrorV1::MissingRoot
                | PointPresentationPathErrorV1::RootConsumedDownstream
                | PointPresentationPathErrorV1::IncompatibleRoot
                | PointPresentationPathErrorV1::InternalInvariant => {
                    ProgramCompileError::InternalInvariant
                }
            })?;
        steps_per_case = steps_per_case
            .checked_add(path.len())
            .ok_or(ProgramCompileError::ResourceExhausted)?;
        compiled.push(CompiledPointPresentationV1 {
            root: target.root,
            terminal,
            target: target.occurrence,
            absence_release: target.absence_release,
            path,
        });
    }

    for root in roots.iter() {
        if targets
            .binary_search_by_key(&root.id, |target| target.root)
            .is_err()
        {
            return Err(ProgramCompileError::UnusedPresentationRoot { root: root.id });
        }
    }
    Ok(CompiledPointPresentationsV1 {
        entries: compiled.into_boxed_slice(),
        steps_per_case,
    })
}

fn compile_outputs(
    graph: &CompiledAppearanceGraph,
    authored: &mut [OutputBinding],
) -> Result<Box<[CompiledOutputBinding]>, ProgramCompileError> {
    let len = authored.len();
    authored.sort_unstable_by_key(|output| output.output);
    if let Some(duplicate) = authored
        .windows(2)
        .find(|pair| pair[0].output == pair[1].output)
        .map(|pair| pair[0].output)
    {
        return Err(ProgramCompileError::DuplicateOutputSlot { output: duplicate });
    }
    for output in authored.iter() {
        if graph.bind_paint(output.paint).is_none() {
            return Err(ProgramCompileError::MissingOutputPaint {
                output: output.output,
                paint: output.paint,
            });
        }
    }

    let mut compiled = Vec::new();
    compiled
        .try_reserve_exact(len)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for output in authored.iter().copied() {
        let paint = graph
            .bind_paint(output.paint)
            .ok_or(ProgramCompileError::InternalInvariant)?;
        compiled.push(CompiledOutputBinding {
            output: output.output,
            paint_id: output.paint,
            paint,
        });
    }
    Ok(compiled.into_boxed_slice())
}

fn admit_field_output_slots(
    point_outputs: &[OutputBinding],
    authored: &mut [ProgramFieldOutputBindingV1],
) -> Result<(), ProgramCompileError> {
    authored.sort_unstable_by_key(|output| output.output());
    if let Some(duplicate) = authored
        .windows(2)
        .find(|pair| pair[0].output() == pair[1].output())
        .map(|pair| pair[0].output())
    {
        return Err(ProgramCompileError::DuplicateOutputSlot { output: duplicate });
    }
    for output in authored.iter().copied() {
        if point_outputs
            .binary_search_by_key(&output.output(), |point| point.output())
            .is_ok()
        {
            return Err(ProgramCompileError::DuplicateOutputSlot {
                output: output.output(),
            });
        }
    }
    Ok(())
}

pub(crate) fn check_render_node_count(
    surface_count: usize,
    occurrence_count: usize,
) -> Result<(), ProgramCompileError> {
    surface_count
        .checked_add(occurrence_count)
        .ok_or(ProgramCompileError::ResourceExhausted)
        .map(|_| ())
}

pub(crate) fn canonical_surface_input_port_sequence_matches(
    actual: impl IntoIterator<Item = SurfaceInputPortId>,
    expected: &[SurfaceInputPortId],
) -> bool {
    actual.into_iter().eq(expected.iter().copied())
}

const fn target_paint_input_id(target: TargetId) -> PaintInputId {
    PaintInputId::new(target.value())
}

fn try_collect_program<T>(
    exact_len: usize,
    values: impl IntoIterator<Item = T>,
) -> Result<Vec<T>, ProgramCompileError> {
    let mut collected = Vec::new();
    collected
        .try_reserve_exact(exact_len)
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    collected.extend(values);
    Ok(collected)
}

fn lower_graph<Evaluation>(
    program: &Program<Evaluation>,
) -> Result<AppearanceGraphSpec, ProgramCompileError>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let paint_inputs = try_collect_program(
        program.targets.len(),
        program
            .targets
            .iter()
            .map(|target| target_paint_input_id(target.id)),
    )?;
    let surface_inputs = try_collect_program(
        program.observation_group.surface_input_ports.len(),
        program
            .observation_group
            .surface_input_ports
            .iter()
            .copied(),
    )?;
    let opacities = try_collect_program(
        program.opacities.len(),
        program.opacities.iter().map(|input| input.id),
    )?;
    let paints = try_collect_program(
        program.paints.len(),
        program.paints.iter().map(|paint| match *paint {
            Paint::Solid { id, target } => PaintSpec::Input {
                id,
                input: target_paint_input_id(target),
            },
            Paint::Opacity {
                id,
                source,
                opacity,
            } => PaintSpec::Opacity {
                id,
                source,
                opacity,
            },
        }),
    )?;
    let surfaces = try_collect_program(
        program.surfaces.len(),
        program.surfaces.iter().map(|surface| match *surface {
            Surface::Input { id, input } => SurfaceSpec::Input { id, port: input },
            Surface::FromOccurrence { id, occurrence } => {
                SurfaceSpec::FromOccurrence { id, occurrence }
            }
        }),
    )?;
    let occurrences = try_collect_program(
        program.occurrences.len(),
        program.occurrences.iter().map(|occurrence| OccurrenceSpec {
            id: occurrence.id,
            subject: occurrence.subject,
            against: occurrence.against,
            profile: match occurrence.composition {
                CompositionProfile::EncodedSrgb8SourceOverV1
                | CompositionProfile::RasterSrgb8SourceOverV1 => {
                    CompositionProfileV1::EncodedSrgb8SourceOverV1
                }
            },
        }),
    )?;
    Ok(AppearanceGraphSpec::new(
        paint_inputs,
        surface_inputs,
        opacities,
        paints,
        surfaces,
        occurrences,
    ))
}

fn lower_bindings<Evaluation>(
    program: &Program<Evaluation>,
    relation_paints: Option<&[(TargetId, Srgb8)]>,
) -> Result<AppearanceBindings, ProgramCompileError>
where
    Evaluation: ProgramConstraintEvaluatorSetV1,
    ProgramConstraintInvocationOf<Evaluation>: Copy,
{
    let mut paint_inputs = Vec::new();
    paint_inputs
        .try_reserve_exact(program.targets.len())
        .map_err(|_| ProgramCompileError::ResourceExhausted)?;
    for target in &program.targets {
        let value = match &target.intent {
            TargetIntentV1::FixedSource(source) => {
                let source_index = program
                    .sources
                    .binary_search_by_key(source, |candidate| candidate.id)
                    .map_err(|_| ProgramCompileError::InternalInvariant)?;
                EncodedPointPaintValueV1::opaque(program.sources[source_index].signal.srgb8())
            }
            TargetIntentV1::Finite(domain) => domain
                .candidates()
                .iter()
                // A canonical admitted value exists only to satisfy the cold
                // graph binding. Every search pass overwrites it atomically;
                // physical ordering avoids client-ID and declaration-order
                // influence even on this non-authoritative seed.
                .min_by_key(|candidate| {
                    (
                        candidate.value.source().bytes(),
                        candidate.value.opacity_bits(),
                    )
                })
                .map(|candidate| candidate.value)
                .ok_or(ProgramCompileError::InternalInvariant)?,
            TargetIntentV1::Computed(target) => EncodedPointPaintValueV1::opaque(target.anchor()),
        };
        let value = match relation_paints {
            Some(paints) => {
                let index = paints
                    .binary_search_by_key(&target.id, |entry| entry.0)
                    .map_err(|_| ProgramCompileError::InternalInvariant)?;
                EncodedPointPaintValueV1::opaque(paints[index].1)
            }
            None => value,
        };
        paint_inputs.push((target_paint_input_id(target.id), value));
    }
    let surfaces = try_collect_program(
        program.observation_group.surface_input_ports.len(),
        program
            .observation_group
            .surface_input_ports
            .iter()
            .map(|input| (*input, Srgb8::new([0; 3]))),
    )?;
    let opacities = try_collect_program(
        program.opacities.len(),
        program
            .opacities
            .iter()
            .map(|input| (input.id, input.value)),
    )?;
    Ok(AppearanceBindings::new(paint_inputs, surfaces, opacities))
}

fn map_compile_error(error: CompileError) -> ProgramCompileError {
    match error {
        CompileError::ResourceExhausted => ProgramCompileError::ResourceExhausted,
        CompileError::DuplicatePaintInput { .. } => ProgramCompileError::InternalInvariant,
        CompileError::DuplicateOpacityInput { input } => {
            ProgramCompileError::DuplicateOpacityInput { input }
        }
        CompileError::DuplicateSurfaceInputPort { input } => {
            ProgramCompileError::DuplicateSurfaceInputPort { input }
        }
        CompileError::DuplicatePaint { paint } => ProgramCompileError::DuplicatePaint { paint },
        CompileError::DuplicateSurface { surface } => {
            ProgramCompileError::DuplicateSurface { surface }
        }
        CompileError::DuplicateOccurrence { occurrence } => {
            ProgramCompileError::DuplicateOccurrence { occurrence }
        }
        CompileError::MissingPaintInput { .. } => ProgramCompileError::InternalInvariant,
        CompileError::MissingPaintSource { paint, source } => {
            ProgramCompileError::MissingPaintSource { paint, source }
        }
        CompileError::MissingPaintOpacityInput { paint, input } => {
            ProgramCompileError::MissingPaintOpacityInput { paint, input }
        }
        CompileError::MissingSurfaceInputPort { surface, input } => {
            ProgramCompileError::MissingSurfaceInputPort { surface, input }
        }
        CompileError::MissingSurfaceOccurrence {
            surface,
            occurrence,
        } => ProgramCompileError::MissingSurfaceOccurrence {
            surface,
            occurrence,
        },
        CompileError::MissingOccurrencePaint { occurrence, paint } => {
            ProgramCompileError::MissingOccurrencePaint { occurrence, paint }
        }
        CompileError::MissingOccurrenceBackdrop {
            occurrence,
            surface,
        } => ProgramCompileError::MissingOccurrenceBackdrop {
            occurrence,
            surface,
        },
        CompileError::PaintCycle { paints } => ProgramCompileError::PaintCycle { paints },
        CompileError::RenderCycle {
            surfaces,
            occurrences,
        } => ProgramCompileError::RenderCycle {
            surfaces,
            occurrences,
        },
    }
}

fn map_binding_compile_error(error: BindingError) -> ProgramCompileError {
    match error {
        BindingError::OpacityOutOfDomain { input, .. } => {
            ProgramCompileError::OpacityOutOfDomain { input }
        }
        BindingError::ResourceExhausted => ProgramCompileError::ResourceExhausted,
        _ => ProgramCompileError::InternalInvariant,
    }
}

#[cfg(test)]
mod dependency_tests;
