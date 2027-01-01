import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import test from "node:test";
import init, {colorFamily, colors, compileProgramWire, createColors, pixelGrid} from "../index.js";

await init({module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url))});

test("one contrast order admits both text polarities and locates each end of a reversed pair", async () => {
  const ui = await createColors({
    surfaces: {canvas: "#ffffff"},
    palette: {ink: {color: "#000000", fixed: true}, paper: {color: "#ffffff", fixed: true}},
    tokens: {title: {color: "ink", on: "canvas", as: "decorative"}, note: {color: "paper", on: "canvas", as: "decorative"}},
    contrastOrder: [["title", "note"]], outputs: ["title"],
  });
  const grid = pixelGrid({width: 2, height: 1});
  const surface = left => grid.surface(Uint8Array.of(left, left, left, 255, 85, 85, 85, 255));
  const placements = {title: grid.mask(Uint8Array.of(255, 0)), note: grid.mask(Uint8Array.of(0, 255))};
  const resolve = left => ui.resolve({surfaces: {canvas: surface(left)}, placements});
  try {
    assert.equal(resolve(255).frame.state, "ready");
    const rejected = resolve(136);
    assert.equal(rejected.frame.state, "conflict");
    const witness = rejected.frame.diagnostics.find(d => d.requirement === "visible-contrast-order");
    assert.equal(witness.ties, "forbid");
    assert.deepEqual(witness.stronger.outputs, ["title"]);
    assert.deepEqual(witness.weaker.outputs, []);
    assert.deepEqual(witness.pixelWitnesses.map(({use, x, y}) => [use.role.id, x, y]), [["ink", 0, 0], ["paper", 1, 0]]);
    assert.equal(resolve(255).frame.state, "ready");
  } finally { ui.dispose(); }
});

test("relations compare applications on the same ground, independent of on order and aliases", async () => {
  for (const [as, color, b, expected] of [["decorative", "#ffffff", "#222222", "conflict"], ["text", "#222222", "#aaaaaa", "ready"]]) {
    for (const on of [["a", "alias"], ["alias", "a"]]) {
      const ui = await createColors({
        surfaces: ["a", "b"],
        palette: {ink: {color: "#000000", fixed: true}, note: {color, fixed: true}, paper: {color: b, fixed: true}},
        tokens: {
          card: {color: "paper", on: "b", as: "surface"}, alias: "card",
          title: {color: "ink", on: ["a", "card"], as}, hint: {color: "note", on, as},
        },
        contrastOrder: [["title", "hint"]],
      });
      try { assert.equal(ui.resolve({surfaces: {a: "#ffffff", b}}).frame.state, expected, String(on)); }
      finally { ui.dispose(); }
    }
  }
});

test("ordered paints on a derived card adapt together across themes and brands", async () => {
  const ui = await createColors({
    surfaces: ["canvas"],
    palette: {paper: "#ffffff", ink: "#242424", accent: {color: "#0067f4", input: true}, red: "#ff3b30", green: "#34c759"},
    tokens: {
      card: {color: "paper", on: "canvas", as: "surface", separation: {jnd: [1, 3]}},
      title: {color: "ink", on: "card", as: "text"},
      description: {color: "ink", on: "card", as: "text", lpc: [60, 75]},
      fill: {color: "accent", on: "card", as: "ui"},
      pressed: {color: "accent", on: "card", as: "ui"},
      label: {color: "ink", on: ["fill", "pressed"], as: "text"},
      link: {color: "accent", on: "card", as: "text"},
      error: {color: "red", on: "card", as: "text"},
      success: {color: "green", on: "card", as: "text"},
    },
    contrastOrder: [["title", "description"], ["pressed", "fill"]],
  });
  const wire = ui.encode();
  try {
    for (const canvas of [[247, 248, 250], [16, 16, 18]]) {
      for (const accent of [[0, 103, 244], [255, 222, 0]]) {
        const ids = wire.anchors.accent;
        const runtime = compileProgramWire(wire.bytes, 1);
        let first, edited;
        try {
          edited = runtime.withAnchors(Uint32Array.from(ids), Uint8Array.from(ids.flatMap(() => accent)));
          first = (edited ?? runtime).updateObserved(1n, Uint32Array.of(1), Uint8Array.from(canvas), 1, undefined, "first-frame");
          assert.equal(first.state, "ready", `${canvas} / ${accent}`);
        } finally { first?.free(); edited?.free(); runtime.free(); }
        const result = ui.resolve({surfaces: {canvas}, palette: {accent}});
        assert.equal(result.frame.state, "ready", `${canvas} / ${accent}`);
        assert.notEqual(result.css["--pressed"], result.css["--fill"]);
        assert.notEqual(result.css["--title"], result.css["--description"]);
      }
    }
  } finally { ui.dispose(); }
});

