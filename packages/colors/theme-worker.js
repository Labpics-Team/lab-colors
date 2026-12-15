import { compileColorProgram, initSync } from "./pkg/labcolors.js";
import { updateColorField, violationOccurrences } from "./authoring-frame.js";
import { pixelReceiver, pixelUpdateError } from "./authoring-pixels.js";
import { compositionTrials, physicalPaintRows } from "./authoring-raster.js";

let base, runtime, previousTargets, previousColors, endpoints;
let observation, pendingRead;
const receivePixels = pixelReceiver();
const scenario = Uint32Array.of(1);
const equal = (a, b) => b !== undefined && a.length === b.length && a.every((v, i) => v === b[i]);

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

function readField({report, rows}, authored = false) {
  return new Promise(resolve => {
    pendingRead = resolve;
    self.postMessage({draw: {report, rows, authored}});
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
          field = runtime.captureCompositionReference(...await readField(original, true), original.snapshot, ordinary.snapshot,
            data.opacities, observation.sameViewingContext, trials.restore);
          referencePaints = [rows, original.rows, ordinary.rows];
        }
      } finally { original.snapshot?.free(); }
      if (!field) return {report: ordinary.report, observation: {decision: "reference-unavailable", fieldRelation: "unavailable",
        ordinaryRgb: null, selectedRgb: null}, done: true};
    }
    const draw = candidate => readField(candidate);
    const [selected, decision, ordinaryRgb, selectedRgb, fieldRelation = "unavailable"] = field
      ? await runtime.preferReferenceCompositionAsync(field, ordinary, data.opacities, trials.prepare, draw, referencePaints, false)
      : await runtime.preferCleanerCompositionAsync(presentation, ordinary, data.opacities, trials.prepare, draw, false);
    return {report: selected.report, observation: {decision, ordinaryRgb, selectedRgb, fieldRelation}, done: true};
  } finally { field?.free(); trials.dispose(); }
}

// One worker serves one scope. Only a render reply can arrive while a revision
// awaits pixels. Superseding its update terminates the worker and its private trials.
self.onmessage = async ({data}) => {
  if (data.image) {
    const resolve = pendingRead;
    pendingRead = undefined;
    resolve?.(data.image);
    return;
  }
  let pixels, proposed, result;
  try {
    if (data.wire) {
      initSync({module: data.module});
      base = compileColorProgram(data.wire, 1);
      observation = data.observation;
    }
    if (data.endpoints) endpoints = data.endpoints;
    const sameAnchors = equal(data.targets, previousTargets) && equal(data.colors, previousColors);
    proposed = runtime;
    if (!sameAnchors) proposed = data.targets.length ? (base.withAnchors(data.targets, data.colors) ?? base) : base;
    const accepts = state => state === "ready" && (!data.fields.length || data.preview);
    pixels = receivePixels(data.pixels, data.rgb);
    const resolve = (revision, priority) => {
      const result = evaluate(proposed, data, pixels, revision, priority, !data.fields.length || data.preview,
        observation?.rows, !!observation?.authored);
      // Preserve the last accepted palette and material assignment across a refusal.
      if (accepts(result.report.state) && !sameAnchors) {
        if (runtime && runtime !== base && runtime !== proposed) runtime.free();
        runtime = proposed;
        previousTargets = data.targets;
        previousColors = data.colors;
      }
      return result;
    };
    result = resolve(data.revision, "first-frame");
    const refine = accepts(result.report.state) && result.report.optimality === "unfinished";
    if (result.report.state !== "incomplete") {
      self.postMessage({report: result.report, done: !refine && !(observation && accepts(result.report.state))});
    }
    if (refine || result.report.state === "incomplete") {
      result.snapshot?.free();
      result = undefined;
      result = resolve(data.revision + 1n, "quality");
      self.postMessage({report: result.report, done: !(observation && accepts(result.report.state))});
    }
    if (observation && accepts(result.report.state)) {
      self.postMessage(await observe(proposed, data, pixels, result));
    }
  } catch (error) {
    if (data.pixels) error = pixelUpdateError(error);
    self.postMessage({error: {message: error?.message ?? String(error), code: error?.code}});
  } finally {
    result?.snapshot?.free();
    pixels?.free();
    if (proposed && proposed !== base && proposed !== runtime) proposed.free();
  }
};
