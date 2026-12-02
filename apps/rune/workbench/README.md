# VibeShape workbench

`vibeshape-workbench` owns the in-process SolidCraft CAD session for the Rune editor. It supplies Rust geometry and sketch solving, editable feature history, CPU mesh data, and byte-based design and STEP exchange.

## First build from a clean clone

Run from the VibeShape repository root. Git and Python 3 prepare the source checkout. Rust and Cargo build it.

```sh
python3 apps/rune/workbench/prepare-engine.py
cargo test --manifest-path apps/rune/workbench/Cargo.toml --locked --jobs 1
cargo build --manifest-path apps/rune/workbench/Cargo.toml --locked --jobs 1 --target wasm32-unknown-unknown --lib
```

Install the `wasm32-unknown-unknown` target for the Rust toolchain used by the last command. The preparation step fetches SolidCraft v0.53.0 from its official repository, checks the exact commit and checkout status, and stages the source at the Cargo manifest's relative path under `vendor/`. Re-running it verifies the upstream revision and the full working diff against the tracked component-library and import-units patches in `patches/`. Cargo resolves path dependencies before Rust build scripts run, so editor and CI startup must call the same preparation step before Cargo. One job limits peak memory on the first build.

The official Cargo Git source fetches commit `3e72c48cab23928618506027d7832d0477d56b56` but fails package discovery with `no matching package named solidcore-record found`. That package is in the release's nested `solidcore` workspace. The path dependency keeps the upstream workspace layout and builds the pinned source with the repository’s verified patches and engine default features disabled. The checked-in Cargo lock pins registry dependencies for standalone workbench builds. [Pinned SolidCraft release](https://github.com/tangency-labs/solidcraft/releases/tag/v0.53.0)

The Rune application depends on this workbench by path. Building the application uses its outer Cargo lockfile. Building this crate separately uses its own lockfile.

## Editor contract

- `NativeSession::new()` and `Default` start with an empty document. Use the same session for picks, sketch editing, and geometry commands. `active_sketch()` returns the open model sketch's feature ID.
- `NativeSession::commands()` exposes the workbench palette's command IDs, labels, and parameter guides. Pass JSON objects to `apply(id, &params)`. The engine validates input contracts and returns its structured command reply.
- `apply_batch(&[(id, params), ...])` applies ordered commands as one undoable edit and returns replies in the same order. Each batch targets one model or drawing history. Apply `edit.undo` and `edit.redo` individually. Failed commands and failed dependent rebuilds leave the document, selection, editing context, undo, and redo untouched.
- `source_revision()` is a cheap session-local counter. Successful changes to the persisted design, including visibility, advance it once. Selection, reads, failures, and net no-op batches leave it alone. Compare `content_fingerprint()` with the fingerprint at save time to recognize an Undo back to the same content. It computes a SHA-256 of the native bytes once per content change.
- `apply_with_capture` and `apply_batch_with_capture` return `Capture<T>` with the command reply, meshes, measurements, optional active sketch, and persisted source revision. They prepare the capture before accepting the change. The ordinary `apply` path returns only JSON.
- `inspect_active_sketch()` uses the engine's read-only inspection. Each curve includes a `polyline` in sketch-local millimeters sampled from the solved curve. All upstream curve IDs, geometric fields, point and handle details, and DOF remain visible. A closed model sketch returns `None`.
- `display` re-exports the pinned SolidCraft CPU viewport API, `vec::Bounds`, `Vec3`, and `Mesh`. For an exact pick, call `apply("view.pick", &json!({"rays":[{"origin":[5,4,50],"dir":[0,0,-1]}]}))`. The optional `bodies` filter narrows the hit test. The first `hits` element is the nearest visible surface or null. Picks leave the source revision and history alone.
- `visible_meshes()` supplies world-space body positions, normals, triangles, per-triangle face indices, edge polylines, and optional body color. Mesh indices are meaningful within the returned snapshot. `measurements()` returns exact engine measurements for all evaluated occurrences. `export_step_bytes()` emits exact STEP geometry and preserves assembly structure.
- `save_bytes()` serializes editable native design bytes with authored visibility and drawings. `load_bytes(&bytes)` replaces the session after the design has rebuilt successfully. `from_bytes(&bytes)` opens a new session. History is session-local and a successfully reopened design starts a new undo/redo history.
- `import_with_capture(&ImportRequest)` admits validated bytes through the exchange crate, embeds the resulting geometry, and prepares the scene before committing. Rejected imports preserve the source revision, selection, and Undo/Redo. The generic palette does not expose import paths.

