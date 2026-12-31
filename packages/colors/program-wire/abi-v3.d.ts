import { ProgramWireBuilderV1, type ProgramWireRgbV1 } from "./abi-v1.js";
export { ProgramWireError, PROGRAM_WIRE_INVALID_DECLARATION, PROGRAM_WIRE_TOO_MANY_ENTRIES,
  SURROUND_AVERAGE_V1, SURROUND_DIM_V1, SURROUND_DARK_V1,
  WCAG22_SC143_TEXT_DEFAULT_V1, WCAG22_SC143_TEXT_LARGE_SCALE_V1,
  WCAG22_SC1411_UI_COMPONENT_OR_STATE_V1, WCAG22_SC1411_GRAPHICAL_OBJECT_V1,
  WCAG22_SC146_TEXT_DEFAULT_V1, WCAG22_SC146_TEXT_LARGE_SCALE_V1 } from "./abi-v1.js";

/** Включённые границы множества encoded sRGB8; gray содержит только [g, g, g]. */
export type ProgramWireDomainV3 =
  | Readonly<{ kind: "box"; lower: ProgramWireRgbV1; upper: ProgramWireRgbV1 }>
  | Readonly<{ kind: "gray"; lower: number; upper: number }>
  | Readonly<{ kind: "palette"; colors: readonly ProgramWireRgbV1[] }>;

export interface ProgramWireColorOptionsV3 {
  readonly character?:
    | Readonly<{strength: number; at?: ProgramWireRgbV1; sample?: never; from?: never}>
    | Readonly<{sample: ProgramWireRgbV1; from?: ProgramWireRgbV1; strength?: never; at?: never}>;
  /** После обязательных условий и явной tone предпочитает Oklab a/b исходной краски до наложения. */
  readonly prefer?: "hue-and-chroma" | "pigment";
  readonly domain?: "srgb" | "neutral" | Readonly<{palette: readonly ProgramWireRgbV1[]; path?: never}>
    | Readonly<{path: readonly ProgramWireRgbV1[]; palette?: never}>;
  readonly identity?: Readonly<{
    maxHueDeviation?: number;
    chroma?: readonly [number, number] | Readonly<{relative: readonly [number, number]}>;
    lightness?: readonly [number, number];
  }>;
  readonly maxChange?: number;
  /** Prefer a nearby clean visible point within this Oklab distance. */
  readonly cleanRadius?: number;
  readonly appearance?: number;
  /** Anchor и identity относятся к source; visible-опору и maxChange Core выводит из reference occurrence. */
  readonly referenceAppearance?: number;
  /** Кривая без from читает подложку occurrence. "reference" берёт видимую опору из referenceAppearance. */
  readonly tone?: "reference" | Readonly<{from?: number; curve: readonly (readonly [number | ProgramWireRgbV1, number | ProgramWireRgbV1])[]}>;
}

export interface ProgramWireAssignmentOptionsV3 {
  /** Единственное неизменяемое авторское окружение: [SurfaceInputPortId, RGB]. */
  readonly reference?: readonly (readonly [number, ProgramWireRgbV1])[];
}

/** Предпочтительное значение задано в opacityInput соответствующего порта. */
export type ProgramWireOpacityAlternativesV3 =
  | Readonly<{ alternatives: readonly number[]; throughByte?: never }>
  | Readonly<{ throughByte: number; alternatives?: never }>;

export interface ProgramWireComposeOptionsV3 {
  readonly selectedOpacities?: readonly (readonly [number, ProgramWireOpacityAlternativesV3])[];
  readonly opacities?: readonly number[];
  /** Неизменяемое авторское окружение: [SurfaceInputPortId, RGB]; [] задаёт окружение без входов. */
  readonly reference?: readonly (readonly [number, ProgramWireRgbV1])[];
}

export class ProgramWireBuilderV3 extends ProgramWireBuilderV1 {
  /** Характер и предпочтения видимого применения; источники вычисляет Core. */
  colorTarget(id: number, anchor: ProgramWireRgbV1, options?: ProgramWireColorOptionsV3): this;
  /** Точечное source-over применение со стандартным пакетным контекстом. */
  pointOccurrence(id: number, paint: number, surface: number): this;
  /** Включённые границы 0..2 расстояния Oklab: final visible против actual backdrop. Порог задаёт клиент. */
  visibleSeparationHard(id: number, occurrence: number, minimum: number, maximum: number): this;
  /** Включённый диапазон |LPC| 0..108 между видимой краской и её фактической подложкой. */
  visibleLpcHard(id: number, occurrence: number, minimum: number, maximum: number): this;
  /** Множители нижней и верхней границ различия с фактической подложкой в исходном окружении. */
  referenceBackdropSeparationHard(id: number, occurrence: number, minimumFactor: number, maximumFactor: number): this;
  /** Включённый диапазон 0..2 расстояния Oklab между двумя разными конечными видимыми применениями. */
  visiblePairSeparationHard(id: number, left: number, right: number, minimum: number, maximum: number): this;
  /** Core выводит нижнюю границу из двух нанесений в исходной композиции. Требует reference. */
  visiblePairSeparationHard(id: number, left: number, right: number): this;
  /** Порядок видимой светлоты Oklab на фактических подложках в одном сценарии. */
  visibleLightnessOrderHard(id: number, darker: number, lighter: number, ties?: "forbid" | "allow"): this;
  /** От большего WCAG-контраста к меньшему. Для каждого нанесения используется его собственная видимая подложка. */
  visibleContrastOrderHard(id: number, stronger: number, weaker: number, ties?: "forbid" | "allow"): this;
  /** Сильнее → слабее на одной поверхности; сохраняет reference CRstrong/CRweak, не модель salience. */
  preserveTonalHierarchy(id: number, occurrences: readonly number[]): this;
  /** Опора может лежать вне domain; конечный неотрицательный допуск имеет конечный квадрат. */
  computedTarget(id: number, domain: ProgramWireDomainV3, anchor: ProgramWireRgbV1, maxDelta: number): this;
  /** Лексикографический приоритет: каждый computed target ровно один раз; граф проверяет Core. */
  assignment(targetsInPreferenceOrder: readonly number[], options?: ProgramWireAssignmentOptionsV3): this;
  /** Каждый computed target ровно один раз. Core выбирает целые физические компоненты;
   * порядок деклараций сохраняется только для совместимости implicit-reference компонентов. */
  compose(targets: readonly number[], options?: ProgramWireComposeOptionsV3): this;
  /** Core совместно подбирает связанные применения с учётом физических подложек, включая адаптивные. */
  composeReference(targets: readonly number[], reference: NonNullable<ProgramWireComposeOptionsV3["reference"]>, opacities?: readonly number[], selectedOpacities?: ProgramWireComposeOptionsV3["selectedOpacities"], relationReference?: readonly (readonly [target: number, rgb: readonly [number, number, number]])[]): this;
  finish(): Uint8Array;
}
