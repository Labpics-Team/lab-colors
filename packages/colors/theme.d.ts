import type {
  AuthoredColor, ColorAttachOptions, ColorIdentity, ColorOpacityDomain, ColorUsePolicy, ColorSeparation,
  ColorCleanlinessChoice, ColorFieldObservation, ColorFieldPreference, ColorFieldRenderInput, ColorResolution, ColorTonePolicy, EncodedPointColorSystem, MaterialValues, ResolvedColor,
  UnresolvedColorFrame, ModeledColorFrame, ColorAffineSrgb8Field, ColorLinearSrgb8Field, ColorPixelSurface, ColorPixelArea, ColorPixelCoverage,
} from "./authoring.js";

import type { LcsPoint } from "./index.js";

type Pigment = AuthoredColor | LcsPoint;
type NamedInput<Policy, Surface extends string> = Policy extends unknown ? Omit<Policy, "from"> & {readonly from?: Surface} : never;
type Tone<Surface extends string> = NamedInput<ColorTonePolicy, Surface>;
export type PaletteColor = Pigment | Readonly<{
  color: Pigment;
  fixed?: false;
  /** Explicitly allows replacing the source anchor at runtime. */
  input?: boolean;
  identity?: ColorIdentity;
  /** Предел сдвига в видимых шагах [0, 100], один шаг = 0.02 Oklab.
   * С поверхностями-именами ограничивает краску относительно опоры; с исходной сценой — видимый результат. */
  shift?: number;
  domain?: "srgb" | "neutral" | Readonly<{palette: readonly AuthoredColor[]; path?: never}>
    | Readonly<{path: readonly AuthoredColor[]; palette?: never}>;
}> | Readonly<{color: Pigment; fixed: true; input?: boolean}>;

export type ColorUsage = "surface" | "text" | "ui" | "graphic" | "decorative";

type CommonToken<Surface extends string, Material extends string> = Readonly<{
  /** One paint across all grounds. Each nested token follows every occurrence. */
  on: Surface | readonly [Surface, ...Surface[]];
  /** Visible contrast range with every ground, |LPC| 0..108. */
  lpc?: ColorUsePolicy["lpc"];
  /** A repeated application may constrain the composite on its own ground. */
  clean?: ColorUsePolicy["clean"];
  /** Text and interactive/graphical uses acquire their respective WCAG requirements. */
  as?: ColorUsage;
  /** Крупный текст: снижает требование WCAG к контрасту. Допустимо с `as: "text"`. */
  large?: boolean;
  /** Усиленный контраст WCAG для текста. Допустимо с `as: "text"`. */
  strict?: boolean;
  opacity?: number | Material | ColorOpacityDomain | readonly (number | Material | ColorOpacityDomain)[];
  separation?: ColorSeparation;
}>;

export type ThemeToken<Palette extends string, Surface extends string, Token extends string, Material extends string> =
  | Token
  | (CommonToken<Surface | Token, Material> & Readonly<{
      color: Palette; paint?: never; as: ColorUsage; character?: ColorUsePolicy["character"]; match?: ColorUsePolicy["match"]; shift?: number;
      /** Preferred palette color, if all grounds can accommodate it. */
      prefer?: Palette;
      tone?: "reference" | Tone<Surface>;
    }>)
  | (CommonToken<Surface | Token, Material> & Readonly<{paint: Token; color?: never; tone?: never; character?: never; match?: never; shift?: never; clean?: "require"}>);

// Keep reference names inferred from the map keys, not from typos inside tokens.
// This conditional tuple works on the supported TypeScript 5.2 consumer floor.
type Key<T extends string> = [T][T extends string ? 0 : never];

/** One reusable token recipe. Patterns have one * for the member name. */
export type ColorFamilyVariant = string
  | (CommonToken<string, string> & Readonly<{
      color?: string; paint?: never; as: ColorUsage; character?: ColorUsePolicy["character"]; match?: ColorUsePolicy["match"]; shift?: number;
      prefer?: string;
      tone?: "reference" | Tone<string>;
    }>)
  | (CommonToken<string, string> & Readonly<{paint: string; color?: never; tone?: never; character?: never; match?: never; shift?: never; clean?: "require"}>);

