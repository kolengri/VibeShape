# ADR-0161: Rune editor with Rust geometry and sketch solving

- Status: Accepted for the Rune edition
- Date: 2026-12-02

## Context

The Rune edition targets the workflows of VibeShape at commit `5618732f07aa47fb55922ff13a6b05cf426f98d7` across browser and desktop. Its editable file format can change. CAD geometry and constraint solving must execute in Rust on both hosts.

## Decision

The editor in `apps/rune` uses the pinned [Rune UI runtime](https://github.com/anomalyco/rune/tree/21eaf61c68962a7e9e5f0dc851a8263ed5bfdb90). Part Design uses [SolidCraft](https://github.com/tangency-labs/solidcraft/tree/3e72c48cab23928618506027d7832d0477d56b56), including its Solidcore B-rep, sketch solver and persistent feature model. The isolated rectangle template uses Truck and `sketch-solver`. Continuing a template in Part Design builds an editable sketch and extrusion.

Desktop runs the CAD session on a worker thread. The browser runs it in WebAssembly in a dedicated worker. UI state refers to the current source revision. Geometry previews use a disposable candidate. An accepted edit captures geometry and measurements before publishing it. The editable archive stores the native head, integrity checks and bounded replay history. STEP reads exact solids. Mesh exports apply committed surface relief to the derived triangles. Drawing files come from the evaluated sheet.

The recipe workspace preserves TypeScript authoring. Its Sucrase transpiler and QuickJS interpreter are bundled separately from the geometry engine. A script produces declarative recipe data. Rust validates and stages that data against the active project. Browser file pickers, worker framing and downloads use web platform adapters.

The remote MCP relay negotiates the Rune tool catalog during browser pairing. The paired editor supplies paginated schemas for commands it can execute in the current project. Its Rust worker owns private drafts, validates each operation and routes publication through the same review as the local editor. A reviewed project switch ends the old attachment after delivery of its receipt. A client pairs again to obtain access to the new project.

## Consequences

The Rust edition has its own build, pinned dependencies and `.vshape-rune` archives. Native parameter structures and persistent topology references are specific to its kernel. The source checkout includes a reviewed component-library patch that the preparation script verifies.

Desktop packaging and the browser build must include the complete runtime, fonts, notices and matching source. Release verification includes actual model editing and geometry exchange, isolated script execution, worker cancellation, project recovery and supported-platform packaging. The [edition guide](../../apps/rune/README.md) identifies the implementation and verification scope for each workflow.
