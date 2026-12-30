import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import init from "@labpics/colors";
import { createReleaseColors, defaultBrand, materials, surfaces } from "./theme.js";
import { build, packageAssets, serve } from "./run.mjs";

const { positionals, values: { "source-sha": expectedSource } } = parseArgs({
  allowPositionals: true, options: { "source-sha": { type: "string" } },
});
assert(positionals.length <= 1, "Usage: bun verify.mjs [--source-sha FULL_GIT_SHA] [PACKAGE.tgz]");
const [tarball] = positionals;
const readPackage = specifier => readFile(new URL(import.meta.resolve(specifier)));
const json = bytes => JSON.parse(bytes.toString());
const sha256 = bytes => new Bun.CryptoHasher("sha256").update(bytes).digest("hex");
const name = "@labpics/colors";
const wasmName = "labcolors_bg.wasm";
const wasmPath = `pkg/${wasmName}`;
const manifest = json(await readFile(new URL("./package.json", import.meta.url)));
const installed = json(await readPackage(`${name}/package.json`));
const metadata = json(await readPackage(`${name}/build-metadata.json`));
const wasm = await readFile(packageAssets[`colors/${wasmPath}`]);
assert.match(metadata.sourceSha, /^[\da-f]{40}$/);
if (expectedSource !== undefined) assert.equal(metadata.sourceSha, expectedSource, "Installed source does not match the requested SHA");
const runtime = metadata.wasm.find(entry => entry.role === "runtime" && entry.path === wasmPath);
assert.equal(installed.name, name);
assert.equal(metadata.package.name, installed.name);
assert.equal(metadata.package.version, installed.version);
assert.equal(runtime?.sha256, sha256(wasm), "Installed WASM differs from its build metadata");
assert.equal(runtime.bytes, wasm.length, "Installed WASM size differs from its build metadata");
let tarballSha256;
if (tarball !== undefined) {
  const bytes = await readFile(tarball);
  tarballSha256 = sha256(bytes);
  const files = await new Bun.Archive(Bun.gunzipSync(bytes)).files();
  // Start from the installation: a partial tarball must not qualify a different JS bundle.
  const pkgDir = fileURLToPath(new URL(".", import.meta.resolve(`${name}/package.json`)));
  for await (const path of new Bun.Glob("**/*").scan({ cwd: pkgDir, dot: true, onlyFiles: true })) {
    const key = `package/${path.replaceAll("\\", "/")}`;
    const archived = files.get(key);
    assert(archived, `Candidate is missing installed file: ${key}`);
    const contents = await readFile(join(pkgDir, path));
    assert(contents.equals(Buffer.from(await archived.arrayBuffer())), `Installed file differs from candidate: ${key}`);
    files.delete(key);
  }
  assert.deepEqual([...files.keys()], [], "Candidate contains files missing from the installation");
} else {
  assert.equal(installed.version, manifest.dependencies[name], "Pass the built .tgz to verify an installed prerelease candidate");
}
const radixVersion = json(await readPackage("@radix-ui/themes/package.json")).version;
assert.equal(radixVersion, manifest.dependencies["@radix-ui/themes"]);
const assets = { [`colors/${wasmPath}`]: runtime.sha256, "radix.css": sha256(await readFile(packageAssets["radix.css"])) };
const report = { status: "running", installedMeta: metadata, tarballSha256, radixVersion, assets, frames: {}, failures: [] };
const evidence = new URL("./evidence/", import.meta.url);
await mkdir(evidence, { recursive: true });
const directory = await mkdtemp(new URL(`${metadata.sourceSha.slice(0, 8)}-${runtime.sha256.slice(0, 12)}-`, evidence));
console.log(`Radix evidence: ${directory}`);

const viewport = { width: 1180, height: 740 };
const browserErrors = [];
const viewOptions = {
  ...viewport,
  backend: { type: "chrome", url: false, argv: ["--force-color-profile=srgb", "--force-device-scale-factor=1"] },
  console(level, ...values) { if (level === "error") browserErrors.push(values); },
};
const themeSelector = "#release-theme";
const page = (view, fn, ...data) => view.evaluate(`(${fn})(${data.map(x => JSON.stringify(x)).join(",")})`);

