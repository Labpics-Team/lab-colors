import { authoringError, observationInputs } from "./authoring.js";
import * as wasm from "./pkg/labcolors.js";
import { borrowForAcceptance, programIngressError, withRuntimeOperation } from "./program-transaction.js";

const observations = new WeakMap();
const areas = new WeakMap();
const scenes = new WeakMap();
export function pixelScene(value) { return scenes.get(value); }
export function retainPixelScene(values, descriptor) {
  if (descriptor) scenes.set(values, descriptor);
  return values;
}

function retainArea(grid, create) {
  const area = Object.freeze({});
  let owned;
  areas.set(area, {grid, load() {
    if (create) {
      owned = create();
      create = undefined;
    }
    return owned;
  }});
  return area;
}

// Named tokens and graph handles share the same physical registration.
export function registerPlacements(placements, expectedGrid) {
  const proposed = [], seen = new Set();
  let grid = expectedGrid;
  try {
    for (const [use, area] of placements) {
      const data = areas.get(area);
      grid ??= data?.grid;
      if (!data || data.grid !== grid || seen.has(use)) invalid("pixelGrid.scene", "expected distinct uses with areas from this grid");
      proposed.push({use, area, data});
      seen.add(use);
    }
  } catch (error) {
    if (error?.code === "color_invalid_context") throw error;
    invalid("pixelGrid.scene", "expected an iterable of use and area pairs");
  }
  if (!proposed.length) invalid("pixelGrid.scene", "expected at least one placed use");
  return {...grid, proposed};
}
const typedArray = Object.getPrototypeOf(Uint8Array.prototype);
const typedGetter = key => Object.getOwnPropertyDescriptor(typedArray, key).get;
const tagOf = typedGetter(Symbol.toStringTag);
const lengthOf = typedGetter("length");
const bufferOf = typedGetter("buffer");
const arrayBufferLength = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, "byteLength").get;

function invalid(path, message) {
  authoringError(path, message, "color_invalid_context");
}

// Use intrinsic ImageData accessors across realms. A source can also be a packed RGBA8 view in Node.
function readSurface(source, region, path) {
  let data = source;
  const tag = Reflect.apply(tagOf, source, []);
  if (tag !== "Uint8Array" && tag !== "Uint8ClampedArray") {
    const proto = globalThis.ImageData?.prototype;
    const read = key => Object.getOwnPropertyDescriptor(proto, key).get.call(source);
    let width, height, colorSpace;
    try {
      width = read("width");
      height = read("height");
      colorSpace = read("colorSpace");
      data = read("data");
    } catch { invalid(path, "expected ImageData or packed sRGB RGBA8 bytes"); }
    if (width !== region.width || height !== region.height) invalid(path, "image dimensions differ from the registered region");
    if (colorSpace !== "srgb" || Reflect.apply(tagOf, data, []) !== "Uint8ClampedArray") {
      authoringError(path, "expected an sRGB rgba-unorm8 image", "color_unsupported_context");
    }
  }
  try {
    Reflect.apply(arrayBufferLength, Reflect.apply(bufferOf, data, []), []);
    if (Reflect.apply(lengthOf, data, []) !== region.width * region.height * 4) invalid(path, "RGBA8 buffer has the wrong length");
  } catch (error) {
    if (error?.code === "color_invalid_context") throw error;
    invalid(path, "expected a readable, unshared RGBA8 buffer");
  }
  return data;
}

function captureSurface(source, region, path) {
  const data = readSurface(source, region, path);
  // Capture before the renderer can reuse the image or its byte view.
  try { return new Uint8Array(data); }
  catch { throw programIngressError("updateObservedPixels", "program_resource_exhausted"); }
}

function readRegion(options, path, requireOrigin = false) {
  if (!options || typeof options !== "object") invalid(path, "expected a device-pixel region");
  let keys, x, y, width, height;
  try {
    keys = Object.keys(options);
    const defaultOrigin = requireOrigin ? undefined : 0;
    ({x = defaultOrigin, y = defaultOrigin, width, height} = options);
  } catch { invalid(path, "expected a readable device-pixel region"); }
  if (keys.some(k => !["x", "y", "width", "height"].includes(k))) invalid(path, "unknown region member");
  const originInRange = n => Number.isInteger(n) && n >= -0x80000000 && n <= 0x7fffffff;
  if (!originInRange(x) || !originInRange(y) || !Number.isInteger(width) || !Number.isInteger(height)
      || width < 1 || height < 1 || width * height > 0xffffffff
      || !originInRange(x + width - 1) || !originInRange(y + height - 1)) {
    invalid(path, "expected a nonempty addressable device-pixel rectangle");
  }
  return Object.freeze({x, y, width, height});
}

