import init from "./index.js";
import { compileColorProgram } from "./pkg/labcolors.js";
import { authoringError, resolutionPriority } from "./authoring.js";
import { lowerColorSystem } from "./authoring-graph.js";
import { parseColorContext, resolveColorContext } from "./authoring-frame.js";
import { attachColorView } from "./authoring-view.js";
import { captureRasterReference } from "./authoring-raster.js";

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
  const instantiate = () => compileColorProgram(graph.wire, 1, graph.materialBindings);
  let reserved, headless;
  try {
    reserved = instantiate();
  } catch (error) {
    if (!graph.materialBindings || error?.code !== "program_unsupported_material_field") throw error;
    graph = lowerColorSystem(entries, { ...options, portableMaterialField: true });
    reserved = instantiate();
  }
  let disposed = false, busy = false, revision = 0n;
  const ensureLive = () => {
    if (disposed) authoringError("program", "program is disposed", "color_disposed");
  };
  const source = Object.freeze({ graph, ensureLive,
    createRuntime() {
      ensureLive();
      if (reserved !== undefined) {
        const runtime = reserved;
        reserved = undefined;
        return runtime;
      }
      return instantiate();
    } });
  const program = Object.freeze({
    inputs: graph.inputNames,
    ...(graph.materialField ? {materialField: graph.materialField} : {}),
    outputs: Object.freeze(graph.outputs.map((output) => output.name)),
    resolve(values, options) {
      ensureLive();
      if (busy) authoringError("program.resolve", "program is already updating", "color_busy");
      busy = true;
      try {
        const priority = resolutionPriority(options, "program.resolve");
        const context = parseColorContext(graph, values, priority, "program.resolve");
        headless ??= source.createRuntime();
        return resolveColorContext(headless, graph, context, ++revision, priority);
      } finally {
        busy = false;
      }
    },
    captureRaster(draw) {
      ensureLive();
      if (graph.materialField) authoringError("raster.reference", "one bitmap cannot represent a material coordinate", "color_unsupported_context");
      const ordinary = source.createRuntime();
      try {
        return captureRasterReference(draw, options.reference, graph, ordinary, (proposal) => {
          const constrained = lowerColorSystem(entries, options, proposal);
          return { graph: constrained, runtime: compileColorProgram(constrained.wire, 1) };
        });
      } catch (error) {
        ordinary.free();
        throw error;
      }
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
