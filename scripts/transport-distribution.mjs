import { execFileSync } from "node:child_process";
import { performance } from "node:perf_hooks";
import { command, fail, nativeCliDistribution } from "./native-cli-distribution.mjs";

const BENCHMARK_SCHEMA = 1;
const WARMUP_ROUNDS = 7;
const MEASURED_ROUNDS = 31;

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
  const output = execFileSync(binary, args, {
    input,
    maxBuffer: 16 * 1024 * 1024,
    stdio: ["pipe", "pipe", "pipe"],
  });
  return { milliseconds: performance.now() - start, output };
}

function parseReferenceWire() {
  const path = "crates/labcolors-core/contracts/certificate-envelope-v1/reference-vectors.tsv";
  const text = command("git", ["show", `HEAD:${path}`]);
  const row = text.split("\n").find((line) => line.startsWith("canonical-binary-body\t"));
  if (!row) fail("canonical certificate transport vector is missing");
  const wireHex = row.split("\t")[2];
  if (!wireHex || !/^[0-9a-f]+$/u.test(wireHex) || wireHex.length % 2 !== 0) {
    fail("canonical certificate transport vector is malformed");
  }
  return Buffer.from(wireHex, "hex");
}

function exercise(binary, wire) {
  const parsed = timed(binary, ["parse", "--format", "jsonl", "-"], wire);
  const inspected = timed(binary, ["inspect", "--format", "jsonl", "-"], wire);
  const serialized = timed(binary, ["serialize", "--format", "jsonl", "-"], parsed.output);
  if (!serialized.output.equals(wire)) fail(`${binary}: parse/serialize round-trip drifted`);
  return {
    parse: parsed.milliseconds,
    inspect: inspected.milliseconds,
    serialize: serialized.milliseconds,
  };
}

export function benchmarkPair(candidateBinary, baselineBinary = null) {
  const wire = parseReferenceWire();
  const candidate = { parse: [], inspect: [], serialize: [] };
  const baseline = baselineBinary ? { parse: [], inspect: [], serialize: [] } : null;
  for (let i = 0; i < WARMUP_ROUNDS; i += 1) {
    if (baselineBinary && i % 2 === 0) exercise(baselineBinary, wire);
    exercise(candidateBinary, wire);
    if (baselineBinary && i % 2 !== 0) exercise(baselineBinary, wire);
  }
  for (let i = 0; i < MEASURED_ROUNDS; i += 1) {
    const firstBaseline = baselineBinary && i % 2 === 0;
    const runs = [];
    if (firstBaseline) runs.push(["baseline", baselineBinary]);
    runs.push(["candidate", candidateBinary]);
    if (baselineBinary && !firstBaseline) runs.push(["baseline", baselineBinary]);
    for (const [kind, binary] of runs) {
      const values = exercise(binary, wire);
      const target = kind === "candidate" ? candidate : baseline;
      for (const operation of Object.keys(values)) target[operation].push(values[operation]);
    }
  }
  const result = {
    schemaVersion: BENCHMARK_SCHEMA,
    workload: {
      id: "certificate-envelope-reference-vector-cli-process-v1",
      fixtureBytes: wire.length,
      warmupRounds: WARMUP_ROUNDS,
      measuredRounds: MEASURED_ROUNDS,
      operations: ["parse", "inspect", "serialize"],
      method: "alternating-process-wall-clock-hrtime",
    },
    candidate: Object.fromEntries(Object.entries(candidate).map(([key, values]) => [key, summarize(values)])),
  };
  if (baseline) {
    result.baseline = Object.fromEntries(Object.entries(baseline).map(([key, values]) => [key, summarize(values)]));
    result.pairedMedianRatioCandidateOverBaseline = Object.fromEntries(
      Object.keys(candidate).map((operation) => {
        const ratios = candidate[operation].map((value, index) => value / baseline[operation][index]);
        return [operation, Number(percentile(ratios.sort((a, b) => a - b), 50).toFixed(6))];
      }),
    );
  }
  return result;
}

function verifyBenchmark(benchmark) {
  if (benchmark.schemaVersion !== BENCHMARK_SCHEMA || benchmark.workload?.measuredRounds !== MEASURED_ROUNDS) {
    fail("transport benchmark receipt is malformed");
  }
  for (const operation of ["parse", "inspect", "serialize"]) {
    const sample = benchmark.candidate?.[operation];
    if (sample?.n !== MEASURED_ROUNDS || !(sample.minMs > 0) || !(sample.p95Ms >= sample.medianMs)) {
      fail(`transport benchmark ${operation} summary is invalid`);
    }
  }
}

const { buildSbom, verifyBundle, run } = nativeCliDistribution("transport", benchmarkPair, verifyBenchmark);
export { buildSbom, verifyBundle };
run(import.meta.url);
