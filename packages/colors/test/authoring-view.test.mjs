import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors, createColors } from "../index.js";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

// A deterministic DOM boundary: real Core sessions, with observable stylesheet commits.
// Browser rendering and CSS consumption are exercised by the installed example separately.
function host() {
  const state = { writes: [], failure: null, blocked: false, disabled: false, cascade: new Map() };
  class Node {
    constructor() { this.parentNode = null; this.children = []; this.text = ""; }
    get textContent() { return this.text; }
    set textContent(value) {
      if (state.failure !== null) throw state.failure;
      this.text = value;
      state.writes.push(value);
    }
    appendChild(child) { this.children.push(child); child.parentNode = this; return child; }
    removeChild(child) {
      this.children.splice(this.children.indexOf(child), 1);
      child.parentNode = null;
      return child;
    }
  }
  class Element extends Node {
    constructor() { super(); this.attributes = new Map(); this.inline = new Map(); }
    setAttribute(name, value) { this.attributes.set(name, value); }
    hasAttribute(name) { return this.attributes.has(name); }
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    removeAttribute(name) { this.attributes.delete(name); }
    style = { getPropertyValue: (name) => this.inline.get(name) ?? "" };
  }
  class HTMLElement extends Element {
    getRootNode() { return this.ownerDocument; }
    get sheet() { return state.blocked ? null : { disabled: state.disabled }; }
    isConnected = true;
  }
  const document = {
    head: new Node(),
    defaultView: { Node, Element, HTMLElement, CSS: { supports: () => true }, getComputedStyle(element) {
      const token = element.getAttribute("data-lab-colors-scope");
      const sheet = document.head.children.find((item) => item.getAttribute("data-lab-colors") === token);
      const values = new Map([...sheet.textContent.matchAll(/--([\w-]+):([^;]+);/gu)]
        .map((match) => [`--${match[1]}`, match[2]]));
      return { getPropertyValue: (name) => state.cascade.get(name) ?? values.get(name) ?? "" };
    } },
    createElement() { const element = new HTMLElement(); element.ownerDocument = document; return element; },
  };
  const root = document.createElement("main");
  return { ...state, root, document, state,
    get sheet() { return document.head.children[0]?.textContent ?? ""; } };
}

test("a scalar sharing a material coordinate's name updates independently and rejected rows preserve the view", async () => {
  const h = host(), c = colors();
  const matte = c.surface("matte");
  const layer = c.fixed("base", "#ffffff").on(matte, {opacity: c.opacity("fade", 0)});
  const stroke = c.fixed("mark", "#000000").on(layer, {separation: [0.1, 2]});
  const wash = c.fixed("wash", "#884422").on(matte, {opacity: c.opacity("progress", 0.5)});
  const program = await c.compile({stroke, wash}, {materialField: {
    kind: "unorm8", coordinate: "progress", opacities: {fade: "direct"},
  }});
  const view = program.attach(h.root, {matte: "#ffffff", progress: 0.5});
  try {
    assert.deepEqual(program.inputs, ["matte", "progress"]);
    assert.equal(view.lastUpdate.state, "committed");
    const changed = view.set({matte: "#ffffff", progress: 0.25});
    assert.equal(changed.state, "committed");
    const current = changed.frame, sheet = h.sheet;
    assert.deepEqual(current.opacities, {progress: 0.25});
    assert.equal(current.values.wash.opacity, 0.25);
    const unknown = view.set({matte: "#101010"});
    assert.equal(unknown.proposed.state, "unknown");
    assert.deepEqual(unknown.proposed.diagnostics, [{kind: "unknown-input", input: "progress"}]);
    const failure = view.set({matte: "#000000", progress: 0.75});
    assert.equal(failure.state, "rejected");
    assert.equal(failure.proposed.state, "conflict");
    assert.deepEqual(failure.proposed.diagnostics[0].materialWitness, {coordinate: "progress", byte: 0});
    assert.equal(view.current, current);
    assert.equal(h.sheet, sheet);
    assert.deepEqual(program.resolve(current.context).opacities, {progress: 0.25});
    assert.equal(view.set({matte: "#ffffff", progress: 0.75}).frame.values.wash.opacity, 0.75);
  } finally { view.dispose(); program.dispose(); }
});

async function fixedProgram(name, source = "#808080", options = { separation: [0.1, 2] }) {
  const c = colors(), canvas = c.surface("canvas");
  return c.compile({ [name]: c.fixed(name, source).on(canvas, options) });
}

