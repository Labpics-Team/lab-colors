/** The host stages two Canvas textures and displays the selected CSS paints in the same task. */
export async function verifyObservedPixels(api, host, nonce) {
  const width = 32, height = 24, x = -7, y = 11;
  const grid = api.pixelGrid({x, y, width, height});
  const c = api.colors(), a = c.surface("a"), b = c.surface("b");
  const ink = c.role("ink", "#808080", {domain: "neutral"}).on(a, {opacity: 0.5});
  const clear = c.fixed("clear", "#2c2c2c").on(b, {opacity: 0});
  c.separate(ink, clear, [0.7, 2]);
  const program = await c.compile({ink, clear});
  const root = document.createElement("section");
  const canvas = document.createElement("canvas");
  canvas.width = width * 2;
  canvas.height = height;
  root.append(canvas);
  host.append(root);
  const screen = canvas.getContext("2d", {willReadFrequently: true});
  function texture(inverse) {
    const source = document.createElement("canvas");
    source.width = width;
    source.height = height;
    const draw = source.getContext("2d");
    draw.fillStyle = inverse ? "white" : "black";
    draw.fillRect(0, 0, width, height);
    draw.fillStyle = inverse ? "black" : "white";
    draw.fillRect(width / 2, 0, width / 2, height / 2);
    draw.fillRect(0, height / 2, width / 2, height / 2);
    return draw.getImageData(0, 0, width, height);
  }
  let view;
  try {
    view = program.attach(root, {a: "#000000", b: "#ffffff"}, {nonce});
    if (!getComputedStyle(root).getPropertyValue("--a")) throw new Error("the initial CSS surface was not installed");
    function present(left, right) {
      const update = view.set({a: grid.surface(left), b: grid.surface(right)});
      if (update.state === "committed") {
        const style = getComputedStyle(root);
        for (const [source, offset, paint] of [[left, 0, "--ink"], [right, width, "--clear"]]) {
          screen.putImageData(source, offset, 0);
          screen.fillStyle = style.getPropertyValue(paint).trim();
          screen.fillRect(offset, 0, width, height);
        }
      }
      return update;
    }
    const left = texture(false), right = texture(true);
    const accepted = present(left, right);
    const capture = () => screen.getImageData(0, 0, canvas.width, height).data;
    const initial = capture();
    const paints = () => {
      const style = getComputedStyle(root);
      return [style.getPropertyValue("--ink"), style.getPropertyValue("--clear")].join("|");
    };
    const initialPaints = paints();
    if (accepted.state !== "committed" || accepted.frame.scope !== "observed-pixels"
      || accepted.frame.rendering !== "unknown" || accepted.frame.values.ink.rgb.join() !== "84,84,84"
      || getComputedStyle(root).getPropertyValue("--a") || getComputedStyle(root).getPropertyValue("--b")) {
      throw new Error("missing observed-pixel adaptation");
    }
    // Verify the actual compositor for all pixels and both displayed materials.
    for (let i = 0; i < width * height; i++) {
      const pos = 4 * (Math.floor(i / width) * canvas.width + i % width);
      const expected = (left.data[i * 4] + 84) / 2;
      for (let channel = 0; channel < 4; channel++) {
        const ink = channel === 3 ? 255 : expected;
        if (Math.abs(initial[pos + channel] - ink) > (channel === 3 ? 0 : 1)
          || initial[pos + 4 * width + channel] !== right.data[i * 4 + channel]) {
          throw new Error("rendered materials differ from the accepted textures and paint");
        }
      }
    }
    const changed = texture(true);
    // getImageData returns unpremultiplied RGBA. A translucent texel still depends on its backing layer.
    const partial = document.createElement("canvas").getContext("2d");
    partial.canvas.width = width;
    partial.canvas.height = height;
    partial.putImageData(right, 0, 0);
    partial.clearRect(0, 0, 1, 1);
    partial.fillStyle = "rgb(255 0 0 / 0.5)";
    partial.fillRect(0, 0, 1, 1);
    const transparent = partial.getImageData(0, 0, width, height);
    let transparencyError;
    try { present(left, transparent); } catch (error) { transparencyError = error; }
    if (transparent.data[0] !== 255 || transparent.data[3] !== 128
      || transparencyError?.code !== "color_invalid_context" || view.current !== accepted.frame) {
      throw new Error("a translucent device pixel was silently flattened");
    }
    changed.data.set([0, 0, 0, 255], changed.data.length - 4);
    const rejected = present(left, changed);
    const captureAfter = capture();
    const witness = rejected.proposed?.diagnostics?.find(d => d.requirement === "visible-pair-separation")?.pixelWitness;
    if (rejected.state !== "rejected" || witness?.x !== x + width - 1 || witness.y !== y + height - 1
      || view.current !== accepted.frame || paints() !== initialPaints
      || !initial.every((byte, i) => byte === captureAfter[i])) {
      throw new Error("a rejected single pixel changed the installed composition or lost its coordinate");
    }
    const reversed = present(right, left);
    if (reversed.state !== "committed" || view.current === accepted.frame || capture()[0] === initial[0]) {
      throw new Error("the next co-registered update did not replace the displayed textures");
    }
    return {scope: accepted.frame.scope, paint: accepted.frame.values.ink.rgb, witness, comparedPixels: width * height * 2,
      translucent: {red: transparent.data[0], alpha: transparent.data[3], code: transparencyError.code}};
  } finally {
    view?.dispose();
    program.dispose();
    root.remove();
  }
}
