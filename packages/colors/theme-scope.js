import { authoringError, ColorAuthoringError, colorAnchorEdits } from "./authoring.js";
import { createCssScope } from "./authoring-css.js";
import { copyColorFrame, parseColorContext, pixelDiagnosticEndpoints, unknownColorFrame } from "./authoring-frame.js";
import { pixelSender } from "./authoring-pixels.js";
import { authoredContext, fieldObservation, fieldRenderInput, rasterLayout, readBitmap } from "./authoring-raster.js";
import { compiledColorModule } from "./pkg/labcolors.js";

// Structured clone preserves data, but removes the freeze on Core reports.
// Authored handles are rebound by copyColorFrame in their original JS realm.
function freezeReport(value) {
  if (!value || typeof value !== "object" || ArrayBuffer.isView(value) || Object.isFrozen(value)) return value;
  for (const child of Object.values(value)) freezeReport(child);
  return Object.freeze(value);
}

function readFrame(report, graph, context) {
  freezeReport(report);
  return copyColorFrame({...report,
    fieldAssessment: () => report.field, fieldAssessments: () => report.fields,
    cleanlinessAssessment: () => report.cleanliness, referenceSelections: () => report.reference,
    selectionComponents: () => report.selection, copyOutputTable: () => report.table,
    diagnostics: () => report.diagnostics, locatedPixelRegion: () => report.pixelRegion,
    observedPixelRegion: () => report.pixelRegion, observedPixelWitness: i => report.witnesses?.[i],
    placedPixelWitness: (i, occurrence) => report.witnesses?.[i]?.[occurrence]}, graph, context);
}

function deferred() {
  let resolve, reject;
  const promise = new Promise((accept, fail) => { resolve = accept; reject = fail; });
  return {promise, resolve, reject};
}

function updatedViewingContext(options, observation, previous) {
  if (options === undefined) return previous;
  const path = "scope.update.options";
  if (options === null || typeof options !== "object" || Array.isArray(options)) {
    authoringError(path, "expected an options object", "color_invalid_context");
  }
  for (const key of Object.keys(options)) {
    if (key !== "sameViewingContext") authoringError(path + "." + key, "unknown option", "color_invalid_context");
  }
  const value = options.sameViewingContext;
  if (value === undefined) return previous;
  if (!observation?.reference || typeof value !== "boolean") {
    authoringError(path + ".sameViewingContext", "expected a boolean for an authored field", "color_invalid_context");
  }
  return value;
}

