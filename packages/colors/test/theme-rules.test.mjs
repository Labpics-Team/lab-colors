import assert from "node:assert/strict";
import test from "node:test";
import { colorFamily, compileProgramWire, createColors, lcsFromSrgb } from "@labpics/colors";
import { oklab, oklabDistance } from "./helpers/oklab.mjs";

const gray = value => [value, value, value];
const composite = (paint, ground) => paint.rgb.map((v, i) => Math.round(ground[i] + paint.opacity * (v - ground[i])));
function contrast(a, b) {
  const y = rgb => rgb.reduce((sum, value, i) => {
    const x = value / 255;
    return sum + [0.2126, 0.7152, 0.0722][i] * (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
  }, 0.05);
  return Math.max(y(a), y(b)) / Math.min(y(a), y(b));
}

test("a translucent title stays light through the last admissible tint and returns on the reverse transition", async () => {
  const ui = await createColors({
    surfaces: ["page"], palette: { ink: "#e1e1e1" },
    tokens: { title: { color: "ink", as: "decorative", on: "page", opacity: 0.875, lpc: [30, 50] } },
  });
  try {
    for (const green of [181, 182, 183, 182, 181]) {
      const page = [204, green, 222];
      const frame = ui.resolve({ surfaces: { page } });
      assert.ok(frame.ok);
      const { rgb } = frame.values.title;
      // At 182 only pure white still reaches the lower LPC bound on the light side.
      if (green === 183) assert.ok(rgb.every(channel => channel < 183), `${page}: ${rgb}`);
      else assert.deepEqual(rgb, gray(green === 182 ? 255 : 254), `${page}: ${rgb}`);
    }
  } finally { ui.dispose(); }
});

test("a brand button keeps its hue on middle grays instead of turning black or flashing light", async () => {
  // Reachable fills found by checking every sRGB8 color without the engine.
  const reachable = [[100, [0, 0, 99]], [114, [0, 0, 152]], [116, [0, 0, 158]], [117, [0, 0, 161]],
    [118, [0, 0, 164]], [130, [0, 0, 165]], [160, [0, 65, 207]]];
  const brand = [0, 103, 244];
  const drift = rgb => {
    const [, a, b] = oklab(rgb), [, brandA, brandB] = oklab(brand);
    return Math.hypot(a - brandA, b - brandB);
  };
  const ui = await createColors({
    surfaces: { canvas: "#ffffff" }, palette: { accent: brand, ink: "#242424" },
    tokens: {
      fill: { color: "accent", on: "canvas", as: "ui" },
      label: { color: "ink", on: "fill", as: "text" },
    },
  });
  const wire = ui.encode(), runtime = compileProgramWire(wire.bytes, 1);
  try {
    for (const [value, witness] of reachable) {
      const canvas = gray(value);
      const first = runtime.updateObserved(BigInt(value), Uint32Array.of(1), Uint8Array.from(canvas), 1, undefined, "first-frame");
      try {
        assert.equal(first.state, "ready");
        const slots = new Map(Array.from({ length: first.outputCount() }, (_, i) =>
          [first.outputSlot(i), Array.from(first.outputRgb(i))]));
        const early = Object.fromEntries(wire.outputs.map(({ name, slot }) => [name, slots.get(slot)]));
        const { ok, values } = ui.resolve({ surfaces: { canvas } });
        assert.ok(ok, `canvas ${value}`);
        for (const [fill, label] of [[early.fill, early.label], [values.fill.rgb, values.label.rgb]]) {
          assert.ok(contrast(fill, canvas) >= 3 && contrast(label, fill) >= 4.5, `canvas ${value}`);
          assert.ok(drift(fill) <= drift(witness) + 0.01, `canvas ${value}: ${fill} drifts further than ${witness}`);
        }
        for (const name of ["fill", "label"]) {
          assert.ok(oklabDistance(early[name], values[name].rgb) < .04, `canvas ${value}: ${name} flashes`);
        }
      } finally { first.free(); }
    }
  } finally { runtime.free(); ui.dispose(); }
});

test("one label must read on the resting and pressed fill even when only the label is exported", async () => {
  const ui = await createColors({
    surfaces: ["page"],
    palette: { shade: { color: "#000000", fixed: true }, ink: "#767676" },
    families: [colorFamily({ brand: { color: "#ffffff", input: true, fixed: true } }, {
      "label-*": { color: "ink", on: ["fill-*", "pressed-*"], as: "text" },
      "pressed-*": { color: "shade", on: "fill-*", as: "surface", opacity: 0.2 },
      "fill-*": { on: "page", as: "surface" },
    })],
    outputs: ["label-brand"],
  });
  try {
    for (const byte of [255, 240, 220, 40, 20]) {
      const { ok, values } = ui.resolve({ surfaces: { page: "#ffffff" }, palette: { brand: gray(byte) } });
      assert.ok(ok);
      const label = values["label-brand"].rgb;
      assert.deepEqual(Object.keys(values), ["label-brand"]);
      for (const ground of [byte, Math.round(byte * 0.8)]) assert.ok(contrast(label, gray(ground)) >= 4.5);
    }
    const wire = ui.encode();
    const runtime = compileProgramWire(wire.bytes, 1);
    const snapshot = runtime.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(255, 255, 255), 1);
    try {
      assert.equal(snapshot.state, "ready");
      assert.ok(contrast(Array.from(snapshot.outputRgb(0)), gray(204)) >= 4.5);
    } finally { snapshot.free(); runtime.free(); }
  } finally { ui.dispose(); }
});

