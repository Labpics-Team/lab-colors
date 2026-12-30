import { spawnSync } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { performance } from "node:perf_hooks";
import { command, exactSha, fail, nativeCliDistribution, sha256, stableJson } from "./native-cli-distribution.mjs";

const BENCHMARK_SCHEMA = 2;
const WARMUP_ROUNDS = 7;
const MEASURED_ROUNDS = 31;
const GOOD_TERMINAL_SRGB8 = [128, 128, 128];
const REJECTED_EXIT = 4;
const FIXTURE_GOOD = "crates/labcolors-evaluate-cli/examples/declared-point.json";
const FIXTURE_REJECTED = "crates/labcolors-evaluate-cli/examples/rejected-point.json";

function percentile(sorted, p) {
  if (sorted.length === 0) fail("cannot compute percentile of empty sample");
  const rank = Math.ceil((p / 100) * sorted.length) - 1;
  return sorted[Math.max(0, Math.min(sorted.length - 1, rank))];
}

function summarize(samples) {
  const sorted = [...samples].sort((a, b) => a - b);
  return {
    n: sorted.length,
    minMs: Number(sorted[0].toFixed(6)),
    medianMs: Number(percentile(sorted, 50).toFixed(6)),
    p95Ms: Number(percentile(sorted, 95).toFixed(6)),
    maxMs: Number(sorted.at(-1).toFixed(6)),
  };
}

function timed(binary, args, input) {
  const start = performance.now();
  const result = spawnSync(binary, args, {
    input,
    maxBuffer: 16 * 1024 * 1024,
    stdio: ["pipe", "pipe", "pipe"],
  });
  if (result.error) fail(`${binary} ${args.join(" ")} failed to spawn`);
  if (result.status !== 0) {
    const stderr = result.stderr?.toString().trim();
    fail(`${binary} ${args.join(" ")} exited ${result.status}${stderr ? `: ${stderr.slice(0, 200)}` : ""}`);
  }
  return { milliseconds: performance.now() - start, output: result.stdout, stderr: result.stderr };
}

function readFixtures(sourceSha) {
  exactSha(sourceSha, "fixture source SHA");
  return {
    sourceSha,
    good: command("git", ["show", `${sourceSha}:${FIXTURE_GOOD}`], { encoding: "buffer" }),
    rejected: command("git", ["show", `${sourceSha}:${FIXTURE_REJECTED}`], { encoding: "buffer" }),
  };
}

function describeFixtures(fixtures) {
  exactSha(fixtures.sourceSha, "fixture source SHA");
  const result = { sourceSha: fixtures.sourceSha };
  for (const [kind, path] of [["good", FIXTURE_GOOD], ["rejected", FIXTURE_REJECTED]]) {
    const bytes = fixtures[kind];
    if (!Buffer.isBuffer(bytes) || bytes.length === 0 || bytes.length > 2 * 1024 * 1024) {
      fail(`${kind}: expected a bounded JSON fixture`);
    }
    const utf8 = bytes.toString("utf8");
    if (!Buffer.from(utf8).equals(bytes)) fail(`${kind}: fixture is not UTF-8`);
    const request = JSON.parse(utf8);
    const release = request?.profile?.conventionReleaseSha256;
    if (!/^[0-9a-f]{64}$/u.test(release ?? "") || request.formatVersion !== 1 ||
      request.kind !== "labcolors-declared-point-request-v1" ||
      request.profile.scope !== "modeled-srgb8-point" ||
      request.profile.admission !== "declared-package-policy-candidate" ||
      request.profile.human !== "not-requested") {
      fail(`${kind}: fixture does not declare the supported nominal point profile`);
    }
    if (kind === "good") result.conventionReleaseSha256 = release;
    else if (release !== result.conventionReleaseSha256) fail("GOOD and REJECTED release identities differ");
    // Parsing is timed too: preserve whitespace, key order and all bytes except
    // the single literal release selector, whose width is always 64 hex digits.
    const selector = /"conventionReleaseSha256"(\s*:\s*)"([a-f0-9]{64})"/gu;
    const matches = [...utf8.matchAll(selector)];
    if (matches.length !== 1 || matches[0][2] !== release) fail(`${kind}: expected one literal release selector`);
    const normalized = utf8.replace(selector, (_match, separator) => `"conventionReleaseSha256"${separator}"${"0".repeat(64)}"`);
    result[kind] = { path, bytes: bytes.length, sha256: sha256(bytes), utf8,
      normalizedSha256: sha256(normalized) };
  }
  return result;
}

