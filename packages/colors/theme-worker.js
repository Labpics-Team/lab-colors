import { compileColorProgram, initSync } from "./pkg/labcolors.js";
import { updateColorField } from "./authoring-frame.js";

let base, runtime, previousTargets, previousColors;
const scenario = Uint32Array.of(1);
const equal = (a, b) => b !== undefined && a.length === b.length && a.every((v, i) => v === b[i]);

function snapshotReport(snapshot, fieldCount) {
  const {state, revision} = snapshot;
  const region = fieldCount === 1 ? {field: snapshot.fieldAssessment()}
    : fieldCount > 1 ? {fields: snapshot.fieldAssessments()} : {};
  if (state !== "ready") return {state, revision, ...region, reason: snapshot.reason, diagnostics: snapshot.diagnostics()};
  return {state, revision, ...region, optimality: snapshot.optimality, cleanliness: snapshot.cleanlinessAssessment(),
    reference: snapshot.referenceSelections(), selection: snapshot.selectionComponents(), table: snapshot.copyOutputTable()};
}

// An instance belongs to one attached scope. Terminating it cancels a running
// synchronous Core search, including all linear memory and unaccepted state.
self.onmessage = ({data}) => {
  try {
    if (data.wire) {
      initSync({module: data.module});
      base = compileColorProgram(data.wire, 1);
    }
    if (!equal(data.targets, previousTargets) || !equal(data.colors, previousColors)) {
      if (runtime && runtime !== base) runtime.free();
      runtime = data.targets.length ? (base.withAnchors(data.targets, data.colors) ?? base) : base;
      previousTargets = data.targets;
      previousColors = data.colors;
    }
    const evaluate = (revision, priority) => {
      const snapshot = data.fields.length ? updateColorField(runtime, revision, data, undefined, priority)
        : runtime.updateObserved(revision, scenario, data.rgb, data.rgb.length / 3, data.opacities, priority);
      try { return snapshotReport(snapshot, data.fields.length); }
      finally { snapshot.free(); }
    };
    const early = evaluate(data.revision, "first-frame");
    const refine = early.state === "ready" && early.optimality === "unfinished" && (!data.fields.length || data.preview);
    if (early.state !== "incomplete") self.postMessage({report: early, done: !refine});
    if (refine || early.state === "incomplete") {
      self.postMessage({report: evaluate(data.revision + 1n, "quality"), done: true});
    }
  } catch (error) {
    self.postMessage({error: {message: error?.message ?? String(error), code: error?.code}});
  }
};
