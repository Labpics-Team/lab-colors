#!/usr/bin/env python3
"""Publish tested native distribution bytes; no compilation in the publisher."""
from __future__ import annotations

import base64
from datetime import datetime
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import sys
import zipfile


def run(*args, cwd=None, env=None, capture=False):
    result = subprocess.run(args, cwd=cwd, env=env, check=True, text=True,
                            stdout=subprocess.PIPE if capture else None)
    return result.stdout.strip() if capture else ""


def api(path):
    return json.loads(run("gh", "api", path, capture=True))


def verified_native_run(repository, run_id):
    if not re.fullmatch(r"[1-9][0-9]*", run_id):
        raise ValueError("native run ID must be a positive decimal integer")
    build = api(f"repos/{repository}/actions/runs/{run_id}")
    if (build["id"] != int(run_id) or build["path"] != ".github/workflows/native-conformance.yml"
            or (build.get("head_repository") or {}).get("full_name") != repository
            or build["status"] != "completed" or build["conclusion"] != "success"):
        raise ValueError("a successful Native conformance run from this repository is required")
    if type(build.get("run_attempt")) is not int or build["run_attempt"] < 1:
        raise ValueError("invalid Native conformance run attempt")
    return build


SOURCE_FILE = "native-source.json"
SDK_NAMES = ("android", "apple", "desktop")
SOURCE_LIMIT = 65536
NATIVE_TERMINALS = ("swift package (Linux)", "swift package (macOS and iOS)", "android package", "desktop package")


def worker_name(job):
    return job["name"].rsplit(" / ", 1)[-1]


def require_native_terminals(repository, run, jobs):
    sha = run["head_sha"]
    references = run.get("referenced_workflows") or []
    prefix = f"{repository}/.github/workflows/"
    primary = f"{prefix}native-conformance-worker.yml@{sha}"
    paths = [reference.get("path") for reference in references]
    if (paths.count(primary) != 1 or len(paths) != len(set(paths))
            or len(paths) > 16 or not any(r.get("path") == primary and r.get("sha") == sha for r in references)):
        raise ValueError("primary worker is missing or repeated")
    allowed = rf"{re.escape(prefix)}[A-Za-z0-9_-]+\.ya?ml@{sha}"
    if any(not re.fullmatch(allowed, ref.get("path") or "") or ref.get("sha") != sha for ref in references):
        raise ValueError("workflow escaped the admitted source revision")
    for name in NATIVE_TERMINALS:
        found = [job for job in jobs if worker_name(job) == name and job["run_id"] == run["id"]]
        if len(found) != 1 or (found[0]["status"], found[0]["conclusion"]) != ("completed", "success"):
            raise ValueError(f"{name}: expected one successful job in run {run['id']}")


def run_inventory(repository, run, resource, key):
    answer = api(f"repos/{repository}/actions/runs/{run['id']}/{resource}?per_page=100")
    entries = answer[key]
    if answer["total_count"] != len(entries):
        raise ValueError(f"incomplete {key} for native run {run['id']}")
    return entries


def native_artifact(run, entries, name):
    items = [item for item in entries if item["name"] == name]
    if len(items) != 1:
        raise ValueError(f"missing or ambiguous native artifact: {name}")
    item = items[0]
    origin = item.get("workflow_run") or {}
    if (item.get("expired") is not False or type(item.get("id")) is not int or item["id"] <= 0
            or item["size_in_bytes"] <= 0 or not re.fullmatch(r"sha256:[0-9a-f]{64}", item.get("digest") or "")
            or (origin.get("id"), origin.get("head_sha"), origin.get("head_branch")) !=
            (run["id"], run["head_sha"], run["head_branch"])
            or any(origin.get(key) != int(os.environ["GITHUB_REPOSITORY_ID"])
                   for key in ("repository_id", "head_repository_id"))):
        raise ValueError(f"expired or foreign native artifact: {name}")
    return item


