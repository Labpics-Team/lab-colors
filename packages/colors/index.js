export { colors, ColorAuthoringError, pixelGrid } from "./authoring.js";
export { colorFamily } from "./theme.js";
import { captureTheme, createTheme } from "./theme.js";

/** A theme accepts edited LCS points directly. The portable graph stores their display projection. */
export async function createColors(definition) {
  // Loading WASM takes time. The theme is what the author passed, not what the
  // object became while waiting.
  const declared = captureTheme(definition);
  await init();
  return createTheme(declared, point => projectCoordinates(lcsInput(point, "createColors")));
}
import { authoredRgb } from "./authoring.js";
import { borrowForAcceptance, checkSnapshotFree, programIngressError, withRuntimeOperation } from "./program-transaction.js";

import initWasm, {
  initSync as initWasmSync,
  compileProgramWire as compileProgramWireWasm,
  attachProgramWire as attachProgramWireWasm,
  decodeCertificateEnvelope as decodeCertificateEnvelopeWasm,
  issueSourceCertificateEnvelope as issueSourceCertificateEnvelopeWasm,
  lcsFromSrgbValue,
  lcsInterpolateValue,
  lcsProjectSrgbValue,
  lcsToXyzValue,
  ProgramAttachment,
  ProgramRuntime,
  ProgramSnapshot,
} from "./pkg/labcolors.js";

let initState = "idle";
let initFlight;

export {
  evaluateWcag22,
  numericalCapabilityManifest,
  ProgramRuntime,
  ProgramSnapshot,
  ProgramAttachment,
  ProgramAttachedSnapshot,
  ProgramAttachedRender,
  AttachedMaterializationAuthority,
} from "./pkg/labcolors.js";

export const MAX_CERTIFICATE_ENVELOPE_BYTES = 2_097_152;

const typedArrayPrototype = Object.getPrototypeOf(Uint8Array.prototype);
const intrinsicBufferGetter = Object.getOwnPropertyDescriptor(typedArrayPrototype, "buffer").get;
const intrinsicArrayBufferByteLengthGetter = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, "byteLength").get;
const intrinsicByteLengthGetter = Object.getOwnPropertyDescriptor(
  typedArrayPrototype,
  "byteLength",
).get;
const intrinsicLengthGetter = Object.getOwnPropertyDescriptor(
  typedArrayPrototype,
  "length",
).get;
const intrinsicSet = Object.getOwnPropertyDescriptor(
  typedArrayPrototype,
  "set",
).value;
const intrinsicAt = Object.getOwnPropertyDescriptor(typedArrayPrototype, "at").value;
const intrinsicTypedArrayTagGetter = Object.getOwnPropertyDescriptor(
  typedArrayPrototype,
  Symbol.toStringTag,
).get;
const byteStorage = { Type: Uint8Array, tag: "Uint8Array", bytesPerElement: 1 };
const positionStorage = { Type: Float64Array, tag: "Float64Array", bytesPerElement: 8 };
const scenarioStorage = { Type: Uint32Array, tag: "Uint32Array", bytesPerElement: 4 };

const CERTIFICATE_ERROR_CODES = new Set([
  "certificate_invalid_magic",
  "certificate_unsupported_schema",
  "certificate_unknown_operation",
  "certificate_unknown_authority_kind",
  "certificate_unsupported_authority_version",
  "certificate_invalid_utf8",
  "certificate_invalid_length",
  "certificate_truncated_input",
  "certificate_trailing_bytes",
  "certificate_non_canonical_revision",
  "certificate_invalid_payload_type",
  "certificate_unsupported_payload_version",
  "certificate_payload_digest_mismatch",
  "certificate_binding_digest_mismatch",
  "certificate_missing_producer_attestation",
  "certificate_producer_binding_mismatch",
  "certificate_runtime_artifact_mismatch",
  "certificate_producer_revision_mismatch",
  "certificate_content_identity_mismatch",
  "certificate_context_mismatch",
  "certificate_resource_limit_exceeded",
  "certificate_admission_capacity_exceeded",
  "certificate_unsupported_opaque",
  "certificate_binding_conflict",
  "certificate_invalid_input",
]);

function certificateIngressError(code) {
  const error = new Error("Certificate envelope input was refused");
  error.code = code;
  error.operation = "decodeCertificateEnvelope";
  return error;
}

