#!/usr/bin/env python3
"""Run a separate JVM application using only the distribution's Maven repository."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import zipfile

from build_native import ROOT, digest, run


def bytes_literal(values):
    return "byteArrayOf(" + ",".join(str(value if value < 128 else value - 256) for value in values) + ")"


def build_consumer(distribution, output, executable=None):
    if output.exists():
        raise ValueError("consumer output must be new")
    manifest = json.loads((distribution / "desktop-release-manifest.json").read_text(encoding="utf-8"))
    archive = distribution / "LabColors.desktop.zip"
    if manifest["sourceCommit"] != run("git", "rev-parse", "HEAD", capture=True) or digest(archive) != manifest["archiveSha256"]:
        raise ValueError("consumer received the wrong SDK revision or archive")
    repository = output / "sdk"
    with zipfile.ZipFile(archive) as bundle:
        for name in bundle.namelist():
            if name.startswith("/") or ".." in Path(name).parts or "\\" in name:
                raise ValueError("unsafe distribution path")
        bundle.extractall(repository)
    project = repository / "example"
    shutil.copytree(ROOT / "bindings/kotlin/desktop/consumer/src", project / "src", dirs_exist_ok=True)
    vectors = json.loads((ROOT / "conformance/program-runtime-v1.json").read_text(encoding="utf-8"))
    authoring = json.loads((ROOT / "conformance/program-authoring-v3.json").read_text(encoding="utf-8"))
    if authoring["schemaVersion"] != 1:
        raise ValueError("unknown Program authoring fixture")
    authoring_rows = [f'    "{name}" to "{wire}"' for name, wire in authoring.items()
                      if name not in ("schemaVersion", "provenance")]
    outlines = [f'    "{name}" to listOf({r}, {g}, {b})'
                for name, (r, g, b) in vectors["materialOutline"].items()]
    authoring_tests = project / "src/main/kotlin/pics/lab/colors/conformance"
    authoring_tests.mkdir(parents=True)
    shutil.copy2(ROOT / "bindings/kotlin/conformance/ProgramAuthoringV3.kt", authoring_tests)
    rows = []
    for row in vectors["history"]:
        background = row.get("backgrounds", [])
        values = [value for rgb in background for value in rgb]
        ids = "listOf(" + ",".join(str(index + 1) + "u" for index in range(len(background))) + ")"
        reason = str(row["unknownReason"]) + "u" if "unknownReason" in row else "null"
        rgb = bytes_literal(row["rgb"]) if "rgb" in row else "null"
        rows.append(f'    Frame({row["revision"]}uL, {ids}, {bytes_literal(values)}, {reason}, "{row["state"]}", {rgb})')
    core_tree = run("git", "rev-parse", "HEAD:crates/labcolors-core", capture=True)
    source = ('package consumer\n'
              f'const val expectedCoreTree = "{core_tree}"\n'
              'data class Frame(val revision: ULong, val ids: List<UInt>, val background: ByteArray, '
              'val reason: UInt?, val state: String, val rgb: ByteArray?)\n'
              f'val fixedWire = "{vectors["fixed"]}"\nval adaptiveWire = "{vectors["adaptive"]}"\n'
              'val history = listOf(\n' + ',\n'.join(rows) + '\n)\n'
              'val materialOutline = mapOf(\n' + ',\n'.join(outlines) + '\n)\n'
              'val authoringV3Wires = mapOf(\n' + ',\n'.join(authoring_rows) + '\n)\n')
    (project / "src/main/kotlin/consumer/Vectors.kt").write_text(source, encoding="utf-8")
    if executable is None:
        sys.path.insert(0, str(ROOT / "bindings/kotlin/ci"))
        from gradle_distribution import gradle
        executable = gradle(output / "tools")
    run(str(executable), "--no-daemon", "--max-workers=2", "distZip", cwd=project)
    # Gradle resolved the SDK through the external project's Maven dependency.
    # Compare its runtime JAR in the portable application with the published one.
    version = manifest["version"]
    jar = repository / "repository/pics/lab/colors-desktop" / version / f"colors-desktop-{version}.jar"
    built, = (project / "build/distributions").glob("*.zip")
    with zipfile.ZipFile(built) as application:
        resolved = application.read(f"{built.stem}/lib/{jar.name}")
    if hashlib.sha256(resolved).hexdigest() != digest(jar):
        raise ValueError("installed SDK JAR differs from the published Maven artifact")
    return built.rename(output / "desktop-consumer.zip")


def run_consumer(archive, expected_sha256=None, platform=None):
    if expected_sha256 is not None and digest(archive) != expected_sha256:
        raise ValueError("consumer distribution checksum mismatch")
    environment = dict(os.environ)
    environment.pop("JNA_LIBRARY_PATH", None)
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        with zipfile.ZipFile(archive) as bundle:
            bundle.extractall(directory)
        lib, = directory.glob("*/lib")
        command = ["java", "-Djava.awt.headless=true", "-cp", str(lib / "*"), "consumer.MainKt"]
        if platform is not None:
            command.append(platform)
        run(*command, cwd=directory, env=environment)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--run-installed"]:
        parser = argparse.ArgumentParser(description="Run the verified Gradle application on its target JVM.")
        parser.add_argument("archive", type=Path)
        parser.add_argument("sha256")
        parser.add_argument("platform")
        args = parser.parse_args(sys.argv[2:])
        run_consumer(args.archive, args.sha256, args.platform)
    else:
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument("distribution", type=Path)
        parser.add_argument("output", type=Path)
        args = parser.parse_args()
        run_consumer(build_consumer(args.distribution.resolve(), args.output.resolve()))