test("the same layer rule alternates light paper and lifts successive dark levels; one ink follows both", async () => {
  const layer = on => ({ color: "paper", on, as: "surface", tone: { curve: [
    [0, 0.05], [0.5, 0.55], ["#f7f7f7", 1], [1, "#f7f7f7"],
  ] } });
  const ui = await createColors({
    surfaces: ["page"], palette: { paper: "#ffffff", ink: "#333333" },
    tokens: { sheet: layer("page"), card: layer("sheet"), inset: layer("card"),
      caption: { color: "ink", on: ["sheet", "card", "inset"], as: "text" } },
  });
  try {
    for (const byte of [255, 16, 53, 255]) {
      const frame = ui.resolve({ surfaces: { page: gray(byte) } });
      assert.ok(frame.ok);
      const { sheet, card, inset, caption } = frame.values;
      const levels = [sheet.rgb, card.rgb, inset.rgb];
      if (byte === 255) assert.deepEqual(levels, [gray(247), gray(255), gray(247)]);
      else assert.ok(byte < sheet.rgb[0] && sheet.rgb[0] < card.rgb[0] && card.rgb[0] < inset.rgb[0]);
      for (const color of levels) assert.ok(contrast(color, caption.rgb) >= 4.5);
    }
  } finally { ui.dispose(); }
});

