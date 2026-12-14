import init from "./index.js";
import { compileColorProgram, compileExpandedMaterialProgram } from "./pkg/labcolors.js";
import { acceptedAnchors, authoringError, prepareAnchorRuntime, resolutionPriority } from "./authoring.js";
import { lowerColorSystem } from "./authoring-graph.js";
import { parseColorContext, resolveColorContext } from "./authoring-frame.js";
import { attachColorView } from "./authoring-view.js";
import { captureRasterReference, compareMaterialRaster, matchComposition, preferCleaner } from "./authoring-raster.js";

const programs = new WeakMap();

export function colorProgramSource(program) {
  const source = programs.get(program);
  if (source === undefined) authoringError("program", "expected a compiled ColorProgram", "color_foreign_reference");
  source.ensureLive();
  return source;
}

export async function compileColorSystem(entries, options) {
  let graph = lowerColorSystem(entries, options);
  await init();
  // Compilation validates Core once. The first independent owner consumes this session.
  let open = compileColorProgram;
  let lowering = options;
  const instantiate = () => open(graph.wire, 1);
  let reserved, headless;
  try {
    reserved = instantiate();
  } catch (error) {
    if (!graph.materialField || error?.code !== "program_unsupported_material_field") throw error;
    lowering = { ...options, portableMaterialField: true };
    graph = lowerColorSystem(entries, lowering);
    open = compileExpandedMaterialProgram;
    reserved = instantiate();
  }
  let disposed = false, busy = false, revision = 0n;
  const ensureLive = () => {
    if (disposed) authoringError("program", "program is disposed", "color_disposed");
  };
  const source = Object.freeze({ graph, ensureLive, chooseCleaner,
    createRuntime() {
      ensureLive();
      if (reserved !== undefined) {
        const runtime = reserved;
        reserved = undefined;
        return runtime;
      }
      return instantiate();
    } });
  function rasterSession(anchors = acceptedAnchors(headless)) {
    const definition = anchors?.size ? {...lowering, anchors} : lowering;
    const constrained = proposal => {
      const graph = lowerColorSystem(entries, definition, proposal);
      return {graph, runtime: open(graph.wire, 1)};
    };
    const current = definition === lowering ? {graph, runtime: source.createRuntime()} : constrained();
    return {...current, constrained};
  }
  function chooseCleaner(values, observation, anchors) {
    ensureLive();
    if (graph.materialField) authoringError("preferCleaner", "one bitmap cannot represent a material transition", "color_unsupported_context");
    if (busy) authoringError("preferCleaner", "program is already updating", "color_busy");
    busy = true;
    let session;
    try {
      session = rasterSession(anchors);
      return preferCleaner(values, observation, session.graph, session.runtime, session.constrained, options.reference);
    } finally {
      try { session?.runtime.free(); } finally { busy = false; }
    }
  }
  const program = Object.freeze({
    inputs: graph.inputNames,
    ...(graph.materialField ? {materialField: graph.materialField} : {}),
    outputs: Object.freeze(graph.outputs.map((output) => output.name)),
    resolve(values, options) {
      ensureLive();
      if (busy) authoringError("program.resolve", "program is already updating", "color_busy");
      busy = true;
      let nextRuntime;
      try {
        const priority = resolutionPriority(options, "program.resolve", true);
        const context = parseColorContext(graph, values, priority, "program.resolve");
        headless ??= source.createRuntime();
        nextRuntime = prepareAnchorRuntime(headless, graph, options, "program.resolve");
        const frame = resolveColorContext(nextRuntime ?? headless, graph, context, ++revision, priority);
        if (nextRuntime !== undefined && (frame.state === "ready" || frame.state === "modeled")) {
          headless.free();
          headless = nextRuntime;
          nextRuntime = undefined;
        }
        return frame;
      } finally {
        nextRuntime?.free();
        busy = false;
      }
    },
    captureRaster(draw) {
      ensureLive();
      if (graph.materialField) authoringError("raster.reference", "one bitmap cannot represent a material coordinate", "color_unsupported_context");
      const session = rasterSession();
      try {
        return captureRasterReference(draw, options.reference, session.graph, session.runtime, session.constrained);
      } catch (error) {
        session.runtime.free();
        throw error;
      }
    },
    compareMaterialRaster(values, renderers) {
      ensureLive();
      if (!graph.materialField) authoringError("raster.material", "expected a material coordinate", "color_unsupported_context");
      if (busy) authoringError("raster.material", "program is already updating", "color_busy");
      busy = true;
      let session;
      try {
        session = rasterSession();
        return compareMaterialRaster(values, renderers, options.reference, session.graph, session.runtime, session.constrained);
      } finally { session?.runtime.free(); busy = false; }
    },
    preferCleaner(values, observation) {
      return chooseCleaner(values, observation);
    },
    matchComposition(reference, values) {
      ensureLive();
      if (graph.materialField) authoringError("composition", "a byte material field requires its registered renderer", "color_unsupported_context");
      if (busy) authoringError("composition", "program is already updating", "color_busy");
      busy = true;
      let session;
      try {
        session = rasterSession();
        return matchComposition(reference, values, session.graph, session.runtime);
      } finally { session?.runtime.free(); busy = false; }
    },
    attach(element, values, options) {
      ensureLive();
      return attachColorView(source, element, values, options, "attach");
    },
    preview(element, values, options) {
      ensureLive();
      return attachColorView(source, element, values, options, "preview");
    },
    dispose() {
      if (busy) authoringError("program.dispose", "program is updating", "color_busy");
      if (disposed) return;
      reserved?.free();
      headless?.free();
      reserved = undefined;
      headless = undefined;
      disposed = true;
    },
  });
  programs.set(program, source);
  return program;
}
