import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { colors } from "../index.js";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

test("a declared scale checks only adjacent visible applications in each observed environment", async () => {
  const c = colors(), film = c.fixed("film", "#777777");
  const [low, middle, high] = ["base", "card", "header"].map(name => film.on(c.surface(name), {opacity: 0}));
  c.orderByLightness([low, middle, high]);
  const program = await c.compile({low});
  try {
    const resolve = (card, header) => program.resolve({base: "#000000", card, header});
    assert.equal(resolve("#555555", "#aaaaaa").state, "ready");
    const reversed = resolve("#bbbbbb", "#aaaaaa");
    assert.equal(reversed.state, "conflict");
    const witness = reversed.diagnostics.find(item => item.requirement === "visible-lightness-order");
    assert.equal(witness.darker.use, middle);
    assert.equal(witness.lighter.use, high);
    assert.equal(witness.ties, "forbid");
    assert.equal(resolve("#aaaaaa", "#aaaaaa").state, "conflict");
    assert.equal(resolve("#555555", "#aaaaaa").state, "ready");
  } finally { program.dispose(); }
});

test("a weak order can admit the same emitted colour and never admits a reversal", async () => {
  const c = colors(), sheet = c.surface("sheet"), panel = c.surface("panel");
  const clear = c.fixed("clear", "#777777");
  const a = clear.on(sheet, {opacity: 0}), b = clear.on(panel, {opacity: 0});
  assert.throws(() => c.orderByLightness([a, a]));
  assert.throws(() => c.orderByLightness([a, b], {ties: null}));
  c.orderByLightness([a, b], {ties: "allow"});
  const program = await c.compile({a, b});
  try {
    assert.equal(program.resolve({sheet: "#777777", panel: "#777777"}).state, "ready");
    assert.equal(program.resolve({sheet: "#aaaaaa", panel: "#333333"}).state, "conflict");
  } finally { program.dispose(); }
});