export async function attachThemeScope({element, options, graph, tokens, scopes, reference, initial, proposal, outcome, operation, preview}) {
  let signal, observation, registration, authored;
  if (options && typeof options === "object" && !Array.isArray(options)) {
    const {signal: abort, preferCleaner, ...css} = options;
    signal = abort;
    options = css;
    if (preferCleaner !== undefined) {
      if (graph.materialField) authoringError("attach.preferCleaner", "one bitmap cannot represent a material transition", "color_unsupported_context");
      observation = fieldObservation(preferCleaner);
      registration = rasterLayout(graph, tokens);
      if (observation.reference) authored = authoredContext(reference, graph);
    }
    if (signal !== undefined && (typeof signal?.aborted !== "boolean" ||
        typeof signal.addEventListener !== "function" || typeof signal.removeEventListener !== "function")) {
      authoringError("attach.options.signal", "expected an AbortSignal", "color_invalid_context");
    }
  }
  const abortReason = () => signal.reason === undefined ? new DOMException("Color attachment aborted", "AbortError") : signal.reason;
  if (signal?.aborted) throw abortReason();
  if (typeof Worker !== "function") authoringError("attach", "a module Worker is required", "color_unsupported_context");
  const sink = createCssScope(element, options, preview ? "preview" : "attach");
  let current, accepted = initial, settled, pending, revision = 0n;
  let acceptedViewing = observation?.sameViewingContext;
  let closed = false, busy = false;
  // Each phase takes the latest revision when free. A synchronous WASM search
  // can still consume a core after Worker.terminate(), so superseding an edit
  // must not start another concurrent search.
  const first = {phase: "first"}, quality = {phase: "quality"};

  function stop(lane) {
    lane.worker?.terminate();
    lane.worker = lane.running = lane.sendPixels = undefined;
    lane.sentEndpoints = false;
  }

  function abandon(error) {
    if (!pending) return;
    const task = pending;
    pending = undefined;
    if (observation && quality.running === task) quality.worker.postMessage({cancel: task.revision});
    task.controller?.abort(error);
    if (error?.name === "AbortError") task.quality.resolve(current);
    else task.quality.reject(error);
    task.first.reject(error);
  }

  async function draw(task, request) {
    try {
      const context = request.authored ? authored : task.context;
      const frame = readFrame(request.report, graph, context);
      const result = await observation.draw(fieldRenderInput(registration, request.rows, frame), task.controller.signal);
      if (pending !== task) return;
      const {width, height, data} = readBitmap(result);
      // draw owns its bitmap. Structured clone snapshots it without detaching a reusable canvas buffer.
      quality.worker.postMessage({revision: task.revision, image: [width, height, data]});
    } catch (error) {
      if (pending === task) abandon(error);
    }
  }

  function receive(lane, message) {
    const task = lane.running;
    if (!task || message.revision !== task.revision) return;
    if (message.done || message.error) lane.running = undefined;
    if (pending !== task) { dispatch(lane); return; }
    if (message.draw) { void draw(task, message.draw); return; }
    const {report, error} = message;
    busy = true;
    try {
      if (error) throw new ColorAuthoringError(error.code ?? "color_worker_error", "scope", error.message);
      const refine = lane === first && (report.state === "incomplete" ||
        report.state === "ready" && (preview || !task.context.fields.length) &&
        (report.optimality === "unfinished" || observation));
      if (refine && report.state === "incomplete") {
        task.phase = quality;
        return dispatch(quality);
      }
      const done = message.done && !refine;
      const frame = readFrame(report, graph, task.context);
      let result = outcome(frame, task.context, preview);
      // A fresh read of the same declaration may change the field decision.
      // Its ordinary proposals have no reason to displace the accepted paint.
      if (task.reread && result.ok && !done) return;
      if (result.ok) {
        if (message.observation) {
          const {decision, ordinaryRgb, selectedRgb, fieldRelation} = message.observation;
          const rgb = value => value && Object.freeze(Array.from(value));
          result = Object.freeze({...result, observation: Object.freeze({decision, fieldRelation, model: observation.model,
            ordinaryRgb: rgb(ordinaryRgb), selectedRgb: rgb(selectedRgb)})});
        }
        operation(() => sink.install(sink.prepare(task.context, frame)));
        current = result;
        accepted = task.next;
        if (message.observation) acceptedViewing = task.sameViewingContext;
        settled = task.quality.promise;
      }
      task.first.resolve(result);
      if (done) {
        pending = undefined;
        task.quality.resolve(current);
      } else if (refine) {
        task.phase = quality;
        dispatch(quality);
      }
    } catch (error) { abandon(error); }
    finally { busy = false; }
  }

  function dispatch(lane) {
    const task = pending;
    if (!task || task.phase !== lane || lane.running) return;
    lane.running = task;
    const {context, revision} = task;
    const failed = error => {
      stop(lane);
      if (task === pending) abandon(error);
      else dispatch(lane);
    };
    try {
      let initialize;
      if (!lane.worker) {
        lane.worker = new Worker(new URL("./theme-worker.js", import.meta.url), {type: "module"});
        lane.sendPixels = pixelSender();
        initialize = {wire: graph.wire, module: compiledColorModule()};
        if (lane === quality && observation) initialize.observation = {
          rows: registration.rows, presentation: observation.presentation,
          authored: authored && {rgb: authored.rgb, opacities: authored.opacities, fields: []}};
        lane.worker.onmessage = ({data}) => receive(lane, data);
      }
      lane.worker.onerror = event => failed(new ColorAuthoringError("color_worker_error", "scope", event.message || "worker failed"));
      lane.worker.onmessageerror = () => failed(new ColorAuthoringError("color_worker_error", "scope", "could not read worker response"));
      const endpoints = context.scene && !lane.sentEndpoints ? pixelDiagnosticEndpoints(graph) : undefined;
      if (endpoints) lane.sentEndpoints = true;
      lane.worker.postMessage({...initialize, phase: lane.phase, endpoints, revision, targets: task.targets, colors: task.colors,
        sameViewingContext: task.sameViewingContext,
        rgb: context.rgb, opacities: context.opacities, fields: context.fields, pixels: lane.sendPixels(context), preview});
    } catch (error) { failed(error); }
  }

  function apply(next, sameViewingContext, reread = false) {
    const context = parseColorContext(graph, next.context);
    abandon(new DOMException("Superseded by a newer color update", "AbortError"));
    revision += 2n;
    if (context.unknown.length) return Promise.resolve(outcome(unknownColorFrame(revision, context.unknown, context), context));
    const {targets, colors} = colorAnchorEdits(graph, next.anchors, "scope.update.palette");
    const task = {next, context, revision, targets, colors, sameViewingContext, reread, phase: reread ? quality : first,
      first: deferred(), quality: deferred(), controller: observation && new AbortController()};
    task.quality.promise.catch(() => {});
    pending = task;
    if (reread) settled = task.quality.promise;
    dispatch(task.phase);
    return task.first.promise;
  }

  function ensureLive() {
    if (closed) authoringError("scope", "scope is disposed", "color_disposed");
  }
  const scope = Object.freeze({
    get current() { ensureLive(); return current; },
    get settled() { ensureLive(); return settled; },
    update(changes, options) {
      ensureLive();
      if (busy) authoringError("scope", "scope is already updating", "color_busy");
      busy = true;
      try {
        return operation(() => {
          const next = proposal(accepted.context, changes, accepted.anchors);
          const viewing = updatedViewingContext(options, observation, acceptedViewing);
          if (current && next.context === accepted.context && next.anchors === accepted.anchors) {
            if (observation && (next.reread || viewing !== acceptedViewing || pending && pending.sameViewingContext !== viewing)) {
              return apply(next, viewing, true);
            }
            try {
              const context = parseColorContext(graph, accepted.context);
              sink.install(sink.prepare(context, current.frame));
            } catch (error) { return Promise.reject(error); }
            if (pending && (pending.next.context !== next.context || pending.next.anchors !== next.anchors)) {
              abandon(new DOMException("Superseded by a newer color update", "AbortError"));
            }
            return Promise.resolve(current);
          }
          return apply(next, viewing);
        });
      } finally { busy = false; }
    },
    dispose() {
      if (closed) return;
      if (busy) authoringError("scope", "scope is already updating", "color_busy");
      closed = true;
      abandon(new DOMException("Color scope disposed", "AbortError"));
      stop(first);
      stop(quality);
      sink.dispose();
      scopes.delete(scope);
    },
  });
  scopes.add(scope);
  const onAbort = () => { if (!busy) scope.dispose(); };
  try {
    signal?.addEventListener("abort", onAbort, {once: true});
    if (signal?.aborted) throw abortReason();
    const first = await apply(initial, acceptedViewing);
    if (signal?.aborted) throw abortReason();
    ensureLive();
    if (first.ok) return scope;
    const reason = first.frame.diagnostics?.find(d => d.kind === "requirement" || d.kind === "relation" || d.kind === "unknown-input");
    const detail = reason?.kind === "requirement" ? reason.requirement + " for " + (reason.outputs.join(", ") || reason.role)
      : reason?.kind === "unknown-input" ? "missing input " + reason.input : reason?.requirement ?? first.frame.state;
    throw new ColorAuthoringError("color_unavailable", "attach", "no admissible initial frame: " + detail, {cause: first.frame});
  } catch (error) {
    scope.dispose();
    throw signal?.aborted ? abortReason() : error;
  } finally {
    signal?.removeEventListener("abort", onAbort);
  }
}
