# Implementation roadmap

Reviewed against the repository on **2026-12-13**. The first local release targets one complete
journey from a parametric sketch to a checked part and a portable export. The
[portable macOS test run](local-release-candidate.md) covers installed recovery, paired
MCP, independent file reads and offline slicing. A [follow-up build](local-release-candidate.md#keyboard-focus-and-startup)
corrects keyboard focus in Firefox. Later builds verified
[pattern recovery and hardware rendering](local-release-candidate.md#packaged-refinement-and-hardware)
and [Retry from Projects](local-release-candidate.md#retry-from-projects) after an interrupted upgrade.
The [local MCP matrix](product/local-mcp-capability-matrix.md) links all 192 advertised tools
to successful SDK calls. **Public release remains on hold.**

This page sets priorities and release criteria for the TypeScript/OCCT edition.
The [Rune edition](../apps/rune/README.md) has its own [Rust architecture](adr/0161-rune-rust-edition.md)
and [MCP modes](../apps/rune/automation/README.md), including terminal review without a browser.

The [CAD and MCP plan](product/local-cad-and-mcp-development-plan.md)
defines the reference models and automation criteria. The [feature matrix](product/feature-matrix.md)
describes individual capabilities. Accepted ADRs govern architecture. Earlier phase estimates and
dated delivery notes describe the work at the time they were written.

## What to do next

| Order | Work | Evidence needed to close it |
| --- | --- | --- |
| 1 | Protect saved work through installation and upgrades | Repeat [installed recovery](#installed-recovery) through native installers and each supported migration path. Preserve the last confirmed revision and a usable backup on every failure path. |
| 2 | Extend CAD and MCP coverage | Repeat the [reference models](product/local-cad-and-mcp-development-plan.md#acceptance-models) on remaining devices. Recheck changed MCP schemas against the [versioned matrix](product/local-mcp-capability-matrix.md) and exercise large patterns under memory pressure. |
| 3 | Verify print and exchange results | Retain the independent reads. Check prepared output, slicing, handoff and calibration for each claimed configuration under [print acceptance](#print-acceptance). |
| 4 | Set release budgets and check accessibility | Run [production measurements](#production-measurements) on named devices and complete keyboard, compact-layout and assistive-technology checks on the same core flows. |
| 5 | Make the release decision | Gather the [release evidence](#release-decision) for the exact build. Publish supported configurations and limitations before distribution. |

Steps 2–4 can proceed in parallel. A linked test identifies executable coverage. A release result
requires a run against the candidate and a record of what passed, failed or was unavailable.

## Delivery by phase

| Original phase | Implemented scope and evidence | Remaining boundary |
| --- | --- | --- |
| 0 · Feasibility | The [six investigations](implementation-blueprint.md) cover the kernel, solver, stable references, 3MF, recovery and sandbox. | Preserve the fixtures. The reduced [extension decision](spikes/spk-006-extension-sandbox.md) does not authorize public third-party execution. |
| 1 · Local foundation | Revisioned commands, worker rebuilds, a project library, [native backup and fresh Open](../tests/e2e/project-file.spec.ts), [durable Undo/Redo](adr/0125-durable-saved-change-navigation.md) and [interrupted migration](local-release-candidate.md#interrupted-writes-and-schema-upgrade). | Preserve recovery through native updates. Keep imported history and quota limits explicit. |
| 2 · Sketch to solid | Constrained profiles, variables, [splines](adr/0158-interpolating-splines-and-model-spline-references.md), multi-profile [Extrude](../tests/e2e/extrusion.spec.ts) and [Revolve](../tests/e2e/revolve.spec.ts) with selectable axes and end conditions. | Exercise upstream edits, ambiguous references, failed solves and reopen on the bracket and bushing. Track additional curve and constraint work in the [sketch plan](product/sketch-first-modeling-plan.md). |
| 3 · Part modeling | Named body outputs, [selected edges](../tests/e2e/selected-edge-treatment.spec.ts), [measurement](../tests/e2e/model-measurements.spec.ts), [patterns](../tests/e2e/body-pattern-ui.spec.ts) with a [256 MiB display budget](architecture/geometry-and-parametrics.md#pattern-display-budget), [Path Pattern](../tests/e2e/path-pattern-ui.spec.ts), Mirror, Shell, Sweep, Loft and [exact source import](../tests/e2e/exact-source-import-ui.spec.ts). | Check sibling isolation, explicit repair, model corpus invariants and large-pattern memory. See [expanded CAD delivery](product/expanded-cad-delivery-plan.md) for per-tool limits. |
| 4 · Print preparation | [Readiness and fit](../tests/e2e/print-readiness-and-fit.spec.ts), printer envelope, [prepared copies](../tests/e2e/print-preparation.spec.ts), mesh quality, [download and desktop handoff](../tests/e2e/document-export.spec.ts). | Qualify independent consumers, report unknown coverage and retain original CAD geometry. Physical claims need calibration prints. |
| 5 · Alpha hardening | [PR checks](../.github/workflows/ci.yml), [portable candidate](local-release-candidate.md) and [desktop packaging and acceptance](desktop-release.md). | Finish device and user testing and record a decision for each advertised configuration. |

### Remaining design work

Keep the following questions visible when planning the next modeling and print slices. They
are distinct from retesting existing features on a release candidate.

- **Sketch and features.** Exercise interior intersections, ambiguous profiles and conflicting
  constraints. Track guided repair, wider reference support, variable completion and dedicated
  Pocket interaction against existing Remove behavior. Preserve legacy files when extending
  selectors or expressions.
- **Large models.** Measure temporary arrays, native geometry and rendering memory beyond the
  [pattern display budget](architecture/geometry-and-parametrics.md#pattern-display-budget).
  Test cancellation and cleanup under device memory pressure. Verify that property-based and golden models
  expose missing and ambiguous references instead of selecting a different sibling.
- **Print workflow.** Evaluate adaptive tessellation, validation profiles, progress, cancellation
  and durable reports on representative parts. Keep printer envelope, overhang, unsupported area
  and unknown coverage visible. Verify fallback when an installed slicer cannot be launched.
- **Local projects.** Preserve [backup after journal replay](../tests/e2e/project-backup.spec.ts)
  without requiring another edit.
  Cover draft recovery, ownership loss, external backup reminders and explicit copy or restore
  without overwriting an existing project.

## Installed recovery

Use a fresh profile and a populated profile. Record the application versions, browser or host,
project identity, committed revision and expected geometry at each transition.

1. Install build A. Create a variable-driven part, save a native backup, close and reopen offline.
   Confirm that the shell, worker, solver, kernel, fonts, notices and source information are usable.
2. Open an unsaved edit and make build B available. Keep A usable until the user secures the work
   and explicitly reloads. Exercise failed installation and rollback without downgrading storage.
3. Reopen in B. Verify the journal, geometry and saved navigation. Interrupt the document worker,
   recover, then exercise a second writer, quota failure and unavailable OPFS. Reject stale writes.
4. Restore the backup as a fresh project. Edit the copy and confirm the original is unchanged.
   Include an older format fixture and reject corrupt history without publishing a partial project.

The [production browser test](../apps/web/offline-editor.spec.ts) covers a variable-driven box,
offline reopen, failed integrity checks, a waiting update, copy isolation and same-schema rollback
in Chromium, Firefox and WebKit. The [installed rehearsal](local-release-candidate.md#installed-recovery)
also passed with two portable packages. The [schema 3 to 4 rehearsal](local-release-candidate.md#interrupted-writes-and-schema-upgrade)
preserved the journal after an aborted upgrade and accepted an intact older backup.
Test both a direct project URL and the editor root. After a load failure, use **Retry**
in the same tab and verify the saved revision before editing. The
[library regression](../tests/e2e/project-file.spec.ts) covers rollback and retry on an older database.
The [packaged regression](../tests/distribution/write-recovery.spec.ts) covers interrupted
writes, retry, Undo and rejection of the former writer after lease expiry. Investigate
the [Firefox last-tab stall and intermittent project creation timeout](local-release-candidate.md#keyboard-focus-and-startup).
The [local desktop packages](local-release-candidate.md#local-desktop-packages) passed
archive checks. The extracted Mac app preserved a project through window closure and
restart with the update check offline. Packaged macOS fullscreen is outside this assessment.
Repeat the [update flow](deployment.md#offline-and-update-flow) through
the native macOS and Windows installers. Keep browser caches separate from
[semantic storage](architecture/local-first-storage.md#service-worker-and-updates).

## Print acceptance

The [packaged candidate](local-release-candidate.md#cad-automation-and-exchange) repeated the
[December reference run](local-cad-qualification.md) and added an imported cube selected from
two solids with identical bounds. FreeCAD validated five STEP exports. Two slicer families
read STL and 3MF for the plate, bracket and enclosure. [Bambu Studio](local-release-candidate.md#offline-slicing)
sliced all six and produced outer-wall extrusion on every layer. Snapmaker Orca failed during
profile loading. Other configurations and physical checks remain open.

Export a bracket and a shelled enclosure as 3MF, STEP and STL. Record units, bounds, tolerances,
solid or mesh validity and selected-body membership. Check STEP in an independent CAD reader.
Open the print files in the release slicer matrix, including PrusaSlicer and Cura or OrcaSlicer.
Compare a prepared 3MF with its source and verify the original revision after handoff or fallback.

The [3MF investigation](spikes/spk-004-3mf.md) covers a small fixture. Keep slicing, toolpath
inspection and physical results distinct. Follow the [print preparation plan](product/print-preparation-and-ux-plan.md#acceptance-boundaries)
for unsupported regions, support removal and calibration. Follow the [desktop handoff contract](3d-printing.md#desktop-slicer-handoff)
for native launch and browser download. The old signed cross-platform bridge proposal concerned
the [legacy compatibility client](3d-printing.md#legacy-source-bridge). [ADR-0111](adr/0111-native-project-assistant-and-handoffs.md)
supersedes that path for the product slicer workflow.

## Production measurements

The [controlled worker run](local-release-candidate.md#worker-and-allocator) passed both
500 ms p95 limits and the 64 KiB retained allocator limit after the topology and fillet fix.
These limits apply to the kernel fixture. The [navigation timings](local-release-candidate.md#navigation-timings)
cover a fresh browser context, one box and saved-project reload with software rendering.
The [Metal run](local-release-candidate.md#packaged-refinement-and-hardware) separates the first
Scale preview, factor changes and Apply on an M5. End-to-end interaction budgets remain open.

Record the build, operating system, CPU, GPU, browser, model size, cold or warm state and sample
count. Establish explicit budgets on representative hardware before using them to accept a build.

- Measure cold launch to first editable model, saved-project reopen and storage growth.
- Separate input-to-preview, exact rebuild, Apply and presentation. Include source preparation
  when measuring Scale. Measure repeated edits, dense picking, thumbnail generation and threads.
- Record peak and retained memory during pattern growth, cancellation, recovery and disposal.
  Repeat the [cached pattern refinement](local-release-candidate.md#refining-a-cached-pattern)
  on target devices. Check exact volume, topology and selected outputs alongside timings.
- Repeat on Windows with a wheel mouse and hardware graphics. Include trackpad navigation and
  high-DPI rendering. Keep software rendering results separate from device measurements.

See [viewport measurements](product/viewport-mesh-performance.md) and
[geometry ownership](architecture/geometry-and-parametrics.md) for existing evidence and limits.

## Release decision

Keep one record per candidate with the commit, package digest, fixture versions, commands,
environments, results, unresolved issues and links to artifacts. Apply the
[release blockers](testing-strategy.md#release-gates) to every advertised configuration.

- Pass the reference journeys and pinned-engine corpus. Reject silent topology remapping,
  data loss, uncontrolled crashes, invalid exports and unexplained performance regressions.
- Exercise bounded malformed imports, migration backups, offline reopen and recovery. Confirm
  that diagnostics can be shared without exposing private project data. Use the
  [CAD summary](local-release-candidate.md#sharing-an-extrude-preview-error) for Extrude preview errors
  and keep raw details local.
- Run the core flows in Chromium, Firefox and Safari. Record WebKit automation separately from
  Safari device evidence. Check keyboard navigation, focus, zoom, accessible names and save state.
  Observe users completing reference tasks and resolve critical misunderstandings about saving,
  commands or geometry before release.
- Verify pairing, revocation, draft isolation, approval policy, stale revisions, cancellation and
  actor provenance through a real MCP client. Document the supported operations and limits.
- Verify [licensing](licensing.md), notices, matching source archives and reproducible WASM.
  Repeat the [solver rebuild](local-release-candidate.md#rebuilding-the-shipped-solver) from the shipped archive.
  Publish operating instructions, known limitations and the actual signing status of each package.

## Beyond the first local release

Some former long-term tracks already have a bounded implementation. Preserve their current
contracts when extending them.

| Track | Current boundary and next decision |
| --- | --- |
| Assemblies and drawings | [Mates](../tests/e2e/assembly-general-mates.spec.ts), assembly export and [derived sheets](../tests/e2e/drawing.spec.ts) exist. Keep additional constraints and drafting features separately scoped. |
| Automation and AI | [Local MCP](mcp-quickstart.md) and [paired remote access](remote-mcp.md) use browser authority. Headless modeling with OCCT requires a separate decision. |
| Authoring and usability | Extend expressions, snapshot comparison, tablet interaction and translated catalogs with compatibility and accessibility tests. |
| Branching and collaboration | Define command conflicts, merge semantics, privacy and optional synchronization before adding multi-user editing. |
| Extensions | Require a reviewed modeling ABI, portable memory limits, package integrity, permission revocation, rollback and restricted recovery before an SDK or catalog. |
| Integrated slicing | Evaluate licensing, performance and safety separately from exporting a model to an external slicer. |

When a milestone changes, update the corresponding row and link the owning contract and evidence.
Keep dated measurements in their original reports so they cannot be mistaken for a new release run.