export function pixelGrid(options) {
  const region = readRegion(options, "pixelGrid");
  const {x, y, width, height} = region;
  let registered;
  // A surface may be declared before async WASM initialization by colors().compile().
  const storage = () => registered ??= new wasm.ColorPixelGrid(x, y, width, height);
  const grid = {region, storage};
  function subregion(options, path) {
    const rect = readRegion(options, path, true);
    if (rect.x < x || rect.y < y || rect.x + rect.width > x + width || rect.y + rect.height > y + height) {
      invalid(path, "rectangle lies outside the registered grid");
    }
    return rect;
  }
  function materialize(state) {
    const pending = [];
    let current = state;
    while (current && !current.plane) {
      pending.push(current);
      current = current.parent;
    }
    for (let i = pending.length - 1; i >= 0; i--) {
      const item = pending[i];
      if (item.parent) {
        const {x, y, width, height} = item.rect;
        item.plane = item.parent.plane.patchRgba8(x, y, width, height, item.rgba);
      } else {
        item.plane = storage().rgba8(item.rgba);
      }
      item.parent = item.rgba = undefined;
    }
    return state.plane;
  }
  function surface(state) {
    const result = Object.freeze({kind: "observed-pixels", region,
      patch(options, source) {
        const rect = subregion(options, "pixelSurface.patch");
        return surface({parent: state, rect, rgba: captureSurface(source, rect, "pixelSurface.patch")});
      },
    });
    observations.set(result, {region, storage, bind(inputs, slot) {
      inputs.bind(slot, state.plane ?? materialize(state));
    }});
    return result;
  }
  return Object.freeze({
    region,
    rectangle(bounds) {
      const rect = subregion(bounds, "pixelGrid.rectangle");
      return retainArea(grid, () => storage().rectangle(rect.x, rect.y, rect.width, rect.height));
    },
    points(coordinates) {
      if (Reflect.apply(tagOf, coordinates, []) !== "Int32Array") invalid("pixelGrid.points", "expected packed signed x, y coordinates");
      let xy;
      try {
        Reflect.apply(arrayBufferLength, Reflect.apply(bufferOf, coordinates, []), []);
        xy = new Int32Array(coordinates);
      } catch { invalid("pixelGrid.points", "expected readable unshared coordinates"); }
      if (!xy.length || xy.length % 2 !== 0) invalid("pixelGrid.points", "expected at least one coordinate pair");
      for (let i = 0; i < xy.length; i += 2) {
        if (xy[i] < x || xy[i] >= x + width || xy[i + 1] < y || xy[i + 1] >= y + height) invalid("pixelGrid.points", "point exceeds the registered grid");
      }
      return retainArea(grid, () => storage().points(xy));
    },
    correspond(members) {
      let list;
      try { list = Array.from(members, member => areas.get(member)); }
      catch { invalid("pixelGrid.correspond", "expected an iterable of areas"); }
      if (list.length < 2 || list.some(area => area?.grid !== grid)) invalid("pixelGrid.correspond", "expected at least two areas of this grid");
      let axis;
      return Object.freeze(list.map(area => retainArea(grid, () => {
        axis ??= list[0].load().correspondence();
        return area.load().onAxis(axis);
      })));
    },
    mask(source) {
      let bytes;
      const tag = Reflect.apply(tagOf, source, []);
      if (tag === "Uint8Array" || tag === "Uint8ClampedArray") {
        if (Reflect.apply(lengthOf, source, []) !== width * height) invalid("pixelGrid.mask", "expected one coverage byte per pixel");
        try {
          Reflect.apply(arrayBufferLength, Reflect.apply(bufferOf, source, []), []);
          bytes = new Uint8Array(source);
        } catch { invalid("pixelGrid.mask", "expected readable unshared coverage bytes"); }
      } else {
        const rgba = readSurface(source, region, "pixelGrid.mask");
        bytes = new Uint8Array(width * height);
        for (let i = 0; i < bytes.length; i++) bytes[i] = rgba[i * 4 + 3];
      }
      if (!bytes.some(Boolean)) invalid("pixelGrid.mask", "expected at least one covered device pixel");
      return retainArea(grid, () => storage().mask(bytes));
    },
    scene(inputs, placements) {
      if (!inputs || typeof inputs !== "object") invalid("pixelGrid.scene", "expected surface inputs");
      const scene = registerPlacements(placements, grid);
      let values;
      try {
        values = Object.freeze(Object.fromEntries(Object.entries(observationInputs(inputs)).map(([name, value]) =>
          [name, Array.isArray(value) ? Object.freeze([...value]) : value])));
      } catch { invalid("pixelGrid.scene", "surface inputs could not be read"); }
      return retainPixelScene(values, scene);
    },
    surface(source) { return surface({rgba: captureSurface(source, region, "pixelGrid.surface")}); },
  });
}

export function pixelObservation(value) {
  return observations.get(value);
}

export function updateObservedPixels(runtime, revision, context, accept) {
  const {pixels, rgb} = context;
  let inputs;
  try {
    inputs = (context.scene ?? pixels[0]).storage().observation(rgb);
    for (const {occurrence, data} of context.scene?.placements ?? []) inputs.place(occurrence, data.load());
    for (const pixel of pixels) pixel.bind(inputs, pixel.inputIndex);
    const operation = accept === undefined ? "updateObservedPixels" : "updateObservedPixelsWith";
    return withRuntimeOperation(runtime, operation, () =>
      inputs.update(runtime, revision, accept === undefined ? undefined : borrowForAcceptance(accept), context.opacities));
  } catch (error) {
    if (error?.code === "program_field_correlation_required") {
      authoringError("context", "corresponding areas require the same grid and number of positions", "color_unsupported_context");
    }
    if (error?.code === "program_update" && (error.operation === "updateObservedPixels" || error.operation === "updateObservedPixelsWith")) {
      invalid("context", "expected opaque registered sRGB RGBA8 planes");
    }
    throw error;
  } finally { inputs?.free(); }
}

export function observedPixelScope(snapshot, context) {
  const {pixels, scene} = context;
  if (!pixels.length && !scene) return {};
  const region = scene ? snapshot.locatedPixelRegion() : snapshot.observedPixelRegion();
  const expected = (scene ?? pixels[0]).region;
  if (!region || region.x !== expected.x || region.y !== expected.y || region.width !== expected.width || region.height !== expected.height) {
    authoringError("resolution.observedPixelRegion", "Core omitted the registered pixel region", "color_core_contract");
  }
  return {scope: scene ? "observed-pixel-areas" : "observed-pixels", region, rendering: "unknown",
    ...(scene ? {placements: scene.readout} : {})};
}
