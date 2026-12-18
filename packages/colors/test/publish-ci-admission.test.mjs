import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import { gunzipSync, gzipSync } from "node:zlib";
import { repackPublicationTarball } from "../../../scripts/verify-publication.mjs";
import { parseAllDocuments } from "yaml";

const workflow = (name) => readFileSync(new URL("../../../.github/workflows/" + name, import.meta.url), "utf8");
const publisher = workflow("publish-worker.yml");
const sha = "1234567890abcdef1234567890abcdef12345678";
const repository = "Labpics-Team/lab-colors";

function stepScript(source, id) {
  const lines = source.split("\n");
  const anchors = lines.flatMap((line, index) => line.trim() === "id: " + id ? [index] : []);
  assert.equal(anchors.length, 1, "publication must execute one " + id + " admission");
  const start = lines.findIndex((line, index) => index > anchors[0] && /^\s+node <<'NODE'\s*$/u.test(line));
  assert.ok(start > anchors[0], id + " admission script is absent");
  const indent = lines[start].match(/^\s*/u)[0];
  const end = lines.findIndex((line, index) => index > start && line === indent + "NODE");
  assert.ok(end > start, id + " admission script is not terminated");
  return lines.slice(start + 1, end).map((line) => {
    assert.ok(line === "" || line.startsWith(indent), "malformed workflow script indentation");
    return line.slice(indent.length);
  }).join("\n");
}

function matrixRows(matrix) {
  if (matrix === undefined) return [{}];
  assert.ok(matrix && typeof matrix === "object" && !Array.isArray(matrix), "matrix must be declared in YAML");
  const axes = Object.keys(matrix).filter((key) => key !== "include" && key !== "exclude");
  let original = axes.length ? [{}] : [];
  for (const axis of axes) {
    assert.ok(Array.isArray(matrix[axis]) && matrix[axis].length > 0, "matrix axis must contain values");
    original = original.flatMap((row) => matrix[axis].map((value) => ({ ...row, [axis]: value })));
    assert.ok(original.length <= 256, "producer matrix exceeds the native job limit");
  }
  const includes = matrix.include ?? [], excludes = matrix.exclude ?? [];
  assert.ok(Array.isArray(includes) && Array.isArray(excludes), "matrix include/exclude must be lists");
  const equal = (left, right) => JSON.stringify(left) === JSON.stringify(right);
  for (const exclusion of excludes) {
    assert.ok(exclusion && typeof exclusion === "object" && !Array.isArray(exclusion), "matrix exclude must be a mapping");
  }
  original = original.filter((row) => !excludes.some((exclude) =>
    Object.entries(exclude).every(([key, value]) => equal(row[key], value))));
  const rows = original.map((row) => ({ ...row }));
  for (const addition of includes) {
    assert.ok(addition && typeof addition === "object" && !Array.isArray(addition), "matrix include must be a mapping");
    const matches = original.flatMap((row, index) =>
      axes.every((axis) => !(axis in addition) || equal(row[axis], addition[axis])) ? [index] : []);
    if (matches.length) for (const index of matches) Object.assign(rows[index], addition);
    else rows.push({ ...addition });
  }
  assert.ok(rows.length > 0 && rows.length <= 256, "producer matrix must yield native jobs");
  return rows;
}

