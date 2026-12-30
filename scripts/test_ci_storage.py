"""Локальные байты пакета и изоляция полномочий публикации."""
from pathlib import Path
import re
import unittest

ROOT=Path(__file__).resolve().parents[1]


def job(source, name):
    match=re.search(r"(?ms)^  "+re.escape(name)+r":\n.*?(?=^  [a-zA-Z][a-zA-Z0-9_-]*:|\Z)",source)
    if not match:
        raise AssertionError("job absent: "+name)
    return match.group()


def validate(ci, package, release):
    for caller in [job(ci,"wasm"),job(release,"prepare")]:
        if "    uses: ./.github/workflows/package-worker.yml\n" not in caller:
            raise AssertionError("package preparation owner changed")
        if "secrets:" in caller or "environment:" in caller:
            raise AssertionError("preparation acquired publisher permissions")
    if "environment:" in package or "secrets." in package:
        raise AssertionError("package checks acquired credentials")
    owner=job(package,"wasm")
    for command in ["build_runtime", 'LABCOLORS_WASM_FRESH: "1"', "diff --no-dereference --recursive",
                    'node "$GITHUB_WORKSPACE/scripts/build-wasm.mjs" "$PWD"',
                    "node scripts/record-wasm-measurement.mjs", "node scripts/check-wasm-size-budget.mjs",
                    "npm run typecheck", "npm test", "npm run release:verify",
                    "wasm-pack test --headless --chrome", "node scripts/test-program-runtime-browser.mjs",
                    'test "$(node -p process.versions.node)" = "$NODE_CONSUMER_FLOOR"',
                    'node scripts/verify-package-release.mjs --package-smoke "$VERIFIED_TARBALL"']:
        blocks=re.findall(r"(?ms)^      - .*?(?=^      - |\Z)",owner)
        matches=[block for block in blocks if command in block]
        if len(matches)!=1 or "\n        if:" in matches[0] or "continue-on-error:" in matches[0]:
            raise AssertionError("package verification missing or conditional: "+command)
    if "uses: actions/download-artifact@" in owner:
        raise AssertionError("local consumers depend on external storage")
    uploads=re.findall(r"(?ms)^      - name: upload verified npm tarball and manifest\n(.*?)(?=^      - name:|\Z)",owner)
    if len(uploads)!=1 or "retention-days: 1\n" not in uploads[0]:
        raise AssertionError("release handoff has no bounded lifetime")
    expected_guard = "github.event_name == 'push' && github.ref_type == 'tag' && startsWith(github.ref_name, 'colors-v')"
    upload_conditions = re.findall(r"(?m)^        if: ([^\r\n]+)$", uploads[0])
    if upload_conditions != [expected_guard] or re.search(r"(?m)^        continue-on-error:", uploads[0]):
        raise AssertionError("release handoff became optional or lost its exact release guard")
    measurements = [block for block in blocks
                    if block.startswith("      - name: upload canonical WASM measurement\n")]
    if len(measurements) != 1:
        raise AssertionError("canonical WASM measurement needs one review handoff")
    measurement = measurements[0]
    required = [
        "        if: ${{ !cancelled() && steps.runtime-build.outputs.measurement-ready == 'true' }}\n",
        "          name: colors-wasm-measurement-${{ github.sha }}-attempt-${{ github.run_attempt }}\n",
        "          path: ${{ runner.temp }}/wasm-measurement-${{ github.job }}\n",
        "          if-no-files-found: error\n",
        "          retention-days: 3\n",
    ]
    if any(value not in measurement for value in required) or "continue-on-error:" in measurement:
        raise AssertionError("canonical measurement lost its reproduced source or bounded lifetime")
    build = next(block for block in blocks if "node scripts/record-wasm-measurement.mjs" in block)
    if "cargo clean" in build or len(re.findall(r"(?m)^          build_runtime$", build)) != 2:
        raise AssertionError("canonical builds must use two independently isolated builder invocations")
    if any(control in build for control in ["CARGO_PROFILE_", "CARGO_ENCODED_RUSTFLAGS", "wasm-pack build", "wasm-opt.js"]):
        raise AssertionError("WASM build settings must belong to the shared build script")
    if ("        id: runtime-build\n" not in build
            or build.index("node scripts/record-wasm-measurement.mjs") < build.index("diff --no-dereference --recursive")
            or owner.index(measurement) < owner.index(build)
            or owner.index(measurement) > owner.index("node scripts/check-wasm-size-budget.mjs")):
        raise AssertionError("measurement must follow reproduction and precede the mandatory size gate")
    if owner.count("uses: actions/upload-artifact@") != 2:
        raise AssertionError("package storage is limited to release and measurement consumers")
    publisher=job(release,"publish")
    if "    needs: prepare\n" not in publisher or "    environment: npm-publish\n" not in publisher:
        raise AssertionError("publish bypasses isolated verification")
    if "run-id:" in publisher or "steps.canonical-runs.outputs.ci_run_attempt" in publisher:
        raise AssertionError("release requires a retained ordinary CI archive")


