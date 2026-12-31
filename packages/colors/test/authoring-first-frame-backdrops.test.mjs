import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, compileProgramWire, evaluateWcag22 } from "../index.js";
import { oklab, oklabDistance } from "./helpers/oklab.mjs";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });
const firstFrame = { priority: "first-frame" };
const gray = (byte) => [byte, byte, byte];
const hex = (rgb) => "#" + Buffer.from(rgb).toString("hex");
const hard = { contrast: "wcag22-text" };
const readable = (ink, backdrop) =>
  assert.equal(evaluateWcag22(hex(ink), hex(backdrop), "sc-1.4.3-text-default").decision, "pass");
const layerStep = 0.078;

test("fixed lettering can keep its color on adaptive opaque fills in the first frame", async () => {
  const anchors = ["#ff3b30", "#ed6e00", "#ffd000", "#34c759", "#5ac8fa",
    "#00c7be", "#1f6ded", "#5856d6", "#af52de", "#ff2d55"];
  for (const options of [{}, {reference: {paper: "#ffffff"}}]) {
    const c = colors(options);
    const paper = c.surface("paper"), initials = c.fixed("initials", "#ffffff");
    const outputs = {};
    for (const [i, anchor] of anchors.entries()) {
      const fill = outputs["fill" + i] = c.role("family" + i, anchor).on(paper);
      outputs["text" + i] = initials.on(fill, hard);
    }
    const p = await c.compile(outputs);
    try {
      const f = p.resolve({paper: "#ffffff"}, firstFrame);
      assert.equal(f.state, "ready");
      for (const [i, anchor] of anchors.entries()) {
        const fill = f.values["fill" + i], text = f.values["text" + i];
        assert.equal(fill.opacity, 1);
        assert.deepEqual(text.rgb, gray(255));
        readable(text.rgb, fill.rgb);
        // An already legible opaque pigment should retain its authored identity.
        if (evaluateWcag22("#ffffff", anchor, "sc-1.4.3-text-default").decision === "pass") {
          assert.equal(hex(fill.rgb), anchor);
        } else {
          assert.ok(new Set(fill.rgb).size > 1);
        }
      }
    } finally { p.dispose(); }
  }
});

test("encoded first-frame updates keep fixed white type on a readable blue in its authored family", () => {
  const canvas = [16, 16, 18];
  for (const options of [{}, {reference: {canvas}}]) {
    const c = colors(options);
    const fill = c.role("fill", "#409cff").on(c.surface("canvas"));
    const label = c.fixed("white", "#ffffff").on(fill, hard);
    const encoded = c.encode({fill, label});
    const program = compileProgramWire(encoded.bytes, 1);
    try {
      const frame = program.updateObserved(1n, Uint32Array.of(1), Uint8Array.from(canvas), 1, undefined, "first-frame");
      try {
        assert.equal(frame.state, "ready");
        const background = [...frame.outputRgb(0)], lettering = [...frame.outputRgb(1)];
        assert.deepEqual(lettering, gray(255));
        assert.ok(background[2] > background[1] && background[1] > background[0]);
        readable(lettering, background);
      } finally { frame.free(); }
    } finally { program.free(); }
  }
});

test("a transparent coating preserves the first frame of the visible opaque pair", async () => {
  for (const options of [{}, {reference: {page: "#ffffff"}}]) {
    const c = colors(options), page = c.surface("page");
    const brand = c.role("brand", "#fcee21"), letters = c.fixed("letters", "#ffffff");
    const bare = brand.on(page), coated = brand.on(page);
    const clear = c.fixed("clear", "#000000").on(coated, {opacity: 0});
    const p = await c.compile({bare, coated, a: letters.on(bare, hard), b: letters.on(clear, hard)});
    try {
      const f = p.resolve({page: "#ffffff"}, firstFrame);
      assert.equal(f.state, "ready");
      assert.deepEqual(f.values.bare.rgb, f.values.coated.rgb);
      readable(f.values.b.rgb, f.values.coated.rgb);
    } finally { p.dispose(); }
  }
});

test("one adaptive fill must support both polarities of fixed lettering", async () => {
  const c = colors(), paper = c.surface("paper");
  const fill = c.role("ground", gray(240), {domain: "neutral"}).on(paper);
  const black = c.fixed("black", gray(0)).on(fill, hard);
  const white = c.fixed("white", gray(255)).on(fill, hard);
  const p = await c.compile({fill, black, white});
  try {
    const f = p.resolve({paper: "#ffffff"}, firstFrame);
    assert.equal(f.state, "ready");
    readable(gray(0), f.values.fill.rgb);
    readable(gray(255), f.values.fill.rgb);
  } finally { p.dispose(); }
});

