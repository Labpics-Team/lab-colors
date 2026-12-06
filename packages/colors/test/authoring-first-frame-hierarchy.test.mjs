import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import test from "node:test";
import init, {colors} from "../index.js";

await init({module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url))});

function luminance(rgb) {
  return rgb.reduce((sum, byte, i) => {
    const v = byte / 255;
    return sum + [0.2126, 0.7152, 0.0722][i] * (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  }, 0);
}

test("text follows a changed hierarchy panel through its primary and repeated uses", async () => {
  const c = colors({reference: {page: "#ffffff"}});
  const page = c.surface("page");
  const tone = {curve: [[0, 0.25], [1, 0.25]]};
  const strong = c.role("strong panel", "#080808").on(page, {tone});
  const weak = c.role("weak panel", "#505050").on(page, {tone});
  c.preserveTonalHierarchy([strong, weak]);
  const title = c.role("title", "#161616").on(strong, {contrast: "wcag22-text"});
  const tint = c.role("brand", "#0043ce").on(page, {opacity: 0.02});
  const veil = c.fixed("veil", "#808080").on(weak, {opacity: 0.03});
  const link = c.reapply(tint, veil, {opacity: 1, contrast: "wcag22-text"});
  const program = await c.compile({strong, weak, title, tint, veil, link});
  try {
    const frame = program.resolve({page: "#000000"}, {priority: "first-frame"});
    assert.equal(frame.state, "ready");
    const v = frame.values;
    const ratio = (x, y) => (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
    const original = ratio(luminance(strong.role.anchor), luminance(weak.role.anchor));
    assert.ok((luminance(v.strong.rgb) + 0.05) / (luminance(v.weak.rgb) + 0.05) >= original);
    assert.ok(luminance(v.weak.rgb) > 0);
    assert.ok(ratio(luminance(v.title.rgb), luminance(v.strong.rgb)) >= 4.5);
    const underneath = v.weak.rgb.map((b, i) => Math.round(b + v.veil.opacity * (v.veil.rgb[i] - b)));
    assert.ok(ratio(luminance(v.link.rgb), luminance(underneath)) >= 4.5);
    assert.equal(v.tint.opacity, 0.02);
    assert.equal(v.link.opacity, 1);
    assert.deepEqual(v.link.rgb, v.tint.rgb);
    assert.ok(v.link.rgb[2] > v.link.rgb[1] && v.link.rgb[1] > v.link.rgb[0]);
  } finally { program.dispose(); }
});

test("a dark first frame preserves all contrast multipliers on the painted panel", async () => {
  const reference = {page: [255, 255, 255]}, current = {page: [21, 49, 66]};
  for (const opacity of [0.34, 1]) {
    const c = colors({reference}), page = c.surface("page");
    const tone = {curve: [[0, 0.078], [0.65, 0.728], ["#f4f4f4", "#ffffff"], ["#ffffff", "#f4f4f4"]]};
    const panel = c.role("panel", "#f4f4f4").on(page, {tone, opacity});
    const wash = c.role("ink", "#161616").on(panel, {opacity: 0.02});
    const title = c.reapply(wash, panel, {opacity: 1, contrast: "wcag22-text"});
    const label = c.role("label", "#393939").on(panel, {contrast: "wcag22-text"});
    const caption = c.role("caption", "#525252").on(panel, {contrast: "wcag22-text"});
    c.preserveTonalHierarchy([title, label, caption]);
    const program = await c.compile({panel, wash, title, label, caption});
    try {
      const strengths = (values, backdrop) => {
        const background = luminance(values.panel.rgb.map((s, i) => Math.round(backdrop[i] + opacity * (s - backdrop[i]))));
        return ["title", "label", "caption"].map(key => {
          const ink = luminance(values[key].rgb);
          return (Math.max(ink, background) + 0.05) / (Math.min(ink, background) + 0.05);
        });
      };
      const original = program.resolve(reference);
      assert.equal(original.state, "ready");
      const frame = program.resolve(current, {priority: "first-frame"});
      assert.equal(frame.state, "ready");
      assert.equal(frame.values.panel.opacity, opacity);
      assert.ok(frame.values.panel.rgb[0] < 150);
      assert.deepEqual(frame.values.wash.rgb, frame.values.title.rgb);
      assert.equal(frame.values.wash.opacity, 0.02);
      const actual = strengths(frame.values, current.page);
      assert.ok(actual.every(contrast => contrast >= 4.5));
      assert.ok(frame.values.title.rgb[0] > frame.values.caption.rgb[0]);
      // All authored inks are darker than their common panel, so the
      // backdrop cancels from every ratio of adjacent contrast strengths.
      const anchors = [title, label, caption].map(use => luminance(use.role.anchor) + 0.05);
      for (let i = 1; i < actual.length; i++) {
        assert.ok(actual[i - 1] / actual[i] + 1e-12 >= anchors[i] / anchors[i - 1]);
      }
    } finally { program.dispose(); }
  }
});

test("a gradient first frame moves the translucent panel far enough to fit its required ink hierarchy", async () => {
  const gray = n => [n, n, n];
  const band = (from, to) => ({page: {kind: "affine-srgb8", from: gray(from), to: gray(to)}});
  const c = colors({reference: {page: gray(255)}});
  const opacity = 0.34;
  const tone = {curve: [[0, 0.078], [0.65, 0.728], ["#f4f4f4", "#ffffff"], ["#ffffff", "#f4f4f4"]]};
  const panel = c.role("panel", "#f4f4f4").on(c.surface("page"), {tone, opacity});
  const anchors = [22, 57, 82];
  const keys = ["title", "label", "caption"];
  // A fixed transparent application has no influence on the picture. Its
  // presence cannot prevent selection of the material below the three inks.
  const veil = c.fixed("overlay", gray(128)).on(panel, {opacity: 0});
  const inks = keys.map((key, i) => c.role(key, gray(anchors[i])).on(veil, {contrast: "wcag22-text"}));
  c.preserveTonalHierarchy(inks);
  const program = await c.compile({panel, ...Object.fromEntries(keys.map((key, i) => [key, inks[i]]))});
  try {
    const frame = program.resolve(band(60, 65), {priority: "first-frame"});
    assert.equal(frame.state, "modeled");
    assert.equal(frame.values.panel.opacity, opacity);
    for (let byte = 60; byte <= 65; byte++) {
      const composite = v => Math.round(byte + opacity * (v - byte));
      const panelRgb = frame.values.panel.rgb.map(composite);
      // Source gray 48 with inks 255, 206, 169 is a verified witness on the
      // whole band. The curve asks for a lighter panel. Retain its tone within
      // one visible code of that witness even when a black panel also fits.
      assert.ok(panelRgb.every(v => v >= composite(48) - 1));
      const backdrop = luminance(panelRgb);
      const strengths = keys.map(key => (luminance(frame.values[key].rgb) + 0.05) / (backdrop + 0.05));
      assert.ok(strengths.every(strength => strength >= 4.5));
      for (let i = 1; i < strengths.length; i++) {
        const ratio = (luminance(gray(anchors[i])) + 0.05) / (luminance(gray(anchors[i - 1])) + 0.05);
        assert.ok(strengths[i - 1] / strengths[i] >= ratio - 1e-12);
      }
    }
    // At byte 115 every panel channel lies in [76, 163]. Even white or
    // black text reaches at most 8.59:1; the title requires over 10.42:1.
    const impossible = program.resolve(band(100, 135), {priority: "first-frame"});
    assert.ok(["unresolved", "conflict"].includes(impossible.state));
    assert.equal("values" in impossible, false);
    assert.equal(program.resolve(band(100, 135)).state, "conflict");
  } finally { program.dispose(); }
});
