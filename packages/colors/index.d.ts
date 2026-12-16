/// <reference lib="esnext.disposable" />

export { colors, pixelGrid, ColorAuthoringError } from "./authoring.js";
export { createColors, colorFamily } from "./theme.js";
export type { PaletteColor, ColorUsage, ThemeToken, ColorFamily, ColorFamilyVariant, ColorThemeDefinition, ColorThemeChanges, ColorThemeReady, ColorThemeRejected, ColorThemeResult, ColorThemeScope, ColorTheme } from "./theme.js";
export type {
  AuthoredColor, ColorAuthoringErrorCode, ColorIdentity, ColorRoleOptions, ColorMaterialField, ColorCompileOptions, ColorEncodeOptions, ColorMaterialFieldAssessment,
  ColorInputSurface, ColorOpacityInput, ColorOpacityDomain, ColorSelectedOpacity, ColorSurface, ColorTonePolicy, ColorCharacter, ColorCharacterSample, ColorSeparation, ColorUsePolicy, ColorMaterialPolicy, ColorRole,
  ColorAdaptiveRole, ColorFixedUsePolicy, ColorFixedRole, ColorFixedUse,
  ColorUse, ResolvedColor, ColorDiagnostic, UnresolvedColorFrame, ColorResolution,
  ColorContext, ColorResolveOptions, ColorAttachOptions, ColorViewUpdate, ColorViewReplacement, ColorView, ColorProgram, ColorSystem, EncodedColorSystem, EncodedPointColorSystem,
  ColorSystemOptions, ReferencedColorSystem, ColorCleanlinessAssessment, ColorReferenceSelection, ColorSelectionComponent, ColorRasterResult, ColorRasterReference,
  ColorMaterialRasterRenderer, ColorMaterialRasterResult, ColorMaterialRasterSample, ColorMaterialRendering,
  ColorSourceOverPass, ColorCompositionMatch, ColorCleanlinessChoice, ColorFieldObservation, ColorFieldPresentation, ColorFieldRenderInput,
  ColorAffineSrgb8Field, ResolvedColorAffineSrgb8Field, ColorLinearSrgb8Field, ResolvedColorLinearSrgb8Field, ResolvedColorContext,
  ColorPixelGrid, ColorPixelArea, ColorPixelSurface, ColorPixelCoverage, ColorPixelRegion, ObservedPixelColorFrame,
  ColorGradientEvent, ColorGradientRegion, ColorFieldWitness, ColorFieldAssessment, ColorFieldModelScope, ModeledColorFrame,
} from "./authoring.js";

// Authoring declarations and low-level wire share one Program runtime.
// Recipe DTOs and legacy theme helpers are not re-exported.

import type { Wcag22AssessmentV1 } from "./pkg/labcolors.js";
import type { ProgramAttachment } from "./pkg/labcolors.js";
import type { Wcag22CriterionV1 } from "./wcag22.js";
import type { AuthoredColor } from "./authoring.js";

/** CAM16 viewing conditions; independent of the product's light/dark theme. */
export type LcsViewing = "average" | "dim";
export interface LcsPoint {
  readonly jp: number;
  readonly u: number;
  readonly v: number;
  readonly viewing: LcsViewing;
}
/** Relative D65 XYZ with white Y = 1, not mapped to a display gamut. */
export interface LcsXyz {
  readonly x: number;
  readonly y: number;
  readonly z: number;
}
export function lcsFromSrgb(color: AuthoredColor, viewing?: LcsViewing): Promise<LcsPoint>;
export function lcsInterpolate(start: LcsPoint, end: LcsPoint, fraction: number): Promise<LcsPoint>;
/** Null means the request is outside the inverse model domain, not just outside the sRGB gamut. */
export function lcsToXyz(point: LcsPoint): Promise<LcsXyz | null>;
/** Project to the sRGB gamut and encode as a normal palette color. */
export function lcsProjectSrgb(point: LcsPoint): Promise<readonly [number, number, number]>;

/** Retain the declaration for registered pixel placements and composition restoration. */
export function compileColorProgram(bytes: Uint8Array, streamId: number): import("./pkg/labcolors.js").ProgramRuntime;

export {
  compileProgramWire,
  numericalCapabilityManifest,
  ProgramRuntime,
  ProgramSnapshot,
  ProgramAttachment,
  ProgramAttachedSnapshot,
  ProgramAttachedRender,
  AttachedMaterializationAuthority,
} from "./pkg/labcolors.js";

export type {
  NumericalCapabilitySiteV2,
  NumericalCapabilityManifestV2,
  Wcag22DecisionV1,
  Wcag22Q55BoundsV1,
  Wcag22AssessmentV1,
} from "./pkg/labcolors.js";
export type { Wcag22CriterionV1 } from "./wcag22.js";