def queue_qualification(repository, sha, run_id):
    if not re.fullmatch(r"[1-9][0-9]*", str(run_id)):
        raise ValueError("invalid native merge run ID")
    endpoint = f"repos/{repository}/actions/runs/{run_id}"
    run = api(endpoint)
    commit = api(f"repos/{repository}/commits/{sha}")
    parents = commit["parents"]
    if (run["id"] != int(run_id) or run["head_sha"] != sha or commit["sha"] != sha or len(parents) != 1
            or not run["head_branch"].startswith("gh-readonly-queue/main/")
            or (run["path"], run["event"], run["status"], run["conclusion"], run["run_attempt"]) !=
            (".github/workflows/ci-gate.yml", "merge_group", "completed", "success", 1)
            or any(run.get(key, {}).get("id") != int(os.environ["GITHUB_REPOSITORY_ID"])
                   or run.get(key, {}).get("full_name") != repository for key in ("repository", "head_repository"))):
        raise ValueError("not a successful first-attempt queue build of this exact main transition")
    jobs = run_inventory(repository, run, "attempts/1/jobs", "jobs")
    gate = [job for job in jobs if job["name"] == "CI"]
    if len(gate) != 1 or (gate[0]["run_id"], gate[0]["head_sha"], gate[0]["run_attempt"],
                          gate[0]["status"], gate[0]["conclusion"]) != (run["id"], sha, 1, "completed", "success"):
        raise ValueError("required CI did not qualify the queue build")
    require_native_terminals(repository, run, jobs)
    return run, {"sha": sha, "tree": commit["commit"]["tree"]["sha"], "before": parents[0]["sha"],
                 "run": run["id"], "attempt": 1}, gate[0]["completed_at"]


def queue_source(repository, sha, run_id):
    run, proof, _ = queue_qualification(repository, sha, run_id)
    found = run_inventory(repository, run, "artifacts", "artifacts")
    sdk = [native_artifact(run, found, f"{platform}-sdk-{sha}") for platform in SDK_NAMES]
    current = api(f"repos/{repository}/actions/runs/{run_id}")
    if (len({item["id"] for item in sdk}) != len(SDK_NAMES)
            or (current["head_sha"], current["run_attempt"], current["conclusion"]) != (sha, 1, "success")):
        raise ValueError("native queue changed while selecting its SDKs")
    return dict(proof, sdk=[[item["id"], item["digest"]] for item in sdk])


def sole_queue_run(repository, sha):
    runs = api(f"repos/{repository}/actions/workflows/ci-gate.yml/runs"
               f"?event=merge_group&head_sha={sha}&per_page=2")
    if runs["total_count"] != 1 or len(runs["workflow_runs"]) != 1:
        raise ValueError("no unambiguous exact CI merge run")
    return runs["workflow_runs"][0]["id"]


def choose_queue():
    repository, sha = os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_SHA"]
    proof = queue_source(repository, sha, sole_queue_run(repository, sha))
    if proof["before"] != os.environ["NATIVE_BEFORE"]:
        raise ValueError("main push does not match the queue transition")
    proof["mainRun"] = int(os.environ["GITHUB_RUN_ID"])
    (Path(os.environ["RUNNER_TEMP"]) / SOURCE_FILE).write_text(json.dumps(proof, sort_keys=True))
    print(f"Native SDKs retained by merge run {proof['run']}.")


def recorded_queue(repository, build):
    sha = build["head_sha"]
    receipt = native_artifact(build, run_inventory(repository, build, "artifacts", "artifacts"),
                              f"native-source-{sha}")
    if receipt["size_in_bytes"] > SOURCE_LIMIT:
        raise ValueError("oversized native source receipt")
    raw = subprocess.check_output(["gh", "api", f"repos/{repository}/actions/artifacts/{receipt['id']}/zip"])
    if len(raw) > SOURCE_LIMIT or "sha256:" + hashlib.sha256(raw).hexdigest() != receipt["digest"]:
        raise ValueError("native source receipt changed")
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        if archive.namelist() != [SOURCE_FILE] or archive.getinfo(SOURCE_FILE).file_size > SOURCE_LIMIT:
            raise ValueError("invalid native source receipt")
        proof = json.loads(archive.read(SOURCE_FILE))
    if dict(queue_source(repository, sha, proof["run"]), mainRun=build["id"]) != proof:
        raise ValueError("recorded native source no longer matches the queue SDKs")
    return proof


