// Run from a clean npm consumer. The material file is produced from the thesis PDF.
import assert from "node:assert/strict";
import {readFile, writeFile} from "node:fs/promises";
import {createRequire} from "node:module";
import {dirname, join, resolve, sep} from "node:path";

const material = JSON.parse(await readFile(process.argv[2], "utf8"));
const consumer = createRequire(join(process.cwd(), "package.json"));
const {chromium} = consumer("playwright-core");
const sdk = dirname(consumer.resolve("@labpics/colors/package.json"));
const browser = await chromium.launch({channel: "chrome", executablePath: process.env.CHROME_PATH,
  args: ["--force-color-profile=srgb"]});
try {
  const page = await browser.newPage();
  await page.route("http://reference.test/**", async route => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/") return route.fulfill({contentType: "text/html", body: "<!doctype html>"});
    const target = resolve(sdk, "." + path);
    if (!target.startsWith(sdk + sep)) return route.abort();
    return route.fulfill({path: target, contentType: path.endsWith(".wasm") ? "application/wasm" : "text/javascript"});
  });
  await page.goto("http://reference.test/");
  const {report, images} = await page.evaluate(async ({source, targets, colors: rgb, figures, joint}) => {
    const {colors} = await import("/index.js");
    const c = colors();
    // One common translucent glaze turns a white substrate into the study's
    // yellow display proxy. Both the substrate and glaze remain fixed.
    const pigment = rgb["Light Yellow"].map((v, i) => 2*v - rgb.White[i]);
    if (pigment.some(v => v < 0 || v > 255)) throw Error("Half-cover glaze is outside sRGB8");
    const amount = c.opacity("amount", 0.5);
    const material = c.fixed("glaze", pigment).on(c.surface("base"), {opacity: amount});
    const carmine = c.fixed("carmine", rgb.Carmine).on(c.surface("paper"));
    const graph = await c.compile({material, carmine});
    const chip = new OffscreenCanvas(1, 1).getContext("2d", {willReadFrequently: true});
    const canvas = document.createElement("canvas");
    canvas.width = 200;
    canvas.height = 360;
    const ctx = canvas.getContext("2d", {colorSpace: "srgb", willReadFrequently: true});
    const css = value => "rgb(" + value.join(" ") + ")";
    const report = [], images = [];

    function command(coverage) {
      const frame = graph.resolve({amount: coverage, base: rgb.White, paper: rgb.Grey_BG});
      if (frame.state !== "ready") throw Error("The declared paint did not resolve");
      chip.fillStyle = css(frame.context.base);
      chip.fillRect(0, 0, 1, 1);
      chip.fillStyle = frame.values.material.css;
      chip.fillRect(0, 0, 1, 1);
      const composite = Array.from(chip.getImageData(0, 0, 1, 1).data).slice(0, 3);
      return {composite, anchor: frame.values.carmine.rgb, rgb: frame.values.material.rgb,
        opacity: frame.values.material.opacity, fieldAssessment: frame.cleanliness.status};
    }
    async function render(shape, upperEditable, ink, variant) {
      let editable = css(variant.composite ?? variant);
      let fill = "";
      if (variant.composite) {
        editable = "url(#glaze)";
        fill = '<defs><pattern id="glaze" width="1" height="1" patternUnits="userSpaceOnUse" shape-rendering="crispEdges">' +
          '<rect width="1" height="1" fill="' + css(variant.base ?? rgb.White) + '"/>' +
          '<rect width="1" height="1" fill="' + css(variant.rgb) + '" opacity="' + variant.opacity +
          '"/></pattern></defs>';
      }
      const markup = figures[shape].replace(">", ">" + fill)
        .replaceAll("UPPER", upperEditable ? editable : css(ink))
        .replaceAll("LOWER", upperEditable ? css(ink) : editable);
      const url = URL.createObjectURL(new Blob([markup], {type: "image/svg+xml"}));
      try {
        const picture = new Image();
        picture.src = url;
        await picture.decode();
        ctx.fillStyle = css(rgb.Grey_BG);
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(picture, 0, 0);
        return ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      } finally {
        URL.revokeObjectURL(url);
      }
    }
    function select(variants, studyDecision) {
      if (studyDecision !== "select" || variants.length !== 2) return;
      const matches = (cmd, expected) => cmd.composite.every((v, i) => v === expected[i]);
      const original = variants.find(cmd => matches(cmd, rgb["Light Yellow"]));
      const replacement = variants.find(cmd => matches(cmd, rgb.White));
      if (original && replacement) return replacement;
    }
    try {
      const before = command(0.5), between = command(0.25);
      const alternatives = [before, command(0)];
      const chosen = select(alternatives, joint);
      if (!chosen || select([...alternatives].reverse(), joint) !== chosen ||
          select([before, between], joint) || select(alternatives, "unavailable")) {
        throw Error("Unsupported source comparison or material state");
      }
      await render(source, true, before.anchor, before);
      images.push([source + "-reference", canvas.toDataURL("image/png")]);
      for (const shape of targets) for (const upperEditable of [true, false]) {
        const ordinary = await render(shape, upperEditable, before.anchor, before);
        if (upperEditable) images.push([shape + "-before", canvas.toDataURL("image/png")]);
        const half = await render(shape, upperEditable, between.anchor, between);
        const result = await render(shape, upperEditable, chosen.anchor, chosen);
        if (upperEditable) images.push([shape + "-after", canvas.toDataURL("image/png")]);
        const solid = color => ({composite: color, base: color, rgb: color, opacity: 1});
        const direct = await render(shape, upperEditable, rgb.Carmine, solid(rgb.White));
        const directBefore = await render(shape, upperEditable, rgb.Carmine, solid(rgb["Light Yellow"]));
        const flat = await render(shape, upperEditable, rgb.Carmine, rgb.White);
        let changed = 0, disagreements = 0, beforeDisagreements = 0, flatDifferences = 0, anchorPixels = 0, changedAnchors = 0, intermediateNew = 0;
        for (let i = 0; i < result.length; i += 4) {
          const same = (a, b) => a[i] === b[i] && a[i+1] === b[i+1] && a[i+2] === b[i+2];
          if (!same(ordinary, result)) changed += 1;
          if (!same(result, direct)) disagreements += 1;
          if (!same(ordinary, directBefore)) beforeDisagreements += 1;
          if (!same(result, flat)) flatDifferences += 1;
          if (!same(ordinary, half) && !same(half, result)) intermediateNew += 1;
          if (rgb.Carmine.every((v, j) => ordinary[i+j] === v)) {
            anchorPixels += 1;
            if (!same(ordinary, result)) changedAnchors += 1;
          }
        }
        report.push({shape, upperEditable, changed, disagreements, beforeDisagreements, flatDifferences,
          anchorPixels, changedAnchors, intermediateNew});
      }
      return {report: {before, between, chosen, fields: report}, images};
    } finally {
      graph.dispose();
    }
  }, material);
  assert.equal(material.joint, "select");
  assert.equal(material.joint_with_warmth, "no-supported-change");
  assert.equal(material.reversed_uses, "select");
  assert.equal(material.with_incompatible_use, "no-supported-change");
  assert.equal(material.unknown_shape, "unavailable");
  assert.equal(material.intermediate_paint, "unavailable");
  assert.equal(report.before.opacity, 0.5);
  assert.equal(report.chosen.opacity, 0);
  assert.equal(report.chosen.fieldAssessment, "not-assessed");
  assert.deepEqual(report.before.composite, material.colors["Light Yellow"]);
  assert.deepEqual(report.chosen.composite, material.colors.White);
  assert.deepEqual(report.chosen.rgb, report.before.rgb);
  for (const row of report.fields) {
    assert.equal(row.disagreements, 0);
    assert.equal(row.beforeDisagreements, 0);
    assert.equal(row.changedAnchors, 0);
    assert.ok(row.changed && row.anchorPixels && row.intermediateNew);
  }
  if (process.argv[3]) for (const [name, data] of images) {
    await writeFile(join(process.argv[3], name + ".png"), Buffer.from(data.split(",")[1], "base64"), {flag: "wx"});
  }
  console.log(JSON.stringify({version: consumer("@labpics/colors/package.json").version, browser: browser.version(),
    eligible: material.joint, withWarmth: material.joint_with_warmth, incompatible: material.with_incompatible_use,
    unknown: material.unknown_shape, intermediateSupport: material.intermediate_paint,
    figureAreas: material.figure_areas, ...report}, null, 2));
} finally {
  await browser.close();
}