test("a system lists its levels once: light alternates, dark climbs, and nesting outlives the list", async () => {
  const swatches = ["#ffffff", "#f7f8fa", "#101012", "#1c1c1e", "#242426"];
  const layers = [["#ffffff", "#f7f8fa", "#ffffff"], ["#101012", "#1c1c1e", "#242426"]];
  const system = domain => createColors({
    surfaces: ["page"], palette: { paper: { color: "#f7f8fa", ...domain }, ink: "#333333" },
    tokens: Object.fromEntries(["page", "one", "two", "three"].slice(1).flatMap((name, i, names) => [
      [name, { color: "paper", on: names[i - 1] ?? "page", as: "surface", tone: { layers } }],
      ["text-" + name, { color: "ink", on: name, as: "text" }],
    ])),
  });
  const approved = await system({ domain: { palette: swatches } }), open = await system({});
  try {
    const levels = (ui, page) => {
      const { ok, values } = ui.resolve({ surfaces: { page } });
      assert.ok(ok);
      for (const name of ["one", "two", "three"]) assert.ok(contrast(values[name].rgb, values["text-" + name].rgb) >= 4.5);
      return ["one", "two", "three"].map(name => values[name].rgb);
    };
    assert.deepEqual(levels(approved, "#ffffff"), [[247, 248, 250], [255, 255, 255], [247, 248, 250]]);
    assert.deepEqual(levels(approved, "#101012").slice(0, 2), [[28, 28, 30], [36, 36, 38]]);
    // Outside the approved swatches the same rule continues with its last step,
    // and an unlisted page still gets a visible, ordered hierarchy.
    for (const page of ["#101012", "#000000", "#283548"]) {
      const lightness = [page, ...levels(open, page)].map(rgb =>
        oklabDistance(typeof rgb === "string" ? [1, 3, 5].map(i => parseInt(rgb.slice(i, i + 2), 16)) : rgb, [0, 0, 0]));
      for (let i = 1; i < lightness.length; i++) assert.ok(lightness[i] > lightness[i - 1] + 0.015, `${page}: ${lightness}`);
    }
  } finally { approved.dispose(); open.dispose(); }
  const declare = tone => createColors({ surfaces: ["page"], palette: { paper: "#ffffff" },
    tokens: { card: { color: "paper", on: "page", as: "surface", tone } } });
  await assert.rejects(declare({ layers: [["#ffffff", "#eeeeee"], ["#ffffff", "#dddddd"]] }), /two different layers/);
  await assert.rejects(declare({ layers, curve: [[0, 0], [1, 1]] }), /layers or a curve/);
});

test("what lies on a tinted card does not pull the card off its listed level", async () => {
  const layers = [["#ffffff", "#f7f8fa"], ["#101012", "#1c1c1e"]];
  const lightness = rgb => oklabDistance(rgb, [0, 0, 0]);
  for (const content of [
    { title: { color: "ink", on: "card", as: "text" } },
    { hint: { color: "ink", on: "card", as: "text", lpc: [60, 75] } },
    { line: { color: "ink", on: "card", as: "decorative", separation: { jnd: [3, 6] } } },
  ]) {
    const ui = await createColors({ surfaces: { page: "#ffffff" }, palette: { paper: "#f7f8fa", ink: "#101012" },
      tokens: { card: { color: "paper", on: "page", as: "surface", tone: { layers } }, ...content } });
    try {
      const { ok, values } = ui.resolve({ surfaces: { page: "#101012" } });
      assert.ok(ok);
      assert.ok(Math.abs(lightness(values.card.rgb) - lightness([28, 28, 30])) < 0.004,
        `${Object.keys(content)}: ${values.card.rgb}`);
    } finally { ui.dispose(); }
  }
});

test("a local clean zone moves only the requested accent; an impossible edit rejects the whole frame", async () => {
  const ui = await createColors({ surfaces: ["canvas"], palette: {
    brand: { color: [0, 199, 64], input: true, maxChange: 0.01 },
  }, tokens: {
    mark: { color: "brand", on: "canvas", as: "decorative", clean: "require" },
    original: { color: "brand", on: "canvas", as: "decorative" },
  } });
  try {
    const surfaces = { canvas: "#ffffff" };
    const result = ui.resolve({ surfaces });
    assert.ok(result.ok);
    assert.deepEqual(result.values.original.rgb, [0, 199, 64]);
    assert.notDeepEqual(result.values.mark.rgb, result.values.original.rgb);
    assert.ok(oklabDistance(result.values.mark.rgb, result.values.original.rgb) <= 0.01);
    assert.equal(result.frame.cleanliness.accepted, 1);
    assert.equal(ui.resolve({ surfaces, palette: { brand: "#283548" } }).ok, false);
    assert.deepEqual(ui.resolve({ surfaces }).css, result.css);
  } finally { ui.dispose(); }
});

