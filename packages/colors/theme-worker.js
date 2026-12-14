import { compileColorProgram, initSync } from "./pkg/labcolors.js";
import { updateColorField, violationOccurrences } from "./authoring-frame.js";
import { pixelReceiver, pixelUpdateError } from "./authoring-pixels.js";

let base, runtime, previousTargets, previousColors, endpoints;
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

// An instance belongs to one attached scope. Terminating it cancels a running
// synchronous Core search, including all linear memory and unaccepted state.
self.onmessage = ({data}) => {
  let pixels, proposed;
  try {
    if (data.wire) {
      initSync({module: data.module});
      base = compileColorProgram(data.wire, 1);
    }
    if (data.endpoints) endpoints = data.endpoints;
    const sameAnchors = equal(data.targets, previousTargets) && equal(data.colors, previousColors);
    proposed = runtime;
    if (!sameAnchors) proposed = data.targets.length ? (base.withAnchors(data.targets, data.colors) ?? base) : base;
    const accepts = state => state === "ready" && (!data.fields.length || data.preview);
    pixels = receivePixels(data.pixels, data.rgb);
    const evaluate = (revision, priority) => {
      let report, snapshot;
      const accept = candidate => {
        snapshot = candidate;
        report = snapshotReport(candidate, data.fields.length, data.pixels);
        return accepts(report.state);
      };
      try {
        if (pixels) pixels.update(proposed, revision, accept, data.opacities, priority);
        else if (data.fields.length) updateColorField(proposed, revision, data, accept, priority);
        else proposed.updateObservedWith(revision, scenario, data.rgb, data.rgb.length / 3, accept, data.opacities, priority);
      } finally { snapshot?.free(); }
      // Preserve the last accepted palette and material assignment across a refusal.
      if (accepts(report.state) && !sameAnchors) {
        if (runtime && runtime !== base && runtime !== proposed) runtime.free();
        runtime = proposed;
        previousTargets = data.targets;
        previousColors = data.colors;
      }
      return report;
    };
    const early = evaluate(data.revision, "first-frame");
    const refine = accepts(early.state) && early.optimality === "unfinished";
    if (early.state !== "incomplete") self.postMessage({report: early, done: !refine});
    if (refine || early.state === "incomplete") {
      self.postMessage({report: evaluate(data.revision + 1n, "quality"), done: true});
    }
  } catch (error) {
    if (data.pixels) error = pixelUpdateError(error);
    self.postMessage({error: {message: error?.message ?? String(error), code: error?.code}});
  } finally {
    pixels?.free();
    if (proposed && proposed !== base && proposed !== runtime) proposed.free();
  }
};