// Generated bindings копируют массив до Rust. Проверяем реальный storage,
// не вызывая пользовательские getters, instanceof hooks или prototype traps,
// и передаём copier-у только собственный fixed-length snapshot.
function inspectTypedArrayStorage(value, storage, invalid) {
  let byteLength, length;
  try {
    if (Reflect.apply(intrinsicTypedArrayTagGetter, value, []) !== storage.tag) {
      throw invalid();
    }
    // ValidateTypedArrayBounds rejects detached and out-of-bounds views even
    // when intrinsic byteLength/length both report zero. at(0) is read-only.
    Reflect.apply(intrinsicAt, value, [0]);
    // A concurrent writer cannot participate in an atomic input snapshot.
    // ArrayBuffer's intrinsic getter rejects shared storage, including other realms.
    Reflect.apply(intrinsicArrayBufferByteLengthGetter,
      Reflect.apply(intrinsicBufferGetter, value, []), []);
    byteLength = Reflect.apply(intrinsicByteLengthGetter, value, []);
    length = Reflect.apply(intrinsicLengthGetter, value, []);
    if (
      !Number.isSafeInteger(byteLength) || byteLength < 0 ||
      length * storage.bytesPerElement !== byteLength ||
      Object.getOwnPropertyDescriptor(value, "byteLength") !== undefined ||
      Object.getOwnPropertyDescriptor(value, "length") !== undefined
    ) {
      throw invalid();
    }
  } catch {
    throw invalid();
  }
  return { byteLength, length };
}

function copyTypedArrayStorage(value, storage, invalid, {
  requiredLength,
  maximumBytes,
  tooLarge = invalid,
  allocation = invalid,
} = {}, inspected = inspectTypedArrayStorage(value, storage, invalid)) {
  const { byteLength, length } = inspected;
  if (requiredLength !== undefined && length !== requiredLength) throw invalid();
  if (maximumBytes !== undefined && byteLength > maximumBytes) throw tooLarge();
  try {
    if (
      Reflect.apply(intrinsicByteLengthGetter, value, []) !== byteLength ||
      Reflect.apply(intrinsicLengthGetter, value, []) !== length
    ) {
      throw invalid();
    }
  } catch {
    throw invalid();
  }
  let normalized;
  try {
    normalized = new storage.Type(length);
  } catch {
    throw allocation();
  }
  try {
    // Даже пустой detached/OOB view обязан пройти intrinsic set и получить отказ.
    Reflect.apply(intrinsicSet, normalized, [value, 0]);
    return normalized;
  } catch {
    throw invalid();
  }
}

export function decodeCertificateEnvelope(bytes) {
  return decodeCertificateEnvelopeWasm(copyTypedArrayStorage(
    bytes, byteStorage, () => certificateIngressError("certificate_invalid_input"), {
      maximumBytes: MAX_CERTIFICATE_ENVELOPE_BYTES,
      tooLarge: () => certificateIngressError("certificate_resource_limit_exceeded"),
    },
  ));
}

function copyProgramInput(value, storage, operation, code, requiredLength, inspected) {
  const resource = operation === "attachmentUpdateObserved" || operation === "materializationAuthority"
    ? "program_attachment_resource_exhausted" : "program_resource_exhausted";
  return copyTypedArrayStorage(value, storage, () => programIngressError(operation, code), {
    requiredLength,
    allocation: () => programIngressError(operation, resource),
  }, inspected);
}

// The two arrays describe one observation matrix. Admit both shapes before
// either snapshot allocation or the generated WASM copier can run.
function copyObservedInputs(scenarioIds, surfaces, surfaceCount, operation) {
  const code = operation === "attachmentUpdateObserved" ? "program_attachment_update" : "program_update";
  const invalid = () => programIngressError(operation, code);
  if (
    typeof surfaceCount !== "number" ||
    !Number.isInteger(surfaceCount) ||
    surfaceCount < 0 ||
    surfaceCount > 0xffff_ffff
  ) {
    throw invalid();
  }
  const scenarios = inspectTypedArrayStorage(scenarioIds, scenarioStorage, invalid);
  const pixels = inspectTypedArrayStorage(surfaces, byteStorage, invalid);
  const expectedBytes = scenarios.length * surfaceCount * 3;
  if (!Number.isSafeInteger(expectedBytes) || expectedBytes !== pixels.byteLength) {
    throw invalid();
  }
  return [
    copyProgramInput(scenarioIds, scenarioStorage, operation, code, undefined, scenarios),
    copyProgramInput(surfaces, byteStorage, operation, code, undefined, pixels),
  ];
}

