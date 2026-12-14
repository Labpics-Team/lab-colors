import { authoringError, ColorAuthoringError, colorAnchorEdits } from "./authoring.js";
import { createCssScope } from "./authoring-css.js";
import { copyColorFrame, parseColorContext } from "./authoring-frame.js";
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
    diagnostics: () => report.diagnostics}, graph, context);
}

function deferred() {
  let resolve, reject;
  const promise = new Promise((accept, fail) => { resolve = accept; reject = fail; });
  return {promise, resolve, reject};
}

export async function attachThemeScope({element, options, graph, scopes, initial, proposal, outcome, operation, preview}) {
  let signal;
  if (options && typeof options === "object" && !Array.isArray(options) && Object.hasOwn(options, "signal")) {
    ({signal, ...options} = options);
    if (signal !== undefined && (typeof signal?.aborted !== "boolean" ||
        typeof signal.addEventListener !== "function" || typeof signal.removeEventListener !== "function")) {
      authoringError("attach.options.signal", "expected an AbortSignal", "color_invalid_context");
    }
  }
  const abortReason = () => signal.reason === undefined ? new DOMException("Color attachment aborted", "AbortError") : signal.reason;
  if (signal?.aborted) throw abortReason();
  if (typeof Worker !== "function") authoringError("attach", "a module Worker is required", "color_unsupported_context");
  const sink = createCssScope(element, options, preview ? "preview" : "attach");
  let current, accepted = initial, settled, pending, worker, revision = 0n;
  let closed = false, busy = false;

  function stopWorker() {
    worker?.terminate();
    worker = undefined;
  }

  function abandon(error) {
    if (!pending) return;
    const task = pending;
    pending = undefined;
    stopWorker();
    if (error.name === "AbortError") task.quality.resolve(current);
    else task.quality.reject(error);
    task.first.reject(error);
  }

  function receive(task, {report, done, error}) {
    if (pending !== task) return;
    busy = true;
    try {
      if (error) throw new ColorAuthoringError(error.code ?? "color_worker_error", "scope", error.message);
      const frame = readFrame(report, graph, task.context);
      const result = outcome(frame, task.context, preview);
      if (result.ok) {
        operation(() => sink.install(sink.prepare(task.context, frame)));
        current = result;
        accepted = task.next;
        settled = task.quality.promise;
      }
      task.first.resolve(result);
      if (done) {
        pending = undefined;
        task.quality.resolve(current);
      }
    } catch (error) { abandon(error); }
    finally { busy = false; }
  }

  function apply(next) {
    const context = parseColorContext(graph, next.context, "first-frame", "scope.update");
    const {targets, colors} = colorAnchorEdits(graph, next.anchors, "scope.update.palette");
    abandon(new DOMException("Superseded by a newer color update", "AbortError"));
    const task = {next, context, first: deferred(), quality: deferred()};
    // Callers reading only CSS may leave an automatic refinement unobserved.
    task.quality.promise.catch(() => {});
    pending = task;
    revision += 2n;
    try {
      let initialize;
      if (!worker) {
        worker = new Worker(new URL("./theme-worker.js", import.meta.url), {type: "module"});
        initialize = {wire: graph.wire, module: compiledColorModule()};
      }
      worker.onmessage = ({data}) => receive(task, data);
      worker.onerror = event => {
        if (pending === task) abandon(new ColorAuthoringError("color_worker_error", "scope", event.message || "worker failed"));
      };
      worker.onmessageerror = () => {
        if (pending === task) abandon(new ColorAuthoringError("color_worker_error", "scope", "could not read worker response"));
      };
      worker.postMessage({...initialize, revision, targets, colors, rgb: context.rgb, opacities: context.opacities,
        fields: context.fields, preview});
    } catch (error) { abandon(error); }
    return task.first.promise;
  }

  function ensureLive() {
    if (closed) authoringError("scope", "scope is disposed", "color_disposed");
  }
  const scope = Object.freeze({
    get current() { ensureLive(); return current; },
    get settled() { ensureLive(); return settled; },
    update(changes) {
      ensureLive();
      if (busy) authoringError("scope", "scope is already updating", "color_busy");
      busy = true;
      try {
        return operation(() => {
          const next = proposal(accepted.context, changes);
          next.anchors = {...accepted.anchors, ...next.anchors};
          return apply(next);
        });
      } finally { busy = false; }
    },
    dispose() {
      if (closed) return;
      if (busy) authoringError("scope", "scope is already updating", "color_busy");
      closed = true;
      abandon(new DOMException("Color scope disposed", "AbortError"));
      stopWorker();
      sink.dispose();
      scopes.delete(scope);
    },
  });
  scopes.add(scope);
  const onAbort = () => { if (!busy) scope.dispose(); };
  try {
    signal?.addEventListener("abort", onAbort, {once: true});
    if (signal?.aborted) throw abortReason();
    const first = await apply(initial);
    if (signal?.aborted) throw abortReason();
    ensureLive();
    if (first.ok) return scope;
    const reason = first.frame.diagnostics?.find(d => d.kind === "requirement" || d.kind === "relation");
    const detail = reason?.kind === "requirement" ? reason.requirement + " for " + (reason.outputs.join(", ") || reason.role)
      : reason?.requirement ?? first.frame.state;
    throw new ColorAuthoringError("color_unavailable", "attach", "no admissible initial frame: " + detail, {cause: first.frame});
  } catch (error) {
    scope.dispose();
    throw signal?.aborted ? abortReason() : error;
  } finally {
    signal?.removeEventListener("abort", onAbort);
  }
}