test("a preview installs the complete modeled frame, retains it on conflict, and keeps its mode after replacement", async () => {
  const h = host(), ink = await fixedProgram("ink", "#000000", { contrast: "wcag22-text" });
  const next = await fixedProgram("label", "#151515", { contrast: "wcag22-text" });
  const light = { kind: "affine-srgb8", from: "#ffffff", to: "#dddddd" };
  const dark = { kind: "affine-srgb8", from: "#222222", to: "#000000" };
  const view = ink.preview(h.root, { canvas: light });
  let replacement;
  try {
    const current = view.current, sheet = h.sheet, writes = h.state.writes.length;
    assert.equal(view.lastUpdate.frame, current);
    assert.equal(current.state, "modeled");
    assert.equal(current.coverage.rendering, "unknown");
    assert.ok(sheet.includes(`--canvas:${current.contextCss.canvas};`));
    assert.ok(sheet.includes(`--ink:${current.values.ink.css};`));
    const refused = view.set({ canvas: dark });
    assert.equal(refused.state, "rejected");
    assert.equal(refused.proposed.state, "conflict");
    assert.equal(view.current, current);
    assert.equal(h.sheet, sheet);
    assert.equal(h.state.writes.length, writes);
    const result = view.replace(next, { canvas: light });
    assert.equal(result.state, "committed");
    replacement = result.view;
    assert.equal(replacement.current.state, "modeled");
    assert.equal(result.frame, replacement.current);
    assert.equal(view.current, null);
    assert.ok(!h.sheet.includes("--ink:"));
    assert.ok(h.sheet.includes(`--label:${result.frame.values.label.css};`));
    assert.equal(replacement.set({ canvas: "#ffffff" }).frame.state, "ready");
    assert.equal(replacement.set({ canvas: light }).frame.state, "modeled");
  } finally { replacement?.dispose(); view.dispose(); ink.dispose(); next.dispose(); }
});

test("preview preserves adjacent positions in its CSS and retains the entire accepted stop list", async () => {
  const h = host(), program = await fixedProgram("ink", "#ffffff", {contrast: "wcag22-text"});
  const at = 0.5, next = at + Number.EPSILON / 2;
  const field = {kind: "linear-srgb8", stops: [
    {at: 0, color: "#010203"}, {at, color: "#020304"}, {at: next, color: "#111111"}, {at: 1, color: "#010203"},
  ]};
  const view = program.preview(h.root, {canvas: field});
  try {
    const current = view.current;
    assert.equal(current.state, "modeled");
    assert.ok(h.sheet.includes("calc(0.5 * 100%)"));
    assert.ok(h.sheet.includes("calc(0.5000000000000001 * 100%)"));
    assert.equal(current.coverage.rendering, "unknown");
    assert.equal(view.set({canvas: "#000000"}).frame.state, "ready");
    assert.deepEqual(current.context.canvas.stops, [
      { at: 0, color: [1, 2, 3] }, { at, color: [2, 3, 4] },
      { at: next, color: [17, 17, 17] }, { at: 1, color: [1, 2, 3] },
    ]);
  } finally { view.dispose(); program.dispose(); }
});

test("a multi-field preview installs all surfaces atomically and checks the browser syntax of each", async () => {
  const h = host(), c = colors();
  const program = await c.compile({
    label: c.fixed("label", "#000000").on(c.surface("track")),
    mark: c.fixed("mark", "#222222").on(c.surface("band")),
  });
  const track = { kind: "affine-srgb8", from: "#cccccc", to: "#dddddd" };
  const band = { kind: "linear-srgb8", stops: [
    { at: 0, color: "#aaaaaa" }, { at: 0.25, color: "#bbbbbb" }, { at: 1, color: "#cccccc" },
  ] };
  const view = program.preview(h.root, { track, band });
  try {
    const frame = view.current, sheet = h.sheet;
    assert.equal(frame.state, "modeled");
    for (const name of ["track", "band"]) assert.ok(sheet.includes(`--${name}:${frame.contextCss[name]};`));
    h.document.defaultView.CSS.supports = (_, value) => !value.includes("calc(");
    assert.throws(() => view.set({ track: { ...track, to: "#ffffff" }, band }),
      { code: "color_unsupported_context", path: "context.band" });
    assert.equal(view.current, frame);
    assert.equal(h.sheet, sheet);
    h.document.defaultView.CSS.supports = () => true;
    const shared = view.set({ track: { ...track, coordinate: "time" }, band: { ...track, coordinate: "time" } });
    assert.equal(shared.state, "committed");
    assert.equal(shared.frame.coverage.sourceModel, "coordinate-opaque-srgb8-fields-v1");
  } finally { view.dispose(); program.dispose(); }
});

