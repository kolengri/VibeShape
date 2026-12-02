#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
release=true
for arg in "$@"; do
    if [[ $arg == --dev ]]; then release=false; fi
done
if $release; then default_output=target/web-release; else default_output=target/web; fi
output=${VIBESHAPE_WEB_OUT:-$default_output}
# Serialize the full build, including the recipe and WASM packaging steps.
if [[ ${1:-} != --locked-output ]]; then
    exec python3 web/with-build-lock.py "$output" bash build-web.sh --locked-output "$@"
fi
shift
build_dir=$output
if $release; then
    staging=$(mktemp -d "$(dirname "$output")/.rune-release.XXXXXXXX")
    trap 'rm -rf -- "$staging"' EXIT
    build_dir="$staging/bundle"
    source_snapshot="$staging/source.json"
    python3 packaging/web.py "$source_snapshot"
fi
rune_manifest=$(cargo metadata --locked --format-version 1 | python3 -c '
import json, sys
print(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"] == "rune"))
')
rune_root=$(cd "$(dirname "$rune_manifest")/../.." && pwd)
bash "$rune_root/scripts/web-build.sh" vibeshape-rune --out "$build_dir" --no-html "$@"
bash web/recipes/build.sh "$build_dir"
python3 web/package-wasm.py "$build_dir" "$@"
cp web/index.html web/cad-worker.js web/start.js ../web/public/brand/app-icon.png "$build_dir/"
if $release; then
    python3 packaging/web.py "$source_snapshot" --publish "$build_dir/source"
    python3 web/install-release.py "$build_dir" "$output"
    echo "Verified release in $output"
fi