// References follow local calls; job names retain caller depth and multiplicity.
function producerGraph(entry, readWorkflow = workflow) {
  const names = [], jobKeys = new Set(), references = new Set(), documents = new Map();
  function visit(file, callers, ancestors) {
    assert.ok(!ancestors.includes(file), "recursive workflow call: " + [...ancestors, file].join(" -> "));
    if (!documents.has(file)) {
      const docs = parseAllDocuments(readWorkflow(file), { strict: true, uniqueKeys: true });
      assert.equal(docs.length, 1, "producer must contain one YAML document");
      assert.deepEqual([...docs[0].errors, ...docs[0].warnings], [], "ambiguous producer YAML: " + file);
      const value = docs[0].toJS({ maxAliasCount: 100 });
      assert.ok(value?.jobs && typeof value.jobs === "object" && !Array.isArray(value.jobs), "producer lacks jobs: " + file);
      assert.ok(Object.keys(value.jobs).length > 0, "producer has no jobs: " + file);
      documents.set(file, value);
    }
    for (const [id, job] of Object.entries(documents.get(file).jobs)) {
      assert.ok(job && typeof job === "object" && !Array.isArray(job), "invalid producer job: " + id);
      assert.ok(job.if === undefined || job.if === true || job.if === "always()" || job.if === "${{ always() }}",
        "healthy fixture cannot assume conditional producer success: " + id);
      const template = job.name ?? id;
      assert.equal(typeof template, "string", "producer job name must be text");
      for (const row of matrixRows(job.strategy?.matrix)) {
        const name = template.replace(/\$\{\{\s*matrix\.([A-Za-z_][A-Za-z0-9_.-]*)\s*\}\}/gu, (_, key) => {
          const value = key.split(".").reduce((value, part) => value?.[part], row);
          assert.ok(["string", "number", "boolean"].includes(typeof value), "unresolved matrix job name: " + key);
          return String(value);
        });
        assert.ok(name.length > 0 && !name.includes("${{"), "unresolved producer job name: " + name);
        if (job.uses !== undefined) {
          assert.ok(job.steps === undefined && job["runs-on"] === undefined, "workflow call cannot contain an inline job");
          assert.equal(typeof job.uses, "string", "workflow call must be text");
          const local = job.uses.match(/^\.\/\.github\/workflows\/([A-Za-z0-9_-]+\.ya?ml)$/u);
          assert.ok(local, "producer call escaped its own source revision: " + job.uses);
          references.add(local[1]);
          visit(local[1], [...callers, name], [...ancestors, file]);
        } else {
          assert.ok(job["runs-on"] && Array.isArray(job.steps) && job.steps.length > 0, "producer lacks an executable job: " + id);
          jobKeys.add(`${file}:${id}`);
          names.push([...callers, name].join(" / "));
        }
      }
    }
  }
  visit(entry, [], []);
  assert.ok(names.length > 0, "producer fixture must contain actual jobs");
  return { names, jobKeys, references: [...references] };
}

function evidence(readWorkflow = workflow) {
  const ciGraph = producerGraph("ci.yml", readWorkflow);
  const primary = "native-conformance-worker.yml";
  const nativeCallers = Object.values(parseAllDocuments(readWorkflow("native-conformance.yml"))[0].toJS().jobs)
    .filter((job) => job.uses === "./.github/workflows/" + primary);
  assert.equal(nativeCallers.length, 1, "full push must call the actual native worker");
  const nativeGraph = producerGraph(primary, readWorkflow);
  nativeGraph.references.unshift(primary);
  for (const id of ["core-tests-worker", "authority-mutation-worker"]) {
    assert.ok(ciGraph.jobKeys.has(`ci-worker.yml:${id}`), `healthy control lacks ${id}`);
  }
  assert.ok(ciGraph.names.some((name) => name.endsWith(" / test")), "healthy control lacks the full verification aggregate");
  const run = (id, file, references) => ({
    id, run_attempt: 1, path: ".github/workflows/" + file,
    head_sha: sha, head_branch: "main", event: "push", head_repository: { full_name: repository },
    status: "completed", conclusion: "success", referenced_workflows: references,
  });
  const references = (graph) => graph.references.map((file) => ({
    path: repository + "/.github/workflows/" + file + "@" + sha, sha,
  }));
  const ci = run(101, "ci.yml", references(ciGraph));
  const native = run(202, "native-conformance.yml", references(nativeGraph));
  const jobs = (id, names) => names.map((name, index) => ({
    id: id * 100 + index, run_id: id, name: "caller / nested caller / " + name,
    status: "completed", conclusion: "success",
  }));
  return {
    runs: { "ci.yml": [ci], "native-conformance.yml": [native] },
    jobs: { 101: jobs(101, ciGraph.names), 202: jobs(202, nativeGraph.names) },
  };
}

