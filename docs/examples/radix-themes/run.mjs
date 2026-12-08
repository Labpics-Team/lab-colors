import { copyFile, mkdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const input = name => fileURLToPath(new URL(name, import.meta.url));
const dist = name => input(`./dist/${name}`);
export const packageAssets = {
  "radix.css": new URL(import.meta.resolve("@radix-ui/themes/styles.css")),
  "labcolors_bg.wasm": new URL(import.meta.resolve("@labpics/colors/pkg/labcolors_bg.wasm")),
};

export async function build() {
  await mkdir(dist(""), { recursive: true });
  const result = await Bun.build({
    entrypoints: [input("./app.jsx")],
    outdir: dist(""),
    target: "browser",
    minify: true,
    define: { "process.env.NODE_ENV": '"production"' },
  });
  if (!result.success) throw new AggregateError(result.logs, "Browser bundle failed");
  for (const log of result.logs) console.warn(log.message);
  await Promise.all([
    copyFile(input("./index.html"), dist("index.html")),
    copyFile(input("./bridge.css"), dist("bridge.css")),
    ...Object.entries(packageAssets).map(([name, source]) => copyFile(source, dist(name))),
  ]);
  console.log("RADIX_BUILD_OK");
}

export async function serve(port = 0) {
  const files = [["/", "index.html"], ...["bridge.css", "app.js", ...Object.keys(packageAssets)].map(name => [`/${name}`, name])];
  // The browser's readback must see the same bytes as the original page load.
  const routes = Object.fromEntries(await Promise.all(files.map(async ([route, name]) => {
    const file = Bun.file(dist(name));
    const body = new Blob([await file.arrayBuffer()], { type: file.type });
    return [route, () => new Response(body)];
  })));
  return Bun.serve({ hostname: "127.0.0.1", port, routes, fetch: () => new Response(null, { status: 404 }) });
}

if (import.meta.main) {
  await build();
  if (!process.argv.includes("--build")) console.log(`Open ${(await serve(4128)).url}`);
}