// Register before a click. A timeout is a failure, never a paint barrier.
function observe(predicate, selector, attribute, expected, assign) {
  const pending = new Promise((resolve, reject) => {
    const handle = () => {
      const root = document.querySelector("#release-theme");
      const status = root?.dataset.status;
      const fatal = document.querySelector('[role="alert"]');
      if (fatal || status && status !== "Ready" && status !== "Loading") return finish(reject, new Error(fatal?.textContent ?? status));
      if (predicate === "settled" && ["exact", "unfinished", "stock"].includes(root?.dataset.paint) && status === "Ready") return finish(resolve);
      if (predicate === "attr" && document.querySelector(selector)?.getAttribute(attribute) === expected) return finish(resolve);
      if (predicate === "removed" && !document.querySelector(selector)) return finish(resolve);
    };
    const observer = new MutationObserver(handle);
    const timeout = setTimeout(() => finish(reject, new Error(`No ${predicate} for ${selector}/${attribute}: ${expected}`)), 12000);
    function finish(fn, value) { clearTimeout(timeout); observer.disconnect(); fn(value); }
    observer.observe(document.documentElement, { attributes: true, childList: true, subtree: true });
    handle();
  });
  if (!assign) return pending;
  window.expectedTransition = pending;
  pending.catch(() => {}); // awaited after CDP input; don't race it to unhandled rejection
}
const settled = view => page(view, observe, "settled", themeSelector, "data-paint", null, false);
const frames = view => view.evaluate("new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))");
async function click(view, control, attribute, expected, selector = themeSelector) {
  await page(view, observe, "attr", selector, attribute, expected, true);
  const start = performance.now();
  if (control === "#brand") {
    await page(view, value => {
      const input = document.querySelector("#brand");
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, value);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    }, expected);
  } else await view.click(control, { timeout: 5000 });
  await view.evaluate("window.expectedTransition");
  return Math.round(performance.now() - start);
}

async function browserAssets(expected) {
  const result = {};
  for (const key of Object.keys(expected)) {
    const path = `/${key}`;
    const request = performance.getEntriesByType("resource").find(entry => new URL(entry.name).pathname === path);
    if (request?.responseStatus !== 200) throw new Error(`Page did not load ${key}`);
    const response = await fetch(path);
    if (!response.ok) throw new Error(`HTTP ${response.status}: ${key}`);
    const bytes = await response.arrayBuffer();
    if (request.decodedBodySize !== bytes.byteLength) throw new Error(`Loaded ${key} size differs from readback`);
    result[key] = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)), byte => byte.toString(16).padStart(2, "0")).join("");
  }
  return result;
}

