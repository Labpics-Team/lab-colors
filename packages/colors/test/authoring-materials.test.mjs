import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, compileProgramWire, evaluateWcag22, pixelGrid } from "../index.js";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

test("a wide material range reaches the first paint that can match the visible card", async () => {
  const paper = "#f0d4b6", visible = "#135d75";
  for (const throughByte of [255, 234]) {
    const c = colors();
    const opacity = c.opacity({fromByte: 61, throughByte});
    const film = c.role("card", visible, {maxChange: 0}).on(c.surface("paper"), {opacity});
    const label = c.role("type", "#808080").on(film, {
      contrast: "wcag22-text", tone: {curve: [[0, 0.93], [1, 0.18]]},
    });
    const program = await c.compile({film, label});
    try {
      const frame = program.resolve({paper});
      if (throughByte === 234) {
        // Even a black source leaves a red channel of 20, above the required 19.
        assert.equal(frame.state, "conflict");
        continue;
      }
      assert.equal(frame.state, "ready");
      const {rgb, opacity} = frame.values.film;
      assert.equal(opacity, 235 / 255);
      const composite = rgb.map((value, i) => Math.round(value * opacity + [240, 212, 182][i] * (1 - opacity)));
      assert.deepEqual(composite, [19, 93, 117]);
      const ink = "#" + Buffer.from(frame.values.label.rgb).toString("hex");
      assert.equal(evaluateWcag22(ink, visible, "sc-1.4.3-text-default").decision, "pass");
    } finally { program.dispose(); }
  }
});

test("one selected Separator material adapts to its second backdrop and returns to the authored paint", async () => {
  for (const domain of [
    {fromByte: 38, throughByte: 255},
    {preferred: 38 / 255, alternatives: [42 / 255, 57 / 255]},
  ]) {
    const c = colors({reference: {page: "#ffffff", card: "#808080"}});
    const page = c.surface("page"), card = c.surface("card");
    const material = c.opacity(domain);
    const mark = c.role("mark", "#000000", {domain: "neutral", maxChange: 0}).on(page, {opacity: material});
    const repeat = c.reapply(mark, card);
    const background = c.fixed("clear", "#000000").on(card, {opacity: 0});
    c.separate(repeat, background);
    const program = await c.compile({mark, repeat});
    try {
      assert.deepEqual(program.inputs, ["page", "card"]);
      for (const [card, channel, alpha] of [["#808080", 0, 38], ["#000000", 22, 42], ["#111111", 87, 57], ["#808080", 0, 38]]) {
        const frame = program.resolve({page: "#ffffff", card});
        assert.equal(frame.state, "ready");
        assert.deepEqual(frame.values.mark, frame.values.repeat);
        assert.deepEqual(frame.values.mark.rgb, [channel, channel, channel]);
        assert.equal(frame.values.mark.opacity, alpha / 255);
      }
    } finally { program.dispose(); }
  }
});

test("two opacity domains distinguish a unique layered paint from interchangeable assignments", async () => {
  for (const reverse of [false, true]) {
    const c = colors(), paper = c.surface(reverse ? "canvas" : "paper");
    const context = reverse ? {canvas: "#ffffff"} : {paper: "#ffffff"};
    const ink = c.fixed(reverse ? "pigment" : "ink", "#000000");
    const ports = [0, 1].map(() => c.opacity({preferred: 0.5, alternatives: [1]}));
    if (reverse) ports.reverse();
    const bottom = ink.on(paper, {opacity: ports[0]});
    const top = ink.on(bottom, {opacity: ports[1], contrast: "wcag22-text"});
    const ordered = await c.compile(reverse ? {top, bottom} : {bottom, top});
    try {
      const frame = ordered.resolve(context);
      assert.equal(frame.state, "ready");
      assert.deepEqual([frame.values.bottom.opacity, frame.values.top.opacity], [0.5, 1]);
    } finally { ordered.dispose(); }

    const parallel = ink.on(paper, {opacity: ports[1]});
    c.separate(reverse ? parallel : bottom, reverse ? bottom : parallel, [0.05, 2]);
    for (const outputs of [reverse ? {parallel, bottom} : {bottom, parallel}, {only: bottom}, {only: parallel}]) {
      const symmetric = await c.compile(outputs);
      try {
        const frame = symmetric.resolve(context);
        assert.equal(frame.state, "unresolved");
        assert.equal(frame.reason, "ambiguous-preference");
        assert.deepEqual(frame.diagnostics, [{kind: "ambiguous-preference"}]);
        assert.equal("values" in frame, false);
      } finally { symmetric.dispose(); }
    }
  }
});

