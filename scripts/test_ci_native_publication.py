"""Native archives must retain their tested source identity at publication."""

import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock
import zipfile


spec = importlib.util.spec_from_file_location(
    "publish_native", Path(__file__).with_name("publish-native.py"))
publisher = importlib.util.module_from_spec(spec)
spec.loader.exec_module(publisher)


class NativeSourceTagTest(unittest.TestCase):
    def setUp(self):
        environment = mock.patch.dict(os.environ)
        environment.start()
        self.addCleanup(environment.stop)
        for name in list(os.environ):
            if name.startswith("GIT_"):
                del os.environ[name]
        os.environ.update({
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_SYSTEM": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_TERMINAL_PROMPT": "0",
        })

    def test_missing_matching_and_conflicting_tags(self):
        with tempfile.TemporaryDirectory() as directory:
            def git(*args):
                return subprocess.check_output(
                    ["git", "-C", directory, *args], text=True,
                    stderr=subprocess.PIPE).strip()

            git("init", "-q")
            git("config", "user.name", "Native publication test")
            git("config", "user.email", "native-test@example.invalid")
            git("-c", "commit.gpgsign=false", "commit", "--allow-empty", "-qm", "tested source")
            tested = git("rev-parse", "HEAD")
            git("-c", "commit.gpgsign=false", "commit", "--allow-empty", "-qm", "different source")
            different = git("rev-parse", "HEAD")
            publisher.verify_source_tag(directory, "absent", tested)
            for annotated in (False, True):
                for correct, commit in ((True, tested), (False, different)):
                    tag = f"native-{annotated}-{correct}"
                    git("-c", "tag.gpgsign=false", "tag", *(["-a", "-m", tag] if annotated else []), tag, commit)
                    with self.subTest(annotated=annotated, correct=correct):
                        if correct:
                            publisher.verify_source_tag(directory, tag, tested)
                        else:
                            with self.assertRaisesRegex(ValueError, "different source"):
                                publisher.verify_source_tag(directory, tag, tested)

    def test_unavailable_remote_is_not_an_absent_tag(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(subprocess.CalledProcessError):
                publisher.verify_source_tag(str(Path(directory) / "absent.git"), "native", "a" * 40)



class NativeRunTest(unittest.TestCase):
    sha = "a" * 40
    repository = "Labpics-Team/lab-colors"
    build = {"id": 41, "path": ".github/workflows/native-conformance.yml",
           "head_repository": {"full_name": repository}, "head_sha": sha, "head_branch": "main",
           "event": "push", "status": "completed", "conclusion": "success", "run_attempt": 1}
    env = {"GITHUB_REPOSITORY": repository, "GITHUB_REPOSITORY_ID": "29", "GITHUB_SHA": sha, "GITHUB_OUTPUT": "unused"}

    def identify(self, responses, *, requested=""):
        output = mock.mock_open()
        with mock.patch.dict(os.environ, dict(self.env, NATIVE_RUN_ID=requested), clear=True), \
                mock.patch.object(publisher, "api", side_effect=responses) as api, \
                mock.patch("builtins.open", output):
            publisher.identify()
        return "".join(call.args[0] for call in output().write.call_args_list), [call.args[0] for call in api.call_args_list]

    def test_main_release_uses_the_exact_checked_run_without_an_id(self):
        chosen, calls = self.identify([
            {"total_count": 1, "workflow_runs": [{"id": 41}]}, self.build,
            {"status": "identical", "merge_base_commit": {"sha": self.sha}},
            {"total_count": 1, "jobs": [{"name": "Native conformance / android package", "conclusion": "success"}]},
        ])
        self.assertEqual(chosen, f"sha={self.sha}\nrun_id=41\nattempt=1\n")
        self.assertTrue(calls[0].endswith(f"?branch=main&event=push&head_sha={self.sha}&per_page=2"))
        self.assertTrue(calls[1].endswith("/actions/runs/41"))

    def test_queue_requires_the_first_attempt_and_all_sealed_sdk_artifacts(self):
        before = "b" * 40
        repository = {"id": 29, "full_name": self.repository}
        branch = "gh-readonly-queue/main/group-with-a-new-GitHub-naming-scheme"
        queue = dict(self.build, path=".github/workflows/ci-gate.yml", event="merge_group",
                     head_branch=branch, repository=repository, head_repository=repository)
        commit = {"sha": self.sha, "parents": [{"sha": before}], "commit": {"tree": {"sha": "c" * 40}}}
        ci = dict(name="CI", run_id=41, head_sha=self.sha, run_attempt=1, conclusion="success")
        origin = dict(id=41, repository_id=29, head_repository_id=29, head_branch=branch, head_sha=self.sha)
        sdk = [dict(id=i, name=f"{family}-sdk-{self.sha}", expired=False, size_in_bytes=10,
                    digest="sha256:" + "d" * 64, workflow_run=origin)
               for i, family in enumerate(publisher.SDK_NAMES, 100)]

        def resolve(run, packages):
            with mock.patch.dict(os.environ, self.env, clear=True), mock.patch.object(
                publisher, "api", side_effect=[run, commit, {"total_count": 1, "jobs": [ci]},
                                               {"total_count": len(packages), "artifacts": packages}, run],
            ):
                return publisher.queue_source(self.repository, self.sha, 41)

        proof = resolve(queue, sdk)
        self.assertEqual((proof["before"], proof["tree"], proof["attempt"]), (before, "c" * 40, 1))
        self.assertEqual([item[0] for item in proof["sdk"]], [100, 101, 102])
        for run, packages in (
            (queue, sdk[:-1]), (queue, [dict(sdk[0], expired=True), *sdk[1:]]),
            (dict(queue, run_attempt=2), sdk), (dict(queue, head_branch=branch.replace("/main/", "/next/")), sdk),
            (queue, [dict(sdk[0], workflow_run=dict(origin, id=99)), *sdk[1:]]),
        ):
            with self.subTest(run=run["run_attempt"], packages=len(packages)), self.assertRaises(ValueError):
                resolve(run, packages)

    def test_an_ambiguous_or_repeated_run_requires_an_explicit_id(self):
        for ids in ([], [41, 42]):
            listing = {"total_count": len(ids), "workflow_runs": [{"id": i} for i in ids]}
            with self.subTest(ids=ids), self.assertRaisesRegex(ValueError, "one Native conformance run"):
                self.identify([listing])
        one = {"total_count": 1, "workflow_runs": [{"id": 41}]}
        with self.assertRaisesRegex(ValueError, "first-attempt push"):
            self.identify([one, dict(self.build, run_attempt=2)])

    def test_choosing_a_historical_run_preserves_the_existing_path(self):
        historical = "b" * 40
        chosen, calls = self.identify([
            dict(self.build, head_sha=historical, event="workflow_dispatch", run_attempt=2),
            {"status": "ahead", "merge_base_commit": {"sha": historical}},
        ], requested="41")
        self.assertEqual(chosen, f"sha={historical}\nrun_id=41\nattempt=2\n")
        self.assertTrue(calls[0].endswith("/actions/runs/41"))

    def test_retry_after_selection_cannot_reach_publication(self):
        env = dict(self.env, NATIVE_SOURCE_SHA=self.sha, NATIVE_SOURCE_RUN_ID="41",
                   NATIVE_SOURCE_RUN_ATTEMPT="1")
        for change in ({"run_attempt": 2}, {"head_sha": "b" * 40}, {"status": "in_progress"}):
            with self.subTest(change=change), mock.patch.dict(os.environ, env, clear=True), \
                    mock.patch.object(publisher, "api", return_value=dict(self.build, **change)), \
                    mock.patch.object(Path, "exists", return_value=False), \
                    mock.patch.object(Path, "mkdir") as mkdir:
                with self.assertRaisesRegex(ValueError, "changed while downloading|successful Native"):
                    publisher.publish(Path("sdk"), Path("publication"))
                mkdir.assert_not_called()

    def test_queue_publication_rechecks_protected_push_after_download(self):
        queue = {"run": 56, "attempt": 1}
        env = dict(self.env, NATIVE_SOURCE_SHA=self.sha, NATIVE_SOURCE_RUN_ID="56",
                   NATIVE_QUEUE_PROOF=json.dumps(dict(queue, mainRun=41)))
        with mock.patch.dict(os.environ, env, clear=True), \
                mock.patch.object(publisher, "queue_source", return_value=queue), \
                mock.patch.object(publisher, "api", return_value=dict(self.build, run_attempt=2)), \
                mock.patch.object(Path, "mkdir") as mkdir:
            with self.assertRaisesRegex(ValueError, "protected main qualification changed"):
                publisher.publish(Path("sdk"), Path("publication"))
            mkdir.assert_not_called()

    def test_published_notes_name_the_verified_run_with_the_form_left_blank(self):
        env = dict(self.env, NATIVE_RUN_ID="", NATIVE_SOURCE_SHA=self.sha,
                   NATIVE_SOURCE_RUN_ID="41", NATIVE_SOURCE_RUN_ATTEMPT="1", GH_TOKEN="test")
        platforms = json.loads((Path(__file__).resolve().parents[1]
                                / "bindings/kotlin/desktop/platforms.json").read_text())
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for platform, manifest_name, archive_name in (
                ("android", "android-release-manifest.json", "LabColors.android.zip"),
                ("apple", "swift-release-manifest.json", "LabColors.swiftpm.zip"),
                ("desktop", "desktop-release-manifest.json", "LabColors.desktop.zip"),
            ):
                sdk = root / f"{platform}-sdk-{self.sha}"
                sdk.mkdir()
                archive = sdk / archive_name
                with zipfile.ZipFile(archive, "w") as bundle:
                    bundle.writestr(f"repository/{platform}/marker", "verified archive")
                (sdk / manifest_name).write_text(json.dumps({
                    "sourceCommit": self.sha, "archiveSha256": publisher.digest(archive),
                    "version": f"1.2.3-{self.sha}",
                    "platforms": [row["platform"] for row in platforms],
                }))
            output = root / "publication"
            with mock.patch.dict(os.environ, env, clear=True), \
                    mock.patch.object(publisher, "api", return_value=self.build), \
                    mock.patch.object(publisher, "run", return_value="") as command, \
                    mock.patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 1)):
                publisher.publish(root, output)
            notes = (output / "release-notes.md").read_text()
            self.assertIn(f"/{self.repository}/actions/runs/41)", notes)
            self.assertEqual((output / "maven/README.md").read_text(), notes)
            self.assertTrue(any(call.args[:3] == ("gh", "release", "create")
                                and str(output / "release-notes.md") in call.args
                                for call in command.call_args_list))


if __name__ == "__main__":
    unittest.main()
