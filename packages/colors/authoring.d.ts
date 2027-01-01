import type { ProgramCleanlinessAssessmentV1, ProgramReferenceSelectionV1, ProgramSelectionComponentV1 } from "./pkg/labcolors.js";

declare const colorHandle: unique symbol;

/** Итог применённой модели; конвенция не является человеческой оценкой всей композиции. */
export type ColorCleanlinessAssessment = ProgramCleanlinessAssessmentV1;

/** Объяснение выбора тем же Core, который адаптирует цвет. Привязано к авторскому применению. */
export type ColorReferenceSelection = Readonly<Omit<ProgramReferenceSelectionV1, "targetId" | "occurrenceId"> & {
  role: string;
  use: ColorUse;
  outputs: readonly string[];
}>;

type AuthoredUse = Pick<ColorReferenceSelection, "role" | "use" | "outputs">;

/** Core-selected rule for a whole connected component, fixed before search. */
export type ColorSelectionComponent = Readonly<{
  mode: ProgramSelectionComponentV1["mode"];
  uses: readonly AuthoredUse[];
}>;

export interface ColorSystemOptions {
  /** Явная ограниченная конвенция; Core ищет соответствующий ей результат для всех reachable uses. */
  readonly cleanliness?: "nominal-srgb8-v2";
  /** Исходное окружение. Core выводит желаемый вид из source anchors и материала; resolve его не меняет. */
  readonly reference?: Readonly<Record<string, AuthoredColor>>;
}

/** Исходный encoded sRGB: HEX без alpha или три целых канала [0, 255]. */
export type AuthoredColor = string | readonly [number, number, number];

/** Один непрозрачный encoded-sRGB сегмент на всей нормированной области t ∈ [0, 1]. */
export interface ColorAffineSrgb8Field {
  readonly kind: "affine-srgb8";
  /** Fields with the same name share one normalized coordinate in this observation. */
  readonly coordinate?: string;
  readonly from: AuthoredColor;
  readonly to: AuthoredColor;
}

/** Неизменяемая копия декларации, а не выбранный представитель поля. */
export interface ResolvedColorAffineSrgb8Field {
  readonly kind: "affine-srgb8";
  readonly coordinate?: string;
  readonly from: readonly [number, number, number];
  readonly to: readonly [number, number, number];
}

/** Opaque stops with strictly increasing positions, starting at 0 and ending at 1. */
export interface ColorLinearSrgb8Field {
  readonly kind: "linear-srgb8";
  /** Fields on the same normalized axis may have different stop positions. */
  readonly coordinate?: string;
  readonly stops: readonly Readonly<{at: number; color: AuthoredColor}>[];
}

export interface ResolvedColorLinearSrgb8Field {
  readonly kind: "linear-srgb8";
  readonly coordinate?: string;
  readonly stops: readonly Readonly<{at: number; color: readonly [number, number, number]}>[];
}