test("exhausted material choices report incomparable preferred tuples across distinct roles", async () => {
  const domains = [[0.12, 0.4, 0.85, 1], [0.15, 0.5, 0.91], [0.09, 0.6, 0.8, 1]];
  const context = {backdrop: "#ffffff"};
  async function compile(ranks) {
    const c = colors(), base = c.surface("backdrop");
    const alpha = domains.map(([preferred, ...alternatives], i) => ranks
      ? domains[i][ranks[i]] : c.opacity({preferred, alternatives}));
    const cyan = c.fixed("cyan", "#004158").on(base, {opacity: alpha[0]});
    const rose = c.fixed("rose", "#591052").on(base, {opacity: alpha[1]});
    const yellow = c.fixed("yellow", "#ffd940").on(cyan, {opacity: alpha[2]});
    c.separate(cyan, rose, [0.07, 0.40]);
    c.separate(rose, yellow, [0.13, 0.53]);
    return c.compile({cyan, rose, yellow});
  }
  const feasible = [];
  for (const i of domains[0].keys()) for (const j of domains[1].keys()) for (const k of domains[2].keys()) {
    const ranks = [i, j, k], fixed = await compile(ranks);
    try {
      if (fixed.resolve(context).state === "ready") feasible.push(ranks);
    } finally { fixed.dispose(); }
  }
  const preferred = feasible.filter(ranks => !feasible.some(peer => peer !== ranks && peer.every((n, i) => n <= ranks[i])));
  // Which tuples win depends on how tightly Core bounds the rounded colors.
  assert.ok(preferred.length > 1, JSON.stringify(preferred));
  const program = await compile();
  try {
    program.resolve(context, {priority: "first-frame"});
    const quality = program.resolve(context);
    assert.equal(quality.state, "unresolved");
    assert.equal(quality.reason, "ambiguous-preference");
    assert.deepEqual(quality.diagnostics, [{kind: "ambiguous-preference"}]);
    assert.equal("values" in quality, false);
  } finally { program.dispose(); }
});

test("an explicit material override retains the shared source and exact authored fractions", async () => {
  const c = colors(), page = c.surface("page");
  const alternatives = [0.90123, 1];
  const selected = c.opacity({preferred: 0.1, alternatives});
  alternatives[0] = 0.2;
  const mark = c.fixed("ink", "#000000").on(page, {opacity: selected, contrast: "wcag22-text"});
  const echo = c.reapply(mark, page);
  const local = c.reapply(mark, page, {opacity: c.opacity("localAlpha", 0.4)});
  const p = await c.compile({mark, echo, local});
  try {
    const frame = p.resolve({page: "#ffffff", localAlpha: 0.25});
    assert.equal(frame.state, "ready");
    assert.deepEqual(frame.values.echo, frame.values.mark);
    assert.equal(frame.values.mark.opacity, 0.90123);
    assert.deepEqual(frame.values.local.rgb, frame.values.mark.rgb);
    assert.equal(frame.values.local.opacity, 0.25);
    assert.deepEqual(frame.opacities, {localAlpha: 0.25});
  } finally { p.dispose(); }
  for (const domain of [{preferred: 0, alternatives: []}, {preferred: 0.5, alternatives: [0.5]},
    {preferred: 1, alternatives: [0, -0]}, {fromByte: 3.5, throughByte: 4}, {fromByte: 4, throughByte: 4}]) {
    assert.throws(() => c.opacity(domain), {code: "color_invalid_definition"});
  }
});