export type ProgramInfrastructureErrorCode =
  | "program_resource_exhausted"
  | "program_internal_invariant";
export type ProgramCompileErrorCode =
  | ProgramInfrastructureErrorCode
  | "program_wire"
  | "program_compile"
  | "program_family_artifacts_required"
  | "program_material_field_version"
  | "program_material_field_bindings"
  | "program_material_field_port"
  | "program_unsupported_material_field"
  | "program_instantiate";
export type ProgramUpdateErrorCode = "program_update" | "program_busy" | ProgramInfrastructureErrorCode;
export type ProgramTransactionErrorCode = ProgramUpdateErrorCode | "program_host_protocol";
export type ProgramAttachmentErrorCode =
  | ProgramCompileErrorCode
  | "program_attachment_binding"
  | "program_attachment_instantiate"
  | "program_attachment_sink_admission"
  | "program_attachment_resource_exhausted"
  | "program_attachment_internal_invariant"
  | "program_attachment_non_terminal_target";
export type ProgramAttachmentUpdateErrorCode =
  | "program_attachment_update"
  | "program_attachment_resource_exhausted"
  | "program_attachment_internal_invariant"
  | "program_attachment_already_disposed"
  | "program_attachment_patch_scope_mismatch"
  | "program_attachment_stamp_mismatch"
  | "program_attachment_revision_mismatch"
  | "program_attachment_already_installed"
  | "program_attachment_host_rejected"
  | "program_attachment_host_protocol"
  | "program_attachment_busy";
export type ProgramAttachmentDisposeErrorCode =
  | "program_attachment_already_disposed"
  | "program_attachment_revoke_unconfirmed"
  | "program_attachment_dispose"
  | "program_attachment_busy";
export type ProgramAttachmentFreeErrorCode =
  | "program_attachment_revoke_unconfirmed"
  | "program_attachment_busy";
export type ProgramPhysicalIdentityErrorCode = "program_physical_identity";
export type ProgramMaterializationErrorCode =
  | "program_attachment_resource_exhausted"
  | "program_materialization_not_ready"
  | "program_materialization_paint_not_authority"
  | "program_materialization_stale_revision"
  | "program_materialization_stale_identity"
  | "program_materialization_stale_sink_stamp"
  | "program_materialization_foreign_binding_epoch"
  | "program_materialization_terminal_binding_mismatch"
  | "program_materialization_missing_point_absence_proof"
  | "program_materialization_ambiguous_observation_cases"
  | "program_attachment_busy";
type FieldUpdate = "updateObservedPixels" | "updateObservedPixelsWith" | "updateIndependentGradients" | "updateIndependentGradientsWith" | "updateCoordinateGradients" | "updateCoordinateGradientsWith";
export type ProgramUpdateOperation = "updateObserved" | "updateUnknown" | "updateObservedWith" | "updateDeclaredField" | "updateDeclaredFieldWith" | "updateGradient" | "updateGradientWith" | FieldUpdate;
export type ProgramError = Error & (
  | Readonly<{ code: "program_update" | ProgramCompileErrorCode; operation: "withAnchors" }>
  | Readonly<{ code: "program_update" | "program_resource_exhausted"; operation: "opacityTrial" }>
  | Readonly<{ code: ProgramCompileErrorCode; operation: "compileProgramWire" }>
  | Readonly<{ code: ProgramUpdateErrorCode; operation: ProgramUpdateOperation }>
  | Readonly<{ code: "program_field_correlation_required"; operation: FieldUpdate }>
  | Readonly<{ code: "program_unsupported_material_field"; operation: Exclude<ProgramUpdateOperation, "updateUnknown" | "updateObserved" | "updateObservedWith"> }>
  | Readonly<{ code: ProgramTransactionErrorCode; operation: Extract<ProgramUpdateOperation, `${string}With`> }>
  | Readonly<{ code: "program_busy"; operation: "runtimeFree" | "snapshotFree" }>
  | Readonly<{ code: "program_resource_exhausted"; operation: "copyOutputTable" | "assessmentReport" | "cleanlinessAssessment" | "referenceSelections" | "selectionComponents" | "fieldAssessment" | "diagnostics" }>
  | Readonly<{ code: ProgramAttachmentErrorCode; operation: "attachProgramWire" }>
  | Readonly<{
      code: ProgramAttachmentUpdateErrorCode;
      operation: "attachmentUpdateObserved" | "attachmentUpdateUnknown";
    }>
  | Readonly<{ code: ProgramAttachmentDisposeErrorCode; operation: "attachmentDispose" }>
  | Readonly<{ code: ProgramAttachmentFreeErrorCode; operation: "attachmentFree" }>
  | Readonly<{ code: ProgramPhysicalIdentityErrorCode; operation: "physicalIdentity" }>
  | Readonly<{ code: ProgramMaterializationErrorCode; operation: "materializationAuthority" }>
);
export type ProgramErrorCode = ProgramError["code"];
export type ProgramOperation = ProgramError["operation"];
export declare function isProgramError(error: unknown): error is ProgramError;