async function admit(record, script = stepScript(publisher, "canonical-runs")) {
  const writes = [], errors = [], requests = [];
  const process = { env: {
    GITHUB_REPOSITORY: repository, GITHUB_REPOSITORY_ID: "29", GITHUB_SHA: sha,
    GITHUB_API_URL: "https://github-api.example.invalid", GITHUB_OUTPUT: "/fixture/output",
    GH_READ_TOKEN: "fixture-read-token",
  } };
  const fetch = async (input) => {
    const url = new URL(input);
    requests.push(url.href);
    assert.ok(requests.length <= 30, "admission must have bounded API reads");
    assert.equal(url.origin, process.env.GITHUB_API_URL);
    let payload;
    const runMatch = url.pathname.match(/\/actions\/workflows\/([^/]+)\/runs$/u);
    const jobMatch = url.pathname.match(/\/actions\/runs\/(\d+)\/jobs$/u);
    if (runMatch) {
      assert.equal(url.searchParams.get("head_sha"), sha);
      assert.equal(url.searchParams.get("branch"), "main");
      assert.equal(url.searchParams.get("event"), "push");
      payload = { workflow_runs: record.runs[decodeURIComponent(runMatch[1])] ?? [] };
    } else if (jobMatch) {
      payload = { jobs: record.jobs[jobMatch[1]] ?? [] };
    } else {
      throw new Error("unexpected API route: " + url.pathname);
    }
    return { ok: true, json: async () => structuredClone(payload) };
  };
  // The actual shared Python reader runs against bounded recorded API inputs;
  // ZIP access on the npm path is deliberately not provided.
  function nativeQualification(command, args) {
    assert.equal(command, "python3");
    assert.deepEqual(Array.from(args.slice(0, 2)), ["scripts/publish-native.py", "qualification"]);
    const execution = spawnSync(globalThis.process.platform === "win32" ? "python" : "python3", ["-B", "-c", `
import importlib.util, json, os, sys
p = importlib.util.spec_from_file_location("publish_native", sys.argv[1])
m = importlib.util.module_from_spec(p)
p.loader.exec_module(m)
record = json.load(sys.stdin)
prefix = "repos/" + os.environ["GITHUB_REPOSITORY"]
def api(path):
    if path == prefix + "/actions/runs/" + sys.argv[2]:
        return next(r for r in record["runs"]["native-conformance.yml"] if r["id"] == int(sys.argv[2]))
    if path.startswith(prefix + "/actions/workflows/ci-gate.yml/runs?"):
        assert "event=merge_group&head_sha=" + os.environ["GITHUB_SHA"] in path
        return {"total_count": len(record["queues"]), "workflow_runs": record["queues"]}
    if path == prefix + "/commits/" + os.environ["GITHUB_SHA"]:
        return record["commit"]
    for entry in record.get("queues", []):
        if path == prefix + "/actions/runs/" + str(entry["id"]):
            return entry
    if path.startswith(prefix + "/actions/runs/") and path.partition("?")[0].endswith("/jobs"):
        jobs = record["jobs"][path.split("/")[5]]
        return {"total_count": len(jobs), "jobs": jobs}
    raise AssertionError("Unexpected native qualification API: " + path)
m.api = api
m.qualification(sys.argv[2])
`, fileURLToPath(new URL("../../../scripts/publish-native.py", import.meta.url)), args[2]], {
      env: { ...globalThis.process.env, ...process.env },
      input: JSON.stringify(record), encoding: "utf8", timeout: 5000,
    });
    if (execution.status !== 0) throw new Error(execution.stderr || String(execution.error));
    return execution.stdout;
  }
  const require = (name) => {
    if (name === "node:child_process") return { execFileSync: nativeQualification };
    assert.equal(name, "node:fs");
    return { appendFileSync(path, value, encoding) {
      assert.equal(path, "/fixture/output");
      assert.equal(encoding, "utf8");
      writes.push(value);
    } };
  };
  await runInNewContext(script, {
    process, fetch, require, URLSearchParams,
    console: { log() {}, error(error) { errors.push(String(error)); } },
  }, { timeout: 1000, filename: "publish-canonical-runs.cjs" });
  return { writes, errors, exitCode: process.exitCode ?? 0, requests };
}

