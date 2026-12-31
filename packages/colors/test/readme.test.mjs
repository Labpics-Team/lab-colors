import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import test from "node:test";
import init, { createColors, evaluateWcag22 } from "../index.js";
import { oklabDistance } from "./helpers/oklab.mjs";

const read = (name) => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
await init({ module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url)) });
const hex = (rgb) => "#" + rgb.map((channel) => channel.toString(16).padStart(2, "0")).join("");
const textPasses = (foreground, background) =>
  evaluateWcag22(hex(foreground), hex(background), "sc-1.4.3-text-default").decision === "pass";

function exampleUnder(heading) {
  const section = read("README.md")
    .split(/^#{2,3} /mu)
    .find((section) => section.split(/\r?\n/u, 1)[0] === heading);
  const example = section?.match(/```js\r?\n([\s\S]*?)\r?\n```/u)?.[1];
  assert.equal(typeof example, "string", `README example: ${heading}`);
  return example;
}

function runReadme(...sections) {
  const result = execFileSync(process.execPath, ["--input-type=module"], {
    cwd: new URL("../", import.meta.url),
    encoding: "utf8",
    timeout: 30_000,
    input: `
      const outputs = [];
      console.log = (...row) => outputs.push(row);
      ${sections.map(exampleUnder).join("\n")}
      process.stdout.write(JSON.stringify(outputs, (_, value) => typeof value === "bigint" ? value.toString() : value));
    `,
  });
  return JSON.parse(result);
}

function themeFrom(file) {
  const page = readFileSync(new URL(`../../../${file}`, import.meta.url), "utf8").replaceAll("\r\n", "\n");
  const example = page.match(/```js\n([\s\S]*?)\n```/u)[1];
  const [declaration] = example.split(/\nconst (?:view|result) =/u);
  const source = declaration.replace(/^import .*$/mu, "").replace("const ui = await", "return");
  return new Function("createColors", source)(createColors);
}

test("the guide keeps one readable label and a visible press across brand changes", async () => {
  const ui = await themeFrom("docs/explanation/color-system.md");
  try {
    for (const page of ["#ffffff", "#101012"]) {
      for (const brand of ["#101012", "#ffd000", "#34c759", "#007aff", "#ffffff"]) {
        const { ok, values } = ui.resolve({ surfaces: { page }, palette: { brand } });
        const context = `${brand} on ${page}`;
        assert.ok(ok, context);
        const { fill, pressed, label } = values;
        const down = pressed.rgb.map((v, i) => Math.round(fill.rgb[i] + pressed.opacity * (v - fill.rgb[i])));
        const gap = oklabDistance(fill.rgb, down);
        assert.ok(gap >= 0.04 && gap <= 0.06, `${context}: ${gap}`);
        assert.ok(textPasses(label.rgb, fill.rgb) && textPasses(label.rgb, down), context);
        if (brand === "#ffd000" || brand === "#ffffff") assert.equal(hex(fill.rgb), brand);
        else assert.equal(hex(label.rgb), "#ffffff", context);
      }
    }
  } finally { ui.dispose(); }
});

test("the repository front page declares what its picture shows", async () => {
  const ui = await themeFrom("README.md");
  try {
    for (const surface of ["#ffffff", "#101012", "#283548"]) for (const brand of [[0, 122, 255], [255, 208, 0]]) {
      const { ok, values } = ui.resolve({ surfaces: { page: surface }, palette: { brand } });
      assert.equal(ok, true);
      const ground = [1, 3, 5].map(i => Number.parseInt(surface.slice(i, i + 2), 16));
      const card = values.card.rgb.map((v, i) => Math.round(ground[i] + values.card.opacity * (v - ground[i])));
      assert.ok(textPasses(values.label.rgb, values.button.rgb));
      if (brand[2] === 0) assert.deepEqual(values.button.rgb, brand);
      else assert.ok(oklabDistance(values.button.rgb, brand) < 0.04);
      const gap = oklabDistance(values.title.rgb, values.hint.rgb);
      assert.ok(gap >= 0.08 && gap <= 0.6);
      for (const name of ["title", "hint", "link"]) assert.equal(textPasses(values[name].rgb, card), true, name);
      assert.deepEqual(values.label.rgb, brand[2] === 255 ? [255, 255, 255] : [16, 16, 18]);
    }
  } finally { ui.dispose(); }
});

test("README first route runs in a fresh Node module and adapts one identity across local uses", () => {
  const frames = runReadme("Объявление ролей", "Node.js").map(([result]) => {
    assert.equal(result.ok, true);
    assert.equal(result.css["--link"], result.values.link.css);
    return result.frame;
  });
  assert.equal(frames.length, 2);
  for (const frame of frames) {
    assert.equal(frame.state, "ready");
    assert.equal(textPasses(frame.values.label.rgb, frame.values.fill.rgb), true);
    assert.equal(textPasses(frame.values.link.rgb, frame.context.canvas), true);
    assert.equal(textPasses(frame.values.text.rgb, frame.context.canvas), true);
  }
  assert.notDeepEqual(frames[0].values.link.rgb, frames[1].values.link.rgb);
  assert.deepEqual(frames.map((frame) => frame.context.canvas), [[230, 221, 208], [40, 53, 72]]);
});
