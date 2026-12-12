// External consumer: npm install --no-save @labpics/colors playwright-core
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { resolve, join, dirname } from "node:path";
import { createRequire } from "node:module";

const requireConsumer = createRequire(join(process.cwd(), "package.json"));
const root = dirname(requireConsumer.resolve("@labpics/colors/package.json"));
const { chromium } = requireConsumer("playwright-core");
const input = JSON.parse(await readFile(resolve(process.argv[2]), "utf8"));
// The older experiment compares the one published dirty-side threshold.
const toCode = rgb => "#" + rgb.map(v => v.toString(16).padStart(2, "0")).join("").toUpperCase();
const legacy = Boolean(input.swatches && !input.model);
if (!legacy && input.model !== "skilters-2023-clean-dirty-type7-v1") throw Error("Expected the exported ordinal swatch model");
const bounds = legacy ? Object.fromEntries(Object.values(input.swatches).map(({ rgb, dirty_percent }) => [
  toCode(rgb), { lower: [[199 - 2 * dirty_percent, 200]], upper: [[201 - 2 * dirty_percent, 200]] },
])) : input.bounds;
const pigment = legacy ? input.swatches.orange.rgb : [237, 27, 36];
const brown = legacy ? input.swatches.brown.rgb : [185, 122, 87];
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH });
try {
  const page = await browser.newPage();
  await page.route("http://swatches.test/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/") return route.fulfill({ contentType: "text/html", body: "<!doctype html>" });
    return route.fulfill({ path: join(root, path), contentType: path.endsWith(".wasm") ? "application/wasm" : "text/javascript" });
  });
  await page.goto("http://swatches.test/");
  const result = await page.evaluate(async ({ bounds, pigment, brown }) => {
    const api = await import("/index.js");
    await api.default();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 32;
    const ctx = canvas.getContext("2d", { colorSpace: "srgb", willReadFrequently: true });
    // A resolved paint may come from any material. Only uniform, opaque final pixels
    // identify a nominal stimulus in this research example.
    function identify(rgba) {
      if (!rgba.length || rgba[3] !== 255 || !rgba.every((v, i) => v === rgba[i % 4])) return null;
      const code = "#" + [...rgba.slice(0, 3)].map(v => v.toString(16).padStart(2, "0")).join("").toUpperCase();
      return bounds[code] ? code : null;
    }
    // Integer cross-products compare rational proportions, all denominators <= 304.
    function dominates(a, b) {
      const differences = bounds[a].lower.map(([p, n], i) => {
        const [q, m] = bounds[b].upper[i];
        return p * m - q * n;
      });
      return differences.every(v => v >= 0) && differences.some(v => v > 0);
    }
    function choose(frames) {
      const nominations = frames.map(frame => identify(frame.rgba));
      if (nominations.some(v => v === null)) return null;
      const index = nominations.findIndex((v, i) =>
        nominations.every((u, j) => i === j || dominates(v, u)));
      return index >= 0 && nominations.length > 1 ? frames[index].amount : null;
    }
    async function material(pigment, ground, lockedCoverage) {
      const c = api.colors();
      const amount = lockedCoverage ?? c.opacity("coverage", 0.5);
      const paint = c.fixed("pigment", pigment).on(c.surface("ground"), { opacity: amount });
      const program = await c.compile({ paint });
      return {
        render(amount) {
          const frame = program.resolve(lockedCoverage === undefined ? { ground, coverage: amount } : { ground });
          if (frame.state !== "ready") throw Error("Material did not resolve");
          const ink = frame.values.paint;
          if (ink.opacity !== (lockedCoverage ?? amount) || !pigment.every((v,i) => v === ink.rgb[i])) throw Error("Fixed paint changed");
          ctx.fillStyle = `rgb(${frame.context.ground.join(" ")})`;
          ctx.fillRect(0,0,canvas.width,canvas.height);
          ctx.fillStyle = ink.css;
          ctx.fillRect(0,0,canvas.width,canvas.height);
          return { amount: ink.opacity, rgba: ctx.getImageData(0,0,canvas.width,canvas.height).data };
        },
        dispose() { program.dispose(); },
      };
    }
    const ground = brown.map((v,i) => 2*v-pigment[i]);
    const first = await material(pigment, ground), second = await material(brown, pigment);
    const fixed = await material(pigment, ground, 0.5);
    try {
      const half = first.render(0.5), full = first.render(1), intermediate = first.render(0.75);
      const mixed = { ...full, rgba: full.rgba.slice() };
      mixed.rgba[0]--;
      return {
        pixels: full.rgba.length/4, pigment, ground,
        half: identify(half.rgba), full: identify(full.rgba),
        selected: choose([half,full]), reversed: choose([full,half]),
        otherMaterial: choose([second.render(0), second.render(1)]),
        unmeasured: choose([half,intermediate]), mixed: choose([half,mixed]),
        equal: choose([full,full]), fixed: choose([fixed.render(0.5)]), fixedRgb: identify(fixed.render(0.5).rgba),
        actualHalf: [...half.rgba.slice(0,4)],
      };
    } finally { first.dispose(); second.dispose(); fixed.dispose(); }
  }, { bounds, pigment, brown });

  assert.equal(result.half, "#B97A57");
  assert.equal(result.fixedRgb, result.half);
  assert.equal(result.full, toCode(pigment));
  assert.equal(result.selected, 1);
  assert.equal(result.reversed, 1);
  assert.equal(result.otherMaterial, 0);
  for (const key of ["unmeasured", "mixed", "equal", "fixed"]) assert.equal(result[key], null);
  // Preserve the original research command's RGB array output.
  const report = legacy ? { ...result, half: brown, full: pigment, nonuniform: result.mixed, same: result.equal } : result;
  console.log(JSON.stringify({ version: requireConsumer("@labpics/colors/package.json").version,
    browser: browser.version(), ...report }, null, 2));
} finally { await browser.close(); }
