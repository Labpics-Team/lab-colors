const active = new WeakSet();
const borrowed = new WeakSet();
const rasterRows = new WeakMap();

export function programIngressError(operation, code) {
  const error = new Error("Program input was refused");
  error.operation = operation;
  error.code = code;
  return error;
}

function busy(operation) {
  const error = new Error("Program transaction is already in progress");
  error.code = "program_busy";
  error.operation = operation;
  return error;
}

export function withRuntimeOperation(runtime, operation, run) {
  if (active.has(runtime)) throw busy(operation);
  active.add(runtime);
  try { return run(); }
  finally { active.delete(runtime); }
}

// Each renderer requests a physical projection of this proposal, in its own
// authored order. Other callers of the same runtime receive ordinary snapshots.
export function acceptWithRasterRows(rows, accept, includeOpacities = false) {
  rasterRows.set(accept, includeOpacities ? [rows, true] : [rows]);
  return accept;
}

export function borrowForAcceptance(accept) {
  const receive = function (snapshot) {
    borrowed.add(snapshot);
    try { return Reflect.apply(accept, undefined, arguments); }
    finally { borrowed.delete(snapshot); }
  };
  const rows = rasterRows.get(accept);
  return rows === undefined ? receive : [receive, ...rows];
}

export function checkSnapshotFree(snapshot) {
  if (borrowed.has(snapshot)) throw busy("snapshotFree");
}
