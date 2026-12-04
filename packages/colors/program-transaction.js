const active = new WeakSet();
const borrowed = new WeakSet();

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

export function borrowForAcceptance(accept) {
  return function (snapshot) {
    borrowed.add(snapshot);
    try { return Reflect.apply(accept, undefined, arguments); }
    finally { borrowed.delete(snapshot); }
  };
}

export function checkSnapshotFree(snapshot) {
  if (borrowed.has(snapshot)) throw busy("snapshotFree");
}
