#!/usr/bin/env bash
set -euo pipefail

output="$(mkdir -p "${1:?pass the web output directory}/recipes" && cd "$1/recipes" && pwd)"
root="$(cd "$(dirname "$0")/../../../.." && pwd)"
sandbox="$root/apps/rune/recipes/browser"
deps="$sandbox/node_modules"
# Use the sandbox's own lockfile independently of the original editor's dependencies.
if [[ ! -f "$deps/sucrase/package.json" ]]; then
    bun install --cwd "$sandbox" --frozen-lockfile --ignore-scripts
fi
NODE_PATH="$deps" bun build "$sandbox/worker.js" --target=browser --format=esm --outfile="$output/worker.js"
cp "$deps/@jitl/quickjs-wasmfile-release-sync/dist/emscripten-module.wasm" "$output/emscripten-module.wasm"
cp "$deps/@jitl/quickjs-wasmfile-release-sync/LICENSE" "$output/quickjs-LICENSE.txt"
cp "$deps/quickjs-emscripten-core/LICENSE" "$output/quickjs-emscripten-core-LICENSE.txt"
cp "$deps/sucrase/LICENSE" "$output/sucrase-LICENSE.txt"
