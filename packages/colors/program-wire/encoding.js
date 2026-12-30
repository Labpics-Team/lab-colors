// Wire V1/V2: LCPW header, little-endian sections in Core draft order.
// This module admits scalar inputs; Rust checks graph semantics in program/wire.rs.

export const PROGRAM_WIRE_MAGIC_V1 = Object.freeze([0x4c, 0x43, 0x50, 0x57]); // LCPW
export const PROGRAM_WIRE_VERSION_V1 = 1;
export const MAX_SECTION_ENTRIES_V1 = 4096;

export const SECTION_ORDER_V1 = Object.freeze([
  "sources",
  "targets",
  "families",
  "jointSelection",
  "surfaceInputPorts",
  "opacityInputs",
  "paints",
  "surfaces",
  "occurrences",
  "presentationRoots",
  "presentationTargets",
  "hardConstraints",
  "reportConstraints",
  "outputs",
]);

export const KIND_EXACT_VISIBLE_UNARY = 1;
export const KIND_EXACT_INTRINSIC_RELATION = 4;
export const KIND_WCAG22_VISIBLE_UNARY = 9;
export const KIND_CLEAN_SET = 10;
export const KIND_NOMINAL_SRGB8_VISIBLE = 12;

export const SURROUND_AVERAGE_V1 = 1;
export const SURROUND_DIM_V1 = 2;
export const SURROUND_DARK_V1 = 3;

export const WCAG22_SC143_TEXT_DEFAULT_V1 = 1;
export const WCAG22_SC143_TEXT_LARGE_SCALE_V1 = 2;
export const WCAG22_SC1411_UI_COMPONENT_OR_STATE_V1 = 3;
export const WCAG22_SC1411_GRAPHICAL_OBJECT_V1 = 4;
export const WCAG22_SC146_TEXT_DEFAULT_V1 = 5;
export const WCAG22_SC146_TEXT_LARGE_SCALE_V1 = 6;

/** Typed-отказ канонического builder-а — зеркало Rust ProgramWireEncodeErrorV1. */
export class ProgramWireError extends Error {
  /**
   * @param {string} code машинный код класса отказа
   * @param {string} message человекочитаемая причина
   */
  constructor(code, message) {
    super(message);
    this.name = "ProgramWireError";
    this.code = code;
  }
}

export const PROGRAM_WIRE_TOO_MANY_ENTRIES = "PROGRAM_WIRE_TOO_MANY_ENTRIES";
export const PROGRAM_WIRE_INVALID_DECLARATION = "PROGRAM_WIRE_INVALID_DECLARATION";

export function invalid(message) {
  throw new ProgramWireError(PROGRAM_WIRE_INVALID_DECLARATION, message);
}

// Диагностика не преобразует отклонённое значение и не вызывает его hooks.
function indexedPath(what, index) {
  return index === undefined ? what : what + "[" + index + "]";
}

export function u32Value(value, what, index) {
  if (!Number.isInteger(value) || value < 0 || value > 0xffff_ffff) {
    invalid(indexedPath(what, index) + " must be a u32 (received type " + typeof value + ")");
  }
  return value >>> 0;
}

export function byteValue(value, what, index) {
  if (!Number.isInteger(value) || value < 0 || value > 0xff) {
    invalid(indexedPath(what, index) + " must be a byte (received type " + typeof value + ")");
  }
  return value;
}

export function f64Value(value, what) {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    invalid(`${what} must be a finite binary64 number (received type ${typeof value})`);
  }
  return value;
}

// Wire producers admit the same physical domains as Core, before emitting bytes.
export function opacityValue(value, what) {
  const admitted = f64Value(value, what);
  if (admitted < 0 || admitted > 1) invalid(`${what} must be in [0, 1]`);
  return admitted === 0 ? 0 : admitted;
}

export function positiveF64Value(value, what) {
  const admitted = f64Value(value, what);
  if (admitted <= 0) invalid(`${what} must be positive`);
  return admitted;
}

export function positiveUnitRatioValue(value, what) {
  const admitted = positiveF64Value(value, what);
  if (admitted > 1) invalid(`${what} must be in (0, 1]`);
  return admitted;
}

export function memberValue(value, allowed, what) {
  if (!allowed.includes(value)) {
    invalid(`${what} must be one of ${allowed.join(", ")} (received type ${typeof value})`);
  }
  return value;
}