export function describeFixturePair(candidate, baseline = null) {
  const result = { candidate: describeFixtures(candidate), baseline: baseline ? describeFixtures(baseline) : null,
    comparison: baseline ? "same-requests-except-convention-release" : "candidate-only" };
  if (result.baseline) {
    for (const kind of ["good", "rejected"]) {
      if (result.candidate[kind].normalizedSha256 !== result.baseline[kind].normalizedSha256) {
        fail(`${kind}: paired workload differs beyond the convention release`);
      }
    }
  }
  return result;
}

function assertGoodReport(stdout, stderr, release, label) {
  if (stderr.length !== 0) fail(`${label}: expected empty stderr`);
  let report;
  try {
    report = JSON.parse(stdout.toString("utf8"));
  } catch {
    fail(`${label}: stdout is not a JSON report`);
  }
  if (report?.formatVersion !== 1 || report.ok !== true || report.kind !== "labcolors-declared-point-report-v1") {
    fail(`${label}: stdout is not a successful declared-point report`);
  }
  if (report.conventionReleaseSha256 !== release || report.scope !== "modeled-srgb8-point" ||
    report.admission !== "declared-package-policy-candidate" || report.human !== "not-requested" ||
    report.rendererProvenance !== "unverified") {
    fail(`${label}: report has the wrong release or claim scope`);
  }
  const terminal = report.terminalSrgb8;
  if (!Array.isArray(terminal) || terminal.length !== GOOD_TERMINAL_SRGB8.length ||
    terminal.some((value, index) => value !== GOOD_TERMINAL_SRGB8[index])) {
    fail(`${label}: terminal sRGB8 is not the declared GOOD point`);
  }
  return report;
}

function exercise(binary, fixtures, fixturePath, release) {
  const viaStdin = timed(binary, [], fixtures.good);
  const stdinReport = assertGoodReport(viaStdin.output, viaStdin.stderr, release, `${binary}: stdin-json`);
  const viaFile = timed(binary, [fixturePath], Buffer.alloc(0));
  assertGoodReport(viaFile.output, viaFile.stderr, release, `${binary}: file-json`);
  if (!viaFile.output.equals(viaStdin.output)) fail(`${binary}: file and stdin reports diverged`);
  const compact = Buffer.from(JSON.stringify(JSON.parse(fixtures.good)));
  const viaJsonl = timed(binary, ["--format", "jsonl", "-"], compact);
  if (viaJsonl.output.filter((byte) => byte === 0x0a).length !== 1) {
    fail(`${binary}: jsonl output is not a single line`);
  }
  const jsonlReport = assertGoodReport(viaJsonl.output, viaJsonl.stderr, release, `${binary}: stdin-jsonl`);
  if (stableJson(jsonlReport) !== stableJson(stdinReport)) fail(`${binary}: jsonl and json reports diverged`);
  return { "stdin-json": viaStdin.milliseconds, "file-json": viaFile.milliseconds, "stdin-jsonl": viaJsonl.milliseconds };
}