function copyDeclaredFieldInputs(surfaces, input, from, to, operation) {
  const invalid = () => programIngressError(operation, "program_update");
  const pixels = inspectTypedArrayStorage(surfaces, byteStorage, invalid);
  const first = inspectTypedArrayStorage(from, byteStorage, invalid);
  const last = inspectTypedArrayStorage(to, byteStorage, invalid);
  if (pixels.length % 3 !== 0 || !Number.isInteger(input) || input < 0
      || input >= pixels.length / 3 || first.length !== 3 || last.length !== 3) throw invalid();
  return [
    copyProgramInput(surfaces, byteStorage, operation, "program_update", undefined, pixels),
    copyProgramInput(from, byteStorage, operation, "program_update", 3, first),
    copyProgramInput(to, byteStorage, operation, "program_update", 3, last),
  ];
}

function copyGradientInputs(surfaces, input, positions, colors, operation) {
  const code = "program_update", invalid = () => programIngressError(operation, code);
  const pixels = inspectTypedArrayStorage(surfaces, byteStorage, invalid);
  const stops = inspectTypedArrayStorage(positions, positionStorage, invalid);
  const rgb = inspectTypedArrayStorage(colors, byteStorage, invalid);
  if (pixels.length % 3 || !Number.isInteger(input) || input < 0 || input >= pixels.length / 3
      || stops.length < 2 || stops.length * 3 !== rgb.length) throw invalid();
  return [
    copyProgramInput(surfaces, byteStorage, operation, code, undefined, pixels),
    copyProgramInput(positions, positionStorage, operation, code, undefined, stops),
    copyProgramInput(colors, byteStorage, operation, code, undefined, rgb),
  ];
}

export function compileProgramWire(bytes, streamId) {
  return compileProgramWireWasm(copyProgramInput(
    bytes, byteStorage, "compileProgramWire", "program_wire",
  ), streamId);
}

export { compileProgramWire as compileColorProgram };

const independentGradientBuffers = [byteStorage, scenarioStorage, scenarioStorage, positionStorage, byteStorage];
const coordinateGradientBuffers = [byteStorage, scenarioStorage, scenarioStorage, scenarioStorage, positionStorage, byteStorage];
const pixelBuffers = [positionStorage, byteStorage, scenarioStorage, byteStorage];
const fieldUpdateBuffers = new Map([
  ["updateObservedPixels", pixelBuffers], ["updateObservedPixelsWith", pixelBuffers],
  ["updateIndependentGradients", independentGradientBuffers], ["updateIndependentGradientsWith", independentGradientBuffers],
  ["updateCoordinateGradients", coordinateGradientBuffers], ["updateCoordinateGradientsWith", coordinateGradientBuffers],
]);
const transactionCallbackSlot = new Map([
  ["updateObservedPixelsWith", pixelBuffers.length + 1],
  ["updateObservedWith", 4], ["updateDeclaredFieldWith", 5], ["updateGradientWith", 5],
  ["updateIndependentGradientsWith", independentGradientBuffers.length + 1],
  ["updateCoordinateGradientsWith", coordinateGradientBuffers.length + 1],
]);

