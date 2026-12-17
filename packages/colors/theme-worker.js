import { compileProgramWire, initSync } from "./pkg/labcolors.js";
import { updateColorField, violationOccurrences } from "./authoring-frame.js";
import { pixelReceiver, pixelUpdateError } from "./authoring-pixels.js";
import { compositionTrials, physicalPaintRows } from "./authoring-raster.js";

let runtime, authoredRuntime, endpoints;
let observation, pendingRead;
const cancelledRead = new DOMException("Color observation superseded", "AbortError");
const palette = new Map();
const receivePixels = pixelReceiver();
const scenario = Uint32Array.of(1);

function rgbAt(colors, index) {
  const offset = 3 * index;
  return (colors[offset] << 16) | (colors[offset + 1] << 8) | colors[offset + 2];
}

function paletteRuntime(targets, colors) {
  if (palette.size === targets.length && targets.every((target, i) => palette.get(target) === rgbAt(colors, i))) return runtime;
  if (!targets.length) return authoredRuntime;
  return authoredRuntime.withAnchors(targets, colors) ?? authoredRuntime;
}

function snapshotReport(snapshot, fieldCount, pixels) {
  const {state, revision} = snapshot;
  const region = fieldCount === 1 ? {field: snapshot.fieldAssessment()}
    : fieldCount > 1 ? {fields: snapshot.fieldAssessments()} : {};
  const located = pixels?.places.length > 0;
  if (pixels) region.pixelRegion = located ? snapshot.locatedPixelRegion() : snapshot.observedPixelRegion();
  if (state !== "ready") {
    const diagnostics = snapshot.diagnostics();
    if (pixels && diagnostics?.witness) {
      region.witnesses = diagnostics.witness.violations.map((violation, i) => {
        if (violation.caseIndex === undefined) return null;
        if (!located) return snapshot.observedPixelWitness(i);
        return Object.fromEntries(violationOccurrences(violation, endpoints).map(id => [id, snapshot.placedPixelWitness(i, id)]));
      });
    }
    return {state, revision, ...region, reason: snapshot.reason, diagnostics};
  }
  return {state, revision, ...region, optimality: snapshot.optimality, cleanliness: snapshot.cleanlinessAssessment(),
    reference: snapshot.referenceSelections(), selection: snapshot.selectionComponents(), table: snapshot.copyOutputTable()};
}

// This worker uses the raw WASM entry, whose optional second/third callback
// slots request physical paints and material ports for a renderer.
function evaluate(runtime, context, pixels, revision, priority, commit, registration, retainSnapshot = false) {
  let snapshot, result;
  const accept = (candidate, rows) => {
    snapshot = candidate;
    result = {report: snapshotReport(candidate, context.fields.length, context.pixels), rows};
    if (rows) result[physicalPaintRows] = rows;
    return commit && candidate.state === "ready";
  };
  const callback = registration ? [accept, registration, true] : accept;
  try {
    if (pixels) pixels.update(runtime, revision, callback, context.opacities, priority);
    else if (context.fields.length) updateColorField(runtime, revision, context, callback, priority);
    else runtime.updateObservedWith(revision, scenario, context.rgb, context.rgb.length / 3, callback, context.opacities, priority);
    if (retainSnapshot && result.report.state === "ready") {
      result.snapshot = snapshot;
      snapshot = undefined;
    }
    return result;
  } finally { snapshot?.free(); }
}

function readField(revision, {report, rows}, authored = false) {
  return new Promise((resolve, reject) => {
    pendingRead = {revision, resolve, reject};
    self.postMessage({revision, draw: {report, rows, authored}});
  });
}

async function observe(runtime, data, pixels, ordinary) {
  const {rows, presentation, authored} = observation;
  const revision = ordinary.report.revision;
  const trials = compositionTrials(runtime, (trial, ports) => {
    const candidate = evaluate(trial, {...data, opacities: ports}, pixels, revision, "quality", false, rows);
    return candidate.report.state === "ready" ? candidate
      : candidate.report.reason === "limit" ? "search-limit" : "not-ready";
  });
  let field, referencePaints;
  try {
    if (authored) {
      const original = evaluate(runtime, authored, undefined, revision + 1n, "quality", false, rows, true);
      try {
        if (original.snapshot) {
          field = runtime.captureCompositionReference(...await readField(data.revision, original, true), original.snapshot, ordinary.snapshot,
            data.opacities, observation.sameViewingContext, trials.restore);
          referencePaints = [rows, original.rows, ordinary.rows];
        }
      } finally { original.snapshot?.free(); }
      if (!field) return {report: ordinary.report, observation: {decision: "reference-unavailable", fieldRelation: "unavailable",
        ordinaryRgb: null, selectedRgb: null}, done: true};
    }
    const draw = candidate => readField(data.revision, candidate);
    const [selected, decision, ordinaryRgb, selectedRgb, fieldRelation = "unavailable"] = field
      ? await runtime.preferReferenceCompositionAsync(field, ordinary, data.opacities, trials.prepare, draw, referencePaints, false)
      : await runtime.preferCleanerCompositionAsync(presentation, ordinary, data.opacities, trials.prepare, draw, false);
    return {report: selected.report, observation: {decision, ordinaryRgb, selectedRgb, fieldRelation}, done: true};
  } finally { field?.free(); trials.dispose(); }
}

self.onmessage = async ({data}) => {
  if (data.cancel !== undefined || data.image) {
    if (!pendingRead || pendingRead.revision !== (data.cancel ?? data.revision)) return;
    const read = pendingRead;
    pendingRead = undefined;
    if (data.image) read.resolve(data.image);
    else read.reject(cancelledRead);
    return;
  }
  const {revision, targets, colors} = data;
  let pixels, proposed, result;
  try {
    if (data.wire) {
      initSync({module: data.module});
      runtime = authoredRuntime = compileProgramWire(data.wire, 1);
      observation = data.observation;
    }
    if (data.endpoints) endpoints = data.endpoints;
    // Each request describes every override from the authored palette, even if a
    // previous result from this worker was superseded before the host accepted it.
    proposed = paletteRuntime(targets, colors);
    const quality = data.phase === "quality";
    const commit = !data.fields.length || data.preview;
    const registration = quality ? observation : undefined;
    pixels = receivePixels(data.pixels, data.rgb);
    result = evaluate(proposed, data, pixels, quality ? revision + 1n : revision,
      quality ? "quality" : "first-frame", commit, registration?.rows, !!registration?.authored);
    const accepted = commit && result.report.state === "ready";
    if (accepted && proposed !== runtime) {
      if (runtime !== authoredRuntime) runtime.free();
      runtime = proposed;
      palette.clear();
      for (const [i, target] of targets.entries()) palette.set(target, rgbAt(colors, i));
    }
    const read = accepted && registration;
    self.postMessage({revision, report: result.report, done: !read});
    if (read) self.postMessage({revision, ...await observe(proposed, data, pixels, result)});
  } catch (error) {
    if (error === cancelledRead) self.postMessage({revision, done: true, cancelled: true});
    else {
      if (data.pixels) error = pixelUpdateError(error);
      self.postMessage({revision, done: true, error: {message: error?.message ?? String(error), code: error?.code}});
    }
  } finally {
    pendingRead = undefined;
    result?.snapshot?.free();
    pixels?.free();
    if (proposed && proposed !== runtime && proposed !== authoredRuntime) proposed.free();
  }
};