```rust
use serde_json::json;
use vibeshape_workbench::{Error, NativeSession};

fn make_plate(session: &mut NativeSession) -> Result<(), Error> {
    session.apply_batch(&[
        ("sketch.create", json!({"plane":"XY","name":"Outline"})),
        ("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[40,30]})),
        ("sketch.finish", json!({})),
        ("solid.extrude", json!({"distance":10,"name":"Slab","body_name":"Plate"})),
    ])?;
    session.apply(
        "solid.fillet",
        &json!({"body":"Plate","edges":[[20,0,10]],"radius":2}),
    )?;
    Ok(())
}
```

| Command | Example parameters |
| --- | --- |
| `solid.box` | `{"length":40,"width":30,"height":10,"corner":[0,0,0],"body_name":"Plate","operation":"new"}` |
| `solid.cylinder` | `{"radius":4,"height":12,"base":[50,0,0],"body_name":"Pin","operation":"new"}` |
| `solid.sphere` | `{"radius":5,"center":[65,0,8],"body_name":"Ball","operation":"new"}` |
| `solid.fillet` | `{"body":"Plate","edges":[[20,0,10]],"radius":2}`. The point selects a boundary edge of the top face. |

The command boundary uses an explicit CAD allowlist and an empty upstream filesystem scope. File access, plugin execution, script dispatch, external drawing sources, and arbitrary timeline replacement stay outside the palette. Editable imports are limited to supported self-contained designs. The editor owns user file selection, persistence, browser hosting, and rendering. Run expensive native modeling on a dedicated thread with an 8 MiB stack, as recommended by SolidCraft for recursive geometry. [Upstream modeling thread](https://github.com/tangency-labs/solidcraft/blob/v0.53.0/crates/kernel/src/par.rs)

## Drawings

- `drawing_snapshot(Option<&str>)` reads the drawing list and the selected sheet of the open drawing. The sheet includes the engine-rendered PNG preview, stable IDs, view bounds in paper and model millimeters, editable dimensions, and rendering diagnostics. The first sheet is used when the caller omits its ID.
- `apply_drawing(command, params, sheet)` applies an allowlisted edit and prepares its preview on the same candidate. A new sheet becomes active when added. Undoing or deleting the selected sheet selects the first remaining sheet. The typed drawing route also handles `drawing.dimension.auto`, which accepts optional `body`, `overall`, and `diameters` parameters and commits its generated engine dimensions as one edit.
- `export_drawing_bytes(DrawingFormat, Option<&str>)` returns the engine's exact SVG or DXF for one sheet. Pass `None` with `DrawingFormat::Pdf` to print the full drawing in sheet order. The host chooses where to deliver the bytes.

The [previous drawing workspace](../../../docs/product/drawings.md) generated overall and diameter annotations on derived sheets. The Rune panel authors editable overall dimensions and groups visible diameter callouts by size. Automatic measurements need exact engine references and enough room on the sheet. The panel reports omitted annotations. It also exposes millimeters or inches, ISO paper sizes, US Letter and Tabloid, and title, drawing number, author, date and material overrides for the active sheet. Full sections and circular details extend the shipped legacy drawing capability. The pinned engine does not draw half or offset sections.

## Surface relief

- `texture_snapshot()` lists visible exact body targets, saved layers, and any unresolved targets. Face choices use persistent engine names backed by exact naming evidence.
- `preview_texture(&TextureRequest)` derives a disposable display mesh for the supplied `source_revision`. `apply_texture(&TextureRequest)` checks the same revision, preflights the manufacturing mesh, and records the layer replacement as one CAD edit.
- `display_meshes()` reads committed relief at display resolution. `textured_meshes()` reads committed relief at manufacturing resolution for STL, 3MF, OBJ, and GLB. STEP and original-surface picks use the exact model.

The Rust relief crate implements the six legacy procedural maps, bounded PNG, JPEG and WebP grayscale maps, four projections, ordered layers, and face and normal-aware brush masks. It checks welded edge orientation, triangle budgets, and local folding before delivery. The initial storage uses up to 160 KiB of versioned VibeShape metadata in each design. Relief currently targets exact design bodies with an unchanged feature and body identity. Instance relief and automatic retargeting on body rename are outside that contract. [Legacy texture specification](../../../docs/adr/0059-editable-surface-texture-layers.md)

## Workbench archives

Use `save_archive_bytes()` for a VibeShape workbench file with durable Undo/Redo. `load_archive_bytes(&bytes)` replaces the current session after validation and returns `ArchiveHistory::Restored` or `ArchiveHistory::HeadOnly { reason }`. `from_archive_bytes(&bytes)` returns a new session and that same status. Loading a bad head returns an error and keeps the existing session.

Version 1 starts with the eight ASCII bytes `VSHWB001`. The header then contains a little-endian u32 byte count, a 32-byte SHA-256, and the native `.sc` head. An optional trailer starts with a 32-byte SHA-256 of its payload. The payload is a little-endian u32 base length, a little-endian u64 ID seed, the 40 ASCII bytes of the upstream commit, the base `.sc` bytes, and newline-delimited UTF-8 JSON records. A zero-length base starts from an empty session. Records have the shape `{"apply":[id,params]}`, `{"batch":[[id,params],...]}` or `{"import":{"format":"step","name":"part.step","bytes":"..."}}`. Import records store the original bytes in standard Base64 and replay through the same admission checks.

Replay runs the same allowlisted command and batch code as the live session. It verifies the saved native head before restoring history. If different Rust builds serialize JSON object keys in different orders, replay compares every archive member, JSON value and embedded binary resource. The archive stores command input and at most two compact authored containers. It keeps no per-edit B-rep snapshots. The journal seals a compressed page after 4,096 commands or 16 MiB, then continues on a fresh page. Large individual records and native bases also use bounded DEFLATE compression. Replay validates each page in order and reconstructs the engine’s retained Undo and Redo. Once history grows beyond 16 MiB, admission uses the actual candidate head and the shared project archive byte limit. A transaction that exceeds file capacity leaves the saved model and navigation unchanged. A corrupt, incompatible, or divergent journal also recovers the checksum-valid head with an explicit status. The engine's in-session history retention still applies. [Durable saved-change ADR](../../../docs/adr/0125-durable-saved-change-navigation.md)

## Fabrication

`fabrication_snapshot()` lists exact stock bodies, solved sketch lines, construction planes, and editable fabrication features. `preview_fabrication(&request)` evaluates the typed operation in scratch state. `apply_fabrication(&request)` checks the same source revision, rebuilds and captures the candidate, then commits one Undo step. Editing supplies the existing feature ID. The archive records fabrications as `{"fabrication":{...}}` with the typed request. Replay rebuilds the exact tools from these parameters.

- Connect Mounts uses exact spherical nodes and straight circular struts. Tree mode uses the deterministic Euclidean minimum spanning tree and Complete mode connects every pair. The result is one solid. [Legacy specification](../../../docs/product/connect-mounts.md)
- The FDM adapter evaluates the twelve legacy tool families through exact extrusions and Booleans. Modifying features retain native tool and material steps so subsequent stock edits rebuild. Web and Rib read saved sketch line IDs. Web supports bounded rectangular wall extension and a parallel origin, datum, or explicit stop plane. This adapter captures spatial numeric inputs in millimeters and roof angle in degrees. It does not retain dimensional formulas. [Legacy specification](../../../docs/product/fdm-tools.md)
- Compound retains each original body and its ordered membership. `compound_geometry(feature)` materializes the aggregate B-rep without welding or consuming any member. The editable file stores the member references and the native bodies once. [Legacy compound and union ADR](../../../docs/adr/0057-trusted-body-compound-and-union.md)

## CAD automation adapters

The host can use `automation_adapters` with either a native or browser transport. It resolves the exact project revision and applies edits to its isolated draft session. Review and publication use the host's existing authorization and draft lifecycle.

- `fabrication::FabricationEdit::apply` creates or updates Connect Mounts, FDM, and ordered Compound features through the same Workbench transaction as the editor. An update carries the native feature ID, and an optional suppression change is part of the same Undo entry. FDM updates preserve the operation variant and target mode.
- `texture::TextureEdit::apply` creates, patches, or removes a layer. Creation takes an exact `BodyTarget { feature, body }` and a UUIDv7 layer ID. Workbench assigns IDs to older anonymous editor layers and preserves them when reordering or reopening. An update can retarget to another output of the same feature. Replacing a mask and appending strokes are mutually exclusive. `texture::read` returns ordered metadata for the chosen feature, including hidden targets, with image dimensions and mask counts.
- `drawing::prepare` returns a derived one-sheet SVG, DXF, or PDF up to 6 MiB, plus its scale and fit status. It projects exact terminal root solids, optionally limited to a `BodyTarget`, and accepts projection, views, paper, scale, units, hidden lines, dimensions, and title block settings. The in-memory export preserves the authored drawing workspace and source history.
- The modeling registry in `vibeshape-automation` uses the pinned native creation schemas and applies changes to the existing native timeline feature. Its update tools take a `featureId` and a `set` object of native editable fields. Read the feature definition to obtain exact references and its current values. Sketch edits target one saved sketch and preserve its ID. Driving dimension updates use the existing dimension IDs and editable text uses a native text link and the bundled font.
