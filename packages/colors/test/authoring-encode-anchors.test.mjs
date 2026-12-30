import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
import test from "node:test";
import init, {colors, compileProgramWire} from "../index.js";
import {compileColorProgram} from "../pkg/labcolors.js";

await init({module_or_path: readFileSync(new URL("../pkg/labcolors_bg.wasm", import.meta.url))});

test("standalone encoded pigments retain the original separation across independent installations", () => {
  const c = colors({reference: {paper: "#ffffff"}});
  const paper = c.surface("paper");
  const sent = c.fixed("sent", "#101012").on(paper);
  const received = c.fixed("received", "#0050cf").on(paper);
  c.separate(sent, received);
  const outputs = {received};
  function evaluate(anchors) {
    const {bytes, inputs} = c.encode(outputs, {anchors});
    const runtime = compileProgramWire(bytes, 1);
    try {
      const snapshot = runtime.updateObserved(1n, Uint32Array.of(inputs[0].port), Uint8Array.of(255, 255, 255), 1);
      try { return {state: snapshot.state, rgb: snapshot.state === "ready" ? [...snapshot.outputRgb(0)] : undefined}; }
      finally { snapshot.free(); }
    } finally { runtime.free(); }
  }
  assert.deepEqual(evaluate(undefined), {state: "ready", rgb: [0, 80, 207]});
  assert.deepEqual(evaluate({received: "#00aaff"}), {state: "ready", rgb: [0, 170, 255]});
  assert.notEqual(evaluate({received: "#101012"}).state, "ready");
  assert.notEqual(evaluate({sent: "#0050cf"}).state, "ready");
  const reset = c.encode(outputs, {anchors: {}});
  assert.deepEqual(c.encode(outputs, {anchors: {received: [0, 80, 207]}}).bytes, reset.bytes);
  const installed = compileColorProgram(reset.bytes, 1);
  try {
    const edited = installed.withAnchors(Uint32Array.from(reset.anchors.received), Uint8Array.of(16, 16, 18));
    try {
      const rejected = edited.updateObserved(1n, Uint32Array.of(reset.inputs[0].port), Uint8Array.of(255, 255, 255), 1);
      try { assert.notEqual(rejected.state, "ready"); } finally { rejected.free(); }
    } finally { edited.free(); }
  } finally { installed.free(); }
  c.fixed("unused", "#eeeeee").on(paper);
  for (const name of ["unused", "missing"]) {
    assert.throws(() => c.encode(outputs, {anchors: {[name]: "#eeeeee"}}), {code: "color_invalid_context"});
  }
  assert.throws(() => c.encode(outputs, {anchors: {received: [300, 1, 1]}}));
});
