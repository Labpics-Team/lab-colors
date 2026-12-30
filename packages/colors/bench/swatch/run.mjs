import {spawn} from "node:child_process";
import {createHash} from "node:crypto";
import {once} from "node:events";
import {createServer} from "node:http";
import {mkdir, readFile, readdir, writeFile} from "node:fs/promises";
import {createRequire} from "node:module";
import {cpus, release, totalmem} from "node:os";
import {dirname, join, resolve, sep} from "node:path";
import {createInterface} from "node:readline";
import {fileURLToPath} from "node:url";

const root = dirname(fileURLToPath(import.meta.url));
const installed = createRequire(join(process.cwd(), "package.json"));
const {chromium} = installed("playwright-core");
const [directory, pkgPath = dirname(installed.resolve("@labpics/colors/package.json")), rounds = "20"] = process.argv.slice(2);
if (!directory) throw Error("pass a new output directory for the timing and memory samples");
const sdk = resolve(pkgPath);
const output = resolve(directory);
await mkdir(output);
const timings = Number(rounds);
if (!Number.isInteger(timings) || timings < 1) throw Error("invalid warm round count");
const sha = data => createHash("sha256").update(data).digest("hex");
const binary = await readFile(join(sdk, "pkg/labcolors_bg.wasm"));
const metadata = JSON.parse(await readFile(join(sdk, "package.json"), "utf8"));
const jsSha = {};
for (const file of [...(await readdir(sdk)).filter(f => f.endsWith(".js")), "pkg/labcolors.js"]) {
    jsSha[file] = sha(await readFile(join(sdk, file)));
}
const manifest = {start: new Date().toISOString(), os: release(), cpu: cpus()[0].model, logicalCPUs: cpus().length,
    physicalBytes: totalmem(), node: process.version, playwright: installed("playwright-core/package.json").version,
    sdkVersion: metadata.version, wasmSHA256: sha(binary), wasmBytes: binary.length, jsSha,
    command: process.argv.slice(1), displayed: false, warmTrials: timings};
const server = createServer(async (req, res) => {
    try {
        const path = new URL(req.url, "http://127.0.0.1").pathname;
        const file = resolve(sdk, "." + path.slice(4));
        const html = '<!doctype html><script type="importmap">{"imports":{"@labpics/colors":"/sdk/index.js"}}</script>';
        let bytes, type;
        if (path === "/") { bytes = html; type = "text/html"; }
        else if (path === "/consumer.js") { bytes = await readFile(join(root,"consumer.js")); type = "text/javascript"; }
        else if (path.startsWith("/sdk/") && file.startsWith(sdk + sep)) {
            bytes = await readFile(file);
            type = file.endsWith(".wasm") ? "application/wasm" : "text/javascript";
        } else { res.writeHead(404).end(); return; }
        res.writeHead(200, {"Content-Type":type,"Cross-Origin-Opener-Policy":"same-origin","Cross-Origin-Embedder-Policy":"require-corp"}).end(bytes);
    } catch { res.writeHead(404).end(); }
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const summaries = [];
const writeJSON = (name, data) => writeFile(join(output, name + ".json"), JSON.stringify(data, null, 2) + "\n");
async function measure(kind, size) {
    const args = ["--force-color-profile=srgb"];
    const launcher = await chromium.launchServer({headless:true, channel:"chrome", args,
        ...(process.env.CHROME_PATH ? {executablePath:process.env.CHROME_PATH} : {})});
    let browser, monitor;
    try {
        browser = await chromium.connect(launcher.wsEndpoint());
        const page = await browser.newPage();
        page.on("pageerror", error => console.error(error));
        const cdp = await page.context().newCDPSession(page);
        manifest.chrome = browser.version();
        manifest.browserCommandLine = launcher.process().spawnargs;
        await page.goto("http://127.0.0.1:" + server.address().port + "/");
        const setup = await page.evaluate(async config => {
            window.probe = await (await import("/consumer.js")).prepare(config);
            return {beforeWasmBytes:probe.memorySize(),crossOriginIsolated};
        }, {kind, size});
        await cdp.send("HeapProfiler.collectGarbage");
        const beforeHeap = await cdp.send("Runtime.getHeapUsage");
        monitor = spawn(process.env.PYTHON || "python", [join(root, "rss.py"), String(launcher.process().pid)],
            {stdio:["pipe","pipe","inherit"],windowsHide:true});
        const lines = createInterface({input:monitor.stdout})[Symbol.asyncIterator]();
        const initial = JSON.parse((await lines.next()).value);
        manifest.psutil = initial.psutil;
        const samples = [];
        for (let index = 0; index <= timings; index++) {
            const result = await page.evaluate(() => probe.run());
            samples.push({index, ...result, heap: await cdp.send("Runtime.getHeapUsage")});
        }
        monitor.stdin.end("end\n");
        const rss = JSON.parse((await lines.next()).value);
        await cdp.send("HeapProfiler.collectGarbage");
        const afterGC = await cdp.send("Runtime.getHeapUsage");
        await page.evaluate(() => probe.close());
        const warm = samples.slice(1).map(s=>s.latencyMs).sort((a,b)=>a-b);
        const mid = Math.floor(warm.length / 2);
        const median = warm.length % 2 ? warm[mid] : (warm[mid-1] + warm[mid]) / 2;
        const peak = field => Math.max(beforeHeap[field], ...samples.map(s=>s.heap[field]));
        const summary = {kind,size,firstMs:samples[0].latencyMs,medianMs:median,p95Ms:warm[Math.ceil(warm.length*.95)-1],
            draws:[...new Set(samples.map(s=>s.draws))],beforeWasmBytes:setup.beforeWasmBytes,
            highWasmBytes:Math.max(...samples.map(s=>s.wasmBytes)),beforeHeap,afterGC,
            highJsBytes:peak("usedSize"),highBackingBytes:peak("backingStorageSize"),
            baseRss:initial.initial[1],highRss:Math.max(...rss.map(row=>row[1])),endRss:rss.at(-1)[1],rssSamples:rss.length};
        await writeJSON(kind + "-" + size, {setup,beforeHeap,samples,afterGC,rss,summary});
        summaries.push(summary);
        await writeJSON("summary",summaries);
        console.log(JSON.stringify(summary));
    } finally {
        if (monitor && monitor.exitCode === null) monitor.stdin.end();
        if (browser) await browser.close();
        await launcher.close();
    }
}
try {
    for (const size of [256,512])
        for (const kind of ["scene","white","yellow"])
            await measure(kind, size);
} finally {
    manifest.end = new Date().toISOString();
    await writeJSON("manifest",manifest);
    server.close();
}