for (const method of ["updateObserved", "updateObservedWith", "updateDeclaredField", "updateDeclaredFieldWith", "updateGradient", "updateGradientWith", ...fieldUpdateBuffers.keys(), "updateUnknown", "free"]) {
  const original = ProgramRuntime.prototype[method];
  ProgramRuntime.prototype[method] = function guardedRuntimeOperation(...args) {
    const operation = method === "free" ? "runtimeFree" : method;
    return withRuntimeOperation(this, operation, () => {
      const acceptIndex = transactionCallbackSlot.get(method);
      if (acceptIndex !== undefined && typeof args[acceptIndex] !== "function") {
        throw programIngressError(operation, "program_update");
      }
      if (method === "updateObserved" || method === "updateObservedWith") {
        [args[1], args[2]] = copyObservedInputs(args[1], args[2], args[3], operation);
      }
      if (method === "updateDeclaredField" || method === "updateDeclaredFieldWith") {
        [args[1], args[3], args[4]] = copyDeclaredFieldInputs(args[1], args[2], args[3], args[4], operation);
      }
      if (method === "updateGradient" || method === "updateGradientWith") {
        [args[1], args[3], args[4]] = copyGradientInputs(args[1], args[2], args[3], args[4], operation);
      }
      const buffers = fieldUpdateBuffers.get(method);
      if (buffers !== undefined) {
        for (const [ordinal, storage] of buffers.entries()) {
          args[ordinal + 1] = copyProgramInput(args[ordinal + 1], storage, operation, "program_update");
        }
      }
      const materialSlot = acceptIndex !== undefined ? acceptIndex + 1
        : buffers !== undefined ? buffers.length + 1 : method === "updateObserved" ? 4 : 5;
      if (method !== "updateUnknown" && method !== "free" && !method.startsWith("updateObservedPixels")) {
        const priority = args[materialSlot + 1];
        if (priority !== undefined && typeof priority !== "string") throw programIngressError(operation, "program_update");
      }
      if (method !== "updateUnknown" && method !== "free" && args[materialSlot] != null) {
        args[materialSlot] = copyProgramInput(args[materialSlot], positionStorage, operation, "program_update");
      }
      if (acceptIndex !== undefined) args[acceptIndex] = borrowForAcceptance(args[acceptIndex]);
      return original.apply(this, args);
    });
  };
}

// Capture the source projection before the generated binding allocates or the
// renderer calls back. Both can grow WASM and detach the caller's three views.
for (const method of ["preferReferenceComposition", "preferReferenceCompositionAsync"]) {
  const choose = ProgramRuntime.prototype[method];
  ProgramRuntime.prototype[method] = function(reference, ordinary, observed, prepare, draw, rows, ...output) {
    if (rows != null) {
      const operation = "opacityTrial";
      if (!Array.isArray(rows) || rows.length !== 3) throw programIngressError(operation, "program_update");
      rows = [
        copyProgramInput(rows[0], scenarioStorage, operation, "program_update"),
        copyProgramInput(rows[1], positionStorage, operation, "program_update"),
        copyProgramInput(rows[2], positionStorage, operation, "program_update"),
      ];
    }
    return choose.call(this, reference, ordinary, observed, prepare, draw, rows, ...output);
  };
}

const snapshotFree = ProgramSnapshot.prototype.free;
ProgramSnapshot.prototype.free = function guardedSnapshotFree(...args) {
  checkSnapshotFree(this);
  return snapshotFree.apply(this, args);
};
if (Symbol.dispose) {
  ProgramRuntime.prototype[Symbol.dispose] = ProgramRuntime.prototype.free;
  ProgramSnapshot.prototype[Symbol.dispose] = ProgramSnapshot.prototype.free;
}

// Идентичность и тело принадлежат Core; аргументы вызывающего кода не передаются.
export function issueSourceCertificateEnvelope() {
  return issueSourceCertificateEnvelopeWasm();
}

export function isCertificateError(error) {
  try {
    if (!(error instanceof Error)) return false;
    const operation = error.operation;
    const code = error.code;
    if (operation === "decodeCertificateEnvelope") return CERTIFICATE_ERROR_CODES.has(code);
    if (operation === "issueSourceCertificateEnvelope") {
      return code === "certificate_producer_identity_unavailable" ||
        (code !== "certificate_invalid_input" && CERTIFICATE_ERROR_CODES.has(code));
    }
    return false;
  } catch {
    return false;
  }
}

// wasm-bindgen выставляет `free()` как потребляющий метод JavaScript.
// Синхронный host callback может повторно войти в тот же объект, поэтому
// facade пакета держит небольшой JS-шлюз для каждой публичной операции
// attachment, включая освобождение. Rust-шлюз остаётся авторитетной
// отказоустойчивой границей внутри WASM.
const attachmentStates = new WeakMap();

function attachmentBusyError(operation) {
  const error = new Error("Program attachment operation is already in progress");
  error.code = "program_attachment_busy";
  error.operation = operation;
  return error;
}

