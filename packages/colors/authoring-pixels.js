import { authoringError, ColorAuthoringError, observationInputs } from "./authoring.js";
import * as wasm from "./pkg/labcolors.js";
import { borrowForAcceptance, programIngressError, withRuntimeOperation } from "./program-transaction.js";

// Both ordinary contexts and placed scenes need named inputs before copying:
// Object.entries(new Map()) would silently turn a supplied context into {}.
export function isInputMap(value) {
  try { return typeof value === "object" && Object.prototype.toString.call(value) === "[object Object]"; }
  catch { return false; }
}

const observations = new WeakMap();
const areas = new WeakMap();
const scenes = new WeakMap();
export function pixelScene(value) { return scenes.get(value); }
export function retainPixelScene(values, descriptor) {
  if (descriptor) scenes.set(values, descriptor);
  return values;
}

function retainArea(grid, recipe, create) {
  const area = Object.freeze({});
  let owned;
  areas.set(area, {grid, recipe, load() {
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

function captureCoverage(source, region, path) {
  const tag = Reflect.apply(tagOf, source, []);
  if (tag === "Uint8Array" || tag === "Uint8ClampedArray") {
    if (Reflect.apply(lengthOf, source, []) !== region.width * region.height) invalid(path, "expected one opacity byte per pixel");
    try {
      Reflect.apply(arrayBufferLength, Reflect.apply(bufferOf, source, []), []);
      return new Uint8Array(source);
    } catch { invalid(path, "expected readable unshared coverage bytes"); }
  }
  const rgba = readSurface(source, region, path);
  const bytes = new Uint8Array(region.width * region.height);
  for (let i = 0; i < bytes.length; i++) bytes[i] = rgba[i * 4 + 3];
  return bytes;
}

const colorPlane = {
  kind: "observed-pixels", channels: 4, key: "rgba", capture: captureSurface,
  copy: plane => plane.copyRgba8(), create: (grid, bytes) => grid.rgba8(bytes),
  patch: (plane, r, bytes) => plane.patchRgba8(r.x, r.y, r.width, r.height, bytes),
  bind: (observation, slot, plane) => observation.bind(slot, plane),
};
const opacityPlane = {
  kind: "observed-opacity", channels: 1, key: "alpha", capture: captureCoverage,
  copy: plane => plane.copyAlpha8(), create: (grid, bytes) => grid.alpha8(bytes),
  patch: (plane, r, bytes) => plane.patchAlpha8(r.x, r.y, r.width, r.height, bytes),
  bind: (observation, port, plane) => observation.bindOpacity(port, plane),
};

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
  // One immutable capture plus the current replacements. Successive edits share
  // untouched pages without keeping their parents or an unbounded undo history.
  const pageBytes = 4096;
  function patchedPages(base, pages, rect, bytes, channels) {
    const changed = new Map(pages);
    const rowBytes = rect.width * channels;
    for (let row = 0; row < rect.height; row++) {
      let at = ((rect.y - y + row) * width + rect.x - x) * channels;
      let src = row * rowBytes;
      const end = at + rowBytes;
      while (at < end) {
        const index = Math.floor(at / pageBytes);
        const start = index * pageBytes, n = Math.min(end - at, start + pageBytes - at);
        let page = changed.get(index);
        if (page === pages?.get(index)) {
          page = (page ?? base.subarray(start, start + pageBytes)).slice();
          changed.set(index, page);
        }
        page.set(bytes.subarray(src, src + n), at - start);
        at += n;
        src += n;
      }
    }
    return changed;
  }
  function requireOpaque(bytes, path) {
    for (let i = 3; i < bytes.length; i += 4) {
      if (bytes[i] !== 255) invalid(path, "expected an opaque sRGB RGBA8 plane");
    }
  }
  function surface(state, format) {
    const {base, delta} = state;
    const key = delta ? {} : base.key;
    const full = () => {
      if (state.plane) return format.copy(state.plane);
      const bytes = state.capture ?? base.bytes;
      if (!state.pages) return bytes;
      // A newly built full frame must pass the same root admission as a delta.
      if (format === colorPlane && !base.checked) {
        requireOpaque(bytes, "pixelGrid.surface");
        base.checked = true;
      }
      const result = bytes.slice();
      for (const [index, page] of state.pages) result.set(page, index * pageBytes);
      return result;
    };
    const result = Object.freeze({kind: format.kind, region,
      ...(format === opacityPlane && {alphaAt(px, py) {
        if (!Number.isInteger(px) || !Number.isInteger(py) || px < x || py < y || px >= x + width || py >= y + height) return undefined;
        if (state.plane) return state.plane.alphaAt(px, py);
        const offset = (py - y) * width + px - x;
        const page = state.pages?.get(Math.floor(offset / pageBytes));
        return page ? page[offset % pageBytes] : (state.capture ?? base.bytes)[offset];
      }}),
      patch(options, source) {
        const path = format === colorPlane ? "pixelSurface.patch" : "pixelCoverage.patch";
        const rect = subregion(options, path);
        const bytes = format.capture(source, rect, path);
        const update = {parent: key, rect, bytes};
        if (state.plane) {
          try {
            const next = format.patch(state.plane, rect, bytes);
            return surface({base, delta: update, plane: next}, format);
          } catch (error) { throw pixelUpdateError(error); }
        }
        // A later patch must not mask a previously transparent patch.
        if (format === colorPlane) requireOpaque(bytes, path);
        // A sibling can enter headless Core while this branch still serves Workers.
        const capture = state.capture ?? base.bytes;
        const pages = patchedPages(capture, state.pages, rect, bytes, format.channels);
        return surface({base, capture, pages, delta: update}, format);
      },
    });
    observations.set(result, {region, storage, format, plane: key, base: base.key, packet(known, intern) {
      if (delta) {
        const parent = known.get(delta.parent) ?? (delta.parent === base.key
          ? intern(base.key, () => ({[format.key]: state.capture ?? base.bytes ?? format.copy(base.plane)})) : undefined);
        if (parent !== undefined) return {parent, rect: delta.rect, [format.key]: delta.bytes};
      }
      return {[format.key]: full()};
    }, bind(inputs, slot) {
      state.plane ??= format.create(storage(), full());
      // A later Worker can recover this capture from the same native plane.
      if (key === base.key) {
        base.plane = state.plane;
        base.bytes = undefined;
      }
      state.capture = state.pages = undefined;
      format.bind(inputs, slot, state.plane);
    }});
    return result;
  }
  return Object.freeze({
    region,
    rectangle(bounds) {
      const rect = subregion(bounds, "pixelGrid.rectangle");
      return retainArea(grid, {rect}, () => storage().rectangle(rect.x, rect.y, rect.width, rect.height));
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
      return retainArea(grid, {xy}, () => storage().points(xy));
    },
    correspond(members) {
      let list;
      try { list = Array.from(members, member => areas.get(member)); }
      catch { invalid("pixelGrid.correspond", "expected an iterable of areas"); }
      if (list.length < 2 || list.some(area => area?.grid !== grid)) invalid("pixelGrid.correspond", "expected at least two areas of this grid");
      const axis = {basis: list[0]};
      return Object.freeze(list.map(area => retainArea(grid, {source: area, axis}, () => {
        axis.owned ??= axis.basis.load().correspondence();
        return area.load().onAxis(axis.owned);
      })));
    },
    mask(source) {
      const bytes = captureCoverage(source, region, "pixelGrid.mask");
      if (!bytes.some(Boolean)) invalid("pixelGrid.mask", "expected at least one covered device pixel");
      return retainArea(grid, {mask: bytes}, () => storage().mask(bytes));
    },
    scene(inputs, placements) {
      if (!isInputMap(inputs)) invalid("pixelGrid.scene", "expected surface inputs");
      const scene = registerPlacements(placements, grid);
      let values;
      try {
        values = Object.freeze(Object.fromEntries(Object.entries(observationInputs(inputs)).map(([name, value]) =>
          [name, Array.isArray(value) ? Object.freeze([...value]) : value])));
      } catch { invalid("pixelGrid.scene", "surface inputs could not be read"); }
      return retainPixelScene(values, scene);
    },
    surface(source) {
      return surface({base: {key: {}, bytes: captureSurface(source, region, "pixelGrid.surface")}}, colorPlane);
    },
    coverage(source) {
      return surface({base: {key: {}, bytes: captureCoverage(source, region, "pixelGrid.coverage")}}, opacityPlane);
    },
  });
}

export function pixelObservation(value) {
  const data = observations.get(value);
  return data?.format === colorPlane ? data : undefined;
}

export function pixelCoverage(value) {
  const data = observations.get(value);
  return data?.format === opacityPlane ? data : undefined;
}

// A Worker retains the current registrations and their shared original captures.
// A new Worker receives enough data to reconstruct its first frame.
export function pixelSender() {
  let previous = new Map(), serial = 0;
  return context => {
    const descriptor = context.scene ?? context.pixels[0];
    const current = new Map(), records = [];
    function intern(key, value) {
      if (current.has(key)) return current.get(key);
      const id = previous.get(key) ?? ++serial;
      current.set(key, id);
      if (!previous.has(key)) records.push({id, ...value()});
      return id;
    }
    function footprint(area) {
      if (current.has(area)) return current.get(area);
      const r = area.recipe;
      if (!r.axis) return intern(area, () => r);
      const source = footprint(r.source), basis = footprint(r.axis.basis);
      const axis = intern(r.axis, () => ({basis}));
      return intern(area, () => ({source, axis}));
    }
    let packet;
    if (descriptor) {
      const grid = intern(descriptor.region, () => ({region: descriptor.region}));
      const planes = [], opacities = [];
      for (const pixel of context.pixels) {
        // Sibling patches can share one capture across successive Worker frames.
        if (previous.has(pixel.base)) current.set(pixel.base, previous.get(pixel.base));
        const id = intern(pixel.plane, () => pixel.packet(previous, intern));
        if (pixel.port !== undefined) opacities.push([pixel.port, id]);
        else planes.push([pixel.inputIndex, id]);
      }
      const places = (context.scene?.placements ?? []).map(({occurrence, data}) => [occurrence, footprint(data)]);
      packet = {grid, planes, opacities, places, records, retain: Array.from(current.values())};
    }
    previous = current;
    return packet;
  };
}

// RegisteredPixelInputs is the same Core ingress used by synchronous resolve.
// Numeric ids exist only within this scope and one uninterrupted Worker lifetime.
export function pixelReceiver() {
  const owned = new Map();
  return (packet, rgb) => {
    let inputs;
    try {
      if (!packet) return;
      let grid = owned.get(packet.grid);
      for (const record of packet.records) {
        let value;
        if (record.region) {
          const {x, y, width, height} = record.region;
          grid = value = new wasm.ColorPixelGrid(x, y, width, height);
        } else if (record.parent !== undefined) {
          const format = record.alpha ? opacityPlane : colorPlane;
          value = format.patch(owned.get(record.parent), record.rect, record[format.key]);
        } else if (record.rgba) value = grid.rgba8(record.rgba);
        else if (record.alpha) value = grid.alpha8(record.alpha);
        else if (record.rect) {
          const {x, y, width, height} = record.rect;
          value = grid.rectangle(x, y, width, height);
        } else if (record.xy) value = grid.points(record.xy);
        else if (record.mask) value = grid.mask(record.mask);
        else if (record.basis !== undefined) value = owned.get(record.basis).correspondence();
        else value = owned.get(record.source).onAxis(owned.get(record.axis));
        owned.set(record.id, value);
      }
      inputs = grid.observation(rgb);
      for (const [slot, id] of packet.planes) inputs.bind(slot, owned.get(id));
      for (const [port, id] of packet.opacities) inputs.bindOpacity(port, owned.get(id));
      for (const [occurrence, id] of packet.places) inputs.place(occurrence, owned.get(id));
      return inputs;
    } catch (error) {
      inputs?.free();
      throw pixelUpdateError(error);
    } finally {
      const retain = new Set(packet?.retain);
      for (const [id, value] of owned) if (!retain.has(id)) {
        owned.delete(id);
        value.free();
      }
    }
  };
}

export function pixelUpdateError(error) {
  if (error?.code === "program_field_correlation_required") {
    return new ColorAuthoringError("color_unsupported_context", "context", "corresponding areas require the same grid and number of positions");
  }
  if (error?.code === "program_update" && (error.operation === "updateObservedPixels" || error.operation === "updateObservedPixelsWith")) {
    return new ColorAuthoringError("color_invalid_context", "context", "expected opaque registered sRGB RGBA8 planes");
  }
  return error;
}

export function updateObservedPixels(runtime, revision, context, accept, priority) {
  const {pixels, rgb} = context;
  let inputs;
  try {
    inputs = (context.scene ?? pixels[0]).storage().observation(rgb);
    for (const {occurrence, data} of context.scene?.placements ?? []) inputs.place(occurrence, data.load());
    for (const pixel of pixels) pixel.bind(inputs, pixel.port ?? pixel.inputIndex);
    const operation = accept === undefined ? "updateObservedPixels" : "updateObservedPixelsWith";
    return withRuntimeOperation(runtime, operation, () =>
      inputs.update(runtime, revision, accept === undefined ? undefined : borrowForAcceptance(accept), context.opacities, priority));
  } catch (error) {
    throw pixelUpdateError(error);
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
