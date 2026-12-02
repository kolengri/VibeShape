# Rune automation over MCP

`vibeshape-automation` serves one explicitly attached Rune project. The terminal review mode uses the native project catalog, including `VIBESHAPE_PROJECTS_DIR`. The live editor modes send authority requests to Rune and leave the editor in charge of the active project, approvals, and publication.

```sh
CARGO_TARGET_DIR="$PWD/apps/rune/target" cargo build --locked --manifest-path apps/rune/automation/Cargo.toml
apps/rune/target/debug/vibeshape-automation --list-projects
```

## Attach a client

- **Native editor on Unix and Windows.** Open a saved project and choose **Connect MCP**. Configure the MCP client's stdio command with `--paired` and the displayed descriptor path. Treat the descriptor as a credential. The first `model_info` opens the editor pairing prompt. The editor shows each proposed publication for review. **Stop MCP**, project navigation, and client exit end the attachment. Windows uses an authenticated ephemeral `127.0.0.1` endpoint. It uses Windows PowerShell to verify a current-user-only ACL before creating the descriptor.
- **Browser editor.** Build or locate the trusted Rune web distribution. Launch the MCP client using `--browser WEB_DIR PORT PROJECT_ID general` or `--browser WEB_DIR PORT PROJECT_ID template`. Visit the loopback address printed on stderr, open the pinned project, and select **Connect MCP**. Keep the port fixed across launches to retain that origin's IndexedDB project library. Port `0` creates a disposable origin. The helper serves the editor and its bridge on the same origin. Use the same on-screen reviews as on native.
- **Terminal review.** Configure the MCP client's stdio command with `--project ID`. Keep a local terminal for pairing and review. If the launcher has no controlling terminal, specify its device with `--review-tty DEVICE` in the trusted client configuration. On Unix, `tty` in the review terminal prints its device. Type the fresh challenge there when asked. This mode pins the configured project independently of editor selection.
- **Remote HTTPS.** Use **Settings → Connections** on a Rune site configured with a remote MCP endpoint. Connect the client and approve it in the tab that owns the project. When the relay and browser negotiate the Rune catalog, follow `tools/list` cursors for the current host’s schemas. Each page contains up to 24 editor commands. Project and library operations have their own scope and review in the editor. An approved project switch requires a new pairing.

Both MCP streams use pipes. A cancelled request revokes the attachment. Approval is consumed when publication starts. If the client disconnects during publication, reconnect and inspect the saved revision before retrying.

## Rune tool surface

Template projects expose `model_info`, `model_history_state`, `prepare_project_backup`, `read_export_chunk`, and `discard_export`. A host can also enable scoped project or library operations. Use `tools/list` for the connected project kind and host capabilities. The [coverage inventory](CAPABILITIES.md) lists implemented IDs and remaining gaps against the earlier TypeScript catalog. `vibeshape_automation::catalog::tool_catalog(ProjectKind)` supplies the shared project-specific tool metadata.

1. Read `model_info`. Retain `project.projectId` and `project.revision`. On general CAD projects, `model.bodies` provides up to 128 body names for `inspect_body`.
2. Call `create_draft` with `projectId` and `baseRevision`.
3. Stage operations in order using the returned draft ID and revision. `create_box` takes `widthMm`, `depthMm`, `heightMm`, and an optional `label`. The typed semantic tools stage primitives, profile and solid features, History, folder and variable changes. `stage_design_recipe` takes a data-only v1 Rune `recipe` object and appends independently rebuilt features. Each stage advances the draft revision and invalidates its preview. An accepted multi-operation draft creates one undoable edit.
4. Call `preview_draft` with the returned `draftId` and `draftRevision`. The workbench rebuilds a disposable archive, verifies its replayable history, and returns a geometry summary and SHA-256.
5. Call `commit_draft` with the same draft reference. The host checks consent and the saved revision, and publishes the reviewed bytes. A live editor confirms success once the saved revision is installed. Call `discard_draft` to release an unwanted draft.
6. Read `model_info` again. `prepare_model_export` accepts `projectId`, `revision`, `format`, and an optional `body` with the exact native body name. Omit `body` to include all committed parts, including viewport-hidden ones. `prepare_project_backup` accepts the project and revision. Transfer the resulting immutable file with `read_export_chunk`, verify its SHA-256, and release it with `discard_export`.

`stage_primitive` stages a box, cylinder, cone, sphere, or torus with a full shape definition. Its `parameters` contain a tagged `shape` and may include `origin` (three millimeter values or expressions), `centered`, `label`, and `suppressed`. The shape dimensions accept millimeter numbers or authored length expressions such as `#Width + 2 mm`. Supply `featureId` to update an existing producer. The producer ID in the exact preview is also the ID in the matching published archive. Look for `geometry.featureId` on a single edit and `geometry.operations[*].featureId` on an ordered draft. A supplied suppression change is part of the same undoable edit.

