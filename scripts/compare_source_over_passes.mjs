// Run in a consumer with @labpics/colors, playwright-core and Chrome installed.
// An optional argument selects a locally built package instead of the installed SDK.
import assert from "node:assert/strict";
import {createRequire} from "node:module";
import {dirname, join, resolve, sep} from "node:path";

const consumer = createRequire(join(process.cwd(), "package.json"));
const {chromium} = consumer("playwright-core");
const sdk = process.argv[2] ? resolve(process.argv[2]) : dirname(consumer.resolve("@labpics/colors/package.json"));
const browser = await chromium.launch({channel: "chrome", executablePath: process.env.CHROME_PATH,
  args: ["--force-color-profile=srgb"]});
try {
  const page = await browser.newPage();
  await page.route("http://composition.test/**", async route => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/") return route.fulfill({contentType: "text/html", body: "<!doctype html>"});
    const file = resolve(sdk, "." + path);
    if (!file.startsWith(sdk + sep)) return route.abort();
    return route.fulfill({path: file, contentType: path.endsWith(".wasm") ? "application/wasm" : "text/javascript"});
  });
  await page.goto("http://composition.test/");
  const result = await page.evaluate(async () => {
    const {colors} = await import("/index.js");
    const c = colors(), paint = c.fixed("white", "#ffffff"), alpha = 1 / 1024;
    const under = paint.on(c.surface("base"), {opacity: c.opacity("exposure", 0)});
    const top = c.reapply(under, under, {opacity: c.opacity({preferred: alpha, alternatives: [0]})});
    const ramp = {kind: "affine-srgb8", coordinate: "clock", from: "#000000", to: "#ffffff"};
    const original = {base: ramp, exposure: 0}, current = {base: ramp, exposure: alpha};
    const graph = await c.compile({top});
    const width = 256, height = 32;
    const gl = new OffscreenCanvas(width, height).getContext("webgl2", {antialias: false, depth: false, stencil: false});
    if (!gl) throw Error("WebGL2 is unavailable");
    const program = gl.createProgram(), target = gl.createTexture(), fbo = gl.createFramebuffer();
    try {
      const vertex = `#version 300 es
        void main() {
          vec2 q = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
          gl_Position = vec4(q * 2.0 - 1.0, 0, 1);
        }`;
      const fragment = `#version 300 es
        precision highp float;
        uniform bool reverseClock;
        uniform vec3 start, end;
        uniform vec4 coats[2];
        uniform int count;
        out vec4 pixel;
        void main() {
          vec2 p = gl_FragCoord.xy - vec2(0.5);
          float t = clamp((p.x + p.y / 32.0) / 255.0, 0.0, 1.0);
          if (reverseClock) t = 1.0 - t;
          vec3 result = mix(start, end, t);
          for (int i = 0; i < count; ++i) result = mix(result, coats[i].rgb, coats[i].a);
          pixel = vec4(result, 1.0);
        }`;
      for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
        const shader = gl.createShader(type);
        gl.shaderSource(shader, source);
        gl.compileShader(shader);
        if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader));
        gl.attachShader(program, shader);
        gl.deleteShader(shader);
      }
      gl.linkProgram(program);
      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program));
      gl.useProgram(program);
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
      gl.bindTexture(gl.TEXTURE_2D, target);
      gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, width, height);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, target, 0);
      if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw Error("incomplete RGBA8 target");
      gl.viewport(0, 0, width, height);
      gl.disable(gl.DITHER);
      gl.disable(gl.BLEND);
      const uniform = name => gl.getUniformLocation(program, name);
      function draw({backdrop, coats}) {
        const {from, to, coordinate} = backdrop.value;
        gl.uniform3fv(uniform("start"), from.map(v => v / 255));
        gl.uniform3fv(uniform("end"), to.map(v => v / 255));
        gl.uniform1i(uniform("reverseClock"), Number(coordinate === "reverse-clock"));
        const values = new Float32Array(8);
        coats.forEach(({rgb, opacity}, i) => values.set([...rgb.map(v => v / 255), opacity], 4*i));
        gl.uniform4fv(uniform("coats[0]"), values);
        gl.uniform1i(uniform("count"), coats.length);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        const bytes = new Uint8Array(width * height * 4);
        gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
        if (gl.getError() !== gl.NO_ERROR) throw Error("draw or RGBA8 readback failed");
        return bytes;
      }
      const referencePixels = draw(graph.matchComposition(original, original).composition.top);
      const differences = pass => {
        const rgba = draw(pass);
        const perRow = Array(height).fill(0);
        for (let i = 0; i < rgba.length; i += 4) {
          if (rgba.subarray(i, i+4).some((value, k) => value !== referencePixels[i+k])) {
            perRow[Math.floor(i / (4*width))]++;
          }
        }
        return {aligned: perRow[0], pixels: perRow.reduce((a,b) => a+b, 0)};
      };
      const ordinary = graph.matchComposition(current, current);
      const exposed = {...current, exposure: 0.5};
      const coverageControl = graph.matchComposition(exposed, exposed);
      const start = performance.now();
      const selected = graph.matchComposition(original, current);
      const selectionMs = performance.now() - start;
      const reverse = graph.matchComposition(original, {...current, base: {...ramp, coordinate: "reverse-clock"}});
      const debug = gl.getExtension("WEBGL_debug_renderer_info");
      return {renderer: debug && gl.getParameter(debug.UNMASKED_RENDERER_WEBGL), width, height, selectionMs,
        ordinary: differences(ordinary.composition.top), coverageControl: differences(coverageControl.composition.top),
        selected: differences(selected.composition.top),
        selectedOpacity: selected.frame.values.top.opacity, relation: selected.relation,
        fieldRelation: selected.fieldRelation, reverse: differences(reverse.composition.top), reverseRelation: reverse.relation};
    } finally {
      gl.deleteTexture(target); gl.deleteFramebuffer(fbo); gl.deleteProgram(program); graph.dispose();
    }
  });
  assert.equal(result.relation, "restored");
  assert.equal(result.selectedOpacity, 0);
  assert.equal(result.fieldRelation, "unavailable");
  assert.equal(result.selected.pixels, 0);
  assert.ok(result.coverageControl.pixels > 0, "the WebGL pass must apply a visible coat");
  assert.equal(result.reverseRelation, "unavailable");
  assert.ok(result.reverse.pixels > 0);
  console.log(JSON.stringify({browser: browser.version(), ...result}, null, 2));
} finally {
  await browser.close();
}