function attachmentFreeBeforeDisposeError() {
  const error = new Error("Program attachment must be disposed after external revoke before free");
  error.code = "program_attachment_revoke_unconfirmed";
  error.operation = "attachmentFree";
  return error;
}

function withAttachmentOperation(attachment, operation, callback) {
  const state = attachmentStates.get(attachment);
  if (state === undefined) return callback();
  if (state.busy) throw attachmentBusyError(operation);
  state.busy = true;
  try {
    return callback();
  } finally {
    state.busy = false;
  }
}

for (const [method, operation] of [
  ["updateObserved", "attachmentUpdateObserved"],
  ["updateUnknown", "attachmentUpdateUnknown"],
  ["materializationAuthority", "materializationAuthority"],
  ["materializationAuthorityFor", "materializationAuthority"],
  ["dispose", "attachmentDispose"],
]) {
  const original = ProgramAttachment.prototype[method];
  ProgramAttachment.prototype[method] = function guardedAttachmentOperation(...args) {
    const result = withAttachmentOperation(this, operation, () => {
      if (method === "updateObserved") {
        [args[1], args[2]] = copyObservedInputs(args[1], args[2], args[3], operation);
      } else if (method === "materializationAuthorityFor") {
        args[1] = copyProgramInput(args[1], byteStorage, operation, "program_materialization_stale_identity", 32);
      }
      return original.apply(this, args);
    });
    if (method === "dispose") {
      const state = attachmentStates.get(this);
      if (state !== undefined) state.disposed = true;
    }
    return result;
  };
}

const originalAttachmentFree = ProgramAttachment.prototype.free;
ProgramAttachment.prototype.free = function guardedAttachmentFree(...args) {
  const state = attachmentStates.get(this);
  if (state === undefined) return originalAttachmentFree.apply(this, args);
  if (state.busy) throw attachmentBusyError("attachmentFree");
  if (!state.disposed) throw attachmentFreeBeforeDisposeError();
  state.busy = true;
  try {
    const result = originalAttachmentFree.apply(this, args);
    attachmentStates.delete(this);
    return result;
  } finally {
    state.busy = false;
  }
};

// Generated alias захватывает исходный free до установки шлюза. Оба способа
// освобождения обязаны проверять busy и подтверждённый внешний revoke.
if (Symbol.dispose) {
  ProgramAttachment.prototype[Symbol.dispose] = ProgramAttachment.prototype.free;
}

export function attachProgramWire(...args) {
  args[0] = copyProgramInput(args[0], byteStorage, "attachProgramWire", "program_wire");
  const attachment = attachProgramWireWasm(...args);
  attachmentStates.set(attachment, { busy: false, disposed: false });
  return attachment;
}

// wasm-bindgen returns every raw export from its loaders. The public facade
// deliberately erases that value: initialization is an effect, not a second
// uncurated ABI beside the typed package surface.
const PROGRAM_INFRASTRUCTURE_ERROR_CODES = [
  "program_resource_exhausted",
  "program_internal_invariant",
];
const COMPILE_PROGRAM_ERROR_CODES = new Set([
  ...PROGRAM_INFRASTRUCTURE_ERROR_CODES,
  "program_wire",
  "program_compile",
  "program_material_field_version",
  "program_material_field_bindings",
  "program_material_field_port",
  "program_unsupported_material_field",
  "program_family_artifacts_required",
  "program_instantiate",
]);
const UPDATE_PROGRAM_ERROR_CODES = new Set([
  "program_update",
  "program_busy",
  ...PROGRAM_INFRASTRUCTURE_ERROR_CODES,
]);
const ATTACHMENT_ERROR_CODES = new Set([
  ...COMPILE_PROGRAM_ERROR_CODES,
  "program_attachment_binding",
  "program_attachment_instantiate",
  "program_attachment_sink_admission",
  "program_attachment_resource_exhausted",
  "program_attachment_internal_invariant",
  "program_attachment_non_terminal_target",
]);
const ATTACHMENT_UPDATE_ERROR_CODES = new Set([
  "program_attachment_update",
  "program_attachment_resource_exhausted",
  "program_attachment_internal_invariant",
  "program_attachment_already_disposed",
  "program_attachment_patch_scope_mismatch",
  "program_attachment_stamp_mismatch",
  "program_attachment_revision_mismatch",
  "program_attachment_already_installed",
  "program_attachment_host_rejected",
  "program_attachment_host_protocol",
  "program_attachment_busy",
]);
const ATTACHMENT_DISPOSE_ERROR_CODES = new Set([
  "program_attachment_already_disposed",
  "program_attachment_revoke_unconfirmed",
  "program_attachment_dispose",
  "program_attachment_busy",
]);
const ATTACHMENT_FREE_ERROR_CODES = new Set([
  "program_attachment_revoke_unconfirmed",
  "program_attachment_busy",
]);
const MATERIALIZATION_ERROR_CODES = new Set([
  "program_attachment_resource_exhausted",
  "program_materialization_not_ready",
  "program_materialization_paint_not_authority",
  "program_materialization_stale_revision",
  "program_materialization_stale_identity",
  "program_materialization_stale_sink_stamp",
  "program_materialization_foreign_binding_epoch",
  "program_materialization_terminal_binding_mismatch",
  "program_materialization_missing_point_absence_proof",
  "program_materialization_ambiguous_observation_cases",
  "program_attachment_busy",
]);
const PHYSICAL_IDENTITY_ERROR_CODES = new Set([
  "program_physical_identity",
]);

