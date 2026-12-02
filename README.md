# VibeShape

**VibeShape** is a free, local-first CAD system that runs in the browser and focuses on designing parts for 3D printing.

The goal is not to clone all of Onshape. The first practical release must provide one short, reliable path:

> parametric sketch → exact B-Rep solid → printability checks → 3MF/STEP/STL

By default, all computation, files, and model history remain on the user's device. A cloud account, server-side CAD session, and mandatory telemetry are not required.

The [macOS](docs/desktop-macos.md) and [Windows x64](docs/desktop-windows.md) desktop applications
package the same editor with native launch, an isolated persistent profile and GitHub release
checks/downloads. Mac `.app`/`.dmg` and Windows portable ZIP builds require no external runtime.
Windows archives are unsigned; public signing and platform acceptance remain release gates.
The manual [Desktop release workflow](docs/desktop-release.md) builds both platforms, runs native
packaged acceptance and publishes the validated downloads to GitHub Releases and the website.


Parameter templates use [Customizer](docs/product/customizer.md) for grouped sliders and named
configurations. [Print readiness](docs/product/print-readiness.md) provides orientation-aware
wall/overhang inspection and explicit radial fit helpers before export.
[Scripts and macros](docs/product/scripts-and-macros.md) provide isolated TypeScript recipes and
record/replay; [F3D import](docs/adr/0145-bounded-f3d-source-import.md) reports recovered and
unsupported content before applying it.

## Status

Fillet and Chamfer are persistent Part Design features over all or selected edges of one explicit solid target.
Both support unit and variable expressions, exact disposable previews, edit/reopen, and ordinary export.
Selected edges support graphical/keyboard picking, retained references, explicit repair, and upstream dimension edits.
Revolve already supports origin, sketch-line, and stable linear
model-edge axes plus multi-profile New/Add/Remove/Intersect; it is not a missing primitive.
See [ADR-0040](docs/adr/0040-selected-edge-treatments.md) for the selected-edge contract and v1 compatibility.
The Measure task now reads exact per-output volume, surface area, bounding dimensions, and solid count
through a bounded query shared with the automation API. Measurements follow the current document
revision and project units. [ADR-0041](docs/adr/0041-revision-bound-model-measurements.md) defines the
read contract. Exact automation drafts connect to ordinary browser persistence and session Undo/Redo through a trusted application adapter; commits require a host-owned browser review. Local stdio and paired remote MCP expose named CAD, assembly/library and bounded inspection tools. Source geometry and selected treatments can be created and repaired in one draft before one browser approval.

Native STEP/STP/BREP/STL/3MF sources use bounded owned uploads, native inspection and manual browser Apply;
see [the native import workflow](.agents/skills/vibeshape-modeling/references/native-import.md).
SVG/DXF sources use separate [planar import tools](.agents/skills/vibeshape-modeling/references/planar-import.md)
with analytical review and an ordinary editable Sketch transaction.
Editable relief uses four named [SurfaceTexture tools](.agents/skills/vibeshape-modeling/references/surface-textures.md),
lossless packed grayscale maps up to 256 by 256, exact face targets and ordered brush masks.
Texture mutations require manual native relief preview and Apply even when CAD auto-apply is enabled.
Native backups preserve editable layers; STL/3MF bake relief while STEP retains untextured exact geometry.

Committed document Undo/Redo now saves revisioned changes through the ordinary history and rebuild path. Navigation stacks last for the current project session; see [ADR-0039](docs/adr/0039-committed-document-undo.md). Full CAD/MCP command coverage remains unfinished.

Sketch Transform supports preselection and post-selection with a canvas manipulator for free or
axis-constrained translation, rotation, and positive uniform scale. Its live SVG overlay stays local
to the viewport and commits one schema-validated domain edit only on explicit apply; cancel leaves
the draft unchanged. A TanStack Form panel accepts variable-aware, project-unit-aware origin,
translation, rotation, and scale expressions. The manipulator origin can be relocated or snapped to
an authored point without changing the current affine preview.

Linear Sketch Pattern supports preselection and post-selection, one or two exact directions,
project-unit and `#variable` expressions for spacing and angle, a bounded SVG-only preview, and one
undoable commit. The initial implementation materializes independent analytical copies while
cloning internal constraints; editable associative pattern metadata remains open.