function assertRefusal(binary, input, exit, code) {
  const result = spawnSync(binary, [], { input, maxBuffer: 16 * 1024 * 1024, stdio: ["pipe", "pipe", "pipe"] });
  if (result.error) fail(`${binary}: ${code} fixture run failed to spawn`);
  if (result.status !== exit || result.stdout.length !== 0) fail(`${binary}: expected ${code} exit ${exit} and empty stdout`);
  let report;
  try { report = JSON.parse(result.stderr.toString("utf8")); }
  catch { fail(`${binary}: ${code} stderr is not a JSON refusal`); }
  if (stableJson(report) !== stableJson({ formatVersion: 1, ok: false, error: { domain: "clean-convention", code } })) {
    fail(`${binary}: expected typed ${code} refusal`);
  }
}

export async function benchmarkPair(candidateBinary, baselineBinary, sourceSha, baselineSha = null) {
  return benchmarkPairWithFixtures(candidateBinary, baselineBinary, readFixtures(sourceSha),
    baselineSha ? readFixtures(baselineSha) : null);
}

export async function benchmarkPairWithFixtures(candidateBinary, baselineBinary, candidateFixtures, baselineFixtures = null) {
  if (Boolean(baselineBinary) !== Boolean(baselineFixtures)) fail("baseline binary and fixtures must be provided together");
  const fixtures = describeFixturePair(candidateFixtures, baselineFixtures);
  const crossRelease = fixtures.baseline && fixtures.candidate.conventionReleaseSha256 !== fixtures.baseline.conventionReleaseSha256;
  const scratch = await mkdtemp(join(tmpdir(), "labcolors-evaluate-dist-"));
  try {
    const inputs = { candidate: candidateFixtures, baseline: baselineFixtures };
    const paths = { candidate: join(scratch, "candidate.json"), baseline: join(scratch, "baseline.json") };
    const samples = { candidate: { "stdin-json": [], "file-json": [], "stdin-jsonl": [] } };
    const binaries = { candidate: candidateBinary };
    if (baselineBinary) { binaries.baseline = baselineBinary; samples.baseline = { "stdin-json": [], "file-json": [], "stdin-jsonl": [] }; }
    for (const [kind, binary] of Object.entries(binaries)) {
      await writeFile(paths[kind], inputs[kind].good);
      assertRefusal(binary, inputs[kind].rejected, REJECTED_EXIT, "rejected_by_convention");
    }
    if (crossRelease) {
      assertRefusal(candidateBinary, baselineFixtures.good, 3, "unsupported_convention_release");
      assertRefusal(baselineBinary, candidateFixtures.good, 3, "unsupported_convention_release");
    }
    for (let i = 0; i < WARMUP_ROUNDS + MEASURED_ROUNDS; i += 1) {
      const order = baselineBinary ? (i % 2 === 0 ? ["baseline", "candidate"] : ["candidate", "baseline"]) : ["candidate"];
      for (const kind of order) {
        const values = exercise(binaries[kind], inputs[kind], paths[kind], fixtures[kind].conventionReleaseSha256);
        if (i >= WARMUP_ROUNDS) {
          for (const operation of Object.keys(values)) samples[kind][operation].push(values[operation]);
        }
      }
    }
    const result = {
      schemaVersion: BENCHMARK_SCHEMA,
      workload: { id: "evaluate-declared-point-cli-process-v2", warmupRounds: WARMUP_ROUNDS,
        measuredRounds: MEASURED_ROUNDS, operations: ["stdin-json", "file-json", "stdin-jsonl"],
        method: "alternating-process-wall-clock-hrtime", fixtures },
      correctness: { goodTerminalSrgb8: [...GOOD_TERMINAL_SRGB8], rejectedExit: REJECTED_EXIT,
        rejectedCode: "rejected_by_convention", crossReleaseRefusals: crossRelease ? "unsupported_convention_release" : "not-applicable" },
      candidate: Object.fromEntries(Object.entries(samples.candidate).map(([key, values]) => [key, summarize(values)])),
    };
    if (samples.baseline) {
      result.baseline = Object.fromEntries(Object.entries(samples.baseline).map(([key, values]) => [key, summarize(values)]));
      result.pairedRatios = Object.fromEntries(Object.keys(samples.candidate).map((operation) => {
        const ratios = samples.candidate[operation].map((value, index) => value / samples.baseline[operation][index]);
        return [operation, Number(percentile(ratios.sort((a, b) => a - b), 50).toFixed(6))];
      }));
    }
    return result;
  } finally { await rm(scratch, { recursive: true, force: true }); }
}

