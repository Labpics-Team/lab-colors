import { authoringError } from "./authoring.js";
import * as wasm from "./pkg/labcolors.js";
import { borrowForAcceptance, programIngressError, withRuntimeOperation } from "./program-transaction.js";

const observations = new WeakMap();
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
function readSurface(source, region) {
  const path = "pixelGrid.surface";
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
  // The renderer may reuse its ImageData before the program or WASM runtime is ready.
  try { return new Uint8Array(data); }
  catch { throw programIngressError("updateObservedPixels", "program_resource_exhausted"); }
}

export function pixelGrid(options) {
  if (!options || typeof options !== "object") invalid("pixelGrid", "expected a device-pixel region");
  let keys, x, y, width, height;
  try {
    keys = Object.keys(options);
    ({x = 0, y = 0, width, height} = options);
  } catch { invalid("pixelGrid", "expected a readable device-pixel region"); }
  if (keys.some(k => !["x", "y", "width", "height"].includes(k))) invalid("pixelGrid", "unknown region member");
  const originInRange = n => Number.isInteger(n) && n >= -0x80000000 && n <= 0x7fffffff;
  if (!originInRange(x) || !originInRange(y) || !Number.isInteger(width) || !Number.isInteger(height)
      || width < 1 || height < 1 || width * height > 0xffffffff
      || !originInRange(x + width - 1) || !originInRange(y + height - 1)) {
    invalid("pixelGrid", "expected a nonempty addressable device-pixel rectangle");
  }
  const region = Object.freeze({x, y, width, height});
  let registered;
  // A surface may be declared before async WASM initialization by colors().compile().
  const storage = () => registered ??= new wasm.RegisteredPixelGrid(x, y, width, height);
  return Object.freeze({
    region,
    surface(source) {
      let rgba = readSurface(source, region);
      let plane;
      const surface = Object.freeze({kind: "observed-pixels", region});
      observations.set(surface, {region, storage, bind(inputs, slot) {
        if (!plane) {
          plane = storage().capture(rgba);
          rgba = undefined;
        }
        inputs.bind(slot, plane);
      }});
      return surface;
    },
  });
}

export function pixelObservation(value) {
  return observations.get(value);
}

export function updateObservedPixels(runtime, revision, context, accept) {
  const {pixels, rgb} = context;
  let inputs;
  try {
    inputs = pixels[0].storage().observation(rgb);
    for (const pixel of pixels) pixel.bind(inputs, pixel.inputIndex);
    const operation = accept === undefined ? "updateObservedPixels" : "updateObservedPixelsWith";
    return withRuntimeOperation(runtime, operation, () =>
      inputs.update(runtime, revision, accept === undefined ? undefined : borrowForAcceptance(accept)));
  } catch (error) {
    if (error?.code === "program_update" && (error.operation === "updateObservedPixels" || error.operation === "updateObservedPixelsWith")) {
      invalid("context", "expected opaque registered sRGB RGBA8 planes");
    }
    throw error;
  } finally { inputs?.free(); }
}

export function observedPixelScope(snapshot, pixels) {
  if (!pixels.length) return {};
  const region = snapshot.observedPixelRegion();
  const expected = pixels[0].region;
  if (!region || region.x !== expected.x || region.y !== expected.y || region.width !== expected.width || region.height !== expected.height) {
    authoringError("resolution.observedPixelRegion", "Core omitted the registered pixel region", "color_core_contract");
  }
  return {scope: "observed-pixels", region, rendering: "unknown"};
}
