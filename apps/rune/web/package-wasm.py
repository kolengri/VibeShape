"""Package the Rune module into cacheable files that fit the static host's asset limit."""
import base64
import gzip
import hashlib
import json
from pathlib import Path
import sys

CHUNK_BYTES = 16 * 1024 * 1024


def package(output, development):
    module = output / "app_bg.wasm"
    manifest = []
    if not development:
        with module.open("rb") as source:
            while chunk := source.read(CHUNK_BYTES):
                compressed = gzip.compress(chunk, compresslevel=6, mtime=0)
                digest = hashlib.sha256(compressed)
                filename = f"wasm-{digest.hexdigest()}.bin"
                (output / filename).write_bytes(compressed)
                manifest.append({
                    "file": filename,
                    "integrity": "sha256-" + base64.b64encode(digest.digest()).decode(),
                })
        if not manifest:
            raise ValueError("The generated WebAssembly module is empty")
    (output / "wasm-parts.js").write_text(
        "export default " + json.dumps(manifest, separators=(",", ":")) + ";\n",
        encoding="utf-8",
    )
    if manifest:
        module.unlink()
    current = {part["file"] for part in manifest}
    for stale in output.glob("wasm-" + "[0-9a-f]" * 64 + ".bin"):
        if stale.name not in current:
            stale.unlink()


if __name__ == "__main__":
    package(Path(sys.argv[1]), "--dev" in sys.argv[2:])