test("observed opacity preserves the authored composition and updates all uses with their local material", async () => {
  const c = colors({reference: {page: "#ffffff"}}), page = c.surface("page");
  const secondary = c.opacity("secondary", 0.6), elevation = c.opacity("elevation", 0);
  const ink = c.role("ink", "#000000", {domain: "neutral"});
  const outer = ink.on(page, {opacity: secondary, contrast: "wcag22-text"});
  const paper = c.fixed("paper", "#ffffff").on(page, {opacity: elevation});
  const inner = ink.on(paper, {opacity: secondary, contrast: "wcag22-text"});
  const repeated = c.reapply(outer, page), local = c.reapply(repeated, page, {opacity: 0.25});
  const program = await c.compile({outer, paper, inner, repeated, local});
  try {
    assert.deepEqual(new Set(program.inputs), new Set(["page", "secondary", "elevation"]));
    const light = {page: "#fffFFF", secondary: 0.6, elevation: 0};
    const initial = program.resolve(light);
    assert.equal(initial.state, "ready");
    assert.deepEqual(initial.values.outer.rgb, [0,0,0]);
    const dark = program.resolve({page: "#121212", secondary: 0.7, elevation: 0.119});
    assert.equal(dark.state, "ready");
    for (const selection of dark.reference) assert.deepEqual(selection.cases[0].referenceVisible, [102,102,102]);
    assert.deepEqual(dark.values.repeated, dark.values.outer);
    assert.equal(dark.values.inner.opacity, 0.7);
    assert.equal(dark.values.paper.opacity, 0.119);
    assert.equal(dark.values.local.opacity, 0.25);
    assert.equal(program.resolve({...light, secondary: 0}).state, "conflict");
    assert.equal(program.resolve(light).state, "ready");
    assert.equal(program.resolve({page: light.page, elevation: 0}).state, "stale");
    assert.deepEqual(program.resolve(light).values, initial.values);
    assert.deepEqual(Object.entries(initial.context), [["page", [255,255,255]]]);
    assert.deepEqual(initial.opacities, {secondary: 0.6, elevation: 0});
    assert.ok(Object.isFrozen(initial.opacities));
    assert.deepEqual(program.resolve(initial.context).values, initial.values);
    assert.equal(program.resolve({...initial.context, secondary: 0}).state, "conflict");
    assert.deepEqual(program.resolve({...initial.context, ...dark.opacities, page: "#121212"}).values, dark.values);
    for (const value of [NaN, Infinity, 1.1, -0.1, "0.6"]) {
      assert.throws(() => program.resolve({...light, secondary: value}), {code: "color_invalid_context"});
    }
    assert.throws(() => ink.on(page, {opacity: colors().opacity("foreign", 0.6)}), {code: "color_foreign_reference"});
  } finally { program.dispose(); }
});

test("unchanged surfaces, gradients and registered pixels still observe the entire material proposal", async () => {
  const c = colors(), page = c.surface("page");
  const paint = c.fixed("ink", "#000000").on(page, {opacity: c.opacity("a", 0), contrast: "wcag22-text"});
  const encoded = c.encode({paint}), program = await c.compile({paint});
  const grid = pixelGrid({width: 2, height: 1});
  const pixels = grid.surface(new Uint8Array([255,255,255,255,250,250,250,255]));
  const all = grid.rectangle({x:0, y:0, width:2, height:1});
  try {
    for (const shape of [
      a => ({page: "#ffffff", a}),
      a => ({page: {kind:"affine-srgb8", from:"#fafafa", to:"#ffffff"}, a}),
      a => ({page: pixels, a}),
      a => grid.scene({page: pixels, a}, [[paint, all]]),
    ]) {
      const ready = program.resolve(shape(1));
      assert.ok(["ready", "modeled"].includes(ready.state));
      assert.equal(ready.values.paint.opacity, 1);
      assert.equal(program.resolve(shape(0)).state, "conflict");
      const replay = program.resolve(ready.context);
      assert.deepEqual(replay.values, ready.values);
      assert.equal(replay.scope, ready.scope);
      assert.deepEqual(replay.opacities, {a: 1});
      if (ready.scope === "observed-pixels") {
        const placed = program.resolve(grid.scene(ready.context, [[paint, all]]));
        assert.equal(placed.scope, "observed-pixel-areas");
        assert.deepEqual(placed.values, ready.values);
      }
    }
    const runtime = compileProgramWire(encoded.bytes, 1);
    try {
      const revision = 1n, rows = new Uint32Array([1]), rgb = new Uint8Array([255,255,255]);
      const column = alpha => new Float64Array([encoded.opacities[0].port, alpha]);
      assert.equal(runtime.updateObservedWith(revision, rows, rgb, 1, snapshot => {
        assert.equal(snapshot.state, "unsatisfied");
        return false;
      }, column(0)), undefined);
      const accepted = runtime.updateObserved(revision, rows, rgb, 1, column(1));
      try {
        assert.equal(accepted.state, "ready");
        assert.throws(() => runtime.updateObserved(revision, rows, rgb, 1, column(0)), {code: "program_update"});
        assert.equal(accepted.outputOpacity(0), 1);
      } finally { accepted.free(); }
      assert.throws(() => runtime.updateObserved(revision + 1n, rows, rgb, 1, null), {code: "program_update"});
    } finally { runtime.free(); }
  } finally { program.dispose(); }
});