function assertRefused(result, reason) {
  assert.equal(result.exitCode, 1, result.errors.join("\n"));
  assert.deepEqual(result.writes, [], "a refused run must not export partial release authority");
  assert.match(result.errors.join("\n"), reason);
}

test("publication admits successful current producer jobs at arbitrary caller depth", async () => {
  const result = await admit(evidence());
  assert.equal(result.exitCode, 0, result.errors.join("\n"));
  assert.deepEqual(result.errors, []);
  assert.deepEqual(result.writes, ["ci_run_id=101\nci_run_attempt=1\nnative_run_id=202\n"]);
});

test("publication keeps a successful historical full retry without fetching any SDKs", async () => {
  const record = evidence();
  record.runs["native-conformance.yml"][0].run_attempt = 3;
  const result = await admit(record);
  assert.equal(result.exitCode, 0, result.errors.join("\n"));
  assert.deepEqual(result.writes, ["ci_run_id=101\nci_run_attempt=1\nnative_run_id=202\n"]);
});

function promotedEvidence() {
  const record = evidence();
  const native = record.runs["native-conformance.yml"][0];
  const repo = { id: 29, full_name: repository };
  native.referenced_workflows = []; // Nothing from the skipped native worker is required here.
  record.queues = [{ ...native, id: 303, path: ".github/workflows/ci-gate.yml",
    event: "merge_group", head_branch: "gh-readonly-queue/main/pr-123-exact",
    repository: repo, head_repository: repo,
    referenced_workflows: evidence().runs["native-conformance.yml"][0].referenced_workflows }];
  record.commit = { sha, parents: [{ sha: "1".repeat(40) }], commit: { tree: { sha: "2".repeat(40) } } };
  record.jobs[303] = [...record.jobs[202].map((job) => ({ ...job, run_id: 303, head_sha: sha, run_attempt: 1 })),
    { name: "CI", run_id: 303, head_sha: sha, run_attempt: 1, status: "completed", conclusion: "success",
      completed_at: "2026-12-18T08:42:04Z" }];
  record.jobs[202] = [
    { name: "Native conformance", run_id: 202, head_sha: sha, run_attempt: 1, status: "completed", conclusion: "skipped" },
    { name: "Resolve the tested native SDKs", run_id: 202, head_sha: sha, run_attempt: 1,
      status: "completed", conclusion: "success", steps: [
        { name: "Retain the selected queue origin", status: "completed", conclusion: "success",
          started_at: "2026-12-18T08:42:23Z" }] },
  ];
  return record;
}

test("npm admits the exact retained queue qualification without requiring unexpired SDKs", async () => {
  const result = await admit(promotedEvidence());
  assert.equal(result.exitCode, 0, result.errors.join("\n"));
  assert.deepEqual(result.writes, ["ci_run_id=101\nci_run_attempt=1\nnative_run_id=202\n"]);
});

test("npm refuses unrelated or unverified queue evidence, never writing partial authority", async () => {
  for (const [change, reason] of [
    [(record) => { record.jobs[202][1].steps[0].conclusion = "failure"; }, /did not retain/u],
    [(record) => { record.queues[0].run_attempt = 2; }, /first-attempt queue/u],
    [(record) => { record.jobs[303] = record.jobs[303].filter((j) => !j.name.endsWith(" / desktop package")); }, /desktop package/u],
    [(record) => { record.jobs[303].at(-1).completed_at = "2026-12-18T08:42:24Z"; }, /at the time of selection/u],
    [(record) => { record.queues.push({ ...record.queues[0], id: 304 }); }, /no unambiguous exact CI merge run/u],
    [(record) => { record.jobs[202].push({ ...record.jobs[303].find((j) => j.name.endsWith(" / desktop package")),
      run_id: 202, conclusion: "failure" }); }, /primary worker is missing/u],
  ]) {
    const record = promotedEvidence();
    change(record);
    assertRefused(await admit(record), reason);
  }
});