export function isProgramError(error) {
  // A caught value may be a revoked Proxy or expose throwing/stateful getters.
  // Classify one observation; never replace the original failure with a probe error.
  try {
    if (!(error instanceof Error)) return false;
    const operation = error.operation;
    const code = error.code;
    if (operation === "compileProgramWire") return COMPILE_PROGRAM_ERROR_CODES.has(code);
    if (operation === "withAnchors") return code === "program_update" || COMPILE_PROGRAM_ERROR_CODES.has(code);
    if (operation === "opacityTrial") return code === "program_update" || code === "program_resource_exhausted";
    if (fieldUpdateBuffers.has(operation)) {
      return UPDATE_PROGRAM_ERROR_CODES.has(code) || code === "program_field_correlation_required"
        || code === "program_unsupported_material_field"
        || (transactionCallbackSlot.has(operation) && code === "program_host_protocol");
    }
    if (code === "program_unsupported_material_field" && (operation === "updateDeclaredField"
        || operation === "updateDeclaredFieldWith" || operation === "updateGradient" || operation === "updateGradientWith")) return true;
    if (operation === "updateObserved" || operation === "updateDeclaredField" || operation === "updateGradient" || operation === "updateUnknown") {
      return UPDATE_PROGRAM_ERROR_CODES.has(code);
    }
    if (operation === "updateObservedWith" || operation === "updateDeclaredFieldWith" || operation === "updateGradientWith") {
      return UPDATE_PROGRAM_ERROR_CODES.has(code) || code === "program_host_protocol";
    }
    if (operation === "runtimeFree" || operation === "snapshotFree") return code === "program_busy";
    if (operation === "copyOutputTable" || operation === "assessmentReport" || operation === "cleanlinessAssessment" || operation === "referenceSelections" || operation === "selectionComponents" || operation === "fieldAssessment" || operation === "diagnostics") return code === "program_resource_exhausted";
    if (operation === "attachProgramWire") return ATTACHMENT_ERROR_CODES.has(code);
    if (operation === "attachmentUpdateObserved" || operation === "attachmentUpdateUnknown") {
      return ATTACHMENT_UPDATE_ERROR_CODES.has(code);
    }
    if (operation === "attachmentDispose") return ATTACHMENT_DISPOSE_ERROR_CODES.has(code);
    if (operation === "attachmentFree") return ATTACHMENT_FREE_ERROR_CODES.has(code);
    if (operation === "materializationAuthority") return MATERIALIZATION_ERROR_CODES.has(code);
    if (operation === "physicalIdentity") return PHYSICAL_IDENTITY_ERROR_CODES.has(code);
    return false;
  } catch {
    return false;
  }
}