test("a clean preference belongs to one application even on a computed card", async () => {
  const brand = [0, 190, 88], clean = [0, 240, 64];
  for (const opacity of [1, 0.95]) {
    const mark = { color: "brand", on: "card", as: "decorative", opacity };
    const ui = await createColors({ surfaces: { page: "#ffffff" }, palette: {
      paper: { color: "#ffffff", domain: { palette: ["#ffffff", "#fefefe"] } },
      brand: { color: brand, domain: { palette: [brand, clean] } },
    }, tokens: {
      card: { color: "paper", on: "page", as: "surface" },
      original: mark, accent: { ...mark, clean: { within: 0.18 } },
    } });
    try {
      const { values } = ui.resolve();
      assert.deepEqual(values.original.rgb, brand);
      assert.deepEqual(values.accent.rgb, clean);
    } finally { ui.dispose(); }
  }
});

test("a preference improves feasible colors without vetoing a cold neutral or a required contrast", async () => {
  const ui = await createColors({ surfaces: ["canvas"], palette: {
    ink: { color: [0, 199, 64], input: true },
  }, tokens: {
    mark: { color: "ink", on: "canvas", as: "decorative", clean: { within: 0.01 } },
    caption: { color: "ink", on: "canvas", as: "text", clean: { within: 0.01 } },
  } });
  try {
    for (const ink of [gray(128), [128, 128, 129], [16, 16, 18], [0, 199, 64], [0, 199, 63]]) {
      const result = ui.resolve({ surfaces: { canvas: "#ffffff" }, palette: { ink } });
      assert.ok(result.ok);
      assert.ok(contrast(result.values.caption.rgb, gray(255)) >= 4.5);
      const color = result.values.mark.rgb;
      if (ink[2] === 64) {
        assert.notDeepEqual(color, ink);
        assert.ok(oklabDistance(color, ink) <= 0.01);
      } else assert.deepEqual(color, ink);
    }
  } finally { ui.dispose(); }
});

test("a button keeps its brand while the label and a link from the same color adapt", async () => {
  const ui = await createColors({ surfaces: ["page"],
    palette: { brand: { color: "#007aff", input: true }, paper: "#ffffff" },
    tokens: {
      button: { color: "brand", on: "page", as: "surface", maxChange: 0 },
      label: { color: "paper", on: "button", as: "text" },
      link: { color: "brand", on: "page", as: "text" },
    } });
  try {
    for (const page of [[255, 255, 255], [16, 16, 18]]) for (const brand of [[0, 122, 255], [48, 209, 88], [255, 208, 0], [88, 86, 214]]) {
      const { ok, values } = ui.resolve({ surfaces: { page }, palette: { brand } });
      assert.ok(ok);
      assert.deepEqual(values.button.rgb, brand);
      assert.ok(contrast(values.label.rgb, brand) >= 4.5);
      assert.ok(contrast(values.link.rgb, page) >= 4.5);
    }
  } finally { ui.dispose(); }
});

test("a movable panel gives way to accents that must stay themselves", async () => {
  const marks = { blue: "#0090ff", red: "#e5484d", orange: "#f76b15", green: "#30a46c" };
  const ui = await createColors({ surfaces: ["page"], palette: { panel: { color: "#ffffff", input: true }, ...marks },
    tokens: {
      panel: { color: "panel", on: "page", as: "surface" },
      ...Object.fromEntries(Object.keys(marks).map(name => [name, { color: name, on: "panel", as: "graphic", maxChange: 0 }])),
    } });
  try {
    for (const gray of ["#7c7c7c", "#5a5a5a", "#a0a0a0"]) {
      const { ok, values } = ui.resolve({ surfaces: { page: gray }, palette: { panel: gray } });
      assert.ok(ok);
      for (const [name, hex] of Object.entries(marks)) {
        assert.deepEqual(values[name].rgb, [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)));
        assert.ok(contrast(values[name].rgb, values.panel.rgb) >= 3, `${name} on ${values.panel.rgb}`);
      }
    }
  } finally { ui.dispose(); }
});

test("the local limit always bounds pigment unless the author asks to match the visible result", async () => {
  for (const maxChange of [0, 0.000001, 0.02]) {
    const ui = await createColors({ surfaces: { page: "#ffffff" }, palette: { ink: "#007aff" }, tokens: {
      veil: { color: "ink", on: "page", as: "surface", opacity: 0.5, maxChange },
    } });
    try {
      const { ok, values } = ui.resolve({ surfaces: { page: "#000000" } });
      assert.ok(ok, `maxChange ${maxChange}`);
      assert.ok(oklabDistance(values.veil.rgb, [0, 122, 255]) <= maxChange);
    } finally { ui.dispose(); }
  }
});