test("producer fixture preserves YAML names, transitive calls and duplicate job suffixes", () => {
  const files = {
    "entry.yml": "jobs:\n  left:\n    name: \"first: caller\"\n    uses: &call ./.github/workflows/child.yml\n  right:\n    name: >-\n      another caller\n    uses: *call\n",
    "child.yml": "jobs:\n  nested:\n    uses: ./.github/workflows/leaf.yml\n",
    "leaf.yml": "jobs:\n  check:\n    name: 'quoted: leaf'\n    runs-on: ubuntu-latest\n    steps: [{run: true}]\n",
  };
  const graph = producerGraph("entry.yml", (file) => files[file]);
  assert.deepEqual(graph.references, ["child.yml", "leaf.yml"]);
  assert.deepEqual(graph.names, ["first: caller / nested / quoted: leaf", "another caller / nested / quoted: leaf"]);
});

test("producer fixture rejects unknown, cyclic and ambiguous workflow declarations", () => {
  const leaf = "jobs:\n  check:\n    name: check\n    steps: [{run: true}]\n";
  for (const [source, reason] of [
    ["jobs:\n  call:\n    uses: foreign/repo/.github/workflows/worker.yml@main\n", /escaped/u],
    ["jobs:\n  call:\n    uses: ./.github/workflows/unknown.yml\n", /unknown workflow/u],
    ["jobs:\n  call:\n    uses: ./.github/workflows/entry.yml\n", /recursive/u],
    ["jobs:\n  check: {name: first}\n  check: {name: second}\n", /ambiguous/u],
    ["jobs:\n  check:\n    name: ${{ github.unknown }}\n", /unresolved/u],
    ["jobs:\n  check:\n    if: false\n    name: check\n", /conditional producer/u],
  ]) {
    assert.throws(() => producerGraph("entry.yml", (file) => {
      assert.ok(file === "entry.yml" || file === "leaf.yml", "unknown workflow: " + file);
      return file === "entry.yml" ? source : leaf;
    }), reason);
  }
});

test("producer fixture matrix names preserve multiplicity and include after exclude", () => {
  assert.deepEqual(matrixRows({ os: ["linux", "mac"], exclude: [{ os: "mac" }], include: [{ os: "mac", extra: true }] }),
    [{ os: "linux" }, { os: "mac", extra: true }]);
  const graph = producerGraph("entry.yml", () =>
    "jobs:\n  check:\n    name: check\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        shard: [0, 1]\n    steps: [{run: true}]\n");
  assert.deepEqual(graph.names, ["check", "check"]);
});

test("publication refuses duplicate actual reusable calls instead of deduplicating their jobs", async () => {
  const record = evidence((file) => workflow(file) + (file === "ci.yml" ?
    "\n  duplicate-ci:\n    name: Other caller\n    uses: ./.github/workflows/ci-worker.yml\n" : ""));
  assert.equal(record.runs["ci.yml"][0].referenced_workflows.filter((reference) => reference.path.includes("/ci-worker.yml@")).length, 1);
  assertRefused(await admit(record), /expected one job/u);
});

for (const condition of ["missing", "duplicate", "foreign-run", "failure", "cancelled", "skipped", "in-progress"]) {
  test("publication refuses " + condition + " verification aggregate without partial outputs", async () => {
    const record = evidence();
    const jobs = record.jobs[101];
    const index = jobs.findIndex((job) => job.name.endsWith(" / test"));
    assert.ok(index >= 0);
    if (condition === "missing") jobs.splice(index, 1);
    else if (condition === "duplicate") jobs.push({ ...jobs[index], id: 999 });
    else if (condition === "foreign-run") jobs[index].run_id = 999;
    else if (condition === "in-progress") Object.assign(jobs[index], { status: "in_progress", conclusion: null });
    else jobs[index].conclusion = condition;
    assertRefused(await admit(record), /test:/u);
  });
}

