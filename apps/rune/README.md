# VibeShape for Rune

VibeShape runs the same Rune editor on desktop and in the browser. Its CAD kernel and sketch solver run in Rust. New designs use the versioned `.vshape-rune` format.

## Run locally

From the repository root, prepare the pinned SolidCraft source, install the recipe runtime's locked build dependencies, and run the editor. The build uses Git, Python 3.11+, Rust, and Bun. Desktop recipe execution uses a bundled helper.

```sh
python3 apps/rune/workbench/prepare-engine.py
bun install --cwd apps/rune/recipes/browser --frozen-lockfile --ignore-scripts
cargo run --locked --manifest-path apps/rune/Cargo.toml
cargo test --locked --workspace --manifest-path apps/rune/Cargo.toml
```

For the static browser build, install the `wasm32-unknown-unknown` Rust target and the `wasm-bindgen-cli` version matching `wasm-bindgen` in Cargo.lock. Rune's web builder needs Python 3.11 or later. Run `apps/rune/build-web.sh` and serve the resulting `apps/rune/target/web-release/` directory on localhost or HTTPS. Pass `--dev` for a development build in `apps/rune/target/web/`. Release builds split the WebAssembly module into content-addressed gzip files. Serve the whole output directory with JavaScript and WASM MIME types. The browser verifies the compressed pieces before streaming the module to its compiler. The release entry point selects a content-addressed build directory. Existing tabs continue to use matching UI and worker binaries across upgrades when their build directory is retained.

To run a downloaded browser distribution, extract it, start `python3 -m http.server 4180 --bind 127.0.0.1 --directory <extracted-directory>`, and open `http://127.0.0.1:4180/`. Stored projects belong to their browser origin. Use **Save project as** to move an editable design between installations. Desktop downloads include the editor and its automation executable. [Desktop packages](packaging/README.md)

With repository browser test dependencies installed, run `bun test ./apps/rune/tests/browser/editor.spec.ts` against the built site. Set `VIBESHAPE_RUNE_WEB` to test a different static distribution.

## Authoring and exchange

Edit the width and depth of the rectangle on the XY plane and its extrusion height in millimeters. Apply dimensions solves the four-point sketch and sweeps the solved profile into a solid. Drag the viewport to orbit. Geometry stays cached during camera movement. Template parameters accept length expressions and named variables such as `wall = 2 mm` and `10 * #wall`. Apply commits changes to the variables and their dependent dimensions together. The template retains Undo and Redo after saving and reopening.

The rectangle template solver is `sketch-solver`. Its geometry adapter constructs an analytic Truck B-rep. The general design workbench integrates SolidCraft’s Rust engine, solver and Solidcore B-rep in an isolated CAD worker. See [the workbench build and API](workbench/README.md). In Part Design, **Export model** offers all parts or one body, including a display-hidden body. STEP exports the B-rep. STL, OBJ, GLB and 3MF export the derived triangles. Desktop save and export replace the destination atomically. The browser uses its file picker and download mechanisms.

## Direct API assistant

In Part Design, `model_info` lists command IDs. Use `describe_commands` to request the parameter
guides for up to 16 selected IDs. Enable **Send model images to API** for an image-capable endpoint
to receive an overview with model inspection and detail views with changed transactions.
`render_preview` can isolate a named body. Images accompany one completion and stay out of chat
history. The option starts off and applies to the selected endpoint. This API chat catalog is
separate from paired MCP.

## Release coverage

The reference is VibeShape commit `5618732f07aa47fb55922ff13a6b05cf426f98d7`. Its registries contain 101 editor command IDs, 191 local automation tool descriptions and 33 distinct Part Design and reference-geometry feature type IDs. Those registries overlap and omit some workflows exposed directly by the editor and desktop shell. Treat the shipped UI, operator contracts and executable scenarios as the functional baseline. [Product feature matrix](../../docs/product/feature-matrix.md) · [Editor entry points](../web/src/commands/editor-command.ts) · [Automation contracts](../../packages/automation-api/src/tool-metadata.ts)

| Workflow | Rune implementation | Verification scope |
| --- | --- | --- |
| Projects and history | Named projects, browser IndexedDB, desktop files, recovery, Undo/Redo, history folders, insertion between evaluated features, project tabs, local component versions and linked occurrences | Checkpoint and conflict tests. In Chromium, updating a linked occurrence preserved its independent copy and both source versions survived reload. |
| Sketch and expressions | Plane and face sketches, driven and driving dimensions, projected edges, reference repair, variable expressions, grouped Customizer sliders and saved configurations | Native solver, sketch editing, archive and dependent parameter tests. The browser suite edits an existing sketch-based extrusion and restores it through Undo/Redo. |
| Part Design | Exact bodies, face and edge picks, feature properties, booleans, transforms, sweeps, lofts, blends, fabrication features, visibility, measurements and section views | Native geometry fixtures cover volumes, topology and rollback. Browser checks include physical selection, displayed units and viewport clipping. |
| Assembly | Occurrences, copies, grounding, joints, drive, motion studies, interference, parts lists and linked components | The assembly and component suites exercise placement, source changes and reopening. |
| Files and drawings | STEP, STL, OBJ, 3MF, ASCII BREP, planar SVG/DXF and bounded Fusion archive ingestion. STEP, STL, OBJ, 3MF and GLB export. Editable sheets, dimensions, section/detail views and SVG/DXF/PDF output | STEP round-trip, drawing annotations, title blocks, units and editable reopen. Fusion recovery depends on the geometry present in the archive. |
| Printing and analysis | Print orientation, print checks, fins, quick lattices, greedy and SIMP optimization, adaptive lattices, FDM settings and multi-candidate studies | Chromium exports for Quick and structural studies were independently checked for closed edges, triangle counts, bounds and volume. Cancellation and candidate switching were exercised. |
| Surface relief and pictures | Ordered relief layers, image height maps, derived manufacturing meshes, orthographic pictures and PNG export | Chromium applied and exported relief, undid it and exported the original solid. Draft, Standard (24 samples) and High (64 samples) produced downloadable PNGs. |
| Scripts and extensions | TypeScript recipes, recording, preview, single-edit application, script import/export, reviewed declarative packages and scoped panels | Browser import of a downloaded four-body recipe doubled the model volume. One Undo restored it. The calculator extension produced a result and retained its disabled state on reload. |
| Assistant and automation | Project-bound editing and inspection, assistant Before/Current and Undo, paired stdio and remote MCP, project-specific tool discovery | A local mock provider drove a Chromium edit and Undo. A paired browser exercised declined and accepted edits, rendered model and draft previews, and transferred files with verified hashes. See the [tool inventory](automation/CAPABILITIES.md) for coverage. |

The editor, geometry, sketch solvers, CAD workers and analysis are Rust. User-authored TypeScript runs through pinned Sucrase and QuickJS compiled to WebAssembly, with no direct CAD or filesystem bindings. The browser host uses small JavaScript modules for worker startup, downloads and web platform APIs. [Recipe runtime](recipes/README.md) · [Architecture decision](../../docs/adr/0161-rune-rust-edition.md)

The general workbench runs on a dedicated CAD thread on desktop and a Web Worker in the browser. Use **Create sketch** for pointer-based authoring, **Modeling tools** for features, and the model tree for feature properties. The **Drawings** workspace creates associative sheets and exports them from the current design. Print and structural panels operate on evaluated body geometry. For archive recovery limits, see [the workbench archive specification](workbench/README.md). For the standalone automation process, see [the Rust MCP server guide](automation/README.md).