test("two uses of one ink can differ by a declared number of steps on either theme", async () => {
  const on = "page", ink = { color: "ink", on, as: "text" };
  const ui = await createColors({ surfaces: [on], palette: { ink: "#111111" },
    tokens: { title: ink, hint: ink }, contrastOrder: [["title", "hint"]],
    distinct: [{ members: ["title", "hint"], jnd: [4, 30] }],
  });
  try {
    for (const page of [gray(255), gray(16)]) {
      const { ok, values } = ui.resolve({ surfaces: { page } });
      assert.ok(ok, String(page));
      const a = values.title.rgb, b = values.hint.rgb;
      assert.ok(contrast(a, page) > contrast(b, page) && contrast(b, page) >= 4.5);
      const distance = oklabDistance(a, b);
      assert.ok(distance >= 0.08 && distance <= 0.6);
    }
  } finally { ui.dispose(); }
});

test("ordered text stays reachable whether opaque ink is preferred or a fallback", async () => {
  const title = { color: "ink", on: "page", as: "text", maxChange: 0.341 };
  const page = gray(135);
  for (const [preferred, alternative] of [[1, 0.1], [0.1, 1]]) {
    const hint = { ...title, opacity: { preferred, alternatives: [alternative] } };
    const ui = await createColors({ surfaces: ["page"], palette: { ink: "#007aff" },
      tokens: { title, hint }, contrastOrder: [["title", "hint"]],
    });
    try {
      const { frame, values } = ui.resolve({ surfaces: { page } });
      assert.equal(frame.state, "ready", `preferred opacity ${preferred}`);
      for (const paint of [values.title, values.hint]) {
        assert.equal(paint.opacity, 1);
        assert.ok(oklabDistance(paint.rgb, [0, 122, 255]) <= title.maxChange);
      }
      const weaker = contrast(values.hint.rgb, page);
      assert.ok(contrast(values.title.rgb, page) > weaker && weaker >= 4.5);
    } finally { ui.dispose(); }
  }
});

test("a kept paint stays the same through any opacity and backdrop", async () => {
  const ui = await createColors({ surfaces: { page: "#ffffff" }, palette: { brand: { color: "#007aff", input: true } }, tokens: {
    veil: { color: "brand", on: "page", as: "surface", opacity: 0.5, maxChange: 0 },
    note: { color: "brand", on: "veil", as: "text" },
  } });
  try {
    for (const page of [[255, 255, 255], [16, 16, 18], [40, 53, 72]]) {
      const { ok, values } = ui.resolve({ surfaces: { page } });
      assert.ok(ok, String(page));
      assert.deepEqual(values.veil.rgb, [0, 122, 255]);
      assert.ok(contrast(values.note.rgb, composite(values.veil, page)) >= 4.5);
    }
  } finally { ui.dispose(); }
});

test("a theme is the declaration at the moment of the call", async () => {
  const declaration = { surfaces: { page: "#ffffff" }, palette: { ink: "#101012" },
    tokens: { mark: { color: "ink", on: "page", as: "decorative" } } };
  const pending = createColors(declaration);
  declaration.palette.ink = "#ff0000";
  declaration.tokens.mark.on = "nowhere";
  const ui = await pending;
  try { assert.deepEqual(ui.resolve().values.mark.rgb, [16, 16, 18]); }
  finally { ui.dispose(); }
  await assert.rejects(createColors({ ...declaration, palette: { ink: () => "#101012" } }), { code: "color_invalid_definition" });
});