test("null optional material buffers behave like omitted buffers", async () => {
  const c = colors(), page = c.surface("page");
  const paint = c.fixed("ink", "#000000").on(page);
  const encoded = c.encode({paint});
  const runtime = compileProgramWire(encoded.bytes, 1);
  const rows = new Uint32Array([1]), rgb = new Uint8Array([255,255,255]);
  try {
    const withNull = runtime.updateObserved(1n, rows, rgb, 1, null);
    try { assert.equal(withNull.state, "ready"); }
    finally { withNull.free(); }
    const omitted = runtime.updateObserved(2n, rows, rgb, 1);
    try { assert.equal(omitted.state, "ready"); }
    finally { omitted.free(); }
    let accepted = false;
    runtime.updateObservedWith(3n, rows, rgb, 1, snapshot => {
      accepted = snapshot.state === "ready";
      return accepted;
    }, null);
    assert.equal(accepted, true);
  } finally { runtime.free(); }
});

test("a shared neutral paint keeps a readable gray as its first application fades", async () => {
  const c = colors(), paper = c.surface("paper"), dark = c.surface("dark");
  const main = c.role("ink", "#000000", {domain: "neutral"}).on(paper, {opacity: c.opacity("mainAlpha", 0)});
  const visible = c.reapply(main, dark, {opacity: c.opacity("markAlpha", 0), contrast: "wcag22-text"});
  const program = await c.compile({main, visible});
  const context = {paper:"#ffffff", dark:"#000000", mainAlpha:0, markAlpha:1};
  try {
    const first = program.resolve(context);
    assert.equal(first.state, "ready");
    assert.equal(first.values.main.opacity, 0);
    assert.equal(first.values.visible.opacity, 1);
    assert.deepEqual(first.values.main.rgb, first.values.visible.rgb);
    // These adjacent grays bracket the requested text contrast on black.
    assert.equal(evaluateWcag22("#757575", "#000000", "sc-1.4.3-text-default").decision, "pass");
    assert.equal(evaluateWcag22("#747474", "#000000", "sc-1.4.3-text-default").decision, "fail");
    assert.deepEqual(first.values.visible.rgb, [117, 117, 117]);
    for (const mainAlpha of [1, 0.04, 1 / 255, 0.001]) {
      const frame = program.resolve({...context, mainAlpha});
      assert.equal(frame.state, "ready");
      assert.deepEqual(frame.values.visible.rgb, first.values.visible.rgb);
    }
    for (const markAlpha of [1 - Number.EPSILON / 2, 0.99, 0.8, 0.5, 1]) {
      const frame = program.resolve({...context, mainAlpha: 0.001, markAlpha});
      assert.equal(frame.state, "ready");
      const [red, green, blue] = frame.values.visible.rgb;
      assert.equal(red, green);
      assert.equal(green, blue);
      assert.ok(Math.round(red * markAlpha) >= 117);
      assert.deepEqual(frame.values.main.rgb, frame.values.visible.rgb);
    }
    assert.equal(program.resolve({...context, mainAlpha:1, markAlpha:0}).state, "conflict");
    const next = program.resolve({...context, dark:"#ffffff"});
    assert.equal(next.state, "ready");
    assert.deepEqual(next.values.visible.rgb, [0,0,0]);
    assert.deepEqual(program.resolve(context).values, first.values);
  } finally {program.dispose();}
});

