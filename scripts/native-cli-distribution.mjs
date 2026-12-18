import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmod, copyFile, lstat, mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { distributionNotices, licenseInventory, verifyLicenseInventory } from "./distribution-licenses.mjs";

const REPO_ROOT = resolve(fileURLToPath(new URL("..", import.meta.url)));
const REPOSITORY = "https://github.com/Labpics-Team/lab-colors";
const ATTESTATION_TYPE = "https://in-toto.io/Statement/v1";
const EVIDENCE_SCHEMA = 1;
const UUID_DNS_NAMESPACE = Buffer.from("6ba7b8109dad11d180b400c04fd430c8", "hex");

export function fail(message) {
  throw new Error(message);
}

export function sha256(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}

function stable(value) {
  if (Array.isArray(value)) return value.map(stable);
  if (value && typeof value === "object") {
    return Object.fromEntries(Object.keys(value).sort().map((key) => [key, stable(value[key])]));
  }
  return value;
}

export function stableJson(value) {
  return `${JSON.stringify(stable(value), null, 2)}\n`;
}

export function command(name, args, options = {}) {
  try {
    return execFileSync(name, args, {
      cwd: options.cwd ?? REPO_ROOT,
      encoding: options.encoding ?? "utf8",
      input: options.input,
      env: options.env ?? process.env,
      maxBuffer: 64 * 1024 * 1024,
      stdio: options.stdio ?? ["pipe", "pipe", "pipe"],
    });
  } catch (error) {
    const stderr = error?.stderr?.toString().trim();
    const stdout = error?.stdout?.toString().trim();
    fail(`${name} ${args.join(" ")} failed${stderr || stdout ? `: ${[stderr, stdout].filter(Boolean).join("\n")}` : ""}`);
  }
}

function packageRef(pkg) {
  const source = pkg.source ?? "workspace";
  return `cargo:${pkg.name}@${pkg.version}#${source}`;
}

async function fileEvidence(path, displayPath) {
  const status = await lstat(path);
  if (!status.isFile()) fail(`${displayPath} must be a regular file`);
  const bytes = await readFile(path);
  if (bytes.length === 0) fail(`${displayPath} is empty`);
  return { path: displayPath, bytes: bytes.length, sha256: sha256(bytes) };
}

export function exactSha(value, label) {
  if (!/^[0-9a-f]{40}$/u.test(value ?? "")) fail(`${label} must be a full lowercase Git SHA`);
}

function rustHostTriple(verbose) {
  const match = /^host:\s*(\S+)$/mu.exec(verbose);
  if (!match) fail("rustc -vV did not report a host triple");
  const host = match[1];
  if (!/^[A-Za-z0-9_.+]+(?:-[A-Za-z0-9_.+]+){2,}$/u.test(host)) {
    fail("rustc -vV reported a malformed host triple");
  }
  return host;
}

