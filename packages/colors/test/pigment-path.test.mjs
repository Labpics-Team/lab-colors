import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { createColors, evaluateWcag22 } from "../index.js";
import { oklab } from "./helpers/oklab.mjs";

await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });

const hue = (rgb) => {
  const [, a, b] = oklab(rgb);
  return Math.atan2(b, a) * 180 / Math.PI;
};
const hex = (rgb) => "#" + Buffer.from(rgb).toString("hex");
const link = (path) => createColors({
  surfaces: ["page"],
  palette: { brand: { color: "#ffd000", input: true, domain: { path } } },
  tokens: { link: { color: "brand", on: "page", as: "text" } },
});
const onWhite = (ui, palette = {}) => {
  const result = ui.resolve({ surfaces: { page: "#ffffff" }, palette });
  assert.equal(result.ok, true);
  const rgb = [...result.values.link.rgb];
  assert.equal(evaluateWcag22(hex(rgb), "#ffffff", "sc-1.4.3-text-default").decision, "pass");
  return rgb;
};

test("readable yellow deepens towards orange, and a new brand gets its own path", async () => {
  const ui = await link([]);
  try {
    const yellow = hue([255, 208, 0]);
    assert.ok(hue(onWhite(ui)) < yellow - 5, "yellow must not turn olive");
    const blue = onWhite(ui, { brand: "#3e87ff" });
    assert.ok(Math.abs(hue(blue) - hue([62, 135, 255])) < 12, `${blue} left the blue family`);
  } finally { ui.dispose(); }
});

test("an authored sample turns the path further than the default blend", async () => {
  const [plain, guided] = [await link([]), await link(["#b25000"])];
  try {
    assert.ok(hue(onWhite(guided)) < hue(onWhite(plain)) - 5);
  } finally { plain.dispose(); guided.dispose(); }
});