test("a shared paint can compensate a colored backdrop to recreate a neutral appearance", async () => {
  const c = colors(), page = c.surface("page"), panel = c.surface("panel");
  const film = c.role("film", "#808080").on(page, {opacity: 0.5});
  const label = c.reapply(film, panel, {opacity: 1, contrast: "wcag22-text"});
  const program = await c.compile({film, label});
  try {
    const backdrop = [192, 96, 96];
    const frame = program.resolve({page: backdrop, panel: "#000000"});
    assert.equal(frame.state, "ready");
    assert.deepEqual(frame.values.label.rgb, frame.values.film.rgb);
    const composite = frame.values.film.rgb.map((channel, i) => Math.round((channel + backdrop[i]) / 2));
    assert.deepEqual(composite, [128, 128, 128]);
  } finally {program.dispose();}
});

test("an alias, an identical application and an invisible repeat preserve the selected paint", async () => {
  const c = colors(), page = c.surface("page"), panel = c.surface("panel");
  const film = c.role("ink", "#000000").on(page, {opacity: 0.1});
  const programs = [];
  const backdrop = "#b4b5b5";
  try {
    const ordinary = await c.compile({film});
    programs.push(ordinary);
    const expected = ordinary.resolve({page: backdrop});
    assert.equal(expected.state, "ready");
    const material = c.opacity("fraction", 0.9);
    for (const [copy, inputs] of [
      [film, {}],
      [c.reapply(film, page), {}],
      [c.reapply(film, page, {opacity: 0.1}), {}],
      [c.reapply(film, page, {opacity: material}), {fraction: 0.1}],
      [c.reapply(film, panel), {panel: backdrop}],
      [c.reapply(film, c.fixed("paper-copy", backdrop).on(page)), {}],
      [c.reapply(film, c.fixed("clear", "#aa3322").on(page, {opacity: 0})), {}],
      [c.reapply(film, panel, {opacity: 0}), {panel: "#000000"}],
      [c.reapply(film, panel, {opacity: material}), {panel: "#000000", fraction: 0}],
    ]) {
      const program = await c.compile({film, copy});
      programs.push(program);
      const frame = program.resolve({page: backdrop, ...inputs});
      assert.equal(frame.state, "ready");
      assert.deepEqual(frame.values.film, expected.values.film);
      assert.deepEqual(frame.values.copy.rgb, expected.values.film.rgb);
    }
    const copy = c.reapply(film, panel, {opacity: material});
    const program = await c.compile({film, copy});
    programs.push(program);
    const grid = pixelGrid({width: 2, height: 1});
    const pixels = grid.surface(new Uint8Array([180,181,181,255,180,181,181,255]));
    const [first, second] = grid.correspond([grid.points(Int32Array.of(0,0)), grid.points(Int32Array.of(1,0))]);
    const place = fraction => grid.scene({page: pixels, panel: pixels, fraction},
      [[film, first], [copy, second]]);
    const placed = program.resolve(place(0.1));
    assert.equal(placed.scope, "observed-pixel-areas");
    assert.deepEqual(placed.values.film, expected.values.film);
    assert.deepEqual(placed.values.copy.rgb, expected.values.film.rgb);
    // Only the unconstrained repeat changes. Exposing the pigment selects
    // the neutral paint for both placements, even on the same captured pixels.
    const exposed = program.resolve(place(1));
    const [r, g, b] = exposed.values.film.rgb;
    assert.equal(r, g);
    assert.equal(g, b);
    assert.notDeepEqual(exposed.values.film.rgb, placed.values.film.rgb);
    assert.deepEqual(exposed.values.copy.rgb, exposed.values.film.rgb);
    assert.deepEqual(program.resolve(place(0.1)).values, placed.values);
  } finally {for (const program of programs) program.dispose();}
});