test("colored grounds are ordered by the lightness Core reads", async () => {
  // Blue has the smaller luma and the greater Oklab lightness of the two.
  const declare = layers => createColors({ surfaces: ["page"], palette: { paper: "#888888" },
    tokens: { card: { color: "paper", on: "page", as: "surface", tone: { layers } } } });
  const ui = await declare([["#0000ff", "#5555ff"], ["#3c3c3c", "#4a4a4a"]]);
  try { assert.ok(ui.resolve({ surfaces: { page: "#3c3c3c" } }).ok); }
  finally { ui.dispose(); }
});

test("one LPC range keeps a caption quieter than its title on every ground", async () => {
  // SAPC 0.0.98G-4g over display luminance, written out independently of Core.
  const lpc = (ink, ground) => {
    const y = rgb => {
      const [r, g, b] = rgb.map(v => v / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
      const sum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
      return sum < 0.022 ? sum + (0.022 - sum) ** 1.414 : sum;
    };
    const [a, b] = [y(ink), y(ground)];
    const s = b > a ? (b ** 0.56 - a ** 0.57) * 1.14 : (a ** 0.62 - b ** 0.65) * 1.14;
    return s < 0.1 ? 0 : (s - 0.027) * 100;
  };
  const ui = await createColors({ surfaces: ["page"], palette: { ink: "#101012" }, tokens: {
    title: { color: "ink", on: "page", as: "text", lpc: [85, 108] },
    caption: { color: "ink", on: "page", as: "decorative", lpc: [55, 65] },
    line: { color: "ink", on: "page", as: "decorative", lpc: [10, 20] },
  } });
  try {
    for (const page of [[255, 255, 255], [247, 248, 250], [16, 16, 18], [36, 36, 38], [230, 221, 208]]) {
      const { ok, values } = ui.resolve({ surfaces: { page } });
      assert.ok(ok, String(page));
      for (const [name, low, high] of [["title", 85, 108], ["caption", 55, 65], ["line", 10, 20]]) {
        const value = lpc(values[name].rgb, page);
        assert.ok(value >= low - 1e-6 && value <= high + 1e-6, `${name} on ${page}: ${value}`);
      }
    }
    // A mid gray cannot give a title this strength in either direction.
    const refused = ui.resolve({ surfaces: { page: gray(119) } });
    assert.equal(refused.ok, false);
    assert.ok(refused.frame.diagnostics.some(d => d.requirement === "lpc" && d.outputs.includes("title")));
  } finally { ui.dispose(); }
  await assert.rejects(createColors({ surfaces: ["page"], palette: { ink: "#101012" },
    tokens: { title: { color: "ink", on: "page", as: "text", lpc: [90, 60] } } }), /title/);
});

test("JND steps constrain the composite, not the translucent paint", async () => {
  const ui = await createColors({ surfaces: ["canvas"], palette: { ink: "#aaaaaa" }, tokens: {
    edge: { color: "ink", on: "canvas", as: "decorative", opacity: 0.6, separation: { jnd: [1, 3] } },
  } });
  try {
    for (const byte of [255, 30, 112, 225]) {
      const canvas = gray(byte);
      const result = ui.resolve({ surfaces: { canvas } });
      assert.ok(result.ok);
      const distance = oklabDistance(canvas, composite(result.values.edge, canvas));
      assert.ok(distance >= 0.02 && distance <= 0.06, `${byte}: ${distance}`);
    }
  } finally { ui.dispose(); }
});

test("edited LCS points are first-class palette anchors on construction and rebrand", async () => {
  const point = await lcsFromSrgb("#007aff", "dim");
  const ui = await createColors({ surfaces: { canvas: "#ffffff" }, palette: { brand: { color: point, input: true, fixed: true } },
    tokens: { mark: { color: "brand", on: "canvas", as: "surface" } } });
  try {
    assert.deepEqual(ui.resolve().values.mark.rgb, [0, 122, 255]);
    const neutral = ui.resolve({ palette: { brand: { ...point, u: 0, v: 0 } } });
    assert.equal(new Set(neutral.values.mark.rgb).size, 1);
    assert.throws(() => ui.resolve({ palette: { brand: { ...point, u: NaN } } }), /brand/);
  } finally { ui.dispose(); }
});
