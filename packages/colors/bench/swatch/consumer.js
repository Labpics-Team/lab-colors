import {colors} from "@labpics/colors";

export async function prepare({size, kind}) {
    const scene = kind === "scene";
    const mixture = kind === "yellow";
    const color = colors();
    const pigment = mixture ? "#fef300" : "#ffffff";
    const backdrop = mixture ? "#b5735d" : "#b97a57";
    const coat = color.fixed("coating", pigment).on(color.surface("paper"), {
        opacity: color.opacity({fromByte: mixture ? 16 : 0, throughByte: 255})
    });
    const program = await color.compile({coat});
    const canvas = new OffscreenCanvas(size, size);
    const ctx = canvas.getContext("2d", {alpha: false, colorSpace: "srgb", willReadFrequently: true});
    // The public compiler initialized this instance. Read only the length for telemetry.
    const {memory} = await (await import("/sdk/pkg/labcolors.js")).default();
    const expected = scene ? [185, 122, 87] : mixture ? [254, 242, 0] : [255, 255, 255];
    const rgb = v => "rgb(" + v.join(" ") + ")";
    return {
        memorySize: () => memory.buffer.byteLength,
        run() {
            let draws = 0;
            const start = performance.now();
            const selected = program.preferCleaner({paper: backdrop}, {
                presentation: scene ? "scene" : "isolated-swatch",
                draw(input) {
                    const paint = input.paint(coat);
                    ctx.globalAlpha = 1;
                    ctx.fillStyle = rgb(input.context.paper);
                    ctx.fillRect(0, 0, size, size);
                    ctx.globalAlpha = paint.opacity;
                    ctx.fillStyle = rgb(paint.rgb);
                    ctx.fillRect(0, 0, size, size);
                    draws++;
                    return ctx.getImageData(0, 0, size, size);
                }
            });
            const latencyMs = performance.now() - start;
            const {image, decision, model, ordinaryRgb, selectedRgb} = selected;
            const alpha = selected.frame.values.coat.opacity;
            if (selected.state !== "ready" || image.width !== size || image.height !== size ||
                decision !== (scene ? "outside-model" : "improved") ||
                alpha !== (scene ? 0 : mixture ? 254 / 255 : 1) ||
                (scene ? model !== null || ordinaryRgb !== null || selectedRgb !== null :
                    ordinaryRgb?.join() !== "185,122,87" || selectedRgb?.join() !== expected.join()) ||
                image.data[3] !== 255 || !expected.every((v, i) => v === image.data[i]))
                throw Error(JSON.stringify({kind, size, decision, alpha, ordinaryRgb, selectedRgb, rgba: [...image.data.slice(0,4)]}));
            const words = new Uint32Array(image.data.buffer, image.data.byteOffset, size * size);
            if (!words.every(word => word === words[0])) throw Error("nonuniform selected image");
            return {latencyMs, draws, alpha, decision, model, ordinaryRgb, selectedRgb, wasmBytes: memory.buffer.byteLength};
        },
        close: () => program.dispose()
    };
}