function readFrame() {
  const elements = {
    canvas: "#release-theme", panel: "#approval-panel", button: "#release-button", panelLink: "#release-link",
    pageLink: "#canvas-link", line: "#release-separator", warning: "#warning-callout", passed: "#passed-callout",
    neutral: "#neutral-control", popover: "#approval-popover", confirm: "#confirm-button",
    panelHeading: "#approval-panel h2", panelDetail: "#approval-panel p.rt-Text",
  };
  const paints = {};
  function inspect(element, key) {
    const css = getComputedStyle(element), bounds = element.getBoundingClientRect();
    const background = key === "panel" ? getComputedStyle(element, "::before").backgroundColor : css.backgroundColor;
    const read = k => css.getPropertyValue(k).trim();
    const point = key === "canvas" ? [8, 8] : key === "panel" ? [Math.ceil(bounds.left + 20), Math.ceil(bounds.top + 12)]
      : [Math.floor(bounds.right - 12), Math.floor((bounds.top + bounds.bottom) / 2)];
    return { background, color: css.color, outline: css.outlineColor, filter: css.filter, opacity: css.opacity,
      className: element.className, accent: element.getAttribute("data-accent-color"), point,
      bounds: { left: bounds.left, right: bounds.right, top: bounds.top, bottom: bounds.bottom },
      active: element.matches(":active"), hover: element.matches(":hover"), focusVisible: element.matches(":focus-visible"),
      variables: Object.fromEntries(["--accent-9", "--accent-10", "--accent-contrast", "--accent-a3", "--accent-a6", "--accent-a11", "--focus-8", "--indigo-9", "--color-panel", "--lc-solid"].map(k => [k, read(k)])),
    };
  }
  for (const [key, selector] of Object.entries(elements)) {
    const el = document.querySelector(selector);
    if (el) paints[key] = inspect(el, key);
  }
  const root = document.querySelector("#release-theme");
  const css = getComputedStyle(root);
  const emitted = Object.fromEntries(Array.from(css).filter(key => key.startsWith("--lc-"))
    .map(key => [key, css.getPropertyValue(key).trim()]));
  return {
    paints, emitted, settings: { ...root.dataset },
    popoverInScope: root.contains(document.querySelector("#approval-popover")),
  };
}
function pixFromScreenshot(base64, coords, area, ink) {
  return (async () => {
    const image = new Image();
    image.src = "data:image/png;base64," + base64;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = image.width; canvas.height = image.height;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    context.drawImage(image, 0, 0);
    const points = Object.fromEntries(Object.entries(coords).map(([key, [x, y]]) => [key, Array.from(context.getImageData(x, y, 1, 1).data).slice(0, 3)]));
    const swatches = {};
    let pressed;
    for (const [key, bounds] of Object.entries(area)) {
      const { left, right, top, bottom } = bounds;
      const x = Math.ceil(left + 5), y = Math.ceil(top + 5);
      const pixels = context.getImageData(x, y, Math.floor(right - left - 10), Math.floor(bottom - top - 10)).data;
      const counts = new Map();
      for (let i = 0; i < pixels.length; i += 4) {
        const channels = Array.from(pixels.subarray(i, i + 3)).join(",");
        counts.set(channels, 1 + (counts.get(channels) ?? 0));
      }
      swatches[key] = [...counts].sort((a, b) => b[1] - a[1]).slice(0, 12);
      points[key] = swatches[key][0][0].split(",").map(Number);
      if (key === "button" && ink) {
        const inkPixels = counts.get(ink.join(",")) ?? 0;
        if (!inkPixels) throw new Error(`No intact ${ink} glyph pixels in the original pressed button`);
        pressed = { fill: points[key], ink, inkPixels };
      }
    }
    return { points, swatches, pressed };
  })();
}
const setPoints = { canvas: true, panel: true, button: true, line: true, warning: true, passed: true, popover: true, confirm: true };
// A common antialiasing shade is not necessarily the solid glyph ink. Identify
// that ink with a second exposure under the very same button filter; it must
// also occur in the untouched screenshot.
async function pressedInk(view, name, point) {
  const previous = await page(view, () => {
    const { style } = document.querySelector("#release-button");
    const saved = [style.getPropertyValue("background-color"), style.getPropertyPriority("background-color")];
    style.setProperty("background-color", "currentColor", "important");
    return saved;
  });
  try {
    await frames(view);
    const png = await view.screenshot({ encoding: "buffer" });
    await writeFile(join(directory, `${name}-ink-reference.png`), png);
    const { points } = await page(view, pixFromScreenshot, png.toString("base64"), { ink: point }, {});
    return points.ink;
  } finally {
    await page(view, ([value, priority]) => document.querySelector("#release-button").style.setProperty("background-color", value, priority), previous);
  }
}
async function capture(view, name, shot = true) {
  await frames(view);
  const info = await page(view, readFrame);
  if (shot) {
    const png = await view.screenshot({ encoding: "buffer" });
    const points = Object.fromEntries(Object.entries(info.paints).filter(([k]) => setPoints[k]).map(([k, value]) => [k, value.point]));
    await writeFile(join(directory, `${name}.png`), png);
    const buttonAreas = Object.fromEntries(["button", "confirm"].filter(key => info.paints[key]).map(key => [key, info.paints[key].bounds]));
    const ink = info.paints.button.active ? await pressedInk(view, name, info.paints.button.point) : null;
    info.pixels = await page(view, pixFromScreenshot, png.toString("base64"), points, buttonAreas, ink);
  }
  report.frames[name] = info;
  return info;
}
const cssColor = (view, value) => page(view, (css) => {
  const s = document.createElement("span");
  s.style.color = css;
  document.body.append(s);
  const color = getComputedStyle(s).color;
  s.remove();
  return color;
}, value);
const numbers = css => css.match(/[\d.]+/g).map(Number);
const over = (fg, bg) => bg.slice(0, 3).map((x, i) => Math.round(x * (1 - (fg[3] ?? 1)) + fg[i] * (fg[3] ?? 1)));
const linear = x => x / 255 <= 0.04045 ? x / 255 / 12.92 : ((x / 255 + 0.055) / 1.055) ** 2.4;
const luminance = rgb => [0.2126, 0.7152, 0.0722].reduce((sum, weight, i) => sum + weight * linear(rgb[i]), 0);
function contrast(a, b) { const lev = [luminance(a), luminance(b)].sort((a, b) => b - a); return (lev[0] + 0.05) / (lev[1] + 0.05); }
function check(name, condition, details) { if (!condition) report.failures.push({ name, details }); }
function samePixel(frame, key, expected) {
  const actual = frame.pixels.points[key];
  check(`${key}: pixel composites as expected`, actual.every((x, i) => Math.abs(x - expected[i]) <= 1), { actual, expected });
}
async function validatePaints(view, tag, record, state = "rest") {
  const { paints: p, emitted: e } = record;
  const matches = {
    "canvas.background": "--lc-canvas", "panel.background": "--lc-panel", "button.background": state === "rest" ? "--lc-solid" : "--lc-hover",
    "button.color": "--lc-on-solid", "panelLink.color": "--lc-link", "pageLink.color": "--lc-link-on-canvas",
    "line.background": "--lc-separator", "warning.background": "--lc-soft-warning", "warning.color": "--lc-soft-ink-warning",
    "passed.background": "--lc-soft-passed", "passed.color": "--lc-soft-ink-passed",
  };
  for (const [key, token] of Object.entries(matches)) {
    const [which, prop] = key.split(".");
    const color = await cssColor(view, e[token]);
    check(`${tag}.${key} maps to ${token}`, p[which][prop] === color, { actual: p[which][prop], color });
  }
  for (const [which, classes] of Object.entries({ button: "rt-BaseButton", panel: "rt-Card", warning: "rt-CalloutRoot", passed: "rt-CalloutRoot", panelLink: "rt-Link", line: "rt-Separator" })) {
    check(`${tag}.${which} is a Radix component`, p[which].className.includes(classes), p[which].className);
  }
  for (const key of ["canvas", "panel", "button", "line", "warning", "passed"]) {
    const base = key === "canvas" ? numbers(p.canvas.background) : numbers(p.panel.background);
    samePixel(record, key, over(numbers(p[key].background), base));
  }
  const rgb = property => numbers(property).slice(0, 3);
  record.ratios = {
    buttonText: contrast(rgb(p.button.color), rgb(p.button.background)),
    buttonUI: contrast(rgb(p.button.background), rgb(p.panel.background)),
    hoverText: contrast(rgb(p.button.color), numbers(e["--lc-hover"])),
    linkOnPanel: contrast(rgb(p.panelLink.color), rgb(p.panel.background)),
    linkOnCanvas: contrast(rgb(p.pageLink.color), rgb(p.canvas.background)),
    panelHeading: contrast(rgb(p.panelHeading.color), rgb(p.panel.background)),
    panelDetail: contrast(rgb(p.panelDetail.color), rgb(p.panel.background)),
    warnText: contrast(rgb(p.warning.color), record.pixels.points.warning),
    passedText: contrast(rgb(p.passed.color), record.pixels.points.passed),
  };
  for (const [key, value] of Object.entries(record.ratios)) check(`${tag}.${key} WCAG ratio`, value >= (key === "buttonUI" ? 3 : 4.5), value);
  const opacity = materials[record.settings.material];
  check(`${tag}.alpha retained`, numbers(p.warning.background)[3] === opacity && numbers(p.passed.background)[3] === opacity && numbers(p.line.background)[3] === 0.28, p);
  check(`${tag}.rest and hover distinct`, e["--lc-solid"] !== e["--lc-hover"], { rest: e["--lc-solid"], hover: e["--lc-hover"] });
}
async function pointer(view, operation) {
  const [x, y] = await page(view, () => {
    const { left, top, width, height } = document.querySelector("#release-button").getBoundingClientRect();
    return [Math.floor(left + width / 2), Math.floor(top + height / 2)];
  });
  await view.cdp("Input.dispatchMouseEvent", { type: operation, x, y, button: operation === "mouseMoved" ? "none" : "left", buttons: operation === "mousePressed" ? 1 : 0, clickCount: 1 });
}
function measurePressed(record) {
  const { ink, fill } = record.pixels.pressed;
  record.pressedTextContrast = contrast(ink, fill);
}
async function checkPressed(view, tag) {
  await pointer(view, "mouseMoved");
  await pointer(view, "mousePressed");
  const pressed = await capture(view, tag);
  assert(pressed.paints.button.active);
  measurePressed(pressed);
  const { fill, ink } = pressed.pixels.pressed;
  assert.deepEqual([fill, ink], [pressed.paints.button.background, pressed.paints.button.color].map(numbers), "Pressed pixels differ from the authored fill or text");
  check(`${tag} keeps the authored paint on pointer-down`, pressed.paints.button.filter === "none" && pressed.pressedTextContrast >= 4.5, pressed.pressedTextContrast);
  return pressed;
}
const swatch = hex => hex.replace(/^#/, "").match(/../g).map(v => parseInt(v, 16));

let server, staticModel;
try {
  await build();
  server = await serve();
  await using live = new Bun.WebView(viewOptions);
  await live.navigate(server.url.href);
  await settled(live);
  report.browser = await live.evaluate("({ userAgent: navigator.userAgent, dpr: devicePixelRatio, assets: performance.getEntriesByType('resource').map(r=>({url:new URL(r.name).pathname,bytes:r.decodedBodySize,status:r.responseStatus})) })");
  report.browser.assetSha256 = await page(live, browserAssets, assets);
  assert.deepEqual(report.browser.assetSha256, assets, "Chrome loaded different CSS or WASM from the installed package");
  const light = await capture(live, "light");
  await validatePaints(live, "light", light);
  for (let i = 0; i < 7 && !await live.evaluate("document.activeElement.id === 'release-button'"); i++) await live.press("Tab");
  const focus = await capture(live, "light-focus", false);
  check("keyboard focuses release Button with the aliased --focus-8", focus.paints.button.focusVisible && focus.paints.button.outline === await cssColor(live, light.emitted["--lc-focus"]), focus.paints.button);
  await page(live, () => document.activeElement.blur());

  await pointer(live, "mouseMoved");
  const hover = await capture(live, "light-hover");
  await validatePaints(live, "light-hover", hover, "hover");
  await checkPressed(live, "light-pressed");
  await page(live, observe, "attr", "#approval-popover", "id", "approval-popover", true);
  await pointer(live, "mouseReleased");
  await live.evaluate("window.expectedTransition");
  await page(live, async () => {
    const panel = document.querySelector("#approval-popover");
    await Promise.all(panel.getAnimations({ subtree: true }).map(animation => animation.finished));
  });
  const portal = await capture(live, "light-popover");
  check("genuine Popover in scope adopts both paints", portal.popoverInScope && portal.paints.popover.background === light.paints.panel.background && portal.paints.confirm.background === light.paints.button.background, portal.paints);
  samePixel(portal, "popover", numbers(light.paints.panel.background));
  samePixel(portal, "confirm", numbers(light.paints.button.background));
  await click(live, "#confirm-button", "data-approved", "true");
  await page(live, observe, "removed", "#approval-popover", null, null, false);

  const lightTint = { ...surfaces.light, ...surfaces.tinted }, darkTint = { ...surfaces.dark, ...surfaces.tinted };
  const steps = [["light-tint", "#toggle-surface", "data-tinted", "true", lightTint],
    ["dark-tint-from-light", "#toggle-appearance", "data-appearance", "dark", darkTint],
    ["dark", "#toggle-surface", "data-tinted", "false", surfaces.dark],
    ["dark-tint", "#toggle-surface", "data-tinted", "true", darkTint],
    ["dark-tint-rebrand", "#brand", "data-brand", "#ac2966", darkTint],
    ["light-tint-rebrand", "#toggle-appearance", "data-appearance", "light", lightTint],
    ["dark-tint-roundtrip", "#toggle-appearance", "data-appearance", "dark", darkTint],
    ["dark-rebrand", "#toggle-surface", "data-tinted", "false", surfaces.dark],
    ["light-rebrand", "#toggle-appearance", "data-appearance", "light", surfaces.light],
    ["light-roundtrip", "#reset-settings", "data-brand", defaultBrand, surfaces.light]];
  console.log("RADIX_STATES begin");
  for (const [key, control, attribute, value, context] of steps) {
    const toCommitted = await click(live, control, attribute, value);
    const first = await page(live, readFrame);
    const beforeSettled = performance.now();
    await settled(live);
    const remainingToSettled = Math.round(performance.now() - beforeSettled);
    const info = await capture(live, key);
    info.time = { toCommitted, remainingToSettled };
    info.firstReadback = first.paints.button.background;
    await validatePaints(live, key, info);
    check(`${key} contextual surface actually painted`, Bun.deepEquals(info.pixels.points.panel, swatch(context["lc-panel"])) && Bun.deepEquals(info.pixels.points.canvas, swatch(context["lc-canvas"])), info.pixels.points);
    await click(live, "#toggle-material", "data-material", "dense");
    await settled(live);
    const dense = await capture(live, key + "-dense");
    await validatePaints(live, key + "-dense", dense);
    check(`${key} material changes painted status`, !Bun.deepEquals(info.pixels.points.warning, dense.pixels.points.warning), null);
    await click(live, "#toggle-material", "data-material", "sheer");
    await settled(live);
    console.log(`RADIX_STATE ${key} ${toCommitted}ms ${info.settings.paint}`);
  }
  const tinted = report.frames["dark-tint"], brand = report.frames["dark-tint-rebrand"];
  check("tint alone keeps canvas and edits panel and status output", tinted.paints.canvas.background === report.frames.dark.paints.canvas.background && tinted.paints.panel.background !== report.frames.dark.paints.panel.background && tinted.paints.passed.background !== report.frames.dark.paints.passed.background, null);
  check("rebrand changes button, not panel or independent semantic CSS", tinted.paints.button.background !== brand.paints.button.background && ["canvas", "panel", "passed", "warning", "neutral"].every(key => ["background", "color"].every(prop => tinted.paints[key][prop] === brand.paints[key][prop])), null);
  check("exact emitted frame restored on roundtrip", Bun.deepEquals(light.emitted, report.frames["light-roundtrip"].emitted), null);
  const orchard = report.frames["light-rebrand"];
  await click(live, "#brand", "data-brand", "#ac2966");
  await settled(live);
  const fixedPress = await checkPressed(live, "light-rebrand-pressed");

  await using stock = new Bun.WebView(viewOptions);
  await stock.navigate(new URL("/?stock", server.url).href);
  await settled(stock);
  const baseline = await capture(stock, "stock-light");
  check("stock neutral control is unchanged", baseline.paints.neutral.background === light.paints.neutral.background && baseline.paints.neutral.color === light.paints.neutral.color, null);
  check("stock paints actually differ", baseline.paints.button.background !== light.paints.button.background && baseline.paints.warning.background !== light.paints.warning.background, null);
  await click(stock, "#toggle-appearance", "data-appearance", "dark");
  await capture(stock, "stock-dark");
  report.naiveOverride = await page(stock, () => {
    const root = document.querySelector("#release-theme"), warn = document.querySelector("#warning-callout"), button = document.querySelector("#release-button");
    const read = () => [getComputedStyle(root).getPropertyValue("--accent-a3"), getComputedStyle(warn).backgroundColor, getComputedStyle(button).backgroundColor];
    const before = read();
    root.style.setProperty("--accent-a3", "#00aa33", "important");
    root.style.setProperty("--accent-9", "#00aa33", "important");
    return { before, after: read() };
  });
  check("generic root --accent-a3 does not reach explicit orange Callout", report.naiveOverride.before[1] === report.naiveOverride.after[1] && report.naiveOverride.before[2] !== report.naiveOverride.after[2], report.naiveOverride);

  await using unscoped = new Bun.WebView(viewOptions);
  await unscoped.navigate(new URL("/?unscoped-portal", server.url).href);
  await settled(unscoped);
  await click(unscoped, "#release-button", "id", "approval-popover", "#approval-popover");
  const unscopedFrame = await capture(unscoped, "unscoped-popover");
  check("default portal outside the app keeps stock paints", !unscopedFrame.popoverInScope && unscopedFrame.paints.confirm.background === baseline.paints.button.background && unscopedFrame.paints.confirm.variables["--lc-solid"] === "", unscopedFrame.paints);

  await using unfilteredControl = new Bun.WebView(viewOptions);
  await unfilteredControl.navigate(new URL("/?stock-press", server.url).href);
  await settled(unfilteredControl);
  assert.deepEqual(await page(unfilteredControl, browserAssets, assets), assets, "Stock-filter page loaded different CSS or WASM");
  // Match the approved button's label and geometry as well as its before-filter paint.
  await click(unfilteredControl, "#release-button", "id", "approval-popover", "#approval-popover");
  await click(unfilteredControl, "#confirm-button", "data-approved", "true");
  await page(unfilteredControl, observe, "removed", "#approval-popover", null, null, false);
  await click(unfilteredControl, "#brand", "data-brand", "#ac2966");
  await settled(unfilteredControl);
  await pointer(unfilteredControl, "mouseMoved");
  await pointer(unfilteredControl, "mousePressed");
  const stockPress = await capture(unfilteredControl, "stock-filter-rebrand-pressed");
  measurePressed(stockPress);
  for (const key of ["background", "color"]) assert.equal(stockPress.paints.button[key], fixedPress.paints.button[key], `The pressed controls differ before filtering: ${key}`);
  report.stockFilter = { before: fixedPress.pressedTextContrast, after: stockPress.pressedTextContrast,
    crossedTextThreshold: fixedPress.pressedTextContrast >= 4.5 && stockPress.pressedTextContrast < 4.5 };
  check("stock Radix filter changes the declared Orchard paint on pointer-down", stockPress.paints.button.active
    && stockPress.paints.button.filter !== "none" && orchard.ratios.hoverText >= 4.5
    && !Bun.deepEquals(stockPress.pixels.pressed.fill, fixedPress.pixels.pressed.fill)
    && !Bun.deepEquals(stockPress.pixels.pressed.ink, fixedPress.pixels.pressed.ink), report.stockFilter);
  assert.deepEqual(browserErrors, []);

  await init({ module_or_path: wasm });
  staticModel = await createReleaseColors();
  report.staticParity = {};
  for (const tag of ["light", ...steps.flatMap(([tag]) => [tag, tag + "-dense"])]) {
    const { appearance, tinted, brand, material } = report.frames[tag].settings;
    const staticFrame = staticModel.resolve({ surfaces: { ...surfaces[appearance], ...(tinted === "true" && surfaces.tinted) },
      palette: { brand }, materials: { tint: materials[material] } });
    assert(staticFrame.ok, `static ${tag} was not ready`);
    const liveFrame = report.frames[tag];
    report.staticParity[tag] = { optimality: staticFrame.frame.optimality, same: Bun.deepEquals(staticFrame.css, liveFrame.emitted),
      disagreements: Object.keys(staticFrame.css).filter(key => staticFrame.css[key] !== liveFrame.emitted[key]) };
    check(`static and settled browser CSS agree for ${tag}`, report.staticParity[tag].same, report.staticParity[tag].disagreements);
  }
  assert.equal(report.failures.length, 0, `Failed browser/property checks: ${report.failures.map(failure => failure.name).join(", ")}`);
  report.status = "passed";
  console.log(`RADIX_VERIFIED ${installed.version} ${metadata.sourceSha} ${runtime.sha256}: pressed contrast ${fixedPress.pressedTextContrast.toFixed(4)}:1, stock filter ${stockPress.pressedTextContrast.toFixed(4)}:1`);
} catch (error) {
  report.status = "failed";
  report.error = error.message;
  throw error;
} finally {
  staticModel?.dispose();
  server?.stop(true);
  await writeFile(join(directory, "browser-readback.json"), JSON.stringify(report, null, 2));
}