function verifyBenchmark(benchmark, expectedSourceSha) {
  if (benchmark.schemaVersion !== BENCHMARK_SCHEMA || benchmark.workload?.measuredRounds !== MEASURED_ROUNDS) {
    fail("evaluate benchmark receipt is malformed");
  }
  if (benchmark.workload?.id !== "evaluate-declared-point-cli-process-v2") {
    fail("evaluate benchmark workload is not the declared-point process");
  }
  const recordedFixtures = benchmark.workload.fixtures;
  const decodeFixtures = (record) => {
    if (typeof record?.good?.utf8 !== "string" || typeof record?.rejected?.utf8 !== "string") {
      fail("evaluate benchmark fixture bytes are missing");
    }
    return { sourceSha: record.sourceSha, good: Buffer.from(record.good.utf8), rejected: Buffer.from(record.rejected.utf8) };
  };
  const fixtures = describeFixturePair(decodeFixtures(recordedFixtures?.candidate),
    recordedFixtures?.baseline ? decodeFixtures(recordedFixtures.baseline) : null);
  if (stableJson(recordedFixtures) !== stableJson(fixtures)) fail("evaluate benchmark fixture metadata differs from its bytes");
  if (fixtures.candidate.sourceSha !== expectedSourceSha || benchmark.source?.candidate !== expectedSourceSha ||
    (fixtures.baseline?.sourceSha ?? null) !== benchmark.source?.baseline) {
    fail("evaluate benchmark fixture source identity mismatch");
  }
  const crossRelease = fixtures.baseline && fixtures.candidate.conventionReleaseSha256 !== fixtures.baseline.conventionReleaseSha256;
  const correctness = benchmark.correctness;
  if (!Array.isArray(correctness?.goodTerminalSrgb8) ||
    correctness.goodTerminalSrgb8.length !== GOOD_TERMINAL_SRGB8.length ||
    correctness.goodTerminalSrgb8.some((value, index) => value !== GOOD_TERMINAL_SRGB8[index]) ||
    correctness.rejectedExit !== REJECTED_EXIT || correctness.rejectedCode !== "rejected_by_convention" ||
    correctness.crossReleaseRefusals !== (crossRelease ? "unsupported_convention_release" : "not-applicable")) {
    fail("evaluate benchmark correctness is not the declared GOOD/REJECTED pair");
  }
  if (!fixtures.baseline && (benchmark.baseline !== undefined || benchmark.pairedRatios !== undefined)) {
    fail("evaluate benchmark has unbound baseline measurements");
  }
  for (const kind of fixtures.baseline ? ["candidate", "baseline"] : ["candidate"]) {
    for (const operation of ["stdin-json", "file-json", "stdin-jsonl"]) {
      const sample = benchmark[kind]?.[operation];
      if (sample?.n !== MEASURED_ROUNDS || ![sample.minMs, sample.medianMs, sample.p95Ms, sample.maxMs].every(Number.isFinite) ||
        !(sample.minMs > 0) || !(sample.medianMs >= sample.minMs) || !(sample.p95Ms >= sample.medianMs) || !(sample.maxMs >= sample.p95Ms)) {
        fail(`evaluate benchmark ${kind} ${operation} summary is invalid`);
      }
      if (kind === "baseline" && (!Number.isFinite(benchmark.pairedRatios?.[operation]) || benchmark.pairedRatios[operation] <= 0)) {
        fail(`evaluate benchmark ${operation} paired ratio is invalid`);
      }
    }
  }
}

const { buildSbom, verifyBundle, run } = nativeCliDistribution("evaluate", benchmarkPair, verifyBenchmark);
export { buildSbom, verifyBundle };
run(import.meta.url);
