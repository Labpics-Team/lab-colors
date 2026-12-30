import { copyFile, cp, mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

const input = name => fileURLToPath(new URL(name, import.meta.url));
const dist = name => input(`./dist/${name}`);
export const packageAssets = {
  "radix.css": new URL(import.meta.resolve("@radix-ui/themes/styles.css")),
  "colors/pkg/labcolors_bg.wasm": new URL(import.meta.resolve("@labpics/colors/pkg/labcolors_bg.wasm")),
};
const colors = new URL(".", import.meta.resolve("@labpics/colors/package.json"));
const modules = [];
for await (const file of new Bun.Glob("**/*.js").scan({ cwd: fileURLToPath(colors), onlyFiles: true })) {
  const name = file.replaceAll("\\", "/");
  modules.push([`colors/${name}`, new URL(name, colors)]);
}

export async function build() {
  await mkdir(dist(""), { recursive: true });
  const result = await Bun.build({
    entrypoints: [input("./app.jsx")],
    outdir: dist(""),
    target: "browser",
    external: ["@labpics/colors"],
    minify: true,
    metafile: true,
    define: { "process.env.NODE_ENV": '"production"' },
  });
  if (!result.success) throw new AggregateError(result.logs, "Browser bundle failed");
  for (const log of result.logs) console.warn(log.message);
  const assets = [["index.html", input("./index.html")], ["bridge.css", input("./bridge.css")],
    ...Object.entries(packageAssets), ...modules];
  await Promise.all(assets.map(async ([name, source]) => {
    const target = dist(name);
    await mkdir(dirname(target), { recursive: true });
    await copyFile(source, target);
  }));
  for (const name of ["LICENSE", "NOTICE.md", "LICENSES"]) {
    await cp(new URL(name, colors), dist(`colors/${name}`), { recursive: true });
  }
  const packages = new Set();
  for (const output of Object.values(result.metafile.outputs)) {
    for (const path of Object.keys(output.inputs)) {
      const dir = path.match(/^(.*node_modules\/(?:@[^/]+\/)?[^/]+)\//)?.[1];
      if (dir) packages.add(dir);
    }
  }
  const notices = [];
  for (const dir of [...packages].sort()) {
    const files = (await readdir(input(dir))).filter(name => /^(licen[cs]e|notice|copying)/i.test(name));
    for (const name of files) notices.push(dir + "/" + name + "\n\n" + await readFile(input(dir + "/" + name), "utf8"));
  }
  await writeFile(dist("third-party-notices.txt"), notices.join("\n\n"));
  console.log("RADIX_BUILD_OK");
}

export async function serve(port = 0) {
  const paths = ["bridge.css", "app.js", ...Object.keys(packageAssets), ...modules.map(([name]) => name)];
  const files = [["/", "index.html"], ...paths.map(name => [`/${name}`, name])];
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