type FamilyName<Pattern extends string, Member extends string> =
  Pattern extends `${infer Prefix}*${infer Suffix}` ? `${Prefix}${Member}${Suffix}` : never;

type PaletteMap = Readonly<Record<string, PaletteColor>>;
type InputFlag<Color> = Color extends { readonly color: Pigment } ? Color[Extract<"input", keyof Color>] : never;
type PaletteInputs<P extends PaletteMap> = { [K in keyof P]: true extends InputFlag<P[K]> ? K : never }[keyof P] & string;
type MaterialMap = Readonly<Record<string, number | ColorOpacityDomain>>;
type ObservedMaterials<M extends MaterialMap> = { [K in keyof M]: M[K] extends number ? K : never }[keyof M] & string;
type SelectedMaterials<M extends MaterialMap> = { [K in keyof M]: Extract<M[K], ColorOpacityDomain> extends never ? never : K }[keyof M] & string;

type ContrastOrder<Token extends string> = readonly Token[] | Readonly<{
  members: readonly Token[];
  ties?: "forbid" | "allow";
}>;

export interface ColorFamily<Palette extends PaletteMap = PaletteMap, Token extends string = string> {
  readonly palette: Palette;
  readonly tokens: Readonly<Record<Token, ThemeToken<string, string, string, string>>>;
  readonly distinct: readonly (readonly Token[])[];
  /** Within-member relations are expanded using the same Core requirements. */
  readonly hierarchy?: readonly (readonly Token[])[];
  readonly lightness?: readonly (readonly Token[])[];
  readonly contrastOrder?: readonly ContrastOrder<Token>[];
}

export function colorFamily<const Members extends Readonly<Record<string, PaletteColor>>,
  const Variants extends Readonly<Record<string, ColorFamilyVariant>>>(
  members: Members,
  variants: Variants,
  options?: Readonly<{
    distinct?: readonly (keyof Variants & string)[];
    hierarchy?: readonly (readonly (keyof Variants & string)[])[];
    lightness?: readonly (readonly (keyof Variants & string)[])[];
    contrastOrder?: readonly ContrastOrder<keyof Variants & string>[];
  }>
): ColorFamily<Members, FamilyName<keyof Variants & string, keyof Members & string>>;

type FamilyPalette<F extends readonly ColorFamily[]> = F[number] extends infer Item
  ? Item extends ColorFamily ? keyof Item["palette"] & string : never : never;
type FamilyInputs<F extends readonly ColorFamily[]> = F[number] extends infer Item
  ? Item extends ColorFamily ? PaletteInputs<Item["palette"]> : never : never;
type FamilyToken<F extends readonly ColorFamily[]> = F[number] extends infer Item
  ? Item extends ColorFamily ? keyof Item["tokens"] & string : never : never;

export interface ColorThemeDefinition<Surface extends string, Palette extends PaletteMap, Token extends string, Materials extends MaterialMap,
  Families extends readonly ColorFamily[] = readonly [], Output extends string = Token | FamilyToken<Families>> {
  /** Named inputs take their actual surfaces at first use. A map also declares an authored reference scene. */
  readonly surfaces: readonly Surface[] | Readonly<Record<Surface, AuthoredColor>>;
  readonly palette?: Palette;
  readonly materials?: Materials;
  readonly tokens?: Readonly<Record<Token, ThemeToken<Key<keyof Palette & string> | FamilyPalette<Families>, Key<Surface>, Key<Token> | FamilyToken<Families>, Key<keyof Materials & string>>>>;
  readonly families?: Families;
  /** Paint names expose colors; selected material names expose unitless opacity. Defaults to all paint tokens. */
  readonly outputs?: readonly (Output & (Key<Token> | FamilyToken<Families> | SelectedMaterials<Materials>))[];
  /** Preserve reference distances or specify the visible distance of every pair in CSS Color 4 steps. */
  readonly distinct?: readonly (readonly (Key<Token> | FamilyToken<Families>)[] | Readonly<{
    members: readonly (Key<Token> | FamilyToken<Families>)[];
    jnd: readonly [number, number];
  }>)[];
  /** Preserve reference contrast hierarchy, stronger to weaker, on a common surface. */
  readonly hierarchy?: readonly (readonly (Key<Token> | FamilyToken<Families>)[])[];
  /** Visible lightness order, darker to lighter. */
  readonly lightness?: readonly (readonly (Key<Token> | FamilyToken<Families>)[])[];
  /** Strongest WCAG contrast first, each use against its own visible backdrop. Ties are forbidden by default. */
  readonly contrastOrder?: readonly ContrastOrder<Key<Token> | FamilyToken<Families>>[];
}