class CiStorageTests(unittest.TestCase):
    def setUp(self):
        self.sources=[(ROOT/".github/workflows"/name).read_text() for name in
                      ["ci-worker.yml","package-worker.yml","publish-worker.yml"]]

    def test_current_package_graph_retains_release_and_canonical_measurement_handoffs(self):
        validate(*self.sources)

    def test_skipped_floor_external_input_and_changed_permissions_are_rejected(self):
        for index,before,after in [
            (0,'    uses: ./.github/workflows/package-worker.yml','    uses: ./.github/workflows/other.yml'),
            (1,'npm run release:verify','npm --version'),
            (1,'npm run typecheck','echo typecheck'),
            (1,'node scripts/test-program-runtime-browser.mjs','echo browser'),
            (1,'--package-smoke "$VERIFIED_TARBALL"','--help'),
            (1,"github.ref_type == 'tag'","true"),
            (1,"if: github.event_name == 'push'", "if: false && github.event_name == 'push'"),
            (1,"retention-days: 1", "retention-days: 1\n        continue-on-error: true"),
            (1,'retention-days: 1','retention-days: 90'),
            (1,'node scripts/check-wasm-size-budget.mjs','node --version'),
            (1,'node "$GITHUB_WORKSPACE/scripts/build-wasm.mjs" "$PWD"', 'wasm-pack build'),
            (1,'LABCOLORS_WASM_FRESH: "1"', 'LABCOLORS_WASM_FRESH: "0"'),
            (1,'          PROGRAM_BENCHMARK:', '          CARGO_PROFILE_RELEASE_OPT_LEVEL: s\n          PROGRAM_BENCHMARK:'),
            (1,"steps.runtime-build.outputs.measurement-ready == 'true'", "true"),
            (1,"retention-days: 3", "retention-days: 90"),
            (2,'    needs: prepare','    needs: ignored'),
            (2,'    environment: npm-publish','    environment: other'),
        ]:
            with self.subTest(before=before):
                values=list(self.sources)
                self.assertIn(before,values[index])
                values[index]=values[index].replace(before,after)
                with self.assertRaises(AssertionError):
                    validate(*values)
        values=list(self.sources)
        values[1]+='\n      - uses: actions/download-artifact@0000000000000000000000000000000000000000\n'
        with self.assertRaises(AssertionError):
            validate(*values)

    def test_measurement_cannot_be_moved_after_the_failing_size_gate(self):
        values = list(self.sources)
        source = values[1]
        transfer = next(block for block in re.findall(r"(?ms)^      - .*?(?=^      - |\Z)", source)
                        if block.startswith("      - name: upload canonical WASM measurement\n"))
        values[1] = source.replace(transfer, "") + transfer
        with self.assertRaisesRegex(AssertionError, "precede the mandatory size gate"):
            validate(*values)


def job_level_optional(source, name):
    return re.search(r"(?m)^    (?:if|continue-on-error):", job(source, name)) is not None


def workflow_steps(source, name):
    import yaml
    from ci.workflow_results import WorkflowLoader

    workflow = yaml.load(source, Loader=WorkflowLoader)
    return workflow["jobs"][name]["steps"]


def action_inputs(source, name, action):
    matches = [step for step in workflow_steps(source, name) if step.get("uses", "").startswith(action + "@")]
    if len(matches) != 1:
        raise AssertionError("expected one " + action + " step in " + name)
    return matches[0].get("with", {})