The expanded CAD workspace adds a configurable printer envelope and bed-fit feedback; section and
exact topology measurements; Mirror, body patterns, Shell, Split, Sweep, Loft and modeled custom
threads; exact cubic Bézier sketch curves and fixed-font editable text; bounded STEP/STL/3MF and
SVG/DXF imports; frozen placed assemblies with rigid/revolute/prismatic joints and native
interference checks; and a versioned local component library. Source bytes remain embedded and
portable, and mesh imports are explicitly separate from exact B-Rep bodies. See the
[expanded CAD delivery matrix](docs/product/expanded-cad-delivery-plan.md) for acceptance and
bounded limits, and the [local library workflow](docs/product/local-component-library.md).

The repository contains the **research and specification** plus an executable Phase 1 foundation scaffold. The Bun monorepo, shared TypeScript environments, local-first verification gates, Vite application shell, typed ICU localization, Tailwind tokens, and source-owned shadcn primitives are operational.

The pure domain layer provides UUIDv7 identities, canonical quantities, revisioned project display-unit preferences, revisioned document, sketch, variable, and feature commands, deterministic events and replay, actor-bound drafts, validated module and feature-type registries, atomic whole-DAG mutations, canonical feature-content identity, and sequential asynchronous rebuild scheduling. Sketch schema v0 stores bounded analytical point, line, circle, circular-arc, full-ellipse, and elliptical-arc entities on an origin plane plus every P0 constraint family; dimensional constraints retain authored Quantity expressions such as `#width`. The first-party part-design module contributes unit-aware box, cylinder, ordered Boolean/Subtract, and selector-backed extrusion with explicit new/add/remove/intersect body semantics. `@vibeshape/application` accepts a committed `DocumentSnapshot`, validates its DAG, derives changed roots from the previous revision, and composes the scheduler, injected SHA-256 hashing, validated derived state, transient feature-content preparation, and a serializable geometry port into a fail-closed rebuild use case.

Document protocol v24 sends a runtime-validated committed snapshot, including project display units, authored variables, sketches, stable planar-face sketch supports, and stable model vertex, linear-edge, circular-edge, elliptical-edge, and planar-intersection references, to `@vibeshape/document-worker`; permits exact-revision solving of a complete non-persisted sketch draft; carries compound signed line-chain Offset constraints and typed orphan reference intent; and transfers bounded saved-sketch display geometry and selector-backed closed profiles projected onto exact support frames. The worker owns dimensional expression evaluation, trusted feature-parameter resolution, incremental rebuild state, generation checks, sequential scheduling, SHA-256 hashing, the application coordinator, the OCCT engine, and the production sketch-solve boundary for the document. Geometry protocol v17 additionally carries bounded transient analytical loops, ordered topology references, exact right-handed world frames for extrusion, and disposable exact vertex, linear-edge, circle-edge, arc-edge, ellipse-edge, and elliptical-arc-edge reference geometry without persisting solved coordinates, candidate IDs, native topology IDs, or tessellation face IDs. The worker exports exact terminal B-Rep bodies as transferable STEP or binary STL, or retessellates each exact body with fixed print tolerances for deterministic multi-object 3MF, and prunes removed, suppressed, failed, or superseded native shapes after every successful rebuild.

The first sketch solve lazily loads the exact reviewed SolveSpace v3.2 ES module and `251,544`-byte WASM asset. Stable document entity IDs compile to ephemeral native handles; solved points, circles, conflict IDs, degrees of freedom, and residuals map back to stable identities. Authored variable expressions are resolved before native execution, branch continuation is keyed by stable IDs and document revision, and drag targets are applied last. Every valid solve also derives deterministic line, circular-arc, circle, full-ellipse, and elliptical-arc profiles, analytical area and bounds, outer/hole/island nesting, and bounded fail-closed diagnostics without exposing native handles. A document-scoped session replaces a failed worker, increments generation, rebuilds the latest successful semantic snapshot, and retries one recoverable rebuild, export, or sketch solve.