export function init(input) {
  if (initState === "ready") return Promise.resolve();
  if (initState === "async") return initFlight;
  if (initState === "starting") {
    throw new Error("Lab Colors: initialization input admission is in progress");
  }
  if (initState === "sync") {
    throw new Error("Lab Colors: synchronous initialization is in progress");
  }

  let resolveFlight;
  let rejectFlight;
  initFlight = new Promise((resolve, reject) => {
    resolveFlight = resolve;
    rejectFlight = reject;
  });
  const flight = initFlight;
  initState = "starting";

  let pending;
  try {
    // Node's fetch cannot open a packaged file URL. The supported Node
    // floor exposes built-ins without adding a Node import to browser builds.
    // Explicit caller input and the browser's normal wasm URL are unchanged.
    if (input === undefined && import.meta.url.startsWith("file:")
        && typeof globalThis.process?.getBuiltinModule === "function") {
      const fs = globalThis.process.getBuiltinModule("node:fs");
      pending = fs.promises.readFile(new URL("./pkg/labcolors_bg.wasm", import.meta.url))
        .then(bytes => initWasm({ module_or_path: bytes }));
    } else {
      pending = initWasm(input);
    }
  } catch (error) {
    initState = "idle";
    initFlight = undefined;
    rejectFlight(error);
    return flight;
  }
  initState = "async";
  Promise.resolve(pending).then(
    () => {
      initState = "ready";
      resolveFlight();
    },
    (error) => {
      initState = "idle";
      initFlight = undefined;
      rejectFlight(error);
    },
  );
  return flight;
}

export function initSync(input) {
  if (initState === "ready") return;
  if (initState === "async") throw new Error("Lab Colors: asynchronous initialization is in progress");
  if (initState === "starting") throw new Error("Lab Colors: initialization input admission is in progress");
  if (initState === "sync") throw new Error("Lab Colors: synchronous initialization is in progress");
  initState = "sync";
  try {
    initWasmSync(input);
    initState = "ready";
  } catch (error) {
    initState = "idle";
    throw error;
  }
}

export default init;

/** Extract a coordinate point from ordinary authored sRGB, without a runtime handle. */
export async function lcsFromSrgb(color, viewing = "average") {
  const operation = "lcsFromSrgb";
  const rgb = authoredRgb(color, operation);
  const context = lcsViewing(viewing, operation);
  await init();
  return lcsPoint(lcsFromSrgbValue(Uint8Array.from(rgb), context), context);
}

export async function lcsInterpolate(start, end, fraction) {
  const operation = "lcsInterpolate";
  const left = lcsInput(start, operation);
  const right = lcsInput(end, operation);
  if (typeof fraction !== "number") throw lcsError("invalid_lcs_fraction", operation);
  await init();
  return lcsPoint(lcsInterpolateValue(left, right, fraction), left[3]);
}

export async function lcsToXyz(point) {
  const coordinates = lcsInput(point, "lcsToXyz");
  await init();
  const xyz = lcsToXyzValue(coordinates);
  if (xyz === undefined) return null;
  const [x, y, z] = xyz;
  return Object.freeze({x, y, z});
}

export async function lcsProjectSrgb(point) {
  const coordinates = lcsInput(point, "lcsProjectSrgb");
  await init();
  return projectCoordinates(coordinates);
}

function projectCoordinates(coordinates) {
  return Object.freeze(Array.from(lcsProjectSrgbValue(coordinates)));
}

function lcsError(code, operation) {
  return Object.assign(new Error(`${operation}: ${code}`), {code, operation});
}

function lcsViewing(value, operation) {
  if (value !== "average" && value !== "dim") throw lcsError("invalid_lcs_viewing", operation);
  return value;
}

function lcsInput(point, operation) {
  if (!point || typeof point !== "object") throw lcsError("invalid_lcs_point", operation);
  const {jp, u, v, viewing} = point;
  if (typeof jp !== "number" || typeof u !== "number" || typeof v !== "number") {
    throw lcsError("invalid_lcs_point", operation);
  }
  return [jp, u, v, lcsViewing(viewing, operation)];
}

function lcsPoint([jp, u, v], viewing) {
  return Object.freeze({jp, u, v, viewing});
}

/** Читает закрытую пару операции и причины без преобразований и разбора message. */
export function isBindingError(error) {
  try {
    if (!(error instanceof Error)) return false;
    const operation = error.operation;
    const code = error.code;
    switch (operation) {
      case "evaluateWcag22":
        return code === "invalid_color" || code === "unknown_wcag22_criterion" || code === "internal_error";
      case "numericalCapabilityManifest":
        return code === "internal_error";
      case "readProgramOutput":
        return code === "invalid_output_index";
      default:
        return false;
    }
  } catch {
    return false;
  }
}