/** Прямоугольник в целых координатах пикселей устройства. Начало может быть отрицательным. */
export interface ColorPixelRegion {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export interface ColorPixelSurface {
  readonly [colorHandle]: "pixel-surface";
  readonly kind: "observed-pixels";
  readonly region: ColorPixelRegion;
  /** Новая плоскость с заменённым прямоугольником в абсолютных координатах этой регистрации. */
  patch(region: ColorPixelRegion, source: ImageData | Uint8Array | Uint8ClampedArray): ColorPixelSurface;
}

export interface ColorPixelArea {
  readonly [colorHandle]: "pixel-area";
}
export interface ColorPixelCoverage {
  readonly [colorHandle]: "pixel-coverage";
  readonly kind: "observed-opacity";
  readonly region: ColorPixelRegion;
  /** Registered alpha byte, or undefined outside the grid. */
  alphaAt(x: number, y: number): number | undefined;
  patch(region: ColorPixelRegion, source: ImageData | Uint8Array | Uint8ClampedArray): ColorPixelCoverage;
}
export interface ColorPixelGrid {
  rectangle(region: ColorPixelRegion): ColorPixelArea;
  /** Включает все пиксели с ненулевой alpha ImageData или с ненулевым байтом маски. */
  mask(source: ImageData | Uint8Array | Uint8ClampedArray): ColorPixelArea;
  /** Чередующиеся абсолютные x, y в порядке соответствия renderer. */
  points(coordinates: Int32Array): ColorPixelArea;
  /** Связывает i-й пиксель каждой области. Размеры последовательностей должны совпадать. */
  correspond(areas: Iterable<ColorPixelArea>): readonly ColorPixelArea[];
  scene(inputs: Readonly<Record<string, number | AuthoredColor | ColorPixelSurface | ColorPixelCoverage | null | undefined>>,
    placements: Iterable<readonly [ColorUse, ColorPixelArea]>): ColorContext;
  readonly region: ColorPixelRegion;
  /** Сохраняет плоскость encoded sRGB RGBA8 в порядке строк. Все пиксели должны быть непрозрачными. */
  surface(source: ImageData | Uint8Array | Uint8ClampedArray): ColorPixelSurface;
  /** Copies the alpha channel of ImageData or one material opacity byte per device pixel. */
  coverage(source: ImageData | Uint8Array | Uint8ClampedArray): ColorPixelCoverage;
}

/** Совместная регистрация входов в одной системе координат. По умолчанию начало (0, 0). */
export function pixelGrid(region: Pick<ColorPixelRegion, "width" | "height"> & Partial<Pick<ColorPixelRegion, "x" | "y">>): ColorPixelGrid;

type ResolvedFieldContext = Readonly<Record<string,
  readonly [number, number, number] | ResolvedColorAffineSrgb8Field | ResolvedColorLinearSrgb8Field>>;
type ResolvedPixelContext = Readonly<Record<string, readonly [number, number, number] | ColorPixelSurface>>;
export type ResolvedColorContext = ResolvedFieldContext | ResolvedPixelContext;

interface ObservedMaterialInputs {
  /** Observed opacity ports carried by the captured context when the program uses them. */
  readonly opacities?: Readonly<Record<string, number>>;
  readonly pixelOpacities?: Readonly<Record<string, ColorPixelCoverage>>;
}

type ObservedPixelScope = Readonly<{
  region: ColorPixelRegion;
  rendering: "unknown";
  context: ResolvedPixelContext;
}> & (Readonly<{scope: "observed-pixels"; placements?: never}> | Readonly<{
  scope: "observed-pixel-areas";
  placements: readonly Readonly<{use: ColorUse; area: ColorPixelArea}>[];
}>);

/** Адрес в исходном сегменте именованного входа. */
export interface ColorGradientEvent {
  readonly input: string;
  readonly segmentIndex: number;
  readonly coordinate: readonly [number, number];
}

/** В точке или во всём открытом интервале достижимо указанное сочетание цветов. */
export type ColorGradientRegion =
  | Readonly<{ kind: "at"; at: ColorGradientEvent }>
  | Readonly<{ kind: "between"; lower: ColorGradientEvent; upper: ColorGradientEvent }>;

export interface ColorFieldWitness {
  /** Индекс первого stop сегмента для кусочно-аффинного поля. */
  readonly segmentIndex?: number;
  /** Точный рациональный адрес внутри сегмента: [числитель, знаменатель]. */
  readonly coordinate: readonly [number, number];
  readonly nominal: readonly [number, number, number];
}

export interface ColorFieldAssessment {
  readonly input: string;
  readonly coordinate?: string;
  /** First global case for this coordinate. Members of a group share this offset. */
  readonly caseOffset: number;
  readonly sourceModel: "opaque-affine-encoded-srgb8-half-up-v1" | "opaque-piecewise-affine-encoded-srgb8-half-up-v1";
  readonly domain: "whole-field";
  readonly rendering: "unknown";
  /** Число точных точек и открытых интервалов, выведенных Core. */
  readonly regionCount: number;
  /** Локальные представители цветов отдельного поля в порядке случаев Core. */
  readonly witnesses: readonly ColorFieldWitness[];
}

export type ColorFieldModelScope<Model extends "complete" | "violated" | "incomplete"> = Readonly<{
  readonly scope: "nominal-model";
  readonly coverage: Readonly<{
    readonly sourceModel: ColorFieldAssessment["sourceModel"] | "independent-opaque-srgb8-fields-v1" | "coordinate-opaque-srgb8-fields-v1";
    readonly model: Model;
    readonly rendering: "unknown";
  }>;
}> & (Readonly<{ readonly field: ColorFieldAssessment; readonly fields?: never; readonly sharedRegions?: never }> |
  Readonly<{
    readonly fields: readonly ColorFieldAssessment[];
    readonly field?: never;
    /** Общие координаты только для осей с различающимися сетками остановок, в порядке field.witnesses. */
    readonly sharedRegions?: Readonly<Partial<Record<string, readonly ColorGradientRegion[]>>>;
  }>);

export type ColorAuthoringErrorCode =
  | "color_invalid_definition"
  | "color_foreign_reference"
  | "color_invalid_context"
  | "color_unavailable"
  | "color_unsupported_context"
  | "color_disposed"
  | "color_busy"
  | "color_host_changed"
  | "color_core_contract";

export class ColorAuthoringError extends Error {
  readonly code: ColorAuthoringErrorCode;
  readonly path: string;
  constructor(code: ColorAuthoringErrorCode, path: string, message: string, options?: ErrorOptions);
}

/** Геометрическая политика идентичности, а не категория человеческого восприятия. */
export interface ColorIdentity {
  readonly maxHueDeviation?: number;
  /** Диапазон Oklch C. relative задаёт доли цветности текущего пигмента после применения character. */
  readonly chroma?: readonly [number, number] | Readonly<{relative: readonly [number, number]}>;
  readonly lightness?: readonly [number, number];
}

export interface ColorRoleOptions {
  /** После обязательных условий и собственной tone предпочитает оттенок и цветность краски. */
  readonly prefer?: "hue-and-chroma" | "pigment";
  /** path: непрерывный путь от тёмного к светлому; краска темнеет наложением на себя и светлеет экраном, образцы автора задают остановки. Достижимы все оттенки между остановками. */
  readonly domain?: "srgb" | "neutral" | Readonly<{palette: readonly AuthoredColor[]; path?: never}>
    | Readonly<{path: readonly AuthoredColor[]; palette?: never}>;
  readonly identity?: ColorIdentity;
  /** Предел сдвига в видимых шагах [0, 100], один шаг = 0.02 Oklab. Для pigment сравниваются краска и опора.
   * Для видимого применения сравниваются результат наложения и исходный вид либо опора. */
  readonly shift?: number;
}

export interface ColorInputSurface {
  readonly [colorHandle]: "input";
  readonly id: string;
}

export type ColorSurface = ColorInputSurface | ColorUse;

export type ColorTonePolicy = Readonly<{
  /** Внешний вход кривой. По умолчанию кривая читает видимую подложку этого применения. */
  from?: ColorInputSurface;
}> & (Readonly<{
  /** Ряды уровней от нижнего к верхнему, как в палитре. Каждый образец служит подложкой следующему.
   * Ряд может чередовать тона или вести в одну сторону. После последнего уровня его шаг повторяется. */
  layers: readonly (readonly [AuthoredColor, AuthoredColor, ...AuthoredColor[]])[];
  curve?: never;
}> | Readonly<{
  /** Пары [светлота входа, предпочтительная светлота]. Число задаёт Oklab L, образец sRGB8 передаёт его L. Абсциссы возрастают от чёрного до белого. */
  curve: readonly (readonly [number | AuthoredColor, number | AuthoredColor])[];
  layers?: never;
}>);

/** Core пробует исходную долю первой, затем разрешённые доли в указанном порядке. */
export type ColorOpacityDomain =
  | Readonly<{ preferred: number; alternatives: readonly number[]; fromByte?: never; throughByte?: never }>
  | Readonly<{ fromByte: number; throughByte: number; preferred?: never; alternatives?: never }>;

export interface ColorSelectedOpacity {
  readonly [colorHandle]: "selected-opacity";
  readonly reference: number;
}

export interface ColorOpacityInput {
  readonly [colorHandle]: "opacity";
  readonly id: string;
  readonly reference: number;
}

/** Relative chroma of the pigment and an optional tone sample. */
export interface ColorCharacter {
  readonly strength: number;
  readonly at?: AuthoredColor;
  readonly sample?: never;
  readonly from?: never;
}

/** An approved paint and the original pigment it belongs to. Defaults to the role's initial pigment. */
export interface ColorCharacterSample {
  readonly sample: AuthoredColor;
  readonly from?: AuthoredColor;
  readonly strength?: never;
  readonly at?: never;
}

/** Видимый шаг от подложки: ΔE OK, шаги CSS Color 4 (0.02 ΔE OK) или доля исходного отличия. */
export type ColorSeparation = readonly [number, number]
  | Readonly<{ reference: readonly [number, number]; jnd?: never }>
  | Readonly<{ jnd: readonly [number, number]; reference?: never }>;

export interface ColorUsePolicy {
  /** Краска, которую стоит попробовать на всех подложках до обычного подбора. */
  readonly prefer?: AuthoredColor;
  /** Предел сдвига краски в этом месте, видимые шаги [0, 100]. Заменяет shift роли. При match: "visible" или tone: "reference" ограничивает результат наложения. */
  readonly shift?: number;
  /** Сила видимого контраста с подложкой, |LPC| 0..108. Верхняя граница делает подпись или линию тише.
   * Одно и то же число описывает близкую силу тёмного на светлом и светлого на тёмном. */
  readonly lpc?: readonly [number, number];
  /** Prefer a clean composite within a paint change of ΔE OK, or require zone membership. */
  readonly clean?: "require" | Readonly<{within: number}>;
  /** visible подбирает цвет после наложения; в утверждённой сцене целью служит вид исходного нанесения. */
  readonly match?: "visible" | "pigment";
  readonly character?: ColorCharacter | ColorCharacterSample;
  readonly contrast?: "wcag22-text" | "wcag22-large-text" | "wcag22-ui" | "wcag22-graphic"
    | "wcag22-enhanced-text" | "wcag22-enhanced-large-text";
  /** Opacity самого paint, а не CSS opacity всей группы с дочерними элементами. */
  readonly opacity?: number | ColorOpacityInput | ColorSelectedOpacity | readonly (number | ColorOpacityInput | ColorSelectedOpacity)[];
  /** "reference" предпочитает видимый цвет этого применения в исходном окружении, включая его материал. */
  readonly tone?: ColorTonePolicy | "reference";
  /** Обязательное геометрическое различие с фактической подложкой. */
  readonly separation?: ColorSeparation;
}

export interface ColorMaterialPolicy extends Omit<ColorUsePolicy, "tone" | "character" | "match" | "clean" | "shift" | "prefer"> {
  readonly prefer?: never;
  readonly shift?: never;
  readonly clean?: "require";
  readonly match?: never;
  readonly tone?: never;
  readonly character?: never;
}

/** An explicit character derives an adaptive paint from the fixed authored pigment. */
export type ColorFixedUsePolicy = (Omit<ColorMaterialPolicy, "match"> & {readonly match?: "pigment"}) | (ColorUsePolicy & {readonly character: ColorCharacter | ColorCharacterSample});

export type ColorRole = ColorAdaptiveRole | ColorFixedRole;

export interface ColorAdaptiveRole {
  readonly [colorHandle]: "adaptive-role";
  readonly id: string;
  readonly anchor: readonly [number, number, number];
  /** Новое локальное применение. Повторный handle сохраняет один общий paint. */
  on(surface: ColorSurface, policy?: ColorUsePolicy): ColorUse<ColorAdaptiveRole>;
  /** One physical paint on every supplied surface. Tone and character refer to the first use. */
  on<const S extends readonly ColorSurface[]>(surfaces: S, policy?: ColorUsePolicy): {readonly [K in keyof S]: ColorUse<ColorAdaptiveRole>};
}

export interface ColorFixedRole extends Omit<ColorAdaptiveRole, typeof colorHandle | "on"> {
  readonly [colorHandle]: "fixed-role";
  on(surface: ColorSurface, policy?: ColorFixedUsePolicy): ColorFixedUse;
  /** One physical paint on every supplied surface. Tone and character refer to the first use. */
  on<const S extends readonly ColorSurface[]>(surfaces: S, policy?: ColorFixedUsePolicy): {readonly [K in keyof S]: ColorFixedUse};
}

export interface ColorUse<Role extends ColorRole = ColorRole> {
  readonly [colorHandle]: "use";
  readonly role: Role;
  readonly against: ColorSurface;
}

export type ColorFixedUse = ColorUse<ColorFixedRole>;

export interface ResolvedColor {
  readonly rgb: readonly [number, number, number];
  readonly opacity: number;
  readonly css: string;
}

type NamedFieldWitness = Readonly<ColorFieldWitness & { input: string }>;
type FieldDiagnostic = { readonly materialWitness?: Readonly<{ coordinate: string; byte: number }> } & ((Readonly<{
  fieldWitness?: NamedFieldWitness;
  fieldWitnesses?: never;
  sharedRegion?: never;
  pixelWitness?: never;
}> | Readonly<{
  fieldWitness?: never;
  pixelWitness?: never;
  /** Input colors at one shared coordinate in the failing case. */
  fieldWitnesses: readonly NamedFieldWitness[];
  /** Точная общая позиция у полей с разными остановками. */
  sharedRegion?: ColorGradientRegion;
}> | Readonly<{
  fieldWitness?: never;
  fieldWitnesses?: never;
  sharedRegion?: never;
  /** Первый пиксель с этим совместным набором входов, в зарегистрированных координатах. */
  pixelWitness: Readonly<{x: number; y: number}>;
}>) & {readonly pixelWitnesses?: never} | Readonly<{
  fieldWitness?: never;
  fieldWitnesses?: never;
  pixelWitness?: never;
  sharedRegion?: never;
  pixelWitnesses: readonly Readonly<{use: ColorUse; x: number; y: number}>[];
}>);

/** One physical byte coordinate shared by the listed opacity inputs. Endpoints are exact at bytes 0 and 255. */
export interface ColorMaterialField {
  readonly kind: "unorm8";
  readonly coordinate: string;
  readonly opacities: Readonly<Record<string, "direct" | "complement" | {readonly from: number; readonly to: number}>>;
}

export interface ColorCompileOptions {
  readonly materialField?: ColorMaterialField;
}

/** Без encoding поле разворачивается в V3. Загрузчику нужна поддержка остальных возможностей исходного графа. */
export type ColorEncodeOptions = (ColorCompileOptions & {readonly encoding?: undefined} |
  {readonly encoding: "compact"; readonly materialField: ColorMaterialField}) & {
  /** Encode replacement role pigments while keeping the original reference for relational bounds. */
  readonly anchors?: Readonly<Record<string, AuthoredColor>>;
};

export type ColorMaterialFieldAssessment = ColorMaterialField & Readonly<{ stateCount: 256 }>;

export type ColorDiagnostic =
  | Readonly<{
      kind: "relation";
      requirement: "tonal-hierarchy";
      evidence: "candidate-witness";
      stronger: AuthoredUse;
      weaker: AuthoredUse;
      caseIndex: number;
      /** CRstrong / CRweak на общем фоне; сравнение выполняется по этим значениям. */
      requiredRatio: number;
      actualRatio: number;
      /** Натуральный логарифм соответствующего отношения, только для диагностики. */
      requiredGap: number;
      actualGap: number;
      strongerPolarity: "darker" | "equal" | "lighter";
      weakerPolarity: "darker" | "equal" | "lighter";
    } & FieldDiagnostic>
  | Readonly<{
      kind: "relation";
      requirement: "visible-pair-separation";
      evidence: "candidate-witness";
      left: AuthoredUse;
      right: AuthoredUse;
      range: readonly [number, number];
      caseIndex: number;
    } & FieldDiagnostic>
  | Readonly<{
      kind: "relation";
      requirement: "visible-contrast-order";
      evidence: "candidate-witness";
      stronger: AuthoredUse;
      weaker: AuthoredUse;
      ties: "forbid" | "allow";
      caseIndex: number;
    } & FieldDiagnostic>
  | Readonly<{
      kind: "relation";
      requirement: "visible-lightness-order";
      evidence: "candidate-witness";
      darker: AuthoredUse;
      lighter: AuthoredUse;
      ties: "forbid" | "allow";
      caseIndex: number;
    } & FieldDiagnostic>
  | Readonly<{
      kind: "requirement";
      role: string;
      use: ColorUse;
      outputs: readonly string[];
      requirement: "contrast" | "lpc" | "identity" | "max-change" | "output-domain" | "separation" | "cleanliness";
      /** Проверенный нарушивший кандидат; это не минимальное конфликтное множество. */
      evidence: "candidate-witness";
      caseIndex?: number;
      actual?: readonly [number, number, number];
      distanceSquared?: number;
      maximumDistance?: number;
    } & FieldDiagnostic>
  | Readonly<{ kind: "ambiguous-preference" }>
  | Readonly<{ kind: "search-limit"; visited: bigint; budget: bigint; stoppedAfter?: "initial-proposals" }>
  | Readonly<{ kind: "unknown-input"; input: string }>
  | Readonly<{ kind: "stale-context"; revision: bigint }>;

export type UnresolvedColorFrame = ObservedMaterialInputs & {readonly materialField?: ColorMaterialFieldAssessment} & (
  | Readonly<{ state: "conflict"; scope?: never; revision: bigint; diagnostics: readonly ColorDiagnostic[] }>
  | Readonly<{ state: "conflict"; revision: bigint; diagnostics: readonly ColorDiagnostic[] } & ObservedPixelScope>
  | Readonly<{ state: "conflict"; revision: bigint; diagnostics: readonly ColorDiagnostic[];
      context: ResolvedFieldContext } & ColorFieldModelScope<"violated">>
  | Readonly<{ state: "unresolved"; reason: "search-limit" | "ambiguous-preference"; revision: bigint;
      diagnostics: readonly ColorDiagnostic[] } & (
        { scope?: never } | ObservedPixelScope | ({ context: ResolvedFieldContext } & ColorFieldModelScope<"incomplete">)
      )>
  | Readonly<{ state: "unknown"; revision: bigint; diagnostics: readonly ColorDiagnostic[]; context?: ResolvedColorContext }>
  | Readonly<{ state: "stale"; revision: bigint; diagnostics: readonly ColorDiagnostic[]; context?: ResolvedColorContext }>);

/** Пригодный результат на всей области модели; точность браузерного отображения неизвестна. */
export type ModeledColorFrame<Name extends string = string> = Readonly<{
  state: "modeled";
  revision: bigint;
  optimality: "exact" | "unfinished";
  cleanliness: ColorCleanlinessAssessment;
  reference: readonly ColorReferenceSelection[];
  selection: readonly ColorSelectionComponent[];
  context: ResolvedFieldContext;
  /** Целые входы для явного preview: affine поле сериализовано с `in srgb` от 0% до 100%. */
  contextCss: Readonly<Record<string, string>>;
  values: Readonly<Record<Name, ResolvedColor>>;
} & ColorFieldModelScope<"complete"> & ObservedMaterialInputs>;

type ReadyColorFrame<Name extends string> = ObservedMaterialInputs & Readonly<{
  state: "ready";
  readonly materialField?: ColorMaterialFieldAssessment;
  revision: bigint;
  optimality: "exact" | "unfinished";
  cleanliness: ColorCleanlinessAssessment;
  /** Исходный вид и результат адаптации; пусто без reference и для fixed uses. */
  reference: readonly ColorReferenceSelection[];
  selection: readonly ColorSelectionComponent[];
  values: Readonly<Record<Name, ResolvedColor>>;
}>;

type SolidColorFrame<Name extends string> = ReadyColorFrame<Name> & Readonly<{
  scope?: never;
  context: Readonly<Record<string, readonly [number, number, number]>>;
}>;
/** Условия выполнены на всех переданных пикселях области. */
export type ObservedPixelColorFrame<Name extends string = string> = ReadyColorFrame<Name> & ObservedPixelScope;

export type ColorResolution<Name extends string = string> =
  | SolidColorFrame<Name>
  | ObservedPixelColorFrame<Name>
  | ModeledColorFrame<Name>
  | UnresolvedColorFrame;

type DisplayableColorState = "ready" | "modeled";
type InstalledColorFrame<Name extends string, State extends DisplayableColorState> =
  Extract<ColorResolution<Name>, { state: State }>;

export type ColorViewUpdate<Name extends string = string, State extends DisplayableColorState = "ready"> =
  | Readonly<{ state: "committed"; frame: InstalledColorFrame<Name, State> }>
  | Readonly<{ state: "rejected"; proposed: UnresolvedColorFrame | ModeledColorFrame<Name> }>;

/** Каждая выбираемая компонента и каждое условие могут читать несколько полей на одной координате с общими позициями остановок. */
export type ColorContext = Readonly<Record<string, number | AuthoredColor | ColorAffineSrgb8Field | ColorLinearSrgb8Field | ColorPixelSurface | ColorPixelCoverage | null | undefined>>;
type GradientColorContext = Readonly<Record<string, number | AuthoredColor | ColorAffineSrgb8Field | ColorLinearSrgb8Field | null | undefined>>;

/** Выбирает объём поиска. Для любого кадра действуют все объявленные условия. */
export interface ColorResolveOptions {
  /** Новые опоры достижимых ролей. После принятия кадра они действуют для следующих обновлений той же сессии. */
  readonly anchors?: Readonly<Record<string, AuthoredColor>>;
  readonly priority?: "quality" | "first-frame";
}

export interface ColorAttachOptions {
  /** Доверенный nonce приложения для принадлежащего view stylesheet при CSP. */
  readonly nonce?: string;
}

export type ColorViewReplacement<Name extends string = string, State extends DisplayableColorState = "ready"> =
  | Readonly<{
      state: "committed";
      frame: InstalledColorFrame<Name, State>;
      view: ColorView<Name, State>;
    }>
  | Readonly<{ state: "rejected"; proposed: UnresolvedColorFrame | ModeledColorFrame<Name> }>;

export interface ColorView<Name extends string = string, State extends DisplayableColorState = "ready"> {
  readonly current: InstalledColorFrame<Name, State> | null;
  /** При отклонённом replace имена proposed.values принадлежат новой программе. */
  readonly lastUpdate: ColorViewUpdate<Name, State> | Extract<ColorViewReplacement<string>, { state: "rejected" }> | null;
  /** Предлагает полный контекст. Способ подключения определяет, может ли view отобразить modeled. */
  set(surfaces: ColorContext, options?: ColorResolveOptions): ColorViewUpdate<Name, State>;
  /** Уточняет текущий принятый ранний кадр. Возвращает null, если уточнять нечего. */
  refine(): ColorViewUpdate<Name, State> | null;
  /** Новая authored revision; успешный полный frame заменяет прежние variables в том же sink. */
  replace<NextName extends string>(
    program: ColorProgram<NextName>,
    surfaces: ColorContext,
    options?: Pick<ColorResolveOptions, "priority">,
  ): ColorViewReplacement<NextName, State>;
  dispose(): void;
}

/** Result for one complete, opaque sRGB8 reference bitmap in the same renderer context. */
export type ColorRasterResult<Name extends string = string> =
  | Readonly<{ state: "ready"; scope: "renderer-bitmap"; image: ImageData;
      fieldRelation: "not-dirtier" | "incomparable" | "unavailable";
      frame: Extract<ColorResolution<Name>, { state: "ready" | "modeled" }> } & (
        | { relation: "preserved" | "restored"; basis: "exact-bitmap-identity" }
        | { relation: "unavailable"; reason: "incomparable-bitmap" | "no-reference-paints"
            | "different-bitmap" | "search-limit" | "proposal-limit" | "no-ready-proposal" }
      )>
  | Readonly<{ state: "unavailable"; fieldRelation: "unavailable";
      proposed: Exclude<ColorResolution<Name>, { state: "ready" | "modeled" }> }>;

export interface ColorRasterReference<Name extends string = string> {
  /** Declare the same viewing conditions as capture to assess the field returned in this update. */
  resolve(surfaces: ColorContext, options?: { readonly sameViewingContext?: boolean }): ColorRasterResult<Name>;
  dispose(): void;
}

export interface ColorMaterialRasterSample {
  readonly byte: number;
  readonly opacities: Readonly<Record<string, number>>;
  /** Физический пигмент и локальная непрозрачность достижимого применения на этом байте. */
  paint(use: ColorUse): ResolvedColor;
  paintAt(use: ColorUse, x: number, y: number): ResolvedColor;
}

type MaterialRendererFrame<Name extends string> =
  Pick<Extract<ColorResolution<Name>, {state: "ready" | "modeled"}>, "context" | "values" | "opacities">;

export type ColorMaterialRendering<Name extends string = string> = MaterialRendererFrame<Name> & {
  /** Сохраняет краски выбранного решения после следующих обновлений и dispose(). */
  sample(byte: number): ColorMaterialRasterSample;
};

export type ColorMaterialRasterRenderer<Name extends string = string> = (
  frame: MaterialRendererFrame<Name>,
  phase: ColorMaterialRasterSample,
) => ImageData;

type MaterialRasterResult<Name extends string, Result> = Result extends {state: "ready"}
  ? Omit<Result, "scope" | "image"> & {readonly scope: "renderer-material-coordinate"; readonly rendering: ColorMaterialRendering<Name>} : Result;

export type ColorMaterialRasterResult<Name extends string = string> = MaterialRasterResult<Name, ColorRasterResult<Name>>
  | Readonly<{state: "ready"; scope: "renderer-material-coordinate"; relation: "unavailable";
      reason: "reference-unavailable"; fieldRelation: "unavailable"; rendering: ColorMaterialRendering<Name>;
      frame: Extract<ColorResolution<Name>, {state: "ready" | "modeled"}>;
      referenceFrame: Exclude<ColorResolution<Name>, {state: "ready" | "modeled"}>}>;

/** Готовый порядок нанесения красок на общей координате от подложки к наблюдателю. */
export interface ColorSourceOverPass {
  readonly backdrop: Readonly<{input: string; value: readonly [number, number, number] | ResolvedColorAffineSrgb8Field | ResolvedColorLinearSrgb8Field}> | null;
  readonly coats: readonly Readonly<{rgb: readonly [number, number, number]; opacity: number}>[];
}

export type ColorCompositionMatch<Name extends string = string> =
  | Readonly<{state: "unavailable"; proposed: UnresolvedColorFrame; fieldRelation: "unavailable";
      reason?: "different-composition" | "search-limit" | "proposal-limit"}>
  | Readonly<{state: "ready"; scope: "declared-source-over"; fieldRelation: "unavailable";
      frame: Extract<ColorResolution<Name>, {state: "ready" | "modeled"}>;
      composition: Readonly<Record<Name, ColorSourceOverPass>>} & (
        | {relation: "preserved" | "restored"; basis: "identical-composition-inputs"}
        | {relation: "unavailable"; reason: "different-composition" | "search-limit" | "proposal-limit"}
        | {relation: "unavailable"; reason: "reference-unavailable"; referenceFrame: UnresolvedColorFrame}
      )>;

/** Physical paints of one candidate under the same registered rendering operation. */
export type MaterialValues<Name extends string> = [Name] extends [never] ? {} : {readonly materials: Readonly<Record<Name, number>>};
export type ColorFieldRenderInput<Name extends string = string, Token extends string = never, Strength extends string = never> = MaterialRendererFrame<Name> & MaterialValues<Strength> &
  Readonly<{paint(use: ColorUse | Token): ResolvedColor; paintAt(use: ColorUse | Token, x: number, y: number): ResolvedColor;
    pixelOpacities?: Readonly<Record<string, ColorPixelCoverage>>}>;

export type ColorFieldPresentation = "scene" | "isolated-swatch";
export type ColorCleanlinessChoice<Name extends string = string, Token extends string = never, Strength extends string = never> =
  | Readonly<{state:"ready"; model:string | null;
      fieldRelation:"not-dirtier" | "incomparable" | "unavailable";
      decision:"restored" | "improved" | "toward-reference" | "at-reference" | "ordinary-preferred" | "identical" | "incomparable" | "outside-model" |
        "no-alternative" | "ambiguous-material" | "ambiguous-composition" | "search-limit" | "proposal-limit" | "reference-unavailable";
      frame:Extract<ColorResolution<Name>, {state:"ready" | "modeled"}> & MaterialValues<Strength>; image:ImageData;
      rendering:ColorFieldRenderInput<Name, Token, Strength>;
      ordinaryRgb:readonly [number,number,number] | null; selectedRgb:readonly [number,number,number] | null}>
  | Readonly<{state:"unavailable"; decision:"unavailable"; fieldRelation:"unavailable"; model:string | null; frame:UnresolvedColorFrame;
      image:null; rendering:null; ordinaryRgb:null; selectedRgb:null}>;

export type ColorFieldPreference =
  | {readonly presentation?: ColorFieldPresentation; readonly reference?: never; readonly sameViewingContext?: never}
  /** Compare co-registered complete renders; not a prediction of human cleanliness. */
  | {readonly presentation?: "scene"; readonly reference: "authored"; readonly sameViewingContext?: boolean};
export type ColorFieldObservation<Name extends string = string, Token extends string = never, Strength extends string = never> = ColorFieldPreference & {
  readonly draw: (input: ColorFieldRenderInput<Name, Token, Strength>) => ImageData;
};

export interface ColorProgram<Name extends string = string> {
  /** Preview a feasible material against a supported swatch observation or the author's registered field. */
  cleaner(current: ColorContext, observation: ColorFieldObservation<Name>): ColorCleanlinessChoice<Name>;
  /** Подбирает краски для повторения объявленных source-over нанесений во всех позициях исходного поля. */
  matchComposition(reference: GradientColorContext, current: GradientColorContext): ColorCompositionMatch<Name>;
  /** Capture the authored reference using the application's complete opaque bitmap renderer.
   * Reuse only in the same viewing context. Each returned frame has passed its own V3 graph.
   */
  captureRaster(draw: (frame: Extract<ColorResolution<Name>, { state: "ready" | "modeled" }>) => ImageData): ColorRasterReference<Name>;
  /** Сравнивает сразу оба полных поля при каждом общем байте объявленного материала. */
  compareMaterialRaster(surfaces: ColorContext, renderers: {
    readonly draw: ColorMaterialRasterRenderer<Name>;
    readonly reference?: ColorMaterialRasterRenderer<Name>;
    readonly sameViewingContext?: boolean;
  }): ColorMaterialRasterResult<Name>;
  readonly inputs: readonly string[];
  readonly outputs: readonly Name[];
  readonly materialField?: ColorMaterialFieldAssessment;
  /** Явные данные контекста; поле возвращает modeled, недоступный результат не выдаёт старые outputs за свежие. */
  resolve(surfaces: GradientColorContext, options?: ColorResolveOptions): Exclude<ColorResolution<Name>, ObservedPixelColorFrame<Name>>;
  resolve(surfaces: ColorContext, options?: ColorResolveOptions): ColorResolution<Name>;
  /** Владеет CSS custom properties; modeled остаётся lastUpdate.proposed, автоматически не применяется. */
  attach(element: HTMLElement, surfaces?: ColorContext, options?: ColorAttachOptions): ColorView<Name>;
  /** Показывает также пригодное в модели поле; точность его растеризации остаётся неизвестной. */
  preview(element: HTMLElement, surfaces?: ColorContext, options?: ColorAttachOptions): ColorView<Name, DisplayableColorState>;
  dispose(): void;
}

type EncodedColorOutput<Name extends string> = Readonly<{ name: Name; slot: number }>;

/** A portable program and the names needed to read paints and place their applications. */
export interface EncodedColorSystem<Name extends string = string> {
  /** Owned by this invocation. Mutating these bytes cannot change other programs. */
  readonly bytes: Uint8Array;
  readonly materialField?: ColorMaterialFieldAssessment;
  /** Portable witness map from a Core hard-constraint id to its physical byte state. */
  readonly materialConstraintBytes?: readonly (readonly [constraintId: number, byte: number])[];
  readonly inputs: readonly Readonly<{ name: string; port: number }>[];
  /** Editable palette names and every target driven by each pigment. An unused input has no targets. */
  readonly anchors: Readonly<Record<string, readonly number[]>>;
  readonly opacities?: readonly Readonly<{ name: string; port: number }>[];
  /** Material-field programs span a separate byte coordinate and omit pixel placements. */
  readonly outputs: readonly (EncodedColorOutput<Name> & { readonly occurrence?: number })[];
}

export interface EncodedPointColorSystem<Name extends string = string> extends EncodedColorSystem<Name> {
  readonly outputs: readonly (EncodedColorOutput<Name> & { readonly occurrence: number })[];
}

export interface ColorSystem {
  surface(id: string): ColorInputSurface;
  /** Именованный вход непрозрачности и его значение в исходной композиции. */
  opacity(id: string, reference: number): ColorOpacityInput;
  /** Общая доля материала, подбираемая Core вместе с RGB. Байтовый путь включает обе границы. */
  opacity(domain: ColorOpacityDomain): ColorSelectedOpacity;
  role(id: string, anchor: AuthoredColor, options?: ColorRoleOptions): ColorAdaptiveRole;
  fixed(id: string, source: AuthoredColor): ColorFixedRole;
  /** Та же выбранная RGB-краска на другой подложке. Явная opacity заменяет исходную. */
  reapply<Role extends ColorRole>(application: ColorUse<Role>, surface: ColorSurface, policy?: ColorMaterialPolicy): ColorUse<Role>;
  reapply<Role extends ColorRole, const S extends readonly ColorSurface[]>(application: ColorUse<Role>, surfaces: S, policy?: ColorMaterialPolicy): {readonly [K in keyof S]: ColorUse<Role>};
  /** Обе границы расстояния Oklab между конечными цветами включены. Каждое применение имеет свою подложку. */
  separate(left: ColorUse, right: ColorUse, range: readonly [number, number]): void;
  /** От тёмного видимого применения к светлому. По умолчанию соседние ступени должны иметь разную светлоту. */
  orderByLightness(members: readonly ColorUse[], options?: Readonly<{ ties?: "forbid" | "allow" }>): void;
  /** По убыванию WCAG-контраста каждого нанесения на его собственной подложке; по умолчанию строго. */
  orderByContrast(members: readonly ColorUse[], options?: Readonly<{ ties?: "forbid" | "allow" }>): void;
  /** Сохраняет исходные отношения силы контраста сильнее → слабее на общей поверхности. Требует reference. */
  preserveTonalHierarchy(members: readonly ColorUse[]): void;
  /** Encode once at build time for distribution to compatible Core runtimes. */
  encode<const Outputs extends Readonly<Record<string, ColorUse>>>(
    outputs: Outputs, options?: Readonly<{ materialField?: undefined; encoding?: undefined }>,
  ): EncodedPointColorSystem<Extract<keyof Outputs, string>>;
  encode<const Outputs extends Readonly<Record<string, ColorUse>>>(
    outputs: Outputs, options?: ColorEncodeOptions,
  ): EncodedColorSystem<Extract<keyof Outputs, string>>;
  /** Экспортирует reachable graph. Core совместно выбирает Point-применения без приоритета имён и порядка создания.
   * Связанные reference-применения, включая вложенные адаптивные подложки, подбираются совместно.
   * Режим каждой группы доступен в frame.selection.
   */
  compile<const Outputs extends Readonly<Record<string, ColorUse>>>(
    outputs: Outputs, options?: ColorCompileOptions,
  ): Promise<ColorProgram<Extract<keyof Outputs, string>>>;
}

/** Исходная композиция позволяет сохранить заданное автором различие двух применений. */
export type ReferencedColorSystem = ColorSystem & {
  separate(left: ColorUse, right: ColorUse): void;
};

export function colors(options: ColorSystemOptions & Required<Pick<ColorSystemOptions, "reference">>): ReferencedColorSystem;
/** Краткая декларация Program; вычисления, constraints и selection выполняет Core. */
export function colors(options?: ColorSystemOptions): ColorSystem;
