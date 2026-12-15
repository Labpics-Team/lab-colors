"""Native archives must retain their tested source identity at publication."""

import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock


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
    env = {"GITHUB_REPOSITORY": repository, "GITHUB_SHA": sha, "GITHUB_OUTPUT": "unused"}

    def identify(self, responses, *, requested=""):
        output = mock.mock_open()
        with mock.patch.dict(os.environ, dict(self.env, NATIVE_RUN_ID=requested), clear=True), \
                mock.patch.object(publisher, "api", side_effect=responses) as api, \
                mock.patch("builtins.open", output):
            publisher.identify()
        return output().write.call_args.args[0], [call.args[0] for call in api.call_args_list]

    def test_main_release_uses_the_exact_checked_run_without_an_id(self):
        chosen, calls = self.identify([
            {"total_count": 1, "workflow_runs": [{"id": 41}]}, self.build,
            {"status": "identical", "merge_base_commit": {"sha": self.sha}},
        ])
        self.assertEqual(chosen, f"sha={self.sha}\nrun_id=41\nattempt=1\n")
        self.assertTrue(calls[0].endswith(f"?branch=main&event=push&head_sha={self.sha}&per_page=2"))
        self.assertTrue(calls[1].endswith("/actions/runs/41"))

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


if __name__ == "__main__":
    unittest.main()