The browser integration harness proves main-thread session → document worker → variable resolution → domain DAG → application coordinator → OCCT, plus the real generated SolveSpace WASM path. It covers selective geometry rebuild, hard worker replacement, exact-revision export, a variable-driven fully constrained transient and committed sketch, selector-backed exact extrusion, continuation/drag solves, and a 1,000-point under-constrained sketch within the declared solve and heap budgets. Stable profile-selector schema v0 records canonical boundary entity IDs and resolves the same region after transient loop indices change while failing closed on missing or ambiguous intent. The product shell now makes Sketch → selected profile → Extrude its primary path: activating a saved sketch enters editing directly, an open profile can be saved and handed to Extrude through one single-flight action, and direct Box and Cylinder commands remain in a secondary advanced path. A selected supported planar Box face, Cylinder cap, or Extrusion cap can start a sketch immediately through a stable `TopoRef`; the resulting new-body extrusion remains independent from its support body. The interactive orthographic SVG sketcher authors Point, Line/Polyline, Rectangle, Circle, Ellipse, circular and elliptical arcs, and Construction geometry; supports entity and stable region selection, point dragging, cascade Delete, pan, zoom, local undo/redo, every P0 constraint family, variable-ready length and angle dimensions, and visible solver conflicts; and reports live worker-owned SolveSpace status, degrees of freedom, and analytical profiles without committing intermediate edits. It also exposes the TanStack Form-backed Variables table; creates and edits persisted ordered Boolean/Subtract and new/add/remove/intersect extrusion features; protects dependency-owned feature, support-feature, and referenced-sketch deletion; downloads 3MF, STEP, STL, and deterministic `.vshape` v0 backups; and renders authoritative worker meshes through raw Three.js/WebGL2. Origin datums and committed features have independent visibility controls, while successful geometry rebuilds persist disposable project-list previews. `.vshape` round-trip tests preserve stable variable IDs, formulas, feature sources, analytical sketch records, and sketch dimension expressions. Multi-profile feature input, offset/angular datum features, general topology repair, guided conflict repair, interior-intersection splitting, body/edge/vertex selection, restart-persistent undo navigation, `.vshape` migrations, configurable print profiles, and persistent export reports remain open.

The export dialog also remembers an allowlisted desktop slicer and sends its generated 3MF through the explicitly paired, authenticated VibeShape Slicer Bridge on `127.0.0.1`. The source bridge starts OrcaSlicer, Bambu Studio, PrusaSlicer, Snapmaker Orca, or UltiMaker Cura without a shell. If the bridge is unpaired, unavailable, or cannot launch the selected application, the browser downloads the same 3MF and reports the fallback instead of claiming that the slicer opened. Signed bridge installers and background startup remain release-packaging work.

The local-project library now reads bounded, strict IndexedDB summaries; identifies the current project; creates, switches, and duplicates projects; and permanently deletes an explicitly confirmed inactive project in one revision- and lease-checked transaction. Successful geometry rebuilds also produce a bounded isometric SVG preview from authoritative terminal meshes. The exact-revision preview is disposable derived data in an additive IndexedDB v2 store: it cannot block semantic saves, does not enter `.vshape`, fails open to an accessible placeholder, copies separately after semantic duplication, and is removed with project deletion. Duplication verifies the source history, assigns a new document ID and globally unique command IDs, preserves document-scoped variable and feature identities plus authored expressions, appends an explicit copy-name event, and publishes the result atomically without claiming an external backup. Active-project deletion is blocked until the user switches away; richer storage-state presentation remains required before the P0 library is complete.

`@vibeshape/automation-api` provides strict lifecycle schemas and a bounded revision-tagged document-summary view; `@vibeshape/automation-host` coordinates host-generated, owner-bound, expiring disposable drafts over injected document ports and ordinary query and command dispatchers. `apps/mcp-server` now adds the local stdio transport and server-only MCP SDK; see [ADR-0043](docs/adr/0043-local-stdio-mcp-browser-session.md) for its supported subset and limits. SPK-001 through SPK-005 clear the controlled OCCT worker, SolveSpace solver, stable topology, minimal 3MF interoperability, and semantic persistence/recovery gates. SPK-006 proceeds with reduced scope: immutable exact-integrity packages, no-import WebAssembly features, capabilities, restricted states, and opaque iframe UI pass locally in Chromium, Firefox, and WebKit, while arbitrary same-origin workspace JavaScript is rejected. Advanced sketch inference and repair, general production persistence, and extension workflows remain incomplete.

Key decisions:

- exact geometry kernel: **Open CASCADE Technology** through WebAssembly;
- first integration: **Replicad** behind our own `GeometryEngine` interface, with the option to move to a custom OpenCascade.js build;
- rendering: **Three.js/WebGL2**;
- sketch solver: the accepted narrow WebAssembly build of **SolveSpace v3.2** behind a flat worker-owned ABI;
- application: **React + TypeScript + Vite** in a **Bun workspaces monorepo**, delivered as a static installable PWA without a backend;
- UI foundation: **Tailwind CSS v4 + shadcn/ui (Radix)** in a dedicated `@vibeshape/ui` package;
- internationalization: typed ICU messages through **use-intl** in a local-first `@vibeshape/i18n` package;
- code quality: **Biome + TypeScript + Fallow**, with separate formatting/lint, type, and changed-code architecture gates;
- extensibility: an accepted reduced-scope **capability-based extension platform** with exact-integrity no-import WebAssembly features and opaque iframe UI; executable third-party support remains gated by production modeling, memory, document, and recovery work;
- modularity and automation: a proposed **microkernel plus cohesive first-party modules**, with a local MCP bridge implemented over the same revisioned query, draft, preview, and command contracts used by the application;
- heavy CAD operations: a dedicated **Web Worker**;
- persistence: IndexedDB/Dexie for the model and journal, OPFS for large binary caches, and an exportable `.vshape` container for portability;
- primary print format: **3MF**; STEP preserves exact geometry, while STL remains a compatibility format;
- desktop slicer handoff: an opt-in **authenticated loopback bridge** with a remembered allowlisted slicer and transparent 3MF download fallback;
- project license: **GPL-3.0-or-later**; OCCT/OpenCascade.js are distributed under LGPL-2.1 terms and require a separate compliance process.

## Documentation map

| Document | Contents |
|---|---|
| [Documentation overview](docs/README.md) | Reading order and decision status |
| [Product vision and scope](docs/product/vision-and-scope.md) | Audience, value proposition, MVP, and non-goals |
| [Feature specification](docs/product/feature-matrix.md) | Complete feature list by release |
| [Design and UX guidelines](docs/product/design-and-ux-guidelines.md) | Visual system, interaction rules, accessibility, content, and UI acceptance criteria |
| [UX and core flows](docs/product/ux-flows.md) | Interface structure and user journeys |
| [Canvas-first sketch experience](docs/product/canvas-first-sketch-experience.md) | Onshape interaction research, VibeShape gap analysis, and the visual sketch delivery sequence |
| [Sketch-first modeling plan](docs/product/sketch-first-modeling-plan.md) | Canonical Sketch-to-Feature workflow, invariants, and delivery slices |
| [Architecture](docs/architecture/overview.md) | Layers, processes, worker protocol, and rebuild model |
| [Technology stack](docs/architecture/technology-stack.md) | Libraries, alternatives, and reviewed versions |
| [UI system](docs/architecture/ui-system.md) | Tailwind, shadcn/ui, tokens, and component boundaries |
| [Internationalization](docs/architecture/internationalization.md) | Typed messages, locale resolution, catalog ownership, and verification |
| [Geometry and parametrics](docs/architecture/geometry-and-parametrics.md) | B-Rep, solver, topological naming, and caching |
| [Extension architecture](docs/architecture/extensions.md) | Extension profiles, packages, version locks, capabilities, isolation, UX, and spike gate |
| [Automation and MCP](docs/architecture/automation-and-mcp.md) | First-party module boundary, local MCP bridge, resources, tools, drafts, pairing, and safety gates |
| [Skills for agents using VibeShape](docs/agent-skills.md) | Portable application-use skills, installation, local/remote connection, modeling, inspection, organization, and export |
| [Data model and `.vshape`](docs/architecture/data-model-and-file-format.md) | Entities, events, units, and native format |
| [Local-first persistence](docs/architecture/local-first-storage.md) | Autosave, recovery, OPFS, and portability |
| [3D-printing workflow](docs/3d-printing.md) | Analysis, tolerances, export, and slicing boundary |
| [Roadmap](docs/roadmap.md) | Phases, dependencies, and exit criteria |
| [Initial experiment plan](docs/implementation-blueprint.md) | Issue-ready spikes and implementation order |
| [SPK-001 OCCT worker evidence](docs/spikes/spk-001-occt-worker.md) | Executable worker results, measurements, provenance, interoperability evidence, and stop/go decision |
| [SPK-002 sketch solver evidence](docs/spikes/spk-002-sketch-solver.md) | Solver ABI, P0 constraint corpus, measurements, provenance, reproducibility, and stop/go decision |
| [SPK-003 stable topology evidence](docs/spikes/spk-003-toporef.md) | TopoRef schema, resolver policy, OCCT lineage, mutation corpus, local evidence, and stop/go decision |
| [SPK-004 3MF evidence](docs/spikes/spk-004-3mf.md) | Deterministic Core writer, resource limits, XML/OPC checks, slicer matrix, and stop/go decision |
| [SPK-005 local-first evidence](docs/spikes/spk-005-local-first.md) | Atomic history, checksum recovery, writer leases, OPFS fallback, offline reopen, and browser matrix |
| [SPK-006 extension evidence](docs/spikes/spk-006-extension-sandbox.md) | Package validation, runtime comparison, capabilities, restricted mode, iframe isolation, and reduced-scope decision |
| [Local deployment](docs/deployment.md) | Static hosting, offline operation, and browser headers |
| [Testing strategy](docs/testing-strategy.md) | Geometry, formats, UX, security, and performance tests |
| [Security and privacy](docs/security-and-privacy.md) | Threat model and import limits |
| [Licensing](docs/licensing.md) | Project and dependency licensing strategy |
| [Risk register](docs/risks.md) | Technical and product risks |
| [Research sources](docs/research-sources.md) | Primary sources and review date |
| [ADRs](docs/adr/README.md) | Accepted architecture decisions |