test("opaque-pair contrast cannot certify a translucent foreground or backdrop", async () => {
  for (const [fillOpacity, textOpacity] of [[0.25, 1], [1, 0.25]]) {
    const c = colors(), page = c.surface("page");
    const fill = c.role("paper", gray(245)).on(page, {opacity: fillOpacity});
    const ink = c.fixed("ink", gray(255)).on(fill, {...hard, opacity: textOpacity});
    const p = await c.compile({fill, ink});
    try {
      assert.notEqual(p.resolve({page: "#ffffff"}, firstFrame).state, "ready");
    } finally { p.dispose(); }
  }
});
const curve = (step) => ({
  curve: [
    [0, step],
    [0.65, 0.65 + step],
    ["#f4f4f4", "#ffffff"],
    ["#ffffff", "#f4f4f4"],
  ],
});

test("a first-frame surface can move locally to support its dependent pigment", async () => {
  for (const [anchor, ground, step, levels, usage] of [
    ["#0f62fe", 71, layerStep, 3, "single"],
    ["#0f62fe", 71, layerStep, 3, "repeated"],
    ["#8050cb", 81, 0.11, 2, "repeated"],
    ["#0f62fe", 71, layerStep, 3, "separated"],
    ["#0f62fe", 71, layerStep, 3, "two changing surfaces"],
  ]) {
    const changingPair = usage === "two changing surfaces";
    const repeated = usage === "repeated" || changingPair;
    const reference = { paper: gray(255), neighbor: gray(255) };
    if (changingPair) reference.sidePaper = gray(255);
    const c = colors({ reference });
    const layer = c.role("paper paint", "#f4f4f4");
    const caption = c.role("annotation", "#525252");
    const accent = c.role("ink", anchor, { prefer: "hue-and-chroma" });
    const tone = curve(step);
    const neighbor = c.surface("neighbor");
    const outputs = { untouched: caption.on(neighbor, hard) };
    if (repeated) {
      if (changingPair) outputs.sideBase = layer.on(c.surface("sidePaper"), { tone });
      outputs.side = layer.on(outputs.sideBase ?? neighbor, { tone });
      outputs.originalInk = accent.on(outputs.side, hard);
    }
    let parent = c.surface("paper");
    for (let i = 0; i < levels; i++) {
      parent = outputs["layer" + i] = layer.on(parent, { tone });
      outputs["caption" + i] = caption.on(parent, hard);
      if (i === levels - 2)
        outputs.mark = repeated ? c.reapply(outputs.originalInk, parent, hard) : accent.on(parent, hard);
    }
    if (usage === "separated") {
      outputs.symbol = c.fixed("symbol", "#000000").on(parent);
      c.separate(outputs.mark, outputs.symbol, [0.3, 2]);
    }
    const program = await c.compile(outputs);
    try {
      const original = program.resolve(reference, firstFrame);
      const current = { ...reference, paper: gray(ground) };
      if (changingPair) current.sidePaper = gray(ground + 1);
      const frame = program.resolve(current, firstFrame);
      assert.equal(frame.state, "ready");
      const v = frame.values;
      assert.deepEqual(v.untouched, original.values.untouched);
      let backdrop = gray(ground);
      for (let i = 0; i < levels; i++) {
        const paint = v["layer" + i].rgb;
        assert.deepEqual(paint, gray(paint[0]));
        const requested = oklab(backdrop)[0] + step;
        if (i === levels - 2) {
          // Gray 117 supports a dark ink; on gray 106 a light ink can also
          // remain distinct from black. These witnesses bound this fixture.
          const witness = gray(usage === "separated" ? 106 : 117);
          assert.ok(Math.abs(oklab(paint)[0] - requested) <= Math.abs(oklab(witness)[0] - requested));
          readable(v.mark.rgb, paint);
        } else {
          assert.ok(oklab(gray(paint[0] - 1))[0] <= requested && requested <= oklab(gray(paint[0] + 1))[0]);
        }
        readable(v["caption" + i].rgb, paint);
        backdrop = paint;
      }
      if (repeated) {
        if (changingPair) {
          const requestedBase = oklab(current.sidePaper)[0] + step;
          const byte = v.sideBase.rgb[0];
          assert.ok(oklab(gray(byte - 1))[0] <= requestedBase && requestedBase <= oklab(gray(byte + 1))[0]);
          const requested = oklab(v.sideBase.rgb)[0] + step;
          assert.ok(Math.abs(oklab(v.side.rgb)[0] - requested) <= Math.abs(oklab(gray(117))[0] - requested));
        } else {
          assert.deepEqual(v.side.rgb, gray(v.side.rgb[0]));
          // On an unchanged neighbor a surface may still move to support its
          // shared dependent pigment, but only when the pigment cannot read there.
          if (v.side.rgb.some((byte, i) => byte !== original.values.side.rgb[i])) {
            assert.notEqual(evaluateWcag22(hex(v.originalInk.rgb), hex(original.values.side.rgb),
              "sc-1.4.3-text-default").decision, "pass");
          }
        }
        assert.deepEqual(v.originalInk.rgb, v.mark.rgb);
        readable(v.originalInk.rgb, v.side.rgb);
      }
      if (usage === "separated") assert.ok(oklabDistance(v.mark.rgb, v.symbol.rgb) >= 0.3);
    } finally {
      program.dispose();
    }
  }
});