test("publication does not fall back to an old successful run after a failed or pending rerun", async () => {
  for (const [status, conclusion] of [["completed", "failure"], ["in_progress", null]]) {
    const record = evidence();
    record.runs["ci.yml"].push({ ...record.runs["ci.yml"][0], id: 303, status, conclusion });
    assertRefused(await admit(record), /303.*(?:failure|in_progress)/u);
  }
});

test("publication refuses a workflow record outside the exact main push", async () => {
  for (const file of ["ci.yml", "native-conformance.yml"]) {
    for (const [field, value] of Object.entries({
      head_sha: "0".repeat(40), event: "pull_request", head_branch: "colors-v1.2.3",
      path: ".github/workflows/other.yml",
    })) {
      const record = evidence();
      record.runs[file][0][field] = value;
      assertRefused(await admit(record), /no canonical push run/u);
    }
    const record = evidence();
    record.runs[file][0].run_attempt = 0;
    assertRefused(await admit(record), /invalid.*attempt/u);
  }
});

test("publication never releases client bytes without the formal core check", async () => {
  for (const conclusion of ["missing", "skipped"]) {
    const record = evidence();
    const jobs = record.jobs[101];
    const index = jobs.findIndex((job) => job.name.endsWith(" / formal core (Kani)"));
    assert.ok(index >= 0);
    if (conclusion === "missing") jobs.splice(index, 1);
    else jobs[index].conclusion = conclusion;
    assertRefused(await admit(record), /formal core/u);
  }
});

test("publication refuses workflow references from another source revision", async () => {
  for (const [file, index, reason] of [
    ["ci.yml", 0, /primary worker is missing or repeated/u],
    ["ci.yml", 1, /escaped the admitted source revision/u],
    ["native-conformance.yml", 0, /primary worker is missing or repeated/u],
    ["native-conformance.yml", 1, /escaped the admitted source revision/u],
  ]) {
    for (const coordinate of ["path", "sha", "both"]) {
      const record = evidence();
      const reference = record.runs[file][0].referenced_workflows[index];
      if (coordinate !== "sha") {
        reference.path = reference.path.replace(/@[0-9a-f]{40}$/u, "@" + "0".repeat(40));
      }
      if (coordinate !== "path") reference.sha = "0".repeat(40);
      assertRefused(await admit(record), reason);
    }
  }
});

test("publication rejects missing, ambiguous or unrelated workflow references", async () => {
  for (const file of ["ci.yml", "native-conformance.yml"]) {
    for (const edit of [
      () => undefined,
      (refs) => [...refs, refs[0]],
      (refs) => [...refs, { path: "foreign/repo/.github/workflows/package-worker.yml@" + sha, sha }],
      (refs) => [...refs, { path: repository + "/.github/workflows/../outside.yml@" + sha, sha }],
    ]) {
      const record = evidence();
      const run = record.runs[file][0];
      run.referenced_workflows = edit(run.referenced_workflows);
      assertRefused(await admit(record), /references are incomplete|primary worker is missing|escaped the admitted source/u);
    }
  }
});

test("publication rejects a missing native result after a successful CI run", async () => {
  const record = evidence();
  record.jobs[202] = [];
  assertRefused(await admit(record), /swift package/u);
});

test("publication requires each native terminal result even on the ordinary full push", async () => {
  for (const terminal of ["swift package (Linux)", "swift package (macOS and iOS)", "android package", "desktop package"]) {
    for (const conclusion of ["missing", "skipped", "failure"]) {
      const record = evidence();
      const jobs = record.jobs[202];
      const index = jobs.findIndex((job) => job.name.endsWith(" / " + terminal));
      assert.ok(index >= 0);
      if (conclusion === "missing") jobs.splice(index, 1);
      else jobs[index].conclusion = conclusion;
      const result = await admit(record);
      assertRefused(result, /expected one successful job/u);
      assert.ok(result.errors.some((error) => error.includes(terminal)), result.errors.join("\n"));
    }
  }
});