export type CertificateDecodeErrorCode =
  | "certificate_invalid_magic"
  | "certificate_unsupported_schema"
  | "certificate_unknown_operation"
  | "certificate_unknown_authority_kind"
  | "certificate_unsupported_authority_version"
  | "certificate_invalid_utf8"
  | "certificate_invalid_length"
  | "certificate_truncated_input"
  | "certificate_trailing_bytes"
  | "certificate_non_canonical_revision"
  | "certificate_invalid_payload_type"
  | "certificate_unsupported_payload_version"
  | "certificate_payload_digest_mismatch"
  | "certificate_binding_digest_mismatch"
  | "certificate_missing_producer_attestation"
  | "certificate_producer_binding_mismatch"
  | "certificate_runtime_artifact_mismatch"
  | "certificate_producer_revision_mismatch"
  | "certificate_content_identity_mismatch"
  | "certificate_context_mismatch"
  | "certificate_resource_limit_exceeded"
  | "certificate_admission_capacity_exceeded"
  | "certificate_unsupported_opaque"
  | "certificate_binding_conflict"
  | "certificate_invalid_input";
export type CertificateProducerErrorCode =
  | Exclude<CertificateDecodeErrorCode, "certificate_invalid_input">
  | "certificate_producer_identity_unavailable";
export type CertificateErrorCode = CertificateDecodeErrorCode | CertificateProducerErrorCode;
export type CertificateError = Error & (
  | Readonly<{ code: CertificateDecodeErrorCode; operation: "decodeCertificateEnvelope" }>
  | Readonly<{ code: CertificateProducerErrorCode; operation: "issueSourceCertificateEnvelope" }>
);
export interface UntrustedCertificateEnvelopeV1 {
  readonly schemaVersion: 1;
  readonly operation: "issue-certificate";
  readonly authorityKind: "generic-typed-certificate";
  readonly authorityVersion: 1;
  readonly runtimeArtifactId: string;
  readonly producerRevision: string;
  readonly producerContentIdentity: Uint8Array;
  readonly contextId: string;
  readonly payloadType: "non-semantic-transport-v1";
  readonly payloadVersion: 1;
  readonly payloadLength: number;
  readonly payloadSha256: Uint8Array;
  readonly bindingSha256: Uint8Array;
}
export declare const MAX_CERTIFICATE_ENVELOPE_BYTES: 2097152;
export declare function decodeCertificateEnvelope(
  bytes: Uint8Array,
): UntrustedCertificateEnvelopeV1;
/**
 * Копия канонических байтов сертификата встроенного дескриптора исходников Core.
 * Не выдаёт capability или полномочий на приём.
 * При недоступной идентичности бросает certificate_producer_identity_unavailable.
 */
export declare function issueSourceCertificateEnvelope(): Uint8Array;
export declare function isCertificateError(error: unknown): error is CertificateError;

export type ProgramPointSinkOperation = "setAll" | "revokeAll" | "confirmExact";
export interface ProgramPointSinkPoint {
  readonly slot: number;
  readonly source: Uint8Array;
  readonly opacity: number;
}
export interface ProgramPointSinkIntent {
  readonly operation: ProgramPointSinkOperation;
  readonly revision: bigint;
  readonly expectedSequence: bigint;
  readonly desiredSequence: bigint;
  readonly bindingEpoch: bigint;
  readonly sinkOutput: number;
  readonly point: ProgramPointSinkPoint | null;
}
export type ProgramPointSinkHost = (intent: ProgramPointSinkIntent) => boolean;

type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;
type SyncInitInput = BufferSource | WebAssembly.Module;

export declare function init(
  input?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>,
): Promise<void>;
export declare function initSync(input: { module: SyncInitInput } | SyncInitInput): void;
export default init;

export declare function evaluateWcag22(
  foreground: string,
  background: string,
  criterion: Wcag22CriterionV1,
): Wcag22AssessmentV1;

export declare function attachProgramWire(
  bytes: Uint8Array,
  streamId: number,
  outputSlot: number,
  sinkOutput: number,
  presentationRoot: number,
  occurrence: number,
  host: ProgramPointSinkHost,
): ProgramAttachment;


export type BindingError = Error & (
  | Readonly<{
      operation: "evaluateWcag22";
      code: "invalid_color" | "unknown_wcag22_criterion" | "internal_error";
    }>
  | Readonly<{ operation: "numericalCapabilityManifest"; code: "internal_error" }>
  | Readonly<{ operation: "readProgramOutput"; code: "invalid_output_index" }>
);
export declare function isBindingError(error: unknown): error is BindingError;
