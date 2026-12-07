import type {
  AuthoredColor, ColorAttachOptions, ColorIdentity, ColorOpacityDomain,
  ColorResolution, ColorTonePolicy, EncodedColorSystem, ResolvedColor,
  UnresolvedColorFrame, ModeledColorFrame,
} from "./authoring.js";

export type PaletteColor = AuthoredColor | Readonly<{
  color: AuthoredColor;
  fixed?: false;
  identity?: ColorIdentity;
  maxChange?: number;
  domain?: "srgb" | "neutral";
}> | Readonly<{color: AuthoredColor; fixed: true}>;

export type ColorUsage = "text" | "large-text" | "ui" | "graphic" | "decorative";

type CommonToken<Surface extends string, Material extends string> = Readonly<{
  on: Surface;
  /** Text and interactive/graphical uses acquire their respective WCAG requirements. */
  as?: ColorUsage;
  opacity?: number | Material | ColorOpacityDomain;
  separation?: readonly [number, number];
}>;

export type ThemeToken<Palette extends string, Surface extends string, Token extends string, Material extends string> =
  | Token
  | (CommonToken<Surface | Token, Material> & Readonly<{
      color: Palette; paint?: never;
      tone?: "reference" | (Omit<ColorTonePolicy,"from"> & {readonly from?: Surface});
    }>)
  | (CommonToken<Surface | Token, Material> & Readonly<{paint: Token; color?: never; tone?: never}>);

// Keep reference names inferred from the map keys, not from typos inside tokens.
// This conditional tuple works on the supported TypeScript 5.2 consumer floor.
type Key<T extends string> = [T][T extends string ? 0 : never];

export interface ColorThemeDefinition<Surface extends string, Palette extends string, Token extends string, Material extends string> {
  readonly surfaces: Readonly<Record<Surface, AuthoredColor>>;
  readonly palette: Readonly<Record<Palette, PaletteColor>>;
  readonly materials?: Readonly<Record<Material, number | ColorOpacityDomain>>;
  readonly tokens: Readonly<Record<Token, ThemeToken<Key<Palette>, Key<Surface>, Key<Token>, Key<Material>>>>;
  /** Retain the reference visible separation of every distinct pair in each group. */
  readonly distinct?: readonly (readonly Key<Token>[])[];
  /** Preserve reference contrast hierarchy, stronger to weaker, on a common surface. */
  readonly hierarchy?: readonly (readonly Key<Token>[])[];
  /** Visible lightness order, darker to lighter. */
  readonly lightness?: readonly (readonly Key<Token>[])[];
}

export interface ColorThemeChanges<Surface extends string, Palette extends string, Material extends string> {
  readonly surfaces?: Readonly<Partial<Record<Surface, AuthoredColor>>>;
  readonly palette?: Readonly<Partial<Record<Palette, AuthoredColor>>>;
  readonly materials?: Readonly<Partial<Record<Material, number>>>;
}

export type ColorThemeReady<Surface extends string, Token extends string> = Readonly<{
  ok: true;
  css: Readonly<Partial<Record<`--${Surface}`, string>> & Record<`--${Token}`, string>>;
  values: Readonly<Record<Token, ResolvedColor>>;
  frame: Extract<ColorResolution<Token>, {state: "ready"}>;
}>;
export type ColorThemeRejected = Readonly<{ok: false; frame: UnresolvedColorFrame | ModeledColorFrame}>;
export type ColorThemeResult<Surface extends string, Token extends string> = ColorThemeReady<Surface, Token> | ColorThemeRejected;

export interface ColorThemeScope<Surface extends string, Palette extends string, Token extends string, Material extends string> {
  /** The accepted frame. Failed updates do not replace it; a disposed scope throws. */
  readonly current: ColorThemeReady<Surface, Token>;
  update(changes?: ColorThemeChanges<Surface, Palette, Material>): ColorThemeResult<Surface, Token>;
  dispose(): void;
}
export interface ColorTheme<Surface extends string, Palette extends string, Token extends string, Material extends string> {
  /** Every calculation starts from the original definition. No hidden palette edits. */
  resolve(changes?: ColorThemeChanges<Surface, Palette, Material>): ColorThemeResult<Surface, Token>;
  /** Installs one complete frame or throws color_unavailable with the rejected frame as cause. */
  attach(element: HTMLElement, changes?: ColorThemeChanges<Surface, Palette, Material>, options?: ColorAttachOptions):
    ColorThemeScope<Surface, Palette, Token, Material>;
  encode(): EncodedColorSystem<Token>;
  /** Releases all attached scopes and the compiled program. */
  dispose(): void;
}
export function createColors<const Surface extends string, const Palette extends string,
  const Token extends string, const Material extends string = never>(
  definition: ColorThemeDefinition<Surface, Palette, Token, Material>
): Promise<ColorTheme<Surface, Palette, Token, Material>>;