test("families keep ordinal ties explicit and an adjacent reversal still fails", async () => {
  const patterns = ["*-title", "*-body", "*-hint"];
  const rules = Object.fromEntries(patterns.map((name, i) => [name, {on: ["top", "middle", "bottom"][i], as: "decorative"}]));
  const family = colorFamily({news: {color: "#000000", fixed: true}}, rules, {contrastOrder: [{members: patterns, ties: "allow"}]});
  const ui = await createColors({surfaces: {top: "#ffffff", middle: "#ffffff", bottom: "#888888"}, families: [family]});
  try {
    assert.equal(ui.resolve().frame.state, "ready");
    const conflict = ui.resolve({surfaces: {middle: "#666666"}});
    assert.equal(conflict.frame.diagnostics.find(d => d.requirement === "visible-contrast-order").weaker.outputs[0], "news-hint");
  } finally { ui.dispose(); }
  assert.throws(() => colorFamily({news: "#000000"}, rules, {contrastOrder: [{members: patterns, ties: null}]}));
});

test("a changing material behind opaque text affects contrast order and its reported measurements", async () => {
  const c = colors(), matte = c.surface("matte"), dark = c.fixed("dark", "#000000"), white = c.fixed("white", "#ffffff");
  const veil = dark.on(matte, {opacity: c.opacity("cover", 0)});
  const title = dark.on(veil), note = dark.on(white.on(matte), {opacity: 0.5});
  assert.throws(() => c.orderByContrast([title, title]));
  assert.throws(() => c.orderByContrast([title, note], {ties: "unknown"}));
  c.orderByContrast([title, note]);
  const options = {materialField: {kind: "unorm8", coordinate: "distance", opacities: {cover: "direct"}}};
  assert.equal(c.encode({title}, options).materialConstraintBytes.length, 256);
  const program = await c.compile({title}, options), point = await c.compile({title});
  try {
    const witness = program.resolve({matte: "#ffffff"}).diagnostics.find(d => d.requirement === "visible-contrast-order");
    assert.equal(witness.materialWitness.coordinate, "distance");
    assert.equal(point.resolve({matte: "#ffffff",cover: witness.materialWitness.byte / 255}).state, "conflict");
    assert.equal(witness.stronger.use, title);
    assert.equal(witness.weaker.use, note);
  } finally { program.dispose(); point.dispose(); }
  const wire = c.encode({title});
  const raw = compileProgramWire(wire.bytes, 1);
  try {
    const snapshot = raw.updateObserved(1n, Uint32Array.of(1), Uint8Array.of(255,255,255), 1,
      Float64Array.of(wire.opacities[0].port, 0));
    try {
      const assessment = snapshot.assessmentReport().cells.find(c => c.assessment.kind === "visible-contrast-order").assessment;
      assert.equal(assessment.ties, "forbid");
      assert.equal(assessment.verdict, "pass");
      assert.equal(assessment.strongerContrast, 21);
      assert.ok(assessment.weakerContrast > 3.9 && assessment.weakerContrast < 4.1);
      for (const [value, bounds] of [[assessment.strongerContrast, assessment.strongerBounds], [assessment.weakerContrast, assessment.weakerBounds]]) {
        assert.ok(bounds[0] <= value && value <= bounds[1]);
      }
    } finally { snapshot.free(); }
  } finally { raw.free(); }
});
