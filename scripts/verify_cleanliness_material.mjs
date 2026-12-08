// From an external installation: node /path/to/this/script.mjs [local SDK directory].
import assert from "node:assert/strict";
import {createRequire} from "node:module";
import {dirname, join, resolve, sep} from "node:path";

const consumer = createRequire(join(process.cwd(), "package.json"));
const {chromium} = consumer("playwright-core");
const sdk = process.argv[2] ? resolve(process.argv[2]) : dirname(consumer.resolve("@labpics/colors/package.json"));
const browser = await chromium.launch({channel:"chrome", executablePath:process.env.CHROME_PATH,
  args:["--force-color-profile=srgb"]});
try {
  const page = await browser.newPage();
  await page.route("http://swatch.test/**", route => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/") return route.fulfill({contentType:"text/html", body:"<!doctype html>"});
    const file = resolve(sdk, "." + path);
    if (!file.startsWith(sdk + sep)) return route.abort();
    return route.fulfill({path:file, contentType:path.endsWith(".wasm") ? "application/wasm" : "text/javascript"});
  });
  await page.goto("http://swatch.test/");
  const report = await page.evaluate(async () => {
    const {colors, createColors} = await import("/index.js");
    const rgb = a => "rgb(" + a.join(" ") + ")";
    document.body.style.background = "#797979";
    const preview = document.createElement("canvas");
    preview.width = 37;
    preview.height = 29;
    document.body.append(preview);
    const swatch = "isolated-swatch", gray = "gray-surround-swatch";
    const brown = [185,122,87], white = [255,255,255], blue = [70,106,144], brighterBlue = [57,142,217];
    const canvas = new OffscreenCanvas(37,29);
    const ctx = canvas.getContext("2d", {alpha:false, colorSpace:"srgb", willReadFrequently:true});
    async function run(ink, base, from, through, {presentation = swatch, defect, hard = false, endpoints = false} = {}) {
      const c = colors(), surface = c.surface("base");
      const opacity = c.opacity(endpoints ? {preferred: from/255, alternatives:[through/255]} : {fromByte:from, throughByte:through});
      const field = c.fixed("paint", ink).on(surface, {opacity});
      const outputs = {field};
      if (hard) outputs.label = c.fixed("label", white).on(field, {
        contrast: typeof hard === "string" ? hard : "wcag22-large-text",
      });
      const p = await c.compile(outputs);
      try {
        let draws = 0;
        const before = p.resolve({base});
        const start = performance.now();
        const draw = input => {
          const paint = input.values.field;
          const physical = input.paint(field);
          if (paint.opacity !== physical.opacity || paint.rgb.some((v,i) => v !== physical.rgb[i])) {
            throw Error("named renderer values must describe the same physical trial as the ColorUse");
          }
          draws++;
          ctx.globalAlpha = 1;
          ctx.fillStyle = rgb(input.context.base);
          ctx.fillRect(0,0,canvas.width,canvas.height);
          ctx.globalAlpha = paint.opacity;
          ctx.fillStyle = rgb(paint.rgb);
          ctx.fillRect(0,0,canvas.width,canvas.height);
          if (defect && paint.opacity !== before.values.field.opacity) {
            ctx.globalAlpha = 1;
            ctx.fillStyle = "#000";
            ctx.fillRect(canvas.width-1,canvas.height-1,1,1);
          }
          return ctx.getImageData(0,0,canvas.width,canvas.height);
        };
        const result = p.preferCleaner({base}, {presentation, draw});
        const elapsedMs = performance.now()-start;
        if (result.state !== "ready") throw Error(result.decision);
        const sample = [...result.image.data.slice(0,4)];
        const uniform = result.image.data.every((v,i) => v === sample[i%4]);
        const verification = {draws, elapsedMs};
        assertPixels(draw(result.rendering).data, result.image.data);
        if (result.decision === "suggested") {
          const presenter = preview.getContext("2d", { alpha:false, colorSpace:"srgb" });
          presenter.putImageData(result.image,0,0);
          assertPixels(presenter.getImageData(0,0,preview.width,preview.height).data,result.image.data);
        }
        const resolved = p.resolve({base}).values.field;
        return {decision:result.decision, model:result.model, ordinaryRgb:result.ordinaryRgb,
          selectedRgb:result.selectedRgb, opacity:result.frame.values.field.opacity, pigment:result.frame.values.field.rgb,
          unmodified:resolved.opacity === before.values.field.opacity && resolved.rgb.every((v,i) => v === ink[i]),
          sample, uniform, ...verification};
      } finally { p.dispose(); }
    }
    async function palettePreview() {
      const theme = await createColors({
        surfaces: {base: blue}, palette: {brand: {color:blue, fixed:true, input:true}},
        materials: {coat: {preferred:0, alternatives:[1]}},
        tokens: {field: {color:"brand", on:"base", as:"surface", opacity:"coat"}},
      });
      const observation = {presentation:gray, draw({context, values}) {
        ctx.globalAlpha = 1;
        ctx.fillStyle = rgb(context.base);
        ctx.fillRect(0,0,canvas.width,canvas.height);
        ctx.globalAlpha = values.field.opacity;
        ctx.fillStyle = rgb(values.field.rgb);
        ctx.fillRect(0,0,canvas.width,canvas.height);
        return ctx.getImageData(0,0,canvas.width,canvas.height);
      }};
      try {
        const edited = theme.preferCleaner({palette:{brand:brighterBlue}}, observation);
        const initial = theme.preferCleaner({}, observation);
        return {decision:edited.decision, selected:edited.selectedRgb, ordinary:edited.ordinaryRgb,
          next:initial.decision, original:theme.resolve().values.field.rgb};
      } finally { theme.dispose(); }
    }
    async function layers(shared) {
      const c = colors(), base = c.surface("base");
      const first = c.opacity({preferred:0, alternatives:[1]});
      const second = shared ? first : c.opacity({preferred:0, alternatives:[1]});
      const wash = c.fixed("paper",white).on(base,{opacity:first});
      const top = c.fixed("ink",[0,163,232]).on(wash,{opacity:second});
      const p = await c.compile({top});
      const draw = input => {
          ctx.globalAlpha=1;
          ctx.fillStyle=rgb(input.context.base);
          ctx.fillRect(0,0,canvas.width,canvas.height);
          for(const use of [wash,top]) {
            const value=input.paint(use);
            ctx.fillStyle=rgb(value.rgb);
            ctx.globalAlpha=value.opacity;
            ctx.fillRect(0,0,canvas.width,canvas.height);
          }
          return ctx.getImageData(0,0,canvas.width,canvas.height);
      };
      let result;
      try { result = p.preferCleaner({base:brown},{presentation:swatch,draw}); }
      finally {p.dispose()}
      const replay = draw(result.rendering);
      assertPixels(replay.data, result.image.data);
      return {decision:result.decision, selected:result.selectedRgb,
        values:[result.rendering.paint(wash).opacity,result.frame.values.top.opacity]};
    }
    function assertPixels(actual, expected) {
      if (actual.length !== expected.length || actual.some((v, i) => v !== expected[i]))
        throw Error("replaying a hidden layer changed the selected image after disposal");
    }
    return {
      palettePreview:await palettePreview(),
      up:await run(white,brown,0,255), down:await run(brown,white,255,0),
      mixture:await run([254,243,0],[181,115,93],16,255),
      scene:await run(white,brown,0,255,{presentation:"scene"}),
      incompleteField:await run(white,brown,0,255,{defect:true}),
      protected:await run(white,brown,0,255,{hard:true,endpoints:true}),
      unregistered:await run(white,[185,122,86],0,255),
      incomparable:await run([254,242,0],white,0,255,{endpoints:true}),
      identical:await run(white,white,0,255,{endpoints:true}),
      separate:await layers(false), shared:await layers(true),
      advisory:await run(brighterBlue,blue,0,255,{presentation:gray,endpoints:true}),
      advisoryOnNewBackdrop:await run(brighterBlue,[57,95,135],0,255,{presentation:gray,endpoints:true}),
      advisoryReverse:await run(blue,brighterBlue,0,255,{presentation:gray,endpoints:true}),
      advisoryProtected:await run(brighterBlue,blue,0,255,{presentation:gray,endpoints:true,hard:"wcag22-text"}),
      advisoryPartial:await run(brighterBlue,blue,0,255,{presentation:gray,endpoints:true,defect:true}),
      advisoryWrongContext:await run(brighterBlue,blue,0,255,{presentation:"scene",endpoints:true}),
    };
  });
  assert.deepEqual(report.palettePreview, {decision:"suggested", selected:[57,142,217],
    ordinary:[70,106,144], next:"identical", original:[70,106,144]});
  for (const [key,opacity] of [["up",1],["down",0]]) {
    const result = report[key];
    assert.equal(result.decision, "improved");
    assert.deepEqual(result.ordinaryRgb, [185,122,87]);
    assert.deepEqual(result.selectedRgb, [255,255,255]);
    assert.equal(result.opacity, opacity);
    assert.deepEqual(result.sample, [255,255,255,255]);
    assert.equal(result.uniform, true);
  }
  assert.equal(report.scene.model,null);
  assert.equal(report.mixture.decision,"improved");
  assert.deepEqual(report.mixture.ordinaryRgb,[185,122,87]);
  assert.deepEqual(report.mixture.selectedRgb,[254,242,0]);
  assert.ok(report.mixture.opacity > 16/255 && report.mixture.opacity < 1);
  assert.equal(report.scene.decision,"outside-model");
  assert.equal(report.scene.draws,1);
  assert.equal(report.incompleteField.decision,"outside-model");
  assert.equal(report.incompleteField.opacity,0);
  assert.equal(report.protected.opacity,0);
  assert.equal(report.protected.decision,"no-alternative");
  assert.equal(report.protected.draws,1);
  assert.equal(report.unregistered.decision,"outside-model");
  assert.equal(report.incomparable.decision,"incomparable");
  assert.equal(report.identical.decision,"identical");
  assert.equal(report.separate.decision,"ambiguous-material");
  assert.deepEqual(report.separate.values,[0,0]);
  assert.equal(report.shared.decision,"improved");
  assert.deepEqual(report.shared.selected,[0,163,232]);
  assert.deepEqual(report.shared.values,[1,1]);
  for (const [key, base] of [["advisory", [70,106,144]], ["advisoryOnNewBackdrop", [57,95,135]]]) {
    const result = report[key];
    assert.equal(result.decision,"suggested");
    assert.equal(result.model,"sato-gray-swatch-direction-v1");
    assert.deepEqual(result.ordinaryRgb,base);
    assert.deepEqual(result.selectedRgb,[57,142,217]);
    assert.deepEqual(result.pigment,[57,142,217]);
    assert.equal(result.opacity,1);
    assert.equal(result.uniform,true);
    assert.equal(result.unmodified,true);
  }
  for (const [key, decision, draws] of [
    ["advisoryReverse","ordinary-preferred",2], ["advisoryProtected","no-alternative",1],
    ["advisoryPartial","outside-model",2], ["advisoryWrongContext","outside-model",1],
  ]) {
    const result = report[key];
    assert.equal(result.decision,decision);
    assert.equal(result.opacity,0);
    assert.equal(result.draws,draws);
    assert.equal(result.unmodified,true);
  }
  console.log(JSON.stringify({browser:browser.version(),pixels:37*29, ...report},null,2));
} finally {await browser.close();}
