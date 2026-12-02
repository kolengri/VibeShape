"""Bundle matching source and notices with a release-mode Rune web distribution."""
import argparse
import json
from pathlib import Path
import shutil
import tempfile

from source import command, inventory, metadata, source_route


def capture(snapshot_file):
    snapshot_file.write_text(json.dumps(inventory(web=True)), encoding="utf-8")


def publish(snapshot_file, output):
    snapshot = json.loads(snapshot_file.read_text(encoding="utf-8"))
    if snapshot != inventory(web=True):
        raise ValueError("Build inputs changed during web packaging. Rebuild from the intended source.")
    toolchain = command("rustc", "--version", capture=True).stdout.decode().split()[1]
    target = "wasm32-unknown-unknown"
    packages = metadata(("cargo",), target)
    output.mkdir(parents=True, exist_ok=True)
    filename = "VibeShape-Rune-source.tar.gz"
    with tempfile.TemporaryDirectory(prefix=".rune-web-source-", dir=output.parent) as temp:
        stage = Path(temp)
        notices = stage / "notices"
        source_route(stage, notices, snapshot, packages, toolchain, target, "release", filename, web=True)
        for file in ("SOURCE.md", "DEPENDENCIES.json"):
            (notices / file).replace(output / file)
        (stage / filename).replace(output / filename)
    shutil.copyfile(Path(__file__).resolve().parents[3] / "LICENSE", output / "LICENSE.txt")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("--publish", type=Path)
    args = parser.parse_args()
    if args.publish:
        publish(args.snapshot, args.publish)
    else:
        capture(args.snapshot)
