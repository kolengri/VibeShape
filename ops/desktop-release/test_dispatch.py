"""Exercise desktop release requests without triggering GitHub Actions."""

import io
import json
import subprocess
import unittest
from unittest.mock import call, patch

from dispatch import dispatch


SOURCE = "a" * 40
MAIN = json.dumps({"object": {"sha": SOURCE}})
NO_RUNS = json.dumps({"total_count": 0, "workflow_runs": []})
RUN_URL = "https://github.com/kolengri/VibeShape/actions/runs/123"


class DispatchTests(unittest.TestCase):
    def setUp(self):
        output = patch("sys.stdout", new_callable=io.StringIO)
        self.output = output.start()
        self.addCleanup(output.stop)
        cli = patch("dispatch.gh")
        self.gh = cli.start()
        self.addCleanup(cli.stop)
        self.writes = []

    def tearDown(self):
        self.assertEqual([c for c in self.gh.call_args_list if c.args[0] != "api"], self.writes)

    def test_only_dispatches_the_existing_workflow_on_remote_main(self):
        prior = json.dumps({"sha": "b" * 40, "parents": [{"sha": "c" * 40}]})
        self.gh.side_effect = [MAIN, "desktop-v0.1.8", prior, NO_RUNS, MAIN, RUN_URL]
        self.writes = [call("workflow", "run", "desktop-release.yml",
                            "--repo", "github.com/kolengri/VibeShape", "--ref", "main")]
        dispatch(False)
        self.assertIn(RUN_URL, self.output.getvalue())

    def test_dry_run_with_no_desktop_releases_never_dispatches(self):
        self.gh.side_effect = [MAIN, "rune-v0.1.0", NO_RUNS]
        dispatch(True)
        self.assertIn("Would start", self.output.getvalue())

    def test_identifies_the_version_commit_by_its_parent_after_run_retention(self):
        release = json.dumps({"sha": "b" * 40, "parents": [{"sha": SOURCE}]})
        self.gh.side_effect = [MAIN, "desktop-v0.1.9\ndesktop-v0.1.10\ndesktop-v1.0.0-rc", release]
        dispatch(False)
        self.assertIn("releases/tag/desktop-v0.1.10", self.output.getvalue())

    def test_existing_runs_never_create_another_version(self):
        for status, conclusion in [("in_progress", None), ("queued", None),
                                   ("completed", "success"), ("completed", "failure"),
                                   ("completed", "cancelled")]:
            with self.subTest(status=status, conclusion=conclusion):
                self.output.seek(0)
                self.output.truncate()
                run = {"head_sha": SOURCE, "status": status, "conclusion": conclusion,
                       "html_url": RUN_URL}
                self.gh.side_effect = [MAIN, "", json.dumps({"total_count": 1, "workflow_runs": [run]})]
                if conclusion in ("failure", "cancelled"):
                    with self.assertRaisesRegex(ValueError, "existing run"):
                        dispatch(False)
                else:
                    dispatch(False)
                self.assertIn(RUN_URL, self.output.getvalue())

    def test_refuses_a_changed_source(self):
        self.gh.side_effect = [MAIN, "", NO_RUNS, json.dumps({"object": {"sha": "b" * 40}})]
        with self.assertRaisesRegex(ValueError, "main changed"):
            dispatch(False)

    def test_failed_lookup_is_not_an_empty_release_history(self):
        self.gh.side_effect = [MAIN, subprocess.CalledProcessError(1, ["gh", "api"])]
        with self.assertRaises(subprocess.CalledProcessError):
            dispatch(False)
