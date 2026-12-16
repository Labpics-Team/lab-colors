import { colorFamily, createColors } from "@labpics/colors";

export const surfaces = {
  light: { "lc-canvas": "#f5f4f0", "lc-panel": "#fffcf7" },
  dark: { "lc-canvas": "#171924", "lc-panel": "#232638" },
  tinted: { "lc-panel": "#433454" },
};

export const defaultBrand = "#3a5bc7";
export const materials = { sheer: 0.19, dense: 0.36 };

export function createReleaseColors() {
  return createColors({
    surfaces: surfaces.light,
    palette: { brand: { color: defaultBrand, input: true }, neutral: "#636874" },
    materials: { tint: materials.sheer },
    tokens: {
      "lc-solid": { color: "brand", on: "lc-panel", as: "ui" },
      "lc-hover": {
        color: "brand", on: "lc-panel", as: "ui",
        character: { sample: "#2b48b3" },
      },
      "lc-on-solid": {
        color: "brand", on: "lc-solid", as: "text",
        character: { sample: "#f9faff" },
      },
      "lc-on-hover": { paint: "lc-on-solid", on: "lc-hover", as: "text" },
      "lc-link": { color: "brand", on: "lc-panel", as: "text" },
      "lc-link-on-canvas": { color: "brand", on: "lc-canvas", as: "text" },
      "lc-panel-ink": { color: "neutral", on: "lc-panel", as: "text" },
      "lc-focus": "lc-solid",
      "lc-separator": {
        color: "brand", on: "lc-panel", as: "decorative", opacity: 0.28,
        separation: [0.04, 0.16],
      },
    },
    distinct: [["lc-solid", "lc-hover"]],
    families: [colorFamily({ warning: "#d07718", passed: "#167f66" }, {
      "lc-soft-*": {
        on: "lc-panel", as: "surface", opacity: "tint", separation: [0.04, 0.14],
      },
      "lc-soft-ink-*": { on: "lc-soft-*", as: "text", character: { strength: 0.65 } },
    }, { distinct: ["lc-soft-*"] })],
  });
}