def main_native_qualification(repository, build, *, retain_sdk=False, explicit=False):
    """Return recorded queue evidence, or None for a full native run."""
    sha = build["head_sha"]
    ref = (build["event"], build["head_branch"])
    if explicit and (ref != ("push", "main") or build["run_attempt"] != 1):
        return None  # The explicitly selected dispatch or rerun owns its own SDKs.
    if not explicit and (sha != os.environ["GITHUB_SHA"] or ref != ("push", "main")):
        raise ValueError("native qualification needs the exact main push")
    jobs = run_inventory(repository, build, "jobs", "jobs")  # Latest jobs preserve the full rerun path.
    if any((worker_name(job) in NATIVE_TERMINALS or job["name"].startswith("Native conformance / "))
           and job["conclusion"] != "skipped" for job in jobs):
        if not explicit:
            require_native_terminals(repository, build, jobs)
        return None
    selected = [job for job in jobs if job["name"] == "Resolve the tested native SDKs"]
    if explicit and not selected:
        return None  # A legacy run cannot have selected a queue origin.
    if (build["run_attempt"] != 1 or len(selected) != 1
            or (selected[0]["run_id"], selected[0]["head_sha"], selected[0]["run_attempt"],
                selected[0]["status"], selected[0]["conclusion"]) !=
            (build["id"], sha, 1, "completed", "success")):
        raise ValueError(f"{NATIVE_TERMINALS[0]}: missing full or queue native qualification")
    steps = [step for step in selected[0]["steps"] if step["name"] == "Retain the selected queue origin"]
    if len(steps) != 1 or (steps[0]["status"], steps[0]["conclusion"]) != ("completed", "success"):
        raise ValueError("main did not retain the selected native queue origin")
    if retain_sdk or explicit:
        return recorded_queue(repository, build)
    # npm consumes the source qualification, not the SDK artifacts or their retention window.
    _, proof, finished = queue_qualification(repository, sha, sole_queue_run(repository, sha))
    if datetime.fromisoformat(finished) > datetime.fromisoformat(steps[0]["started_at"]):
        raise ValueError("native merge qualification was not available at the time of selection")
    return proof


def qualification(run_id):
    repository = os.environ["GITHUB_REPOSITORY"]
    build = verified_native_run(repository, run_id)
    proof = main_native_qualification(repository, build)
    print(f"Native source qualified by run {proof['run'] if proof else build['id']}.")


def identify():
    repository = os.environ["GITHUB_REPOSITORY"]
    run_id = os.environ.get("NATIVE_RUN_ID", "")
    source = None
    if not run_id:
        source = os.environ["GITHUB_SHA"]
        if not re.fullmatch(r"[0-9a-f]{40}", source):
            raise ValueError("invalid main source revision")
        candidates = api(f"repos/{repository}/actions/workflows/native-conformance.yml/runs"
                         f"?branch=main&event=push&head_sha={source}&per_page=2")
        if candidates["total_count"] != 1 or len(candidates["workflow_runs"]) != 1:
            raise ValueError("main HEAD needs one Native conformance run; select an exact run if there are several")
        run_id = str(candidates["workflow_runs"][0]["id"])
    build = verified_native_run(repository, run_id)
    sha = build["head_sha"]
    # A later attempt can retain SDKs from a previous one. Do not choose that
    # mix implicitly; the existing explicit run input still supports recovery.
    if source is not None and (sha != source or build["event"] != "push" or build["head_branch"] != "main"
                               or build["run_attempt"] != 1):
        raise ValueError("main HEAD needs an exact first-attempt push run; select a rerun explicitly")
    if not re.fullmatch(r"[0-9a-f]{40}", sha):
        raise ValueError("invalid native source revision")
    comparison = api(f"repos/{repository}/compare/{sha}...main")
    if comparison["status"] not in ("ahead", "identical") or comparison["merge_base_commit"]["sha"] != sha:
        raise ValueError("native source revision is not in main history")
    proof = main_native_qualification(repository, build, retain_sdk=True, explicit=source is None)
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        if proof is not None:
            run_id = str(proof["run"])
            ids = ",".join(str(item[0]) for item in proof["sdk"])
            output.write(f"artifact_ids={ids}\nqueue_proof={json.dumps(proof, separators=(',', ':'))}\n")
        output.write(f"sha={sha}\nrun_id={run_id}\nattempt={build['run_attempt']}\n")
    print(f"Native conformance {run_id} verified source {sha}")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_source_tag(remote, tag, sha):
    ref = "refs/tags/" + tag
    refs = dict(line.split()[::-1] for line in
                run("git", "ls-remote", remote, ref, ref + "^{}", capture=True).splitlines())
    commit = refs.get(ref + "^{}", refs.get(ref))
    if commit is not None and commit != sha:
        raise ValueError("release tag points to a different source")