test("a transparent or translucent adjustable coating reveals the movable support underneath", async () => {
  async function paints(opacity, fixed) {
    const c = colors({ reference: { page: gray(255) } });
    const panel = c.role("panel", gray(244)).on(c.surface("page"), { tone: curve(layerStep) });
    const coating = fixed ? c.fixed("veil", gray(78)) : c.role("veil", gray(78));
    const veil = coating.on(panel, { opacity });
    const ink = c.role("accent", "#0f62fe", { prefer: "hue-and-chroma" }).on(veil, hard);
    const p = await c.compile({ panel, veil, ink });
    try {
      const f = p.resolve({ page: gray(92) }, firstFrame);
      assert.equal(f.state, "ready");
      const { panel, veil, ink } = f.values;
      const background = panel.rgb.map((v, i) => Math.round(v + veil.opacity * (veil.rgb[i] - v)));
      readable(ink.rgb, background);
      return { panel: panel.rgb, background, ink: ink.rgb };
    } finally {
      p.dispose();
    }
  }
  assert.deepEqual(await paints(0, false), await paints(0, true));
  const fixed = await paints(0.01, true);
  const adjustable = await paints(0.01, false);
  // Compare the physical ground beneath the ink. A different chosen veil
  // pigment can require a different panel code to produce that same ground.
  assert.deepEqual(adjustable.background, fixed.background);
  assert.deepEqual(adjustable.ink, fixed.ink);
  assert.notDeepEqual(adjustable.panel, gray(244));
});

test("separation preserves nearby surfaces of two distinct pigments", async () => {
  const c = colors({ reference: { a: gray(255), b: gray(255) } });
  const layer = c.role("surface", gray(244)),
    tone = curve(layerStep);
  const left = layer.on(c.surface("a"), { tone }),
    right = layer.on(c.surface("b"), { tone });
  const a = c.role("one", "#0f62fe", { prefer: "hue-and-chroma" }).on(left, hard);
  const b = c.role("two", "#8a3ffc", { prefer: "hue-and-chroma" }).on(right, hard);
  c.separate(a, b, [0.02, 2]);
  const p = await c.compile({ left, right, first: a, second: b });
  try {
    const f = p.resolve({ a: gray(92), b: gray(93) }, firstFrame);
    assert.equal(f.state, "ready");
    const v = f.values;
    for (const [paint, surface, base] of [
      [v.first, v.left, 92],
      [v.second, v.right, 93],
    ]) {
      const target = oklab(gray(base))[0] + layerStep;
      assert.ok(Math.abs(oklab(surface.rgb)[0] - target) <= Math.abs(oklab(gray(117))[0] - target));
      readable(paint.rgb, surface.rgb);
    }
    assert.ok(oklabDistance(v.first.rgb, v.second.rgb) >= 0.02);
  } finally {
    p.dispose();
  }
});

