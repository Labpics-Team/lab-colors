// Run from a consumer with @labpics/colors and playwright-core installed.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";

const consumer = createRequire(join(process.cwd(), "package.json"));
const { chromium } = consumer("playwright-core");
const manifest = consumer.resolve("@labpics/colors/package.json");
const { swatches } = JSON.parse(await readFile(process.argv[2], "utf8"));
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH });

try {
  const page = await browser.newPage();
  // Serve only the installed package's modules and WASM inside this browser session.
  await page.route("http://swatches.test/**", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/") return route.fulfill({ contentType: "text/html", body: "<!doctype html>" });
    const contentType = path.endsWith(".wasm") ? "application/wasm" : "text/javascript";
    return route.fulfill({ path: join(dirname(manifest), path), contentType });
  });
  await page.goto("http://swatches.test/");

  const result = await page.evaluate(async (observations) => {
    const api = await import("/index.js");
    await api.default();
    const pigment = observations.orange.rgb;
    const ground = observations.brown.rgb.map((channel, i) => 2 * channel - pigment[i]);
    const c = api.colors();
    const amount = c.opacity("amount", 0.5);
    const paint = c.fixed("pigment", pigment).on(c.surface("ground"), { opacity: amount });
    const program = await c.compile({ paint });
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 32;
    const ctx = canvas.getContext("2d", { colorSpace: "srgb", willReadFrequently: true });

    function render(amount) {
      const frame = program.resolve({ ground, amount });
      if (frame.state !== "ready") throw Error("Material did not resolve");
      const value = frame.values.paint;
      if (!pigment.every((channel, i) => value.rgb[i] === channel) || value.opacity !== amount) {
        throw Error("Fixed pigment or requested opacity changed");
      }
      ctx.fillStyle = `rgb(${frame.context.ground.join(" ")})`;
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.fillStyle = value.css;
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      return { amount, rgba: ctx.getImageData(0, 0, canvas.width, canvas.height).data };
    }

    function observation(frame) {
      return Object.values(observations).find(({ rgb }) =>
        frame.rgba.every((v, i) => v === (i % 4 === 3 ? 255 : rgb[i % 4])));
    }

    function choose(left, right) {
      const a = observation(left);
      const b = observation(right);
      if (!a || !b) return null;
      // A rounded percentage has a half-point uncertainty on each side.
      if (a.dirty_percent + 0.5 < b.dirty_percent - 0.5) return left.amount;
      if (b.dirty_percent + 0.5 < a.dirty_percent - 0.5) return right.amount;
      return null;
    }

    try {
      const ordinary = render(0.5);
      const opaque = render(1);
      const unknown = render(0.75);
      const mixed = { ...opaque, rgba: opaque.rgba.slice() };
      mixed.rgba[0] -= 1;
      return {
        ground, pigment, pixels: opaque.rgba.length / 4,
        half: observation(ordinary)?.rgb, full: observation(opaque)?.rgb,
        selected: choose(ordinary, opaque), reversed: choose(opaque, ordinary),
        unmeasured: choose(ordinary, unknown), nonuniform: choose(ordinary, mixed), same: choose(ordinary, ordinary),
      };
    } finally {
      program.dispose();
    }
  }, swatches);
  assert.deepEqual(result.half, swatches.brown.rgb);
  assert.deepEqual(result.full, swatches.orange.rgb);
  assert.equal(result.selected, 1);
  assert.equal(result.reversed, 1);
  assert.equal(result.unmeasured, null);
  assert.equal(result.nonuniform, null);
  assert.equal(result.same, null);
  console.log(JSON.stringify({ version: consumer("@labpics/colors/package.json").version, browser: browser.version(), ...result }, null, 2));
} finally {
  await browser.close();
}