export function nativeCliDistribution(name, benchmarkPair, verifyBenchmark) {
  const product = `labcolors-${name}`;
  const packageName = `${product}-cli`;
  const distribution = `${name}-distribution`;
  const predicateType = `https://lab.pics/attestations/${distribution}/v1`;
  const attestationName = `${name}.intoto.json`;

  function evidencePaths(windows) {
    return {
      binary: windows ? `${product}.exe` : product,
      sbom: `${name}.sbom.cdx.json`,
      licenses: `${name}.licenses.json`,
      notices: "NOTICES.txt",
      benchmark: `${name}.benchmark.json`,
    };
  }

  function bomSerialNumber(sourceSha) {
    exactSha(sourceSha, "SBOM source SHA");
    const digest = createHash("sha1")
      .update(UUID_DNS_NAMESPACE)
      .update(`${REPOSITORY}\0${sourceSha}\0${packageName}`, "utf8")
      .digest();
    const bytes = Buffer.from(digest.subarray(0, 16));
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const hex = bytes.toString("hex");
    return `urn:uuid:${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
  }

  function cyclonedxComponent(pkg, sourceSha) {
    const component = {
      type: pkg.name === packageName ? "application" : "library",
      "bom-ref": packageRef(pkg),
      name: pkg.name,
      version: pkg.version,
    };
    if (pkg.source?.startsWith("registry+")) {
      component.purl = `pkg:cargo/${encodeURIComponent(pkg.name)}@${encodeURIComponent(pkg.version)}`;
    } else if (pkg.source == null) {
      component.properties = [
        { name: "labpics:source-repository", value: REPOSITORY },
        { name: "labpics:source-commit", value: sourceSha },
      ];
    }
    if (pkg.license) component.licenses = [{ expression: pkg.license }];
    return component;
  }

  function buildSbom(metadata, sourceSha) {
    const root = metadata.packages.find((pkg) => pkg.name === packageName);
    if (!root) fail(`cargo metadata has no ${packageName} package`);
    const byId = new Map(metadata.packages.map((pkg) => [pkg.id, pkg]));
    const nodes = new Map((metadata.resolve?.nodes ?? []).map((node) => [node.id, node]));
    const selected = new Set();
    const queue = [root.id];
    while (queue.length > 0) {
      const id = queue.shift();
      if (selected.has(id)) continue;
      selected.add(id);
      const node = nodes.get(id);
      if (!node) continue;
      for (const dep of node.deps ?? []) {
        const admittedKinds = (dep.dep_kinds ?? []).filter((kind) => kind.kind !== "dev");
        if (admittedKinds.length > 0) queue.push(dep.pkg);
      }
    }
    const packages = [...selected].map((id) => byId.get(id)).filter(Boolean);
    packages.sort((a, b) => packageRef(a).localeCompare(packageRef(b), "en"));
    const refs = new Set(packages.map(packageRef));
    const dependencies = packages.map((pkg) => {
      const node = nodes.get(pkg.id);
      const dependsOn = (node?.deps ?? [])
        .filter((dep) => refs.has(packageRef(byId.get(dep.pkg))))
        .filter((dep) => (dep.dep_kinds ?? []).some((kind) => kind.kind !== "dev"))
        .map((dep) => packageRef(byId.get(dep.pkg)))
        .sort();
      return { ref: packageRef(pkg), dependsOn: [...new Set(dependsOn)] };
    });
    return {
      bomFormat: "CycloneDX",
      specVersion: "1.6",
      serialNumber: bomSerialNumber(sourceSha),
      version: 1,
      metadata: {
        component: cyclonedxComponent(root, sourceSha),
        properties: [
          { name: "labpics:evidence-kind", value: distribution },
          { name: "labpics:source-commit", value: sourceSha },
        ],
      },
      components: packages.map((pkg) => cyclonedxComponent(pkg, sourceSha)),
      dependencies,
    };
  }

  async function verifyBundle(directory, expectedSourceSha) {
    exactSha(expectedSourceSha, "expected source SHA");
    const attestationPath = resolve(directory, attestationName);
    const attestationStatus = await lstat(attestationPath);
    if (!attestationStatus.isFile()) fail(`${attestationName} must be a regular file`);
    const attestationBytes = await readFile(attestationPath);
    const attestation = JSON.parse(attestationBytes);
    if (attestation._type !== ATTESTATION_TYPE || attestation.predicateType !== predicateType) {
      fail(`${name} attestation has an unsupported type`);
    }
    if (!Array.isArray(attestation.subject) || attestation.subject.length !== 1) {
      fail(`${name} attestation must bind exactly one binary subject`);
    }
    const predicate = attestation.predicate;
    if (predicate?.schemaVersion !== EVIDENCE_SCHEMA || predicate?.source?.commit !== expectedSourceSha) {
      fail(`${name} attestation source identity mismatch`);
    }
    if (predicate.source.repository !== REPOSITORY || predicate.build?.noRebuild !== true) {
      fail(`${name} attestation repository/build contract mismatch`);
    }
    const files = predicate.evidence;
    const target = predicate.build?.target;
    if (typeof target !== "string" || !/^[A-Za-z0-9_.+]+(?:-[A-Za-z0-9_.+]+){2,}$/u.test(target)) {
      fail(`${name} attestation build target is malformed`);
    }
    const canonicalPaths = evidencePaths(target.split("-").includes("windows"));
    const expectedEntries = [attestationName, ...Object.values(canonicalPaths)].sort();
    const actualEntries = (await readdir(directory, { withFileTypes: true }))
      .map((entry) => entry.name)
      .sort();
    if (actualEntries.length !== expectedEntries.length || actualEntries.some((name, index) => name !== expectedEntries[index])) {
      fail(`${name} distribution directory is not the canonical closed file set`);
    }
    for (const key of Object.keys(canonicalPaths)) {
      const record = files?.[key];
      if (!record || !/^[0-9a-f]{64}$/u.test(record.sha256 ?? "") || !Number.isSafeInteger(record.bytes) || record.bytes <= 0) {
        fail(`${name} attestation has malformed ${key} evidence`);
      }
      if (record.path !== canonicalPaths[key] || record.path.includes("/") || record.path.includes("\\")) {
        fail(`${name} attestation has non-canonical ${key} evidence path`);
      }
      const actual = await fileEvidence(resolve(directory, record.path), record.path);
      if (actual.bytes !== record.bytes || actual.sha256 !== record.sha256) {
        fail(`${name} ${key} evidence bytes changed`);
      }
    }
    const binaryDigest = files.binary.sha256;
    const subject = attestation.subject[0];
    if (subject.name !== files.binary.path || subject.digest?.sha256 !== binaryDigest) {
      fail(`${name} attestation subject does not bind the binary evidence`);
    }
    const sbom = JSON.parse(await readFile(resolve(directory, files.sbom.path), "utf8"));
    if (
      sbom.bomFormat !== "CycloneDX" ||
      sbom.specVersion !== "1.6" ||
      sbom.serialNumber !== bomSerialNumber(expectedSourceSha)
    ) {
      fail(`${name} SBOM is not attestable CycloneDX 1.6`);
    }
    const root = sbom.components?.filter((component) => component.name === packageName);
    if (!root || root.length !== 1 || root[0].type !== "application") fail(`${name} SBOM root is not exact`);
    if (sbom.components.some((component) => !(component.licenses ?? []).some((entry) => typeof entry.expression === "string" && entry.expression.length > 0))) {
      fail(`${name} SBOM contains a component without declared license expression`);
    }
    const licenses = JSON.parse(await readFile(resolve(directory, files.licenses.path), "utf8"));
    verifyLicenseInventory(licenses, sbom);
    const benchmark = JSON.parse(await readFile(resolve(directory, files.benchmark.path), "utf8"));
    verifyBenchmark(benchmark, expectedSourceSha);
    return { attestationSha256: sha256(attestationBytes), binarySha256: binaryDigest };
  }

  async function generate(options) {
    const sourceSha = options.sourceSha;
    exactSha(sourceSha, "source SHA");
    const head = command("git", ["rev-parse", "HEAD"]).trim();
    if (head !== sourceSha) fail(`checked-out HEAD ${head} != source SHA ${sourceSha}`);
    const treeSha = command("git", ["rev-parse", "HEAD^{tree}"]).trim();
    const changes = command("git", ["status", "--porcelain=v1", "--untracked-files=all"]).trim();
    if (changes) fail(`tracked source is dirty and cannot attest ${sourceSha}`);

    const out = resolve(options.out);
    await mkdir(out, { recursive: true });
    const paths = evidencePaths(process.platform === "win32");
    const binaryPath = resolve(out, paths.binary);
    await copyFile(resolve(options.binary), binaryPath);
    await chmod(binaryPath, 0o755);

    const rustcVerbose = command("rustc", ["-vV"]);
    const rustHost = rustHostTriple(rustcVerbose);
    const metadata = JSON.parse(command("cargo", ["metadata", "--locked", "--format-version", "1", "--filter-platform", rustHost]));
    const sbom = buildSbom(metadata, sourceSha);
    await writeFile(resolve(out, paths.sbom), stableJson(sbom));
    await writeFile(resolve(out, paths.licenses), stableJson(licenseInventory(sbom)));
    await writeFile(resolve(out, paths.notices), await distributionNotices(metadata, sbom));

    const benchmark = await benchmarkPair(
      binaryPath, options.baselineBinary ?? null, sourceSha, options.baselineSha ?? null,
    );
    benchmark.environment = {
      platform: process.platform,
      arch: process.arch,
      node: process.version,
      rustc: rustcVerbose.trim(),
      cargo: command("cargo", ["-V"]).trim(),
    };
    benchmark.source = {
      candidate: sourceSha,
      baseline: options.baselineSha ?? null,
    };
    await writeFile(resolve(out, paths.benchmark), stableJson(benchmark));

    const evidence = {};
    for (const [kind, path] of Object.entries(paths)) {
      evidence[kind] = await fileEvidence(resolve(out, path), path);
    }
    const cargoLock = await fileEvidence(resolve(REPO_ROOT, "Cargo.lock"), "Cargo.lock");
    const attestation = {
      _type: ATTESTATION_TYPE,
      subject: [{ name: evidence.binary.path, digest: { sha256: evidence.binary.sha256 } }],
      predicateType,
      predicate: {
        schemaVersion: EVIDENCE_SCHEMA,
        source: { repository: REPOSITORY, commit: sourceSha, tree: treeSha },
        build: {
          profile: "release",
          target: rustHost,
          cargoLockSha256: cargoLock.sha256,
          noRebuild: true,
        },
        evidence,
        boundary: {
          semanticAuthority: false,
          registryPublication: false,
          deployedAdoption: false,
        },
      },
    };
    await writeFile(resolve(out, attestationName), stableJson(attestation));
    const verified = await verifyBundle(out, sourceSha);
    return { ...verified, evidence };
  }

  function parseArgs(argv) {
    const [commandName, ...rest] = argv;
    if (!commandName || !["generate", "verify"].includes(commandName)) {
      fail(`usage: ${distribution}.mjs <generate|verify> ...`);
    }
    const options = {};
    for (let i = 0; i < rest.length; i += 2) {
      const flag = rest[i];
      const value = rest[i + 1];
      if (!flag?.startsWith("--") || value == null) fail(`invalid argument near ${flag ?? "<end>"}`);
      options[flag.slice(2)] = value;
    }
    return { commandName, options };
  }

  async function main() {
    const { commandName, options } = parseArgs(process.argv.slice(2));
    if (commandName === "generate") {
      for (const required of ["binary", "source-sha", "out"]) if (!options[required]) fail(`--${required} is required`);
      if (Boolean(options["baseline-binary"]) !== Boolean(options["baseline-sha"])) {
        fail("--baseline-binary and --baseline-sha must be provided together");
      }
      const result = await generate({
        binary: options.binary,
        sourceSha: options["source-sha"],
        out: options.out,
        baselineBinary: options["baseline-binary"],
        baselineSha: options["baseline-sha"],
      });
      console.log(stableJson(result).trim());
      return;
    }
    if (!options.dir || !options["source-sha"]) fail("verify requires --dir and --source-sha");
    console.log(stableJson(await verifyBundle(resolve(options.dir), options["source-sha"])).trim());
  }

  function run(url) {
    if (process.argv[1] !== fileURLToPath(url)) return;
    main().catch((error) => {
      console.error(error instanceof Error ? error.message : String(error));
      process.exitCode = 1;
    });
  }

  return { buildSbom, verifyBundle, run };
}