test("publication inventory and exports match the source package contract", () => {
  const script = stepScript(publisher, "verified-artifact");
  const boundary = script.indexOf("(async () => {");
  assert.ok(boundary > 0, "artifact validator must expose its declaration before IO");
  const declared = runInNewContext(script.slice(0, boundary) +
    "\n({ files: EXPECTED_PACKAGE_FILES, exports: EXPECTED_PACKAGE_EXPORTS });", {
    require: createRequire(import.meta.url), Buffer,
    process: { env: { GITHUB_WORKSPACE: fileURLToPath(new URL("../../../", import.meta.url)) } },
  }, { timeout: 1000, filename: "publish-package-contract.cjs" });
  const actual = JSON.parse(JSON.stringify(declared));
  const source = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
  assert.deepEqual(actual.files, source.files, "publication must retain the source package inventory");
  assert.deepEqual(actual.exports, source.exports, "publication must retain the source public API");
});

test("publication repacking controls remain canonical and preserve zero-filled payloads", (t) => {
  const directory = mkdtempSync(join(tmpdir(), "colors-publication-repack-"));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  const tarball = join(directory, "source.tgz");
  const repacked = join(directory, "repacked.tgz");
  const inventory = join(directory, "inventory.json");
  const inspector = fileURLToPath(new URL("../../../scripts/inspect-npm-tarball.py", import.meta.url));
  const env = { PATH: process.env.PATH };
  // Include full zero blocks and partial blocks: trimming NUL bytes would erase
  // real file contents as well as the padding appended by tarfile.close().
  for (const size of [0, 511, 512, 513, 8192]) {
    const files = {
      "package.json": Buffer.from(JSON.stringify({
        files: ["NOTICE.md", "payload.bin"], exports: { ".": "./index.js" },
      })),
      "NOTICE.md": Buffer.from("synthetic attribution\n"),
      "payload.bin": Buffer.alloc(size),
    };
    const python = process.platform === "win32" ? "python" : "python3";
    execFileSync(python, ["-c", `import base64, io, json, sys, tarfile
with tarfile.open(sys.argv[1], 'w:gz', format=tarfile.USTAR_FORMAT) as target:
    for name, encoded in json.load(sys.stdin).items():
        data = base64.b64decode(encoded)
        member = tarfile.TarInfo('package/' + name)
        member.size = len(data)
        target.addfile(member, io.BytesIO(data))
`, tarball], {
      env, input: JSON.stringify(Object.fromEntries(
        Object.entries(files).map(([name, bytes]) => [name, bytes.toString("base64")]),
      )),
    });
    for (const mode of ["control", "exports", "files", "extra", "missing"]) {
      writeFileSync(repacked, repackPublicationTarball(tarball, mode, env));
      const expected = Object.keys(files).filter((name) => mode !== "missing" || name !== "NOTICE.md");
      if (mode === "extra") expected.push("unreviewed.js");
      writeFileSync(inventory, JSON.stringify({ schemaVersion: 1, files: expected.sort() }));
      const result = spawnSync(python, [inspector,
        "--tarball", repacked, "--declared-inventory-json", inventory,
      ], { env, encoding: "utf8" });
      assert.ifError(result.error);
      assert.equal(result.status, 0, `${mode}, payload size ${size}: ${result.stderr}`);
      const report = JSON.parse(result.stdout);
      assert.equal(report.verdict, "canonical");
      for (const member of report.members) {
        if (mode !== "control" && member.normalizedPath === "package.json") continue;
        const bytes = member.normalizedPath === "unreviewed.js"
          ? Buffer.from("export const unreviewed = true;\n") : files[member.normalizedPath];
        assert.equal(member.size, bytes.length);
        assert.equal(member.sha256, createHash("sha256").update(bytes).digest("hex"));
      }
      if (mode === "control" && size === 513) {
        writeFileSync(repacked, gzipSync(Buffer.concat([
          gunzipSync(readFileSync(repacked)), Buffer.alloc(512),
        ])));
        const padded = spawnSync(python, [inspector,
          "--tarball", repacked, "--declared-inventory-json", inventory,
        ], { env, encoding: "utf8" });
        assert.ifError(padded.error);
        assert.equal(padded.status, 1);
        assert.match(padded.stderr, /tar stream must end with exactly two zero blocks/u);
      }
    }
  }
});