def validate_native_release(source):
    inputs = action_inputs(source, "publish", "actions/download-artifact")
    for name, expected in {
        "artifact-ids": "${{ steps.source.outputs.artifact_ids }}",
        "pattern": "${{ !steps.source.outputs.artifact_ids && format('*-sdk-{0}', steps.source.outputs.sha) || '' }}",
        "run-id": "${{ steps.source.outputs.run_id }}",
    }.items():
        if inputs.get(name) != expected:
            raise AssertionError("native release download changed: " + name)
    (publisher,) = [step for step in workflow_steps(source, "publish")
                    if step.get("run", "").startswith("python3 scripts/publish-native.py publish ")]
    if publisher.get("env", {}).get("NATIVE_SOURCE_RUN_ID") != inputs["run-id"]:
        raise AssertionError("native publication must use the downloaded run ID")


def validate_native_storage(source):
    build = job(source, "android-build")
    if job_level_optional(source, "android-build"):
        raise AssertionError("Android SDK build job became optional")
    blocks = re.findall(r"(?ms)^      - .*?(?=^      - |\Z)", build)
    uploads = [block for block in blocks if "uses: actions/upload-artifact@" in block]
    sdk_upload = [block for block in uploads if "name: android-sdk-" in block]
    if len(sdk_upload) != 1:
        raise AssertionError("Android SDK transfer missing")
    for required in ("name: android-sdk-", "if-no-files-found: error"):
        if required not in sdk_upload[0]:
            raise AssertionError("Android SDK transfer changed: " + required)
    consumer = job(source, "android-consumer")
    if job_level_optional(source, "android-consumer"):
        raise AssertionError("external Android consumer job became optional")
    consumer_steps = re.findall(r"(?ms)^      - .*?(?=^      - |\Z)", consumer)
    downloads = [block for block in consumer_steps if "uses: actions/download-artifact@" in block]
    if len(downloads) != 1:
        raise AssertionError("Android application consumer needs one artifact")
    download_names = re.findall(r"(?m)^          name: (.+)$", downloads[0])
    if len(download_names) != 1:
        raise AssertionError("Android application artifact identity missing")
    application_upload = [block for block in uploads
                          if re.findall(r"(?m)^          name: (.+)$", block) == download_names]
    if len(application_upload) != 1 or application_upload[0] == sdk_upload[0]:
        raise AssertionError("Android application transfer has no matching producer")
    if len(uploads) != len(sdk_upload) + len(application_upload):
        raise AssertionError("Android producer stores an artifact without a consumer")
    for transfer in sdk_upload + application_upload:
        if not re.search(r"(?m)^[ \t]*retention-days:[ \t]*1[ \t]*$", transfer):
            raise AssertionError("Android transfers must expire after one day")
        if "if-no-files-found: error" not in transfer:
            raise AssertionError("Android transfer can silently omit its material")
        conditions = re.findall(r"(?m)^(?:        |      - )if: (.+)$", transfer)
        expected = ["inputs.retain_release_sdk"] if transfer in sdk_upload else []
        if conditions != expected or re.search(r"(?m)^(?:        |      - )continue-on-error:", transfer):
            raise AssertionError("Android release transfer or mandatory consumer changed")
    if "include-hidden-files: true" not in application_upload[0]:
        raise AssertionError("Android application transfer can omit hidden outputs")
    diagnostics = [block for block in consumer_steps if "uses: actions/upload-artifact@" in block]
    if len(diagnostics) != 1:
        raise AssertionError("Android runtime failure context needs one diagnostic handoff")
    roots = re.findall(r"(?m)^          path: (.+)$", downloads[0])
    if len(roots) != 1 or re.findall(r"(?m)^          path: (.+)$", diagnostics[0]) != [roots[0] + "/runtime"]:
        raise AssertionError("Android runtime failure context must transfer its actual material")
    for diagnostic in diagnostics:
        if (re.findall(r"(?m)^        if: (.+)$", diagnostic) != ["failure()"]
                or not re.search(r"(?m)^          retention-days: 1[ \t]*$", diagnostic)):
            raise AssertionError("Android diagnostics must be bounded and failure-only")
    apple = job(source, "apple-package")
    apple_steps = re.findall(r"(?ms)^      - .*?(?=^      - |\Z)", apple)
    apple_uploads = [block for block in apple_steps if "uses: actions/upload-artifact@" in block]
    if len(apple_uploads) != 1:
        raise AssertionError("tested Apple SDK must reach native release")
    apple_upload = apple_uploads[0]
    apple_inputs = action_inputs(source, "apple-package", "actions/upload-artifact")
    for name, expected in {
        "name": "apple-sdk-${{ github.sha }}",
        "if-no-files-found": "error",
        "retention-days": "3",
    }.items():
        if apple_inputs.get(name) != expected:
            raise AssertionError("Apple release handoff changed: " + name)
    if apple_inputs.get("path", "").splitlines() != [
        "${{ runner.temp }}/swift-distribution/LabColors.swiftpm.zip",
        "${{ runner.temp }}/swift-distribution/swift-release-manifest.json",
        "${{ runner.temp }}/swift-distribution/SHA256SUMS",
    ]:
        raise AssertionError("Apple release handoff changed: path")
    verification = apple.find("run: python3 bindings/swift/ci/test-apple.py")
    if verification < 0:
        raise AssertionError("external Apple verification missing: test-apple.py")
    if (re.findall(r"(?m)^(?:        |      - )if: (.+)$", apple_upload) != ["inputs.retain_release_sdk"]
            or re.search(r"(?m)^(?:        |      - )continue-on-error:", apple_upload)
            or apple.index(apple_upload) < verification):
        raise AssertionError("Apple release handoff must follow successful verification")
    if source.count("uses: actions/upload-artifact@") != len(uploads) + len(diagnostics) + len(apple_uploads):
        raise AssertionError("native CI stores an unrelated artifact")
    for required_step in (
        "run: python3 bindings/kotlin/ci/prepare-consumer.py",
        'run: python3 bindings/kotlin/ci/test-consumer.py "$RUNNER_TEMP/android-consumer" --assemble',
        "run: python3 bindings/kotlin/ci/consumer_artifact.py",
    ):
        matching = [block for block in blocks if required_step in block]
        if len(matching) != 1 or re.search(r"(?m)^(?:        |      - )(?:if|continue-on-error):", matching[0]):
            raise AssertionError("Android application producer missing or optional: " + required_step)
    for required_step in (
        "uses: actions/download-artifact@",
        "uses: reactivecircus/android-emulator-runner@",
    ):
        matching = [block for block in consumer_steps if required_step in block]
        if len(matching) != 1 or re.search(r"(?m)^(?:        |      - )(?:if|continue-on-error):", matching[0]):
            raise AssertionError("external Android consumer step missing or optional: " + required_step)
    # The separate inventory command is deliberately conditional on failure; it
    # must not be mistaken for the mandatory external compile step above.
    emulator = next(block for block in consumer_steps
                    if "uses: reactivecircus/android-emulator-runner@" in block)
    expected_runtime = ('script: python3 bindings/kotlin/ci/test-consumer.py '
                        '"$RUNNER_TEMP/android-consumer" ' + '$' + '{{ matrix.page }}')
    runtime_commands = [line.strip() for line in emulator.splitlines()
                        if line.lstrip().startswith("script:")]
    if runtime_commands != [expected_runtime]:
        raise AssertionError("external Android runtime consumer is not executed in the emulator")
    for required in ("needs: android-build", "uses: actions/download-artifact@",
                     "test-consumer.py"):
        if required not in consumer:
            raise AssertionError("external Android consumer missing: " + required)
    if job_level_optional(source, "apple-package"):
        raise AssertionError("external Apple verification job became optional")
    for required in ("build-apple.py", "test-apple.py"):
        matching = [block for block in apple_steps if "run: python3 bindings/swift/ci/" + required in block]
        if len(matching) != 1:
            raise AssertionError("external Apple verification missing: " + required)
        if re.search(r"(?m)^(?:        |      - )(?:if|continue-on-error):", matching[0]):
            raise AssertionError("external Apple verification became optional: " + required)