def publish(artifacts, output):
    repository = os.environ["GITHUB_REPOSITORY"]
    sha = os.environ["NATIVE_SOURCE_SHA"]
    if not re.fullmatch(r"[0-9a-f]{40}", sha) or output.exists():
        raise ValueError("valid source SHA and a new output directory are required")
    # The verified archive has been downloaded. A retry between selection and
    # retrieval cannot silently replace the attempt chosen for this release.
    run_id = os.environ["NATIVE_SOURCE_RUN_ID"]
    queue = os.environ.get("NATIVE_QUEUE_PROOF")
    if queue:
        proof = json.loads(queue)
        requested = os.environ.get("NATIVE_RUN_ID")
        if requested and requested != str(proof["mainRun"]):
            raise ValueError("recorded native SDKs do not match the selected main push")
        if dict(queue_source(repository, sha, run_id), mainRun=proof["mainRun"]) != proof:
            raise ValueError("queued native SDKs changed while downloading")
        push = verified_native_run(repository, str(proof["mainRun"]))
        if (push["head_sha"], push["event"], push["head_branch"], push["run_attempt"]) != (sha, "push", "main", 1):
            raise ValueError("protected main qualification changed while downloading")
    else:
        current = verified_native_run(repository, run_id)
        if current["head_sha"] != sha or str(current["run_attempt"]) != os.environ["NATIVE_SOURCE_RUN_ATTEMPT"]:
            raise ValueError("Native conformance changed while downloading the SDKs")
    maven = output / "maven"
    assets = output / "assets"
    maven.mkdir(parents=True)
    assets.mkdir()
    versions = set()
    for platform, manifest_name, archive_name in [
        ("android", "android-release-manifest.json", "LabColors.android.zip"),
        ("apple", "swift-release-manifest.json", "LabColors.swiftpm.zip"),
        ("desktop", "desktop-release-manifest.json", "LabColors.desktop.zip"),
    ]:
        directory = artifacts / f"{platform}-sdk-{sha}"
        manifest_path = directory / manifest_name
        manifest = json.loads(manifest_path.read_text())
        archive = directory / archive_name
        if manifest["sourceCommit"] != sha or manifest["archiveSha256"] != digest(archive):
            raise ValueError("distribution revision or bytes differ from tested artifact")
        platforms = json.loads((Path(__file__).resolve().parents[1] / "bindings/kotlin/desktop/platforms.json").read_text())
        if platform == "desktop" and set(manifest["platforms"]) != {row["platform"] for row in platforms}:
            raise ValueError("incomplete desktop distribution")
        if "version" in manifest:
            versions.add(manifest["version"])
        shutil.copy2(archive, assets)
        shutil.copy2(manifest_path, assets)
        if platform != "apple":
            with zipfile.ZipFile(archive) as bundle:
                for name in bundle.namelist():
                    path = PurePosixPath(name)
                    if path.is_absolute() or ".." in path.parts or "\\" in name:
                        raise ValueError("unsafe native archive path")
                    if path.parts[0] != "repository":
                        continue
                    target = maven / Path(*path.parts[1:])
                    if target.exists():
                        raise ValueError("overlapping Maven artifacts")
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(bundle.read(name))
    if len(versions) != 1:
        raise ValueError("Android and desktop Maven versions differ")
    version = versions.pop()
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+-" + sha, version):
        raise ValueError("Maven coordinate is not tied to this source revision")
    number = version.removesuffix("-" + sha)
    tag = "colors-native-v" + number + "-" + sha[:12]
    title = f"Lab Colors {number} · Swift и Kotlin"
    remote = f"https://github.com/{repository}.git"
    verify_source_tag(remote, tag, sha)
    branch = "maven-" + tag
    url = f"https://raw.githubusercontent.com/{repository}/{branch}/"
    source = f"https://github.com/{repository}/blob/{sha}"
    notes = (f"**Swift** — скачайте `LabColors.swiftpm.zip`, распакуйте и [подключите локальный пакет]({source}/bindings/swift/DISTRIBUTION.md).\n\n"
             f"**Kotlin** — [Android]({source}/bindings/kotlin/README.md) и [Desktop]({source}/bindings/kotlin/desktop/README.md). Добавьте в Gradle:\n\n"
             f'```kotlin\nrepositories {{ maven {{ url = uri("{url}") }} }}\n'
             f'dependencies {{\n    // Выберите свою платформу\n'
             f'    implementation("pics.lab:colors-android:{version}")\n'
             f'    // implementation("pics.lab:colors-desktop:{version}")\n}}\n```\n\n'
             f"[Исходники]({source}/README.md) · [Проверка пакетов](https://github.com/{repository}/actions/runs/{run_id})\n")
    (maven / "README.md").write_text(notes, encoding="utf-8")
    notes_path = output / "release-notes.md"
    notes_path.write_text(notes, encoding="utf-8")
    (assets / "SHA256SUMS").write_text("".join(f"{digest(path)}  {path.name}\n" for path in sorted(assets.iterdir())))
    run("git", "init", "-b", branch, cwd=maven)
    run("git", "config", "user.name", "github-actions[bot]", cwd=maven)
    run("git", "config", "user.email", "41898282+github-actions[bot]@users.noreply.github.com", cwd=maven)
    run("git", "add", ".", cwd=maven)
    run("git", "commit", "-m", "Publish native Colors " + version, cwd=maven)
    credential = base64.b64encode(("x-access-token:" + os.environ["GH_TOKEN"]).encode()).decode()
    environment = dict(os.environ, GIT_CONFIG_COUNT="1", GIT_CONFIG_KEY_0="http.https://github.com/.extraheader",
                       GIT_CONFIG_VALUE_0="AUTHORIZATION: basic " + credential)
    existing = run("git", "ls-remote", remote, "refs/heads/" + branch, cwd=maven, env=environment, capture=True)
    if existing:
        run("git", "fetch", "--depth=1", remote, branch, cwd=maven, env=environment)
        if run("git", "rev-parse", "HEAD^{tree}", cwd=maven, capture=True) != run("git", "rev-parse", "FETCH_HEAD^{tree}", cwd=maven, capture=True):
            raise ValueError("published Maven version already contains different bytes")
    else:
        run("git", "push", remote, "HEAD:refs/heads/" + branch, cwd=maven, env=environment)
    release = subprocess.run(["gh", "release", "view", tag, "--repo", repository, "--json", "assets"], capture_output=True, text=True)
    if release.returncode != 0:
        run("gh", "release", "create", tag, "--repo", repository, "--target", sha, "--title", title,
            "--notes-file", str(notes_path), *[str(path) for path in sorted(assets.iterdir())])
    else:
        published = {asset["name"]: asset for asset in json.loads(release.stdout)["assets"]}
        for path in sorted(assets.iterdir()):
            if path.name not in published:
                run("gh", "release", "upload", tag, str(path), "--repo", repository)
            else:
                checked = output / "already-published" / path.name
                checked.parent.mkdir(exist_ok=True)
                run("gh", "release", "download", tag, "--repo", repository, "--pattern", path.name, "--dir", str(checked.parent))
                if digest(checked) != digest(path):
                    raise ValueError("existing release asset has different bytes")
    print(notes)


if __name__ == "__main__":
    if sys.argv[1] == "identify":
        identify()
    elif sys.argv[1] == "qualification":
        qualification(sys.argv[2])
    elif sys.argv[1] == "queue":
        choose_queue()
    elif sys.argv[1] == "publish":
        publish(Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve())
    else:
        raise SystemExit("usage: publish-native.py identify | qualification PUSH_RUN | queue | publish ARTIFACTS NEW_OUTPUT")
