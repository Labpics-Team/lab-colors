import { authoringError, prepareAnchorRuntime, resolutionPriority } from "./authoring.js";
import { colorProgramSource } from "./authoring-program.js";
import { copyColorFrame, parseColorContext, unknownColorFrame, updateColorSnapshot } from "./authoring-frame.js";
import { createCssScope } from "./authoring-css.js";

function reject(proposed) { return Object.freeze({ state: "rejected", proposed }); }

function ensureAvailable(state, operation) {
  if (!state.active) authoringError(operation, "view is disposed or replaced", "color_disposed");
  if (state.busy) authoringError(operation, "view is already updating", "color_busy");
}

function update(state, context, priority, replacement, runtime = state.runtime) {
  const revision = ++state.revision;
  if (context.unknown.length > 0) return reject(unknownColorFrame(revision, context.unknown, context));
  let snapshot, outcome;
  try {
    const accept = (candidate) => {
      snapshot = candidate;
      const frame = copyColorFrame(candidate, state.graph, context);
      if (frame.state !== "ready" && !(state.sink.preview && frame.state === "modeled")) {
        outcome = reject(frame);
        return false;
      }
      const prepared = state.sink.prepare(context, frame);
      const lastUpdate = Object.freeze({ state: "committed", frame });
      outcome = replacement === undefined ? lastUpdate : Object.freeze({ ...lastUpdate, view: replacement });
      state.pendingFrame = frame;
      state.pendingUpdate = lastUpdate;
      state.sink.install(prepared);
      return true;
    };
    updateColorSnapshot(runtime, state.graph, context, revision, accept, priority);
    if (outcome.state === "committed") {
      state.current = state.pendingFrame;
      state.lastUpdate = state.pendingUpdate;
      state.refinement = priority === "first-frame" && state.current.optimality === "unfinished" ? context : null;
    }
    return outcome;
  } finally {
    snapshot?.free();
    state.pendingFrame = null;
    state.pendingUpdate = null;
  }
}

function createView(source, runtime, sink, active) {
  const state = { graph: source.graph, runtime, sink, active, busy: false, revision: 0n,
    current: null, lastUpdate: null, refinement: null, pendingFrame: null, pendingUpdate: null };
  const view = Object.freeze({
    get current() { return state.active ? state.current : null; },
    get lastUpdate() { return state.lastUpdate; },
    set(values, options) {
      ensureAvailable(state, "view.set");
      state.busy = true;
      let nextRuntime;
      try {
        const priority = resolutionPriority(options, "view.set", true);
        const context = parseColorContext(state.graph, values, priority, "view.set");
        nextRuntime = prepareAnchorRuntime(state.runtime, state.graph, options, "view.set");
        const outcome = update(state, context, priority, undefined, nextRuntime);
        if (nextRuntime !== undefined && outcome.state === "committed") {
          state.runtime.free();
          state.runtime = nextRuntime;
          nextRuntime = undefined;
        }
        state.lastUpdate = outcome;
        return outcome;
      } finally {
        nextRuntime?.free();
        state.busy = false;
      }
    },
    refine() {
      ensureAvailable(state, "view.refine");
      if (state.refinement === null) return null;
      state.busy = true;
      try {
        const outcome = update(state, state.refinement, "quality");
        state.lastUpdate = outcome;
        return outcome;
      } finally { state.busy = false; }
    },
    replace(program, values, options) {
      ensureAvailable(state, "view.replace");
      state.busy = true;
      let nextRuntime, next, committed = false;
      try {
        const nextSource = colorProgramSource(program);
        const priority = resolutionPriority(options, "view.replace");
        const context = parseColorContext(nextSource.graph, values, priority, "view.replace");
        nextRuntime = nextSource.createRuntime();
        next = createView(nextSource, nextRuntime, state.sink, false);
        const outcome = update(next.state, context, priority, next.view);
        if (outcome.state === "committed") {
          next.state.active = true;
          state.active = false;
          state.current = null;
          state.refinement = null;
          committed = true;
          state.runtime.free();
        } else state.lastUpdate = outcome;
        return outcome;
      } finally {
        if (nextRuntime !== undefined && !committed) nextRuntime.free();
        state.busy = false;
      }
    },
    dispose() {
      if (state.busy) authoringError("view.dispose", "view is updating", "color_busy");
      if (!state.active) return;
      state.busy = true;
      try {
        state.sink.dispose();
        state.runtime.free();
        state.active = false;
        state.current = null;
        state.refinement = null;
      } finally { state.busy = false; }
    },
  });
  return { view, state };
}

export function attachColorView(source, element, values, options, operation) {
  const runtime = source.createRuntime();
  let sink, result;
  try {
    sink = createCssScope(element, options, operation);
    result = createView(source, runtime, sink, true);
    if (values !== undefined) result.view.set(values);
    return result.view;
  } catch (error) {
    sink?.dispose();
    runtime.free();
    throw error;
  }
}