def validate_release_sdk_routes(workflows):
    """Only the native release source run needs the final SDK archives."""
    import yaml
    from ci.workflow_results import WorkflowLoader

    documents = {name: yaml.load(source, Loader=WorkflowLoader)
                 for name, source in workflows.items()}
    native = "native-conformance-worker.yml"
    desktop = "desktop-conformance-worker.yml"
    release = "native-conformance.yml"
    role = "retain_release_sdk"
    for worker in (native, desktop):
        contract = documents[worker]["on"]["workflow_call"]["inputs"][role]
        if contract.get("type") != "boolean" or contract.get("default") != "false":
            raise AssertionError("release SDK retention must be explicitly requested")
    # Derive callers from the actual workflow graph rather than maintaining
    # a parallel list of check entrypoints.
    calls = {}
    for caller, document in documents.items():
        for value in document.get("jobs", {}).values():
            target = value.get("uses", "")
            for worker in (native, desktop):
                if target == "./.github/workflows/" + worker:
                    actual = value.get("with", {}).get(role, "false")
                    expected = ("true" if caller in (release, "ci-gate.yml") and worker == native else
                                "${{ inputs.retain_release_sdk }}" if caller == native and worker == desktop
                                else "false")
                    if actual != expected:
                        raise AssertionError("release SDK role leaked or was lost: " + caller)
                    calls[caller, worker] = calls.get((caller, worker), 0) + 1
    if any(calls.get(edge) != 1 for edge in ((release, native), ("ci-gate.yml", native), (native, desktop))):
        raise AssertionError("native release SDK handoff missing")
    # Desktop has both a release archive and mandatory in-run handoffs.
    transfers = {}
    for value in documents[desktop]["jobs"].values():
        for step in value.get("steps", []):
            if not step.get("uses", "").startswith("actions/upload-artifact@"):
                continue
            name = step.get("with", {}).get("name", "")
            if name in transfers:
                raise AssertionError("duplicate desktop artifact handoff")
            transfers[name] = step
            if name.startswith("desktop-sdk-"):
                if step.get("if") != "inputs.retain_release_sdk" or "continue-on-error" in step:
                    raise AssertionError("desktop SDK release handoff changed")
            elif name.startswith(("desktop-native-", "desktop-consumer-")):
                if "if" in step or "continue-on-error" in step:
                    raise AssertionError("desktop in-run transfer became optional")
            else:
                raise AssertionError("unclassified desktop artifact handoff")
            if step.get("with", {}).get("if-no-files-found") != "error":
                raise AssertionError("desktop artifact may silently omit material")
    for prefix in ("desktop-sdk-", "desktop-native-", "desktop-consumer-"):
        if sum(name.startswith(prefix) for name in transfers) != 1:
            raise AssertionError("desktop artifact handoff missing or duplicated: " + prefix)