export const SURROUND_VALUES_V1 = Object.freeze([
  SURROUND_AVERAGE_V1,
  SURROUND_DIM_V1,
  SURROUND_DARK_V1,
]);

export const WCAG22_CRITERIA_V1 = Object.freeze([
  WCAG22_SC143_TEXT_DEFAULT_V1,
  WCAG22_SC143_TEXT_LARGE_SCALE_V1,
  WCAG22_SC1411_UI_COMPONENT_OR_STATE_V1,
  WCAG22_SC1411_GRAPHICAL_OBJECT_V1,
  WCAG22_SC146_TEXT_DEFAULT_V1,
  WCAG22_SC146_TEXT_LARGE_SCALE_V1,
]);

// Объявление задаёт индексные элементы массива, а не его переопределяемый
// iterator. Длина фиксируется до чтения элементов, чтобы snapshot и wire-count
// описывали один ограниченный набор даже при пользовательском iterator.
export function inputProperty(value, key, what) {
  try {
    return value[key];
  } catch {
    invalid(`${what} could not be read`);
  }
}

// Array.isArray throws on a revoked Proxy. Each public reader reports its own input error.
export function isInputArray(value) {
  try { return Array.isArray(value); }
  catch { return false; }
}

export function inputArrayLength(values, what) {
  if (!isInputArray(values)) invalid(`${what} must be an array`);
  const length = inputProperty(values, "length", what);
  if (!Number.isInteger(length) || length < 0 || length > 0xffff_ffff) {
    invalid(`${what} must have a valid array length`);
  }
  return length;
}

export function indexedValues(values, length, what) {
  return Array.from({ length }, (_, index) => inputProperty(values, index, what));
}

export function candidateList(candidates, what) {
  const length = inputArrayLength(candidates, what);
  if (!Number.isInteger(length) || length <= 0) {
    invalid(`${what} must be a non-empty array`);
  }
  // Вложенный счётчик имеет тот же wire-limit, что и секция. Проверка до
  // копирования и чтения элементов сохраняет builder при отказе.
  if (length > MAX_SECTION_ENTRIES_V1) {
    throw new ProgramWireError(
      PROGRAM_WIRE_TOO_MANY_ENTRIES,
      `${what} exceeds the wire v1 count limit ${MAX_SECTION_ENTRIES_V1}`,
    );
  }
  return indexedValues(candidates, length, what);
}

// Keep the three caller-owned reads ordered and complete before validation.
// The packed number is internal; the wire still carries R, G, B in that order.
export function rgb24(rgb, what) {
  if (inputArrayLength(rgb, what) !== 3) invalid(what + " must be an [r, g, b] triple");
  const r = inputProperty(rgb, 0, what);
  const g = inputProperty(rgb, 1, what);
  const b = inputProperty(rgb, 2, what);
  return byteValue(r, what, 0) | (byteValue(g, what, 1) << 8) | (byteValue(b, what, 2) << 16);
}

/** Stage admitted bytes; only finish() materializes the contiguous wire. */
export class ByteSink {
  bytes = [];
  #float;

  #room(width) {
    if (this.bytes.length > 0xffff_ffff - width) {
      throw new ProgramWireError(PROGRAM_WIRE_TOO_MANY_ENTRIES, "section exceeds the u32 wire length");
    }
  }

  u8(value) { this.#room(1); this.bytes.push(value & 255); }
  u32(value) {
    this.#room(4);
    this.bytes.push(value & 255, (value >>> 8) & 255, (value >>> 16) & 255, value >>> 24);
  }
  u64(value) {
    this.#room(8);
    this.u32(Number(value & 0xffff_ffffn));
    this.u32(Number(value >> 32n));
  }
  f64Bits(value) {
    this.#room(8);
    // Only sections that actually encode floating-point values need a view.
    const view = this.#float ??= new DataView(new ArrayBuffer(Float64Array.BYTES_PER_ELEMENT));
    view.setFloat64(0, value, true);
    this.u32(view.getUint32(0, true));
    this.u32(view.getUint32(4, true));
  }
  rgb24(value) {
    this.#room(3);
    this.bytes.push(value & 255, (value >>> 8) & 255, value >>> 16);
  }
}