test("unsupported gradient syntax leaves the preview and its last accepted update untouched", async () => {
  const h = host(), program = await fixedProgram("ink", "#000000", {});
  const field = { kind: "affine-srgb8", from: "#dddddd", to: "#ffffff" };
  const view = program.preview(h.root, { canvas: "#ffffff" });
  try {
    const current = view.current, lastUpdate = view.lastUpdate, sheet = h.sheet;
    h.document.defaultView.CSS.supports = (property, value) => {
      assert.equal(property, "background-image");
      assert.match(value, /^linear-gradient\(90deg in srgb,/);
      return false;
    };
    assert.throws(() => view.set({ canvas: field }), { code: "color_unsupported_context", path: "context.canvas" });
    assert.equal(view.current, current);
    assert.equal(view.lastUpdate, lastUpdate);
    assert.equal(h.sheet, sheet);
    h.document.defaultView.CSS.supports = () => true;
    assert.equal(view.set({ canvas: field }).frame.state, "modeled");
  } finally { view.dispose(); program.dispose(); }
});

test("modeled set and replacement reject the complete proposal without changing the accepted composition", async () => {
  const h = host(), program = await fixedProgram("ink", "#242424", {});
  const next = await fixedProgram("newInk", "#ffffff", {});
  const field = { kind: "affine-srgb8", from: "#000000", to: "#010000" };
  const view = program.attach(h.root, { canvas: "#ffffff" });
  try {
    const current = view.current, sheet = h.sheet, writes = h.state.writes.length;
    const refused = view.set({ canvas: field });
    assert.equal(refused.state, "rejected");
    assert.equal(refused.proposed.state, "modeled");
    assert.equal(refused.proposed.coverage.rendering, "unknown");
    assert.equal(view.current, current);
    assert.equal(view.lastUpdate, refused);
    assert.equal(h.sheet, sheet);
    assert.equal(h.state.writes.length, writes);
    const replacement = view.replace(next, { canvas: field });
    assert.equal(replacement.state, "rejected");
    assert.equal(replacement.proposed.state, "modeled");
    assert.ok(replacement.proposed.values.newInk);
    assert.equal("view" in replacement, false);
    assert.equal(view.current, current);
    assert.equal(h.sheet, sheet);
    assert.equal(h.state.writes.length, writes);
    assert.equal(view.set({ canvas: "#283548" }).state, "committed");
    assert.deepEqual(view.current.context.canvas, [40, 53, 72]);
    assert.deepEqual(current.context.canvas, [255, 255, 255]);
  } finally { view.dispose(); program.dispose(); next.dispose(); }
});

test("an initial modeled attachment remains an unapplied proposal", async () => {
  const h = host(), program = await fixedProgram("ink", "#ffffff", {});
  const view = program.attach(h.root, { canvas: { kind: "affine-srgb8", from: "#000000", to: "#010000" } });
  try {
    assert.equal(view.current, null);
    assert.equal(view.lastUpdate.state, "rejected");
    assert.equal(view.lastUpdate.proposed.state, "modeled");
    assert.equal(h.sheet, "");
    assert.equal(h.state.writes.length, 0);
    assert.equal(view.set({ canvas: "#000000" }).state, "committed");
    assert.equal(h.state.writes.length, 1);
  } finally { view.dispose(); program.dispose(); }
});

test("a missing own context property rejects a view update without reading its prototype", async () => {
  const h = host(), c = colors(), surface = c.surface("toString");
  const program = await c.compile({ ink: c.fixed("ink", "#242424").on(surface) });
  const view = program.attach(h.root, { toString: "#e6ddd0" });
  try {
    const current = view.current, sheet = h.sheet, writes = h.state.writes.length;
    let inheritedReads = 0;
    const inherited = Object.create({
      get toString() { inheritedReads += 1; return "#283548"; },
    });
    for (const context of [{}, inherited]) {
      const update = view.set(context);
      assert.equal(update.state, "rejected");
      assert.equal(update.proposed.state, "unknown");
      assert.deepEqual(update.proposed.diagnostics, [{ kind: "unknown-input", input: "toString" }]);
      assert.equal(view.current, current);
      assert.equal(h.sheet, sheet);
      assert.equal(h.state.writes.length, writes);
    }
    assert.equal(inheritedReads, 0);
    assert.equal(view.set({ toString: "#283548" }).state, "committed");
    assert.deepEqual(view.current.context.toString, [40, 53, 72]);
  } finally { view.dispose(); program.dispose(); }
});

test("a cleanliness conflict retains the entire previously accepted material and context", async () => {
  const h = host(), c = colors({ cleanliness: "nominal-srgb8-v2" }), canvas = c.surface("canvas");
  const program = await c.compile({ material: c.fixed("material", "#ffffff").on(canvas, { opacity: 0.5 }) });
  const view = program.attach(h.root, { canvas: "#000000" });
  try {
    assert.equal(view.lastUpdate.state, "committed");
    assert.equal(view.current.cleanliness.status, "conforms");
    const current = view.current, sheet = h.sheet, writes = h.state.writes.length;
    const update = view.set({ canvas: "#010103" });
    assert.equal(update.state, "rejected");
    assert.equal(update.proposed.state, "conflict");
    assert.ok(update.proposed.diagnostics.some((item) => item.requirement === "cleanliness"));
    assert.equal(view.current, current);
    assert.equal(h.sheet, sheet);
    assert.equal(h.state.writes.length, writes);
    assert.equal(view.set({ canvas: "#040404" }).state, "committed");
    assert.equal(view.current.values.material.opacity, 0.5);
    assert.deepEqual(current.context.canvas, [0, 0, 0]);
  } finally { view.dispose(); program.dispose(); }
});

test("controlled context and all values commit once; conflict and unknown keep the accepted frame", async () => {
  const h = host(), program = await fixedProgram("ink");
  const view = program.attach(h.root, { canvas: "#e6ddd0" });
  try {
    assert.equal(view.lastUpdate.state, "committed");
    assert.equal(h.state.writes.length, 1);
    assert.match(h.sheet, /--canvas:rgb\(230 221 208 \/ 1\);--ink:rgb\(128 128 128 \/ 1\);/u);
    const current = view.current, sheet = h.sheet;
    const conflict = view.set({ canvas: "#808080" });
    assert.equal(conflict.state, "rejected");
    assert.equal(conflict.proposed.state, "conflict");
    assert.equal(view.current, current);
    assert.equal(h.sheet, sheet);
    assert.equal(h.state.writes.length, 1);
    assert.equal(view.lastUpdate, conflict);
    const unknown = view.set({ canvas: null });
    assert.equal(unknown.state, "rejected");
    assert.equal(unknown.proposed.state, "unknown");
    assert.equal(view.current, current);
    assert.equal(h.sheet, sheet);
    assert.equal(view.set({ canvas: "#283548" }).state, "committed");
    assert.equal(h.state.writes.length, 2);
    assert.notEqual(view.current, current);
    assert.match(h.sheet, /--canvas:rgb\(40 53 72 \/ 1\)/u);
    assert.deepEqual(current.context.canvas, [230, 221, 208]);
  } finally { view.dispose(); program.dispose(); }
});

test("a host exception and reentrant input access cannot partially commit or poison later updates", async () => {
  const h = host(), program = await fixedProgram("ink");
  const view = program.attach(h.root, { canvas: "#e6ddd0" });
  try {
    const current = view.current, sheet = h.sheet, failure = new Error("host refused stylesheet");
    h.state.failure = failure;
    assert.throws(() => view.set({ canvas: "#283548" }), (error) => error === failure);
    assert.equal(view.current, current);
    assert.equal(h.sheet, sheet);
    h.state.failure = null;
    let reentrantError;
    assert.throws(() => view.set({ get canvas() {
      try { view.set({ canvas: "#283548" }); }
      catch (error) { reentrantError = error; throw error; }
      return "#283548";
    } }), { code: "color_invalid_context" });
    assert.equal(reentrantError.code, "color_busy");
    assert.equal(view.current, current);
    assert.equal(h.sheet, sheet);
    assert.equal(view.set({ canvas: "#283548" }).state, "committed");
    assert.equal(h.state.writes.length, 2);
  } finally { view.dispose(); program.dispose(); }
});

test("each attached owner survives program disposal and has an independent runtime", async () => {
  const a = host(), b = host(), program = await fixedProgram("ink");
  const first = program.attach(a.root, { canvas: "#e6ddd0" });
  const second = program.attach(b.root, { canvas: "#283548" });
  program.dispose();
  try {
    assert.throws(() => program.resolve({ canvas: "#283548" }), { code: "color_disposed" });
    assert.equal(first.set({ canvas: "#283548" }).state, "committed");
    assert.equal(second.set({ canvas: "#e6ddd0" }).state, "committed");
    assert.deepEqual(first.current.context.canvas, [40, 53, 72]);
    assert.deepEqual(second.current.context.canvas, [230, 221, 208]);
    first.dispose();
    assert.equal(a.document.head.children.length, 0);
    assert.equal(second.set({ canvas: "#283548" }).state, "committed");
  } finally { first.dispose(); second.dispose(); program.dispose(); }
});

test("replacement swaps the whole alias frame and transfers ownership only after acceptance", async () => {
  const h = host(), original = await fixedProgram("oldInk");
  const next = await fixedProgram("newInk", "#0067f4", {});
  const rejected = await fixedProgram("impossible", "#283548", { separation: [0.1, 2] });
  const old = original.attach(h.root, { canvas: "#283548" });
  let active = old;
  try {
    const frame = old.current, sheet = h.sheet;
    const refused = old.replace(rejected, { canvas: "#283548" });
    assert.equal(refused.state, "rejected");
    assert.equal(refused.proposed.state, "conflict");
    assert.equal(old.current, frame);
    assert.equal(h.sheet, sheet);
    assert.equal(h.state.writes.length, 1);

    const outcome = old.replace(next, { canvas: "#6b7f72" });
    assert.equal(outcome.state, "committed");
    active = outcome.view;
    assert.equal(active.current, outcome.frame);
    assert.equal(old.current, null);
    assert.throws(() => old.set({ canvas: "#e6ddd0" }), { code: "color_disposed" });
    assert.equal(h.state.writes.length, 2);
    assert.doesNotMatch(h.sheet, /--oldInk:|--impossible:/u);
    assert.match(h.sheet, /--canvas:rgb\(107 127 114 \/ 1\);--newInk:rgb\(0 103 244 \/ 1\);/u);
    old.dispose();
    next.dispose();
    assert.equal(h.document.head.children.length, 1);
    assert.equal(active.set({ canvas: "#e6ddd0" }).state, "committed");
  } finally { active.dispose(); original.dispose(); next.dispose(); rejected.dispose(); }
  assert.equal(h.document.head.children.length, 0);
  assert.equal(h.root.hasAttribute("data-lab-colors-scope"), false);
});

test("foreign changes to the owned CSS are detected before any runtime or style commit", async () => {
  const h = host(), program = await fixedProgram("ink");
  const view = program.attach(h.root, { canvas: "#e6ddd0" });
  try {
    const current = view.current;
    h.root.inline.set("--ink", "red");
    assert.throws(() => view.set({ canvas: "#283548" }), { code: "color_host_changed" });
    assert.equal(view.current, current);
    assert.equal(h.state.writes.length, 1);
    h.root.inline.clear();
    assert.equal(view.set({ canvas: "#283548" }).state, "committed");
    assert.throws(() => program.attach(h.root), { code: "color_host_changed" });
    assert.equal(h.document.head.children.length, 1);
  } finally { view.dispose(); program.dispose(); }
});

test("separate module copies allocate distinct selectors in the same document", async () => {
  const h = host(), program = await fixedProgram("ink");
  const view = program.attach(h.root, { canvas: "#e6ddd0" });
  const copy = await import("../authoring-css.js?independent-module-copy");
  const secondRoot = h.document.createElement("main"), second = copy.createCssScope(secondRoot);
  try {
    assert.notEqual(h.root.getAttribute("data-lab-colors-scope"), secondRoot.getAttribute("data-lab-colors-scope"));
    second.install(second.prepare({ colors: [] }, { values: { accent: { css: "rgb(0 103 244 / 1)" } } }));
    assert.equal(h.document.defaultView.getComputedStyle(secondRoot).getPropertyValue("--accent"), "rgb(0 103 244 / 1)");
    assert.equal(h.document.defaultView.getComputedStyle(h.root).getPropertyValue("--accent"), "");
    assert.throws(() => copy.createCssScope(h.root), { code: "color_host_changed" });
    view.dispose();
    assert.equal(h.document.head.children.length, 1);
    assert.equal(h.document.defaultView.getComputedStyle(secondRoot).getPropertyValue("--accent"), "rgb(0 103 244 / 1)");
  } finally { second.dispose(); view.dispose(); program.dispose(); }
});

test("blocked stylesheets refuse acceptance and leave no scope after failed attach", async () => {
  const h = host(), program = await fixedProgram("ink");
  try {
    h.state.blocked = true;
    assert.throws(() => program.attach(h.root, { canvas: "#e6ddd0" }), { code: "color_host_changed" });
    assert.equal(h.document.head.children.length, 0);
    assert.equal(h.root.hasAttribute("data-lab-colors-scope"), false);
    h.state.blocked = false;
    const view = program.attach(h.root, { canvas: "#e6ddd0" }, { nonce: "trusted-by-the-application" });
    try {
      assert.equal(h.document.head.children[0].nonce, "trusted-by-the-application");
      assert.equal(view.lastUpdate.state, "committed");
    } finally { view.dispose(); }
  } finally { program.dispose(); }
});

test("a cascade conflict rolls back the CSS proposal and preserves the accepted Core frame", async () => {
  const h = host(), program = await fixedProgram("ink");
  const view = program.attach(h.root, { canvas: "#e6ddd0" });
  try {
    const current = view.current, accepted = view.lastUpdate, sheet = h.sheet;
    h.state.cascade.set("--canvas", "rgb(34 34 34 / 1)");
    assert.throws(() => view.set({ canvas: "#283548" }), { code: "color_host_changed", path: "view.--canvas" });
    assert.equal(view.current, current);
    assert.equal(view.lastUpdate, accepted);
    assert.equal(h.sheet, sheet);
    h.state.cascade.clear();
    assert.equal(view.set({ canvas: "#283548" }).state, "committed");
    assert.deepEqual(view.current.context.canvas, [40, 53, 72]);
  } finally { view.dispose(); program.dispose(); }
});

test("attach validates nonce options before taking ownership of the element", async () => {
  const h = host(), program = await fixedProgram("ink");
  try {
    for (const options of [null, [], 1, { nonce: null }, { nonce: "" }, { nonce: 1 }, { unexpected: true },
      { get nonce() { throw new Error("unreadable"); } }]) {
      assert.throws(() => program.attach(h.root, undefined, options), { code: "color_invalid_context" });
      assert.equal(h.document.head.children.length, 0);
      assert.equal(h.root.hasAttribute("data-lab-colors-scope"), false);
    }
  } finally { program.dispose(); }
});

test("a role anchor updates all its paints in one view and rechecks linked hidden uses", async () => {
  const white = { paper: "#ffffff", card: "#f4f4f4" };
  const declare = (print, marker) => {
    const c = colors({reference: white}), p = c.surface("paper"), q = c.surface("card");
    const pigment = c.role("print", print, {prefer: "hue-and-chroma"});
    const a = pigment.on(p, {contrast: "wcag22-text"}), b = pigment.on(q);
    const visible = c.fixed("marker", marker).on(p);
    c.separate(a, visible);
    return c.compile({a, alias: a, b});
  };
  const initial = await declare("#664422", "#a098af"), fresh = await declare("#361053", "#8e96cf");
  const main = host(), sibling = host(), view = initial.attach(main.root, white), other = initial.attach(sibling.root, white);
  try {
    const original = other.current.values, expected = fresh.resolve(white);
    assert.equal(expected.state, "ready");
    const change = {anchors: {print: "#361053", marker: "#8e96cf"}};
    const accepted = view.set(white, change);
    assert.equal(accepted.state, "committed");
    assert.deepEqual(accepted.frame.values, expected.values);
    assert.deepEqual(accepted.frame.values.a.rgb, [54, 16, 83]);
    assert.deepEqual(accepted.frame.values.b.rgb, [54, 16, 83]);
    assert.deepEqual(view.set(white).frame.values, expected.values);
    assert.deepEqual(other.set(white).frame.values, original);
    assert.deepEqual(initial.resolve(white).values, original);
    assert.deepEqual(initial.resolve(white, change).values, expected.values);
    assert.deepEqual(initial.resolve(white, {anchors: {}}).values, expected.values);
    assert.equal(initial.resolve({}, {anchors: {print: "#abcdef"}}).state, "unknown");
    assert.deepEqual(initial.resolve(white).values, expected.values);
    assert.throws(() => view.set(white, {anchors: {missing: "#121212"}}), {code: "color_invalid_context"});
    const previous = view.current;
    main.state.failure = new Error("host rejected installation");
    assert.throws(() => view.set(white, {anchors: {print: "#25452a"}}));
    main.state.failure = null;
    assert.equal(view.current, previous);
    assert.deepEqual(view.set(white).frame.values, expected.values);
  } finally { other.dispose(); view.dispose(); initial.dispose(); fresh.dispose(); }
});

test("a proposed anchor can invalidate strict order and can change the reference separation itself", async () => {
  const white = {paper: "#ffffff", alpha: 1};
  const declare = (a, b, relation) => {
    const c = colors({reference: {paper: "#ffffff"}}), p = c.surface("paper");
    const dark = c.fixed("dark", a).on(p), light = c.fixed("light", b).on(p, {opacity: c.opacity("alpha", 1)});
    if (relation === "order") c.orderByLightness([dark, light]); else c.separate(dark, light);
    return c.compile({dark, light});
  };
  for (const relation of ["order", "separation"]) {
    const initial = await declare("#000000", "#999999", relation);
    const next = await declare("#999999", "#999999", relation);
    const h = host(), v = initial.attach(h.root, white), previous = v.current, sheet = h.sheet;
    try {
      const expected = next.resolve(white), proposal = v.set(white, {anchors: {dark: "#999999"}});
      if (relation === "order") {
        assert.equal(expected.state, "conflict");
        assert.equal(proposal.state, "rejected");
        assert.equal(proposal.proposed.state, expected.state);
        assert.equal(proposal.proposed.diagnostics.find(d => d.kind === "relation").requirement, "visible-lightness-order");
        assert.equal(v.current, previous);
        assert.equal(h.sheet, sheet);
        assert.deepEqual(v.set(white).frame.values, previous.values);
      } else {
        assert.equal(proposal.state, "committed");
        assert.deepEqual(proposal.frame.values, expected.values);
        assert.deepEqual(proposal.frame.values.dark.rgb, [153, 153, 153]);
      }
    } finally { v.dispose(); initial.dispose(); next.dispose(); }
  }
});

test("a preview rechecks an accepted contour over both field axes before installing and refining it", async () => {
  function program(anchor = "#8dbbce") {
    const c = colors(), out = c.opacity("out",1), incoming = c.opacity("incoming",0);
    const placeholder = c.fixed("placeholder","#f1f5f9").on(c.surface("matte"),{opacity:out});
    const image = c.fixed("image","#fff7ed").on(placeholder,{opacity:incoming});
    const stroke = c.role("stroke",anchor,{prefer:"hue-and-chroma",identity:{maxHueDeviation:6,chroma:[0.045,0.07]}}).on(image);
    c.separate(stroke,image,[0.09,2]);
    return c.compile({stroke},{materialField:{kind:"unorm8",coordinate:"load",opacities:{out:"complement",incoming:"direct"}}});
  }
  const shade = n => [n,n,n];
  const context = lo => ({matte:{kind:"affine-srgb8",coordinate:"space",from:shade(lo),to:shade(lo+2)}});
  const fast = {priority:"first-frame"}, c = await program(), reference = await program(), h = host();
  const v = c.preview(h.root,context(18));
  try {
    const original = v.current;
    assert.deepEqual(original.values.stroke.rgb,[121,166,185]);
    const incoming = context(60);
    const accepted = v.set(incoming,fast);
    assert.equal(accepted.state,"committed");
    assert.equal(accepted.frame.state,"modeled");
    assert.equal(accepted.frame.optimality,"unfinished");
    assert.deepEqual(accepted.frame.values.stroke,original.values.stroke);
    assert.notDeepEqual(accepted.frame.field.witnesses,original.field.witnesses);
    assert.deepEqual(accepted.frame.field.witnesses.map(w=>w.nominal[0]).sort(),[60,61,62]);
    assert.equal(accepted.frame.materialField.stateCount,256);
    assert.equal(accepted.frame.coverage.rendering,"unknown");
    assert.ok(h.sheet.includes("--stroke:"+accepted.frame.values.stroke.css));
    incoming.matte.from[0]=0;
    const refined = v.refine();
    assert.deepEqual(refined.frame.values,reference.resolve(context(60)).values);
    assert.deepEqual(refined.frame.values.stroke.rgb,[131,177,196]);
    assert.equal(v.refine(),null);

    const reset = v.set(context(18)).frame, css = h.sheet;
    const refused = v.set(context(15),fast);
    assert.equal(refused.state,"rejected");
    assert.equal(refused.proposed.state,"unresolved");
    assert.equal(refused.proposed.diagnostics[0].stoppedAfter,"initial-proposals");
    assert.equal("values" in refused.proposed,false);
    assert.equal(v.current,reset);
    assert.equal(h.sheet,css);
    assert.deepEqual(v.set(context(15)).frame.values,reference.resolve(context(15)).values);

    const fresh = await program("#b291b9");
    try {
      const changed = v.set(context(18),{...fast,anchors:{stroke:"#b291b9"}});
      if (changed.state === "committed") assert.notDeepEqual(changed.frame.values,reset.values);
      const normal = v.set(context(18),{anchors:{stroke:"#b291b9"}});
      assert.deepEqual(normal.frame.values,fresh.resolve(context(18)).values);
    } finally {fresh.dispose();}
  } finally {v.dispose();c.dispose();reference.dispose();}
});

test("simple scopes patch accepted inputs and palette independently, never leaving a half-committed frame", async () => {
  const ui = await createColors({
    surfaces:{page:"#ffffff",card:"#eeeeee"},
    palette:{ink:{color:"#000000",fixed:true},brand:{color:"#007aff",input:true}},
    materials:{tint:.5},
    tokens:{
      label:{color:"ink",on:"page",as:"text"},
      mark:{color:"brand",on:"card", as:"surface",opacity:"tint"},
      markAlias:"mark",
    },
  });
  const a=host(), b=host();
  try {
    const one=ui.attach(a.root),two=ui.attach(b.root);
    const start=one.current, startSheet=a.sheet;
    assert.throws(()=>one.update({get surfaces(){one.update({materials:{tint:.9}});return {};}}),
      {code:"color_busy"});
    assert.throws(()=>one.update({get surfaces(){ui.dispose();return {};}}),{code:"color_busy"});
    assert.equal(one.current,start);
    assert.equal(a.sheet,startSheet);
    const rejected=one.update({surfaces:{page:"#000000"},palette:{brand:"#8855dd"}});
    assert.equal(rejected.ok,false);
    assert.equal(one.current,start);
    assert.equal(a.sheet,startSheet);
    const next=one.update({materials:{tint:.25}});
    assert.equal(next.ok,true);
    assert.deepEqual(next.frame.context.page,[255,255,255]);
    assert.deepEqual(next.values.mark.rgb,start.values.mark.rgb);
    assert.equal(next.values.mark.opacity,.25);
    const rebrand=one.update({palette:{brand:"#8855dd"}});
    assert.equal(rebrand.ok,true);
    const changed=one.update({surfaces:{card:"#dddddd"}});
    assert.equal(changed.ok,true);
    assert.equal(changed.values.mark.opacity,.25);
    assert.notDeepEqual(changed.values.mark.rgb,start.values.mark.rgb);
    assert.deepEqual(two.current.css,start.css);
    assert.deepEqual(ui.resolve().frame.context.card,[238,238,238]);
    assert.deepEqual(ui.resolve().values.mark.rgb,[0,122,255]);
    for (const [name,value] of Object.entries(one.current.css)) assert.ok(a.sheet.includes(name+":"+value+";"));
    const failedHost=host();
    assert.throws(()=>ui.attach(failedHost.root,{surfaces:{page:"#000000"}}),
      error=>error.code==="color_unavailable"&&error.cause.state==="conflict");
    assert.equal(failedHost.document.head.children.length,0);
    assert.equal(failedHost.root.hasAttribute("data-lab-colors-scope"),false);
    ui.dispose();
    assert.equal(a.document.head.children.length,0);
    assert.equal(b.document.head.children.length,0);
    assert.throws(()=>one.current,{code:"color_disposed"});
    assert.throws(()=>two.update(),{code:"color_disposed"});
  } finally {ui.dispose();}
});

test("ordinary scopes refine automatically and cancel superseded or disposed work", async () => {
  const h=host(), tasks=new Map();
  let next=0;
  h.document.defaultView.requestIdleCallback=fn=>{tasks.set(++next,fn);return next;};
  h.document.defaultView.cancelIdleCallback=id=>tasks.delete(id);
  const run=()=>{const [id,fn]=tasks.entries().next().value;tasks.delete(id);fn();};
  const ui=await createColors({surfaces:{canvas:"#ffffff"},palette:{ink:"#8ac0f0"},
    tokens:{ink:{color:"ink",on:"canvas",as:"text",opacity:.5}}});
  const scope=ui.attach(h.root,{surfaces:{canvas:"#000000"}});
  try {
    const early=scope.current;
    const pending=scope.settled;
    assert.equal(early.frame.optimality,"unfinished");
    assert.equal(tasks.size,1);
    run();
    const quality=await pending;
    assert.equal(scope.current,quality);
    assert.deepEqual(quality.values,ui.resolve({surfaces:{canvas:"#000000"}}).values);
    assert.notDeepEqual(early.values,quality.values);
    assert.ok(h.sheet.includes(quality.values.ink.css));
    const a=scope.update({surfaces:{canvas:"#010101"}});
    assert.equal(a.ok,true);
    const previous=scope.settled;
    const b=scope.update({surfaces:{canvas:"#000000"}});
    assert.equal(b.ok,true);
    assert.equal(await previous,a);
    assert.ok(tasks.size<=1);
    const final=scope.settled;
    scope.dispose();
    assert.equal(tasks.size,0);
    await final;
  } finally {ui.dispose();}
});