type ThemeSurface = AuthoredColor | ColorAffineSrgb8Field | ColorLinearSrgb8Field;
export interface ColorThemeChanges<Surface extends string, Palette extends string, Material extends string, Value = ThemeSurface> {
  readonly surfaces?: Readonly<Partial<Record<Surface, Value>>>;
  readonly palette?: [Palette] extends [never] ? never : Readonly<Partial<Record<Palette, Pigment>>>;
  readonly materials?: [Material] extends [never] ? never : Readonly<Partial<Record<Material, number | ColorPixelCoverage>>>;
}

type DisplayableState = "ready" | "modeled";
type FieldChoice = Pick<Extract<ColorCleanlinessChoice, {state:"ready"}>, "model" | "decision" | "fieldRelation" | "ordinaryRgb" | "selectedRgb">;
type ThemeAttachOptions<Token extends string, Placement extends string, Strength extends string> = ColorAttachOptions & {
  readonly signal?: AbortSignal;
  readonly cleaner?: ColorFieldPreference & {
    readonly draw: (input: ColorFieldRenderInput<Token, Placement, Strength>, signal: AbortSignal) => ImageData | Promise<ImageData>;
  };
};
type ObservedChanges<Surface extends string, Palette extends string, Material extends string, Token extends string> =
  ColorThemeChanges<Surface, Palette, Material, ThemeSurface | ColorPixelSurface> & {
    readonly placements?: Readonly<Partial<Record<Token, ColorPixelArea>>>;
  };
export type ColorThemeReady<Surface extends string, Token extends string, State extends DisplayableState = "ready", Strength extends string = never> = Readonly<{
  ok: true;
  css: Readonly<Partial<Record<`--${Surface}`, string>> & Record<`--${Token | Strength}`, string>>;
  values: Readonly<Record<Token, ResolvedColor>>;
  frame: Extract<ColorResolution<Token>, {state: State}> & MaterialValues<Strength>;
  /** Present when the field renderer has finished comparing the accepted alternatives. */
  observation?: FieldChoice;
}> & MaterialValues<Strength>;
export type ColorThemeRejected<Token extends string = string> = Readonly<{ok: false; frame: UnresolvedColorFrame | ModeledColorFrame<Token>}>;
export type ColorThemeResult<Surface extends string, Token extends string, State extends DisplayableState = "ready", Strength extends string = never> =
  ColorThemeReady<Surface, Token, State, Strength> | ColorThemeRejected<Token>;

export interface ColorThemeScope<Surface extends string, Palette extends string, Token extends string, Material extends string, State extends DisplayableState = "ready", Placement extends string = Token, Strength extends string = never> {
  /** The accepted frame. Failed updates do not replace it; a disposed scope throws. */
  readonly current: ColorThemeReady<Surface, Token, State, Strength>;
  /** Completion of the accepted frame's automatic quality pass. */
  readonly settled: Promise<ColorThemeReady<Surface, Token, State, Strength>>;
  /** Resolves with the first admissible frame or a diagnosed refusal. Superseded requests reject with AbortError.
   * After a field decision, repeated input values retain the selected paint. Call update() without a patch
   * to observe a change in external drawing. For an authored field, update({}, {sameViewingContext})
   * compares it again under the reported conditions. Later edits inherit the last completed comparison's setting. */
  update(changes?: ObservedChanges<Surface, Palette, Material, Placement>,
    options?: {readonly sameViewingContext?: boolean}): Promise<ColorThemeResult<Surface, Token, State, Strength>>;
  dispose(): void;
}
// Core knows which declared surfaces reach the requested outputs.
type ActualSurfaces<Surface extends string> = {
  [Name in Surface]: Readonly<Record<Name, ThemeSurface | ColorPixelSurface>>
}[Surface];
type InitialContext<Surface extends string, Changes, NeedsSurfaces extends boolean> =
  NeedsSurfaces extends true ? Changes & { readonly surfaces: ActualSurfaces<Surface> } : Changes;