test("one physical ink supports opposite changes on two surfaces", async () => {
  const c = colors({ reference: { a: gray(0), b: gray(255) } });
  const layer = c.role("paper", gray(0)),
    tone = {
      curve: [
        [0, 0],
        [1, 1],
      ],
    };
  const left = layer.on(c.surface("a"), { tone }),
    right = layer.on(c.surface("b"), { tone });
  const L = oklab(gray(117))[0];
  const ink = c
    .role("ink", gray(117), { domain: "neutral", identity: { lightness: [L - 0.0005, L + 0.0005] } })
    .on(left, hard);
  const peer = c.reapply(ink, right, hard);
  const p = await c.compile({ left, right, ink, peer });
  try {
    p.resolve({ a: gray(0), b: gray(255) }, firstFrame);
    const f = p.resolve({ a: gray(8), b: gray(249) }, firstFrame);
    assert.equal(f.state, "ready");
    assert.deepEqual(f.values.ink.rgb, gray(117));
    assert.deepEqual(f.values.ink.rgb, f.values.peer.rgb);
    // Compute the nearest actually readable gray for each authored tone.
    const nearest = (base) =>
      Array.from({ length: 256 }, (_, i) => i)
        .filter(
          (i) => evaluateWcag22(hex(gray(117)), hex(gray(i)), "sc-1.4.3-text-default").decision === "pass"
        )
        .sort((a, b) => Math.abs(a - base) - Math.abs(b - base))[0];
    assert.deepEqual(f.values.left.rgb, gray(nearest(8)));
    assert.deepEqual(f.values.right.rgb, gray(nearest(249)));
  } finally {
    p.dispose();
  }
});

test("first-frame character recovery retains authored support and every physical use", async () => {
  const cases = [
    { anchor: "#e5a509", ground: 80, ref: 0, witness: "#f5bd53" },
    { anchor: "#17905c", ground: 108, ref: 0, witness: "#bcffd8" },
    { anchor: "#7248c6", ground: 145, ref: 255, witness: "#34006e", repeated: true },
    { anchor: "#e5a509", ground: 80, ref: 0, witness: "#ffda97", nested: true },
  ];
  const color = (value) => Array.from(Buffer.from(value.slice(1), "hex"));
  const mix = (paint, backdrop, opacity) =>
    paint.map((v, i) => Math.round(backdrop[i] + opacity * (v - backdrop[i])));
  const characterLoss = (paint, anchor) => {
    const [, a, b] = oklab(paint);
    const [, ar, br] = oklab(anchor);
    return Math.hypot(a - ar, b - br);
  };
  const tone = { curve: [[0, 0], [1, 1]] };
  for (const { anchor, ground, ref, witness, repeated, nested } of cases) {
    const reference = { paper: gray(ref), stable: gray(255) };
    const current = { paper: gray(ground), stable: gray(255) };
    if (repeated) {
      reference.side = gray(ref);
      current.side = gray(ground + 26);
    }
    const c = colors({ reference });
    const surface = c.role("surface", gray(ref), { domain: "neutral" });
    const panel = surface.on(c.surface("paper"), { tone, opacity: nested ? 0.75 : 1 });
    const top = nested ? surface.on(panel, { tone, opacity: 0.5 }) : panel;
    const accent = c.role("pigment", anchor, { prefer: "hue-and-chroma" })
      .on(top, { ...hard, opacity: nested ? 0.9 : 1 });
    const outputs = { panel, accent, stableInk: c.fixed("stable ink", "#000000").on(c.surface("stable"), hard) };
    if (nested) outputs.top = top;
    if (repeated) {
      outputs.sidePanel = surface.on(c.surface("side"), { tone });
      outputs.repeat = c.reapply(accent, outputs.sidePanel, hard);
    }
    const p = await c.compile(outputs);
    try {
      assert.equal(p.resolve(reference, firstFrame).state, "ready");
      const f = p.resolve(current, firstFrame);
      assert.equal(f.state, "ready");
      const v = f.values;
      const panelColor = mix(v.panel.rgb, current.paper, v.panel.opacity);
      const support = nested ? mix(v.top.rgb, panelColor, v.top.opacity) : panelColor;
      assert.deepEqual(panelColor, current.paper);
      assert.deepEqual(support, current.paper);
      readable(mix(v.accent.rgb, support, v.accent.opacity), support);
      // A real readable witness on the same support bounds the loss. Do not
      // demand particular RGB bytes or change the authored tone policy.
      readable(mix(color(witness), support, v.accent.opacity), support);
      assert.ok(characterLoss(v.accent.rgb, color(anchor)) <= characterLoss(color(witness), color(anchor)), anchor);
      assert.deepEqual(v.stableInk.rgb, gray(0));
      if (repeated) {
        assert.deepEqual(v.repeat.rgb, v.accent.rgb);
        assert.deepEqual(v.sidePanel.rgb, current.side);
        readable(v.repeat.rgb, v.sidePanel.rgb);
        readable(color(witness), v.sidePanel.rgb);
      }
    } finally {
      p.dispose();
    }
  }
});
