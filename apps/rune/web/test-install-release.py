"""Verify the Pages publisher against a static server with Pages-style index routing."""

from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from threading import Thread
import unittest


PUBLISHER = Path(__file__).with_name("install-release.py")


class PagesFixture(SimpleHTTPRequestHandler):
    def do_GET(self):
        if not (Path(self.directory) / "index.html").exists():
            body = b"<title>Deployment Not Found</title>"
            self.send_response(404)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        else:
            super().do_GET()

    def log_message(self, *_):
        pass


class PublisherTest(unittest.TestCase):
    def setUp(self):
        temp = self.enterContext(tempfile.TemporaryDirectory())
        self.root = Path(temp)
        self.live = self.root / "live"
        host = ThreadingHTTPServer(("127.0.0.1", 0), partial(PagesFixture, directory=self.live))
        server = Thread(target=host.serve_forever, daemon=True)
        server.start()
        self.addCleanup(host.server_close)
        self.addCleanup(server.join)
        self.addCleanup(host.shutdown)
        self.origin = f"http://127.0.0.1:{host.server_port}"

    def install(self, source, output, *args, check=True):
        return subprocess.run(
            [sys.executable, str(PUBLISHER), str(source), str(output), *args],
            capture_output=True, text=True, check=check,
        )

    def artifact(self, label):
        bundle = self.root / f"{label}-bundle"
        recipes = bundle / "recipes"
        recipes.mkdir(parents=True)
        (bundle / "index.html").write_text(f"<head></head><body>{label}</body>")
        (recipes / "worker.js").write_text(label)
        output = self.root / f"{label}-artifact"
        self.install(bundle, output)
        return output

    def prepare(self, source, output, *args, check=True):
        return self.install(source, output, "--retain-from", self.origin, *args, check=check)

    def published(self, label):
        self.prepare(self.artifact(label), self.live, "--initialize")
        return next((self.live / "builds").iterdir())

    def test_missing_alias_requires_explicit_first_release_initialization(self):
        first = self.artifact("first")
        result = self.prepare(first, self.live, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Initialize only for its first release", result.stderr)
        self.assertFalse(self.live.exists())
        self.prepare(first, self.live, "--initialize")
        stage = self.root / "staged"
        result = self.prepare(first, stage, "--initialize", check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("already exists", result.stderr)
        self.assertFalse(stage.exists())

    def test_retains_every_published_build_over_two_rollovers(self):
        self.published("first")
        for label in ("second", "third"):
            staged = self.root / "staged"
            self.prepare(self.artifact(label), staged)
            self.live.rename(self.root / f"prior-{label}")
            staged.rename(self.live)
        files = list((self.live / "builds").glob("*/recipes/worker.js"))
        self.assertEqual({file.read_text() for file in files}, {"first", "second", "third"})
        self.assertIn(b"<body>third</body>", (self.live / "index.html").read_bytes())

    def test_rejects_same_length_tampering_without_preparing_a_deployment(self):
        prior = self.published("first")
        (prior / "recipes/worker.js").write_text("wrong")
        stage = self.root / "staged"
        result = self.prepare(self.artifact("second"), stage, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not match its asset identity", result.stderr)
        self.assertFalse(stage.exists())
        self.assertIn(b"<body>first</body>", (self.live / "index.html").read_bytes())

    def test_fails_closed_when_existing_inventory_is_missing_or_contains_traversal(self):
        prior = self.published("first")
        previous = self.live / "release-history.json"
        previous.unlink()
        stage = self.root / "staged"
        candidate = self.artifact("second")
        result = self.prepare(candidate, stage, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("release-history.json", result.stderr)
        name = prior.name
        previous.write_text(json.dumps({
            "version": 1, "current": name,
            "builds": {name: {"index.html": 1, "../escape.js": 1}},
        }))
        result = self.prepare(candidate, stage, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Invalid paths or sizes", result.stderr)
        self.assertFalse(stage.exists())


if __name__ == "__main__":
    unittest.main()