def validate_mutation_storage(source):
    # Shards and their manifest cross job boundaries; the aggregate report
    # already appears in job logs and must never consume artifact quota.
    if source.count("uses: actions/upload-artifact@") != 2:
        raise AssertionError("mutation CI may only transfer its manifest and shards")
    manifest = job(source, "manifest")
    shard = job(source, "shard")
    aggregate = job(source, "aggregate")
    if ("uses: actions/upload-artifact@" not in manifest
            or "name: mutation-manifest" not in manifest):
        raise AssertionError("mutation manifest handoff missing")
    if ("uses: actions/upload-artifact@" not in shard
            or "name: mutation-shard-" not in shard):
        raise AssertionError("mutation shard handoff missing")
    # Shards are only a live workflow handoff. They must not retain 32
    # archives for a month after aggregation finishes.
    for owner, transfer in ((manifest, "mutation-manifest"), (shard, "mutation-shard-")):
        blocks = re.findall(r"(?ms)^      - .*?(?=^      - |\Z)", owner)
        uploads = [block for block in blocks if "uses: actions/upload-artifact@" in block]
        if (len(uploads) != 1 or "name: " + transfer not in uploads[0]
                or not re.search(r"(?m)^          retention-days: 2[ \t]*$", uploads[0])):
            raise AssertionError("mutation transfer must expire after two days: " + transfer)
    if "uses: actions/upload-artifact@" in aggregate or "name: mutation-report" in aggregate:
        raise AssertionError("aggregate diagnostic upload returned")
    if (not re.search(r"(?m)^    if: always\(\)$", aggregate)
            or re.search(r"(?m)^    continue-on-error:", aggregate)):
        raise AssertionError("mutation aggregation job must run after failures")
    steps = re.findall(r"(?ms)^      - .*?(?=^      - |\Z)", aggregate)
    aggregation_steps = [step for step in steps
                         if step.startswith("      - name: verify exact non-overlapping aggregate\n")]
    if len(aggregation_steps) != 1 or re.search(
            r"(?m)^        (?:if|continue-on-error):", aggregation_steps[0]):
        raise AssertionError("mutation aggregation step is missing or optional")
    # These are real shell pipelines: pipefail keeps the exit status, and no
    # command may mask it after either materialization or aggregation.
    commands = [line.strip() for line in aggregation_steps[0].splitlines()]
    tee_command = '2>&1 | tee -a "$diagnostic"'
    if (commands.count(tee_command) != 2 or commands[-1] != tee_command
            or "          set -euo pipefail\n" not in aggregation_steps[0]):
        raise AssertionError("mutation aggregation can conceal an execution failure")
    # The aggregator executes the script from the materialized source tree.
    # Match the actual shell command, not a filename fragment that never
    # appears when the path is prefixed by "$source_root".
    if not re.search(
        r'(?m)^[ \t]+python3 "\$source_root/scripts/mutation\.py" aggregate[ \t]*\\[ \t]*$',
        aggregation_steps[0],
    ):
        raise AssertionError("mutation aggregation cannot be skipped")