## Rust edition

The [Rune editor](apps/rune/README.md) runs on desktop and web with a Rust CAD kernel and sketch solver. Its workspace guide covers installation, supported workflows and verification.

## Development

The presentation website lives in `apps/site`. Run `bun run dev:site` to preview it or
`bun run build:site` to produce an independent static build. See the
[presentation website guide](docs/presentation-site.md) for documentation ownership, download
availability, browser checks, and static hosting handoff.

Use the Bun version pinned in `packageManager`:

```bash
bun install
bun run dev
```

For source-based desktop slicer handoff, pair the exact development origin and paste the printed token into the Export dialog:

```bash
bun run slicer:bridge -- --origin http://localhost:5173
```

See the [3D-printing workflow](docs/3d-printing.md#desktop-slicer-handoff) for pairing, executable overrides, and security boundaries.

The local pre-merge verification contract is:

```bash
bun run check
bun run fallow:audit
bun run test:e2e
```

Automatic pull-request CI runs static/integration checks and complete Node/DOM unit groups in parallel. The `Fast PR checks` gate requires every job to succeed, including the production build. See [CI test scheduling and receipts](docs/testing-strategy.md#ci-unit-test-receipts). Playwright remains a local gate. Changes to sketch/profile workflows or shared CAD task lifecycle require the [focused CAD baseline](docs/testing-strategy.md#cad-workflow-baseline-gate) and its recorded complete result before merge.

`bun run typecheck` runs Bun's built-in checker against every existing project configuration
with dependency-aware Turbo result caching. Use this command rather than `bun check`, which
selects the repository's complete `check` script. Biome remains the formatter and linter;
see [ADR-0124](docs/adr/0124-bun-project-typechecking.md).

Run `bun ci` to verify a frozen installation from `bun.lock`. `bun run solvespace:verify:runtime` verifies the promoted ES module, WASM, and matching public corresponding-source bundle before tests or production bundling. The first local cross-browser run may require `bunx playwright install chromium firefox webkit`; use `bun run test:e2e:chromium` for the fastest local E2E feedback and `bun run test:e2e:ui` for Playwright UI mode. `bun run shadcn:add <component>` adds one reviewed component through the app workspace; `add --all` is prohibited. `bun run occt:prepare` verifies the pinned controlled OCCT inputs, `bun run occt:build:source` performs the local Docker source build, `bun run occt:evidence:memory` runs the local allocator matrix, `bun run occt:evidence:performance` runs the local controlled Chromium budget, `bun run occt:evidence:step` exports through the browser worker and validates the STEP file with local headless FreeCAD, and `bun run occt:bundle:compliance` creates the verified corresponding-source archive from the staged package. Use `bun run occt:verify:compliance` to recheck an existing bundle. `bun run solvespace:prepare` verifies pinned solver sources, `bun run solvespace:build` performs the local source build, `bun run solvespace:evidence` runs the Bun and Chromium-worker corpus, and `bun run solvespace:bundle:compliance` creates its corresponding-source archive. `bun run topology:evidence` runs the dedicated stable-reference corpus in local Chromium. `bun run formats:evidence:3mf` generates the deterministic Core fixture and verifies it with local XML tooling plus at least two independent slicer families. `bun run persistence:evidence` verifies atomic history, forced-page recovery, writer takeover, quota rollback, OPFS degradation, and cached-shell offline reopen in Chromium, Firefox, and WebKit. `bun run extension:evidence` verifies the extension package and sandbox corpus in the same three engines. Heavy OCCT, SolveSpace, topology, slicer, persistence, and extension evidence paths are local-only, have no GitHub Actions workflow, reject truthy `CI`, and keep generated artifacts under `.artifacts`.

## Next practical step

Follow the [local CAD and MCP development plan](docs/product/local-cad-and-mcp-development-plan.md).
Revolve, Fillet/Chamfer, sketch-point Hole, selected-edge repair, committed Undo/Redo, bounded measurements, and the first
paired local MCP workflow now have implementation evidence. The next boundaries are:

1. Extend the implemented CAD and variable MCP path with profile/face inspection
   and the remaining existing CAD workflows, each with matching inspection and review.
2. Complete the broader CAD workflow baseline and introduce constituent-body identity when an
   operation requires it.
3. Add everyday part features in bounded slices: solid patterns, mirror/transform, richer extrusion
   extents, then shell and more complex profile-based operations.
4. Complete recovery-to-backup, installation, offline updates, and performance release gates.

Executable third-party extensions remain subject to their separate production and release gates.

## Scale estimate

This is harder than a typical web application. Geometry robustness, the sketch solver, and stable topology addressing are independent engineering problems.

- One experienced developer: approximately **6–9 months** to a useful alpha and **12–18+ months** to a robust v1.
- A 3–5 person team with CAD/WebAssembly experience: approximately **4–7 months** to alpha.
- A full Onshape equivalent with assemblies, drawings, PDM, and real-time collaboration is a multi-year product and is outside the current scope.

These are estimates, not commitments. Phase 0 measurements must replace them with evidence-based projections.

## Repository language

All documentation, architecture records, source identifiers, commit-facing technical text, and code comments are written in **English**. Product localization may support other languages later, but English is the canonical source language.

## License

VibeShape is distributed under the **GNU General Public License v3.0 or later**. See [LICENSE](LICENSE) and the [licensing strategy](docs/licensing.md).

## Local MCP development preview

For native chat that selects CAD actions with TypeSafe Jev, choose **Jev (TypeSafe)** in the agent
settings. Its [bundled ACP adapter](docs/jev-agent.md) uses the app runtime and separate provider
configuration; custom source-checkout launch remains available for development.

`bun run dev` starts the Vite editor and a loopback Streamable HTTP MCP endpoint in the same
process. Connect an HTTP MCP client to the `Local MCP` URL printed in the terminal (normally
`http://localhost:5173/mcp`), open that editor, and enable its AI session. Vite hot reload and
browser-local projects remain on the development origin. See [development MCP setup](docs/mcp-quickstart.md#development-server).

Build the editor with `bun run build`, then configure a local stdio MCP client to run `bun` with the
absolute path to `apps/mcp-server/src/index.ts`. The process writes its editor URL to stderr and
keeps stdout for MCP. The default is `http://127.0.0.1:43114`; open that URL, open/import a project,
and choose **Enable AI session**. Use **Disable AI session** to revoke access.

The tool set supports model information, paged model inspection, disposable drafts, box creation,
variable inspection and editing, all-edge and selected-edge Fillet/Chamfer creation and correction with expressions,
sketch/Extrude/Revolve creation and editing, exact preview,
browser-confirmed commit, discard, and STEP/STL/3MF export links. See
[CAD authoring and inspection](docs/adr/0044-local-mcp-cad-authoring-and-inspection.md) and
[variables and Chamfer](docs/adr/0045-local-mcp-variables-and-chamfer.md), plus
[selected-edge inspection and authoring](docs/adr/0046-local-mcp-selected-edge-inspection.md), and
[draft inspection](docs/adr/0047-local-mcp-draft-inspection.md) for the expanded tool contracts.
It does not yet expose all editor CAD features. Browser storage at this origin is separate from the
development server: transfer a project through native backup/import when needed. See
[the local MCP decision](docs/adr/0043-local-stdio-mcp-browser-session.md) for limits and remaining gates.