type InitialArgs<Surface extends string, Changes, NeedsSurfaces extends boolean> =
  NeedsSurfaces extends true ? [changes: InitialContext<Surface, Changes, true>] : [changes?: Changes];

export interface ColorTheme<Surface extends string, Palette extends string, Token extends string, Material extends string, Placement extends string = Token, Strength extends string = never, NeedsSurfaces extends boolean = false> {
  /** Every calculation starts from the original definition. No hidden palette edits. */
  resolve(...args: InitialArgs<Surface, ObservedChanges<Surface, Palette, Material, Placement>, NeedsSurfaces>): ColorThemeResult<Surface, Token, "ready", Strength>;
  /** Preview feasible materials in this palette and context. Never changes an attached scope. */
  cleaner(changes: InitialContext<Surface, ObservedChanges<Surface, Palette, Material, Placement>, NeedsSurfaces>, observation: ColorFieldObservation<Token, Placement, Strength>): ColorCleanlinessChoice<Token, Placement, Strength>;
  /** Abort the pending attachment with signal. The returned scope has its own dispose(). */
  attach(element: HTMLElement, ...args: [...InitialArgs<Surface, ObservedChanges<Surface, Palette, Material, Placement>, NeedsSurfaces>, options?: ThemeAttachOptions<Token, Placement, Strength>]):
    Promise<ColorThemeScope<Surface, Palette, Token, Material, "ready", Placement, Strength>>;
  /** Also displays a complete nominal gradient model. The frame retains its rendering coverage. */
  preview(element: HTMLElement, ...args: [...InitialArgs<Surface, ObservedChanges<Surface, Palette, Material, Placement>, NeedsSurfaces>, options?: ThemeAttachOptions<Token, Placement, Strength>]):
    Promise<ColorThemeScope<Surface, Palette, Token, Material, DisplayableState, Placement, Strength>>;
  encode(): EncodedPointColorSystem<Token> & {
    /** Reachable paint applications for pixel masks. Aliases share the same occurrence. */
    readonly placements: Readonly<Partial<Record<Placement, number>>>;
  } & ([Strength] extends [never] ? {} : {
    /** Read the opacity of each slot from the same ready portable snapshot as the paints. */
    readonly materialOutputs: readonly Readonly<{name: Strength; slot: number}>[];
  });
  /** Releases all attached scopes and the compiled program. */
  dispose(): void;
}
export function createColors<const Surface extends string, const Palette extends PaletteMap = Record<never, never>,
  const Token extends string = never, const Materials extends MaterialMap = Record<never, never>,
  const Families extends readonly ColorFamily[] = readonly [], const Output extends string = Token | FamilyToken<Families>,
  const Surfaces extends readonly Surface[] | Readonly<Record<Surface, AuthoredColor>> = Readonly<Record<Surface, AuthoredColor>>>(
  definition: ColorThemeDefinition<Surface, Palette, Token, Materials, Families, Output> & { readonly surfaces: Surfaces }
): Promise<ColorTheme<Surface, PaletteInputs<Palette> | FamilyInputs<Families>, Extract<Output, Token | FamilyToken<Families>>,
  ObservedMaterials<Materials>, Token | FamilyToken<Families>, Extract<Output, SelectedMaterials<Materials>>, Surfaces extends readonly string[] ? true : false>>;
