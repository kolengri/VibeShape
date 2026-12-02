# Scripts and macros

The Rune editor runs TypeScript in a disposable QuickJS WASM realm. Sucrase 3.35.1 removes TypeScript syntax. QuickJS is written in C and is distributed through the pinned quickjs-emscripten 0.31.0 synchronous release. TypeScript reaches QuickJS as source text. The realm has no host bindings or module loader. The 2 MiB input/output bounds, 16 MiB interpreter heap, 512 KiB stack and one-second interpreter deadline apply on both hosts. A 20-second outer deadline covers startup and transpilation.

Browser builds use `bash web/recipes/build.sh "$output"` from `apps/rune`. Desktop builds with the `native-script` feature package the same trusted script and WebAssembly runtime in a Bun 1.4.3 standalone helper. It receives source via stdin and returns JSON bytes. Cancellation terminates the helper. The distributed binary needs no Bun executable or JavaScript package installation at runtime.

Install the build inputs independently of the original editor with `bun install --cwd apps/rune/recipes/browser --frozen-lockfile --ignore-scripts`. The workspace's `browser/bun.lock` pins the direct and transitive script tooling.

Run and preview rebuilds an independent source and a scratch candidate. Apply checks the open session, source revision, content fingerprint and reproduced draft before committing one ordinary Undo step. The archive stores declarations, and saved geometry rebuilds as ordinary CAD features. Script text remains in the editor session. Macro recording captures new surviving feature identities and their dependencies.

The v1 importer supports the original box, cylinder, cone, sphere and torus declarations. It converts independent sketches, local constraints and expression-backed dimensions. Stable whole-profile boundaries drive extrusion and revolution, including single-sketch profile sets, bounded two-sided distances or angles, and explicit body targets. Additional routes cover ruled hole-free lofts, subtract, union, uniform scale, single-axis placement, origin datum planes and literal datum points.

The Customizer range, group and named configurations travel with a user variable. Replay renames the variable and transfers the matching slider together. Saved Rune recipes keep native editable sketch and feature parameters. Topology-bound schemes, source assets, model-supported sketches, cross-sketch profile sets and unsupported legacy variants require conversion or a native backup.

Run the isolated Bun package's graph and complexity checks from the repository root.

```sh
bun run fallow --root apps/rune/recipes/browser --config apps/rune/recipes/browser/.fallowrc.jsonc dead-code
bun run fallow --root apps/rune/recipes/browser --config apps/rune/recipes/browser/.fallowrc.jsonc health
```

- [ADR 0146](../../../docs/adr/0146-isolated-design-recipes-and-macros.md)
- [Original scripts and macros guide](../../../docs/product/scripts-and-macros.md)