class NativeStorageTests(unittest.TestCase):
    def setUp(self):
        self.source = (ROOT / ".github/workflows/native-conformance-worker.yml").read_text()
        self.mutation_source = (ROOT / ".github/workflows/mutation-worker.yml").read_text()

    def test_transfers_follow_the_producer_and_diagnostics_only_follow_failure(self):
        validate_native_storage(self.source)
        validate_mutation_storage(self.mutation_source)

    def test_application_transfer_uses_its_consumer_identity_not_a_name_registry(self):
        changed = self.source.replace("name: android-consumer-", "name: verified-applications-")
        self.assertNotEqual(changed, self.source)
        validate_native_storage(changed)
        consumer = job(self.source, "android-consumer")
        mismatch = consumer.replace("name: android-consumer-", "name: unrelated-")
        with self.assertRaisesRegex(AssertionError, "matching producer"):
            validate_native_storage(self.source.replace(consumer, mismatch))
        with self.assertRaisesRegex(AssertionError, "hidden outputs"):
            validate_native_storage(self.source.replace("include-hidden-files: true", "include-hidden-files: false"))
        diagnostic = "      - name: retain runtime diagnostics on failure\n        if: failure()"
        self.assertIn(diagnostic, self.source)
        with self.assertRaisesRegex(AssertionError, "failure-only"):
            validate_native_storage(self.source.replace(diagnostic, diagnostic.replace("failure()", "always()")))

    def test_tested_apple_sdk_reaches_native_release(self):
        release = (ROOT / ".github/workflows/release-native.yml").read_text()
        validate_native_release(release)
        for before, after in (("LabColors.swiftpm.zip", "screenshots.zip"),
                              ("swift-release-manifest.json", "unrelated.json"),
                              ("swift-distribution/swift-release-manifest.json",
                               "unrelated/swift-release-manifest.json"),
                              ("retention-days: 3", "retention-days: 30"),
                              ("retention-days: 3", "retention-days: 90")):
            with self.subTest(before=before):
                self.assertIn(before, self.source)
                with self.assertRaisesRegex(AssertionError, "Apple release handoff"):
                    validate_native_storage(self.source.replace(before, after))

    def test_release_sdk_retention_is_separate_from_required_checks(self):
        workflows = {path.name: path.read_text(encoding="utf-8")
                     for path in (ROOT / ".github/workflows").iterdir()
                     if path.suffix in (".yml", ".yaml")}
        validate_release_sdk_routes(workflows)
        for file, before, after in (
            ("native-conformance.yml", "retain_release_sdk: true", "retain_release_sdk: false"),
            ("ci-gate.yml", "retain_release_sdk: true", "retain_release_sdk: false"),
            ("native-conformance-worker.yml", "retain_release_sdk: ${{ inputs.retain_release_sdk }}",
             "retain_release_sdk: true"),
            ("desktop-conformance-worker.yml", "if: inputs.retain_release_sdk", "if: false"),
            ("desktop-conformance-worker.yml", "name: desktop-sdk-", "name: discarded-sdk-"),
            ("desktop-conformance-worker.yml", "name: desktop-consumer-", "name: discarded-consumer-"),
        ):
            with self.subTest(file=file):
                self.assertIn(before, workflows[file])
                changed = dict(workflows)
                changed[file] = changed[file].replace(before, after, 1)
                with self.assertRaises(AssertionError):
                    validate_release_sdk_routes(changed)
        for name in ("retain the tested Apple SDK for native release",
                     "retain the tested Android SDK for native release"):
            before = f"      - name: {name}\n        if: inputs.retain_release_sdk\n"
            self.assertIn(before, self.source)
            for after in (before.replace("inputs.retain_release_sdk", "true"),
                          before.replace("inputs.retain_release_sdk", "false")):
                with self.assertRaises(AssertionError):
                    validate_native_storage(self.source.replace(before, after))

    def test_native_download_parameters_cannot_be_satisfied_by_comments(self):
        release = (ROOT / ".github/workflows/release-native.yml").read_text()
        for name, value in (("artifact-ids", "${{ steps.source.outputs.artifact_ids }}"),
                            ("run-id", "${{ steps.source.outputs.run_id }}")):
            with self.subTest(name=name):
                before = "          " + name + ": " + value
                after = "          # " + name + ": " + value + "\n          " + name + ": unrelated"
                self.assertIn(before, release)
                with self.assertRaisesRegex(AssertionError, "native release download changed: " + name):
                    validate_native_release(release.replace(before, after))

    def test_release_cannot_bypass_the_identified_run_in_historical_mode(self):
        release = (ROOT / ".github/workflows/release-native.yml").read_text()
        for field, error in (("run-id", "native release download changed: run-id"),
                             ("NATIVE_SOURCE_RUN_ID", "native publication must use the downloaded run ID")):
            with self.subTest(field=field):
                before = field + ": ${{ steps.source.outputs.run_id }}"
                self.assertIn(before, release)
                with self.assertRaisesRegex(AssertionError, error):
                    validate_native_release(release.replace(before, field + ": ${{ inputs.conformance_run_id }}"))

    def test_complete_runtime_failure_context_must_reach_the_diagnostic_consumer(self):
        consumer = job(self.source, "android-consumer")
        blocks = re.findall(r"(?ms)^      - .*?(?=^      - |\Z)", consumer)
        diagnostic = next(block for block in blocks if "uses: actions/upload-artifact@" in block)
        for kind, changed in (("missing", self.source.replace(diagnostic, "")),
                              ("wrong material", self.source.replace(diagnostic, diagnostic.replace("/runtime", "/unrelated")))):
            with self.subTest(kind=kind):
                with self.assertRaisesRegex(AssertionError, "failure context"):
                    validate_native_storage(changed)

    def test_reintroduced_diagnostics_and_weakened_transfer_are_rejected(self):
        for before, after in [
            ("retention-days: 1", "retention-days: 7"),
            ("retention-days: 1", "retention-days: 14"),
            ("if-no-files-found: error", "if-no-files-found: ignore"),
            ("needs: android-build", "needs: other"),
            ("test-apple.py", "skip-apple.py"),
            ("script: python3 bindings/kotlin/ci/test-consumer.py", "script: echo skip-runtime"),
            ('run: python3 bindings/kotlin/ci/test-consumer.py "$RUNNER_TEMP/android-consumer" --assemble',
             'run: echo skip-external-assembly'),
        ]:
            with self.subTest(before=before):
                self.assertIn(before, self.source)
                with self.assertRaises(AssertionError):
                    validate_native_storage(self.source.replace(before, after))
        runtime = ('script: python3 bindings/kotlin/ci/test-consumer.py '
                   '"$RUNNER_TEMP/android-consumer" ' + '$' + '{{ matrix.page }}')
        self.assertIn(runtime, self.source)
        with self.assertRaises(AssertionError):
            validate_native_storage(self.source.replace(runtime, runtime + " || true", 1))
        for command in ("build-apple.py", "test-apple.py"):
            for setting in ("if: false", "continue-on-error: true"):
                with self.subTest(command=command, setting=setting):
                    original = "        run: python3 bindings/swift/ci/" + command
                    changed = "        " + setting + "\n" + original
                    self.assertIn(original, self.source)
                    with self.assertRaises(AssertionError):
                        validate_native_storage(self.source.replace(original, changed))
        for name in ("android-build", "android-consumer", "apple-package"):
            for setting in ("if: false", "continue-on-error: true"):
                with self.subTest(job=name, setting=setting):
                    original = "  " + name + ":\n"
                    self.assertIn(original, self.source)
                    changed = self.source.replace(original, original + "    " + setting + "\n", 1)
                    with self.assertRaises(AssertionError):
                        validate_native_storage(changed)
        for step in (
            "      - uses: actions/download-artifact@",
            "        run: python3 bindings/kotlin/ci/prepare-consumer.py",
            "        run: python3 bindings/kotlin/ci/test-consumer.py",
            "      - uses: reactivecircus/android-emulator-runner@",
        ):
            with self.subTest(step=step):
                self.assertIn(step, self.source)
                if step.startswith("      -"):
                    changed = self.source.replace(step, "      - if: false\n        " + step.strip().removeprefix("- "), 1)
                else:
                    changed = self.source.replace(step, "        if: false\n" + step, 1)
                with self.assertRaises(AssertionError):
                    validate_native_storage(changed)
        with self.assertRaises(AssertionError):
            validate_native_storage(self.source + "\n      - uses: actions/upload-artifact@v4\n")
        with self.assertRaises(AssertionError):
            validate_mutation_storage(self.mutation_source.replace(
                "      - name: verify exact non-overlapping aggregate",
                "      - uses: actions/upload-artifact@v4\n"
                "      - name: verify exact non-overlapping aggregate", 1))
        with self.assertRaises(AssertionError):
            validate_mutation_storage(self.mutation_source.replace(
                'python3 "$source_root/scripts/mutation.py" aggregate',
                'echo skipped-aggregate', 1))
        aggregate_job = "  aggregate:\n    name: prove complete mutation population\n    if: always()\n"
        self.assertIn(aggregate_job, self.mutation_source)
        for replacement in (
                aggregate_job.replace("    if: always()\n", "    if: false\n"),
                aggregate_job + "    continue-on-error: true\n"):
            with self.subTest(aggregate_job=replacement):
                with self.assertRaises(AssertionError):
                    validate_mutation_storage(self.mutation_source.replace(aggregate_job, replacement, 1))
        tee_line = '          2>&1 | tee -a "$diagnostic"\n'
        self.assertEqual(self.mutation_source.count(tee_line), 2)
        prefix, separator, suffix = self.mutation_source.rpartition(tee_line)
        with self.assertRaises(AssertionError):
            validate_mutation_storage(prefix + separator.rstrip("\n") + " || true\n" + suffix)
        aggregation = "      - name: verify exact non-overlapping aggregate\n"
        self.assertIn(aggregation, self.mutation_source)
        for setting in ("if: false", "continue-on-error: true"):
            with self.subTest(aggregate_setting=setting):
                changed = self.mutation_source.replace(aggregation,
                    aggregation + "        " + setting + "\n", 1)
                with self.assertRaises(AssertionError):
                    validate_mutation_storage(changed)
        for retention in ("retention-days: 30", "retention-days: 7", "retention-days: 1"):
            with self.subTest(mutation_retention=retention):
                changed = self.mutation_source.replace("retention-days: 2", retention, 1)
                self.assertNotEqual(changed, self.mutation_source)
                with self.assertRaises(AssertionError):
                    validate_mutation_storage(changed)
        for before, after in (
            ("name: mutation-manifest", "name: dropped-manifest"),
            ("name: mutation-shard-", "name: dropped-shard-"),
        ):
            with self.subTest(before=before):
                self.assertIn(before, self.mutation_source)
                with self.assertRaises(AssertionError):
                    validate_mutation_storage(self.mutation_source.replace(before, after, 1))


if __name__=="__main__":
    unittest.main()