`export_design_recipe` reads a data-only recipe at the exact saved revision. It uses workbench preservation checks and rejects content that needs a native backup. MCP recipe import and export are limited to 128 KiB of JSON. Script execution and recording remain editor workflows. Revision-bound reads expose saved or previewed measurements and History, including folders, authored variables and customizer metadata. Queries reject results over 128 KiB.

Each attachment holds one draft, one prepared file, one upload, and one numerical job or result. Drafts and uploads expire after five minutes idle. Prepared files expire after five minutes. Pairing expires after one hour. Stdio accepts 256 KiB input lines. Live attachments and draft candidates handle archives up to 32 MiB. Transfers allow up to 6 MiB per file and 90 KiB per chunk. General edits preserve workbench undo history.

## Import a file

1. Call `begin_import_upload` with the exact `projectId` and `revision`, display `filename`, `format`, `byteLength`, and lowercase `sha256`. Rune accepts exact STEP, STEP as mesh (`step_mesh`), STL, OBJ, ASCII BREP, 3MF, DXF, SVG and F3D. For STL, OBJ and BREP, `sourceUnit` selects `micrometer`, `millimeter`, `centimeter`, `meter`, `inch` or `foot`. The default is millimeters. STEP, 3MF and F3D use file units. DXF and SVG have a 4 MiB source cap.
2. Append standard base64 with `append_import_chunk` at each returned `receivedBytes` offset. Call `inspect_import_upload` to validate the complete source in an isolated workbench and inspect the resulting native receipt.
3. Use `stage_import_upload` to append the verified source to an existing draft, followed by `preview_draft` and `commit_draft`. For a single-file import with no open private draft, `commit_import_upload` previews and requests ordinary host approval internally. Both publication paths create one saved Undo entry. `discard_import_upload` releases an unfinished upload.

The five `*_planar_import_*` names use the same flow for SVG and DXF. `begin_planar_import_upload` selects the format by filename extension. Set `plane` to `xy`, `xz` or `yz` for a new editable sketch. Omission extends the active sketch or uses XY. The optional planar `unit` accepts `um`, `mm`, `cm`, `m`, `in`, `ft`, SVG `px` (96 dpi), or DXF `declared` (requires a physical header unit). An SVG physical viewport keeps its declared size. A physical DXF override replaces the header unit. Without an override Rune reads native dimensions. Combined drafts can use the general upload route with `format: "svg"` or `"dxf"`, `sourceUnit`, and `plane`. Inspect the receipt before publication. The archived import replays the original bytes with the same options.

## Run a derived job

Start a job against the exact saved revision, then use its `jobId` with `get_numerical_job` or `cancel_numerical_job`. Analysis results return bounded data. `prepare_numerical_export` exposes the completed job's supported mesh, PNG, or exact STEP artifact through the same export chunk tools. `request_print_optimization` stages a verified editable result in an existing draft when its job is polled to completion. The returned draft still requires an exact preview and ordinary Apply review before publication.

## Component library and private draft recovery

`save_library_definition` takes the exact saved `projectId` and `revision`. Its `parameters` specify the part or definition source, the library name, and tags. The worker captures a frozen source. The editor reviews the exact payload digest before the local library publishes a version.

`insert_library_version` and `relink_library_definition` take a private draft reference and an explicit `itemId` and `version`. The host loads that immutable version into the worker. Prepared component edits stay private until ordinary draft preview and Apply. `detach_library_definition` stages a draft edit using the definition already present in the model.

In the Rune browser worker, `retain_draft_for_recovery` parks a private draft made of recoverable semantic edits. `list_recoverable_drafts` returns the parked entries for the same lease and saved head. `restore_draft` takes the listed `recoveryId` and its `baseRevision` and creates a fresh private draft. Inspect its new preview and request ordinary Apply to save it. A changed head or ended lease invalidates these parked entries. Asset-backed edits require their live draft and immutable source.

## Editor authority

`AutomationServer::new` takes a `Host`, the exact project ID and kind, and a revocation token. Live adapters load the active saved project, ask the operator to review the pinned candidate, and use `Operation::CompareActiveAndSave` for atomic active-project and revision checks. The native listener also rebuilds the received candidate before asking the editor to accept publication.

The native in-app assistant can privately issue the same transport to a trusted child after an explicit project grant. Ending a turn clears its pending review and unused grant. Its approval surface is separate from the external attachment controls. It receives a local settlement after installation of the saved revision or publication failure.

## Verification

```sh
CARGO_TARGET_DIR="$PWD/apps/rune/target" cargo test --locked --manifest-path apps/rune/automation/Cargo.toml --test stdio
```

The Unix subprocess tests send MCP JSON-RPC over pipes and drive review using a separate pseudo-terminal. They cover pairing, exact preview and approval, durable Undo and Redo, recipe and feature authoring, STEP transfer, STEP and planar imports, numerical jobs and retained STEP export, stale revisions, cancellation, and client EOF.
