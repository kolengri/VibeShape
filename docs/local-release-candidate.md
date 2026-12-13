# Portable CAD and MCP candidate, 2026-12-12

**Decision — hold public release.** The [portable Bun package](local-distribution.md) passed
installation, offline recovery and independent file checks on one Mac. The
[release checklist](roadmap.md#release-decision) still requires other devices, interactive
performance budgets and observed user workflows. This record covers the TypeScript/OCCT
editor and local stdio MCP. Desktop installers and Rune have separate delivery paths.

The [December 13 follow-up](#keyboard-focus-and-startup) identifies a second build with a
sketch focus fix. The [pattern follow-up](#source-follow-up-after-the-packaged-runs)
covers a later package and the subsequent refinement change. The latest
[Projects retry check](#retry-from-projects) covers recovery after an interrupted upgrade.
Unless stated otherwise, the measurements below apply to `51a1103f`.

## Build identity

The host ran macOS 27.2.1 on an Apple M5 with 10 logical CPUs and 32 GiB of RAM, Bun 1.4.3
and Playwright 1.62.1. The unsigned candidate contains 81 verified files. Retain the package
with its manifest. Another build of the same commit may have a different digest.

| Item | Identifier or SHA-256 |
| --- | --- |
| Source commit | `51a1103f6e4e3a7523a64b7b9570d5b7c189a960` |
| Candidate release ID | `v1-51a1103f6e4e-4a41337090ce86013700d3bf` |
| Candidate manifest | `704a5ac33aac4c54fff63a416f475d304bfd9f6f976bf2aabffad87365abffec` |
| Previous release ID | `v1-2e5696558c7e-030395f862ec0557ba041c53` |
| Previous manifest | `bafd7e2449e23eeb17f56305d4652867f62b20715583e32bf3675af9c55e5229` |
| Schema 3 release ID | `v1-6b0ef5741b24-b23c89cfe3aee852a6d68bd3` |
| Schema 3 manifest | `6df86df25df6fb42802259da2fd62017cd8c22e5bc8d8ec63d4f035dabc6f315` |
| Candidate offline worker | `aada3f5b720b3cf04a39c6d4c2025f81cf55d856c8ecef8d08ec446e8abb4d95` |
| OCCT WASM | `eb24a2724fffc11dfb492291947042cd948f139727243490151c06a3267430b6` |
| OCCT corresponding source archive | `f7d35809206a62cc175a08bb782239b6e67afe8e4293a549c7def8aa105fecc1` |
| SolveSpace WASM | `4f11c532844b963910bf9bf5aebabe67aed7926d1307195cc2d4fcc9f06dee82` |
| SolveSpace corresponding source archive | `a7064eb4a1e2defff4a2b310d3d727f0ccf42c4a625f51aad638ce05c13a5c65` |

Build from the pinned inputs on a local machine. Use a fresh destination and keep the kernel
used for the checks through packaging.

```sh
bun run occt:build:source
bun run occt:bundle:compliance
bun run occt:verify:compliance
bun run solvespace:verify:runtime
bun run prepare:local
export VIBESHAPE_DISTRIBUTION_ROOT="$PWD/artifacts/roadmap/portable-$(git rev-parse --short HEAD)"
bun run package:local "$VIBESHAPE_DISTRIBUTION_ROOT"
"$VIBESHAPE_DISTRIBUTION_ROOT/vibeshape" verify
bun run test:distribution --workers=2
```

The [source reproduction contract](spikes/spk-001-occt-worker.md#source-reproduction-contract)
passed with OCCT `bb368e271e24f63078129283148ce83db6b9670a`. The patched binary grew
from 10,856,959 to 10,856,961 bytes relative to the [engineering run](local-cad-qualification.md).
The JavaScript, 68 WASM imports and 17 exports matched. The binaries differ, so the geometry,
allocator and exchange checks below used the new binary. The OCCT compliance verifier checked
40 files. The package also contains application source, notices and replacement instructions.
The solver check used the verified shipped runtime. Staging its module and WASM in
`.artifacts/solvespace-build/output/` for `bun run solvespace:evidence` passed the solver
fixtures including 24 browser results. This run did not recompile SolveSpace.

### Rebuilding the shipped solver

On December 13 the [later package](#packaged-refinement-and-hardware) carried the same
SolveSpace archive hash as the table above. Extract
`apps/web/dist/sources/solvespace-corresponding-source.tar.gz` into an empty directory.
All 20 entries passed `shasum -a 256 -c SHA256SUMS`. Follow the archive README with its
pinned Linux arm64 Emscripten 6.0.6 image, read-only source mount and an empty output
directory. The container ran with networking disabled. Both outputs matched the SHA-256
values in `evidence/build-report.json`. The JavaScript module was 14,889 bytes and the
253,725-byte WASM matched the distributed asset byte for byte. This check covers the
solver independently of the OCCT comparison above.

## Portable verification on d2da5199

The December 13 package from `d2da5199527d384f37717e9b549a7d4f8372927a` has release ID
`v1-d2da5199527d-29f736a556c120c4095b620d` and manifest SHA-256
`3eb488eeee80612a0cd0aaff5f7785ceccf1afcb2b08c98bc0f3cdb07b5d10d2`.
The launcher verified all 81 files. Seven distribution checks passed and two duplicate
filesystem checks were skipped. All three engines passed the packaged
[Extrude diagnostic](#sharing-an-extrude-preview-error) and repeated the
[installed recovery](#installed-recovery) from `2e569655`.

All 57 Chromium MCP cases passed without retries. Successful SDK calls in 55 cases
covered all 192 advertised IDs. The catalog matched the
[previous matrix](product/local-mcp-capability-matrix.md) byte for byte.

For the [schema 3 upgrade](#interrupted-writes-and-schema-upgrade), start with a direct
project URL. After the abort, choose **Retry** and open the saved project at revision 4.
Chromium, Firefox and WebKit preserved the original journal, rejected the corrupted
archive and opened the intact backup under a new ID. Firefox also passed after reloading
the tab and after restarting the browser with the same profile. Closing its last tab
and opening another timed out after 300 seconds following rollback. Chromium and WebKit
passed that path. The [Firefox stall](#keyboard-focus-and-startup) remains unresolved.

## Retry from Projects

Starting at the editor root exposed a different failure. On `d2da5199` Chromium kept
showing the library error after **Retry**. A [version-one database fixture](../tests/e2e/project-file.spec.ts)
reproduced the failure in all three engines. A direct project URL exercised a different
startup path. The library reused the failed database connection on subsequent reads.

The December 13 build from `742e36d6fe1206ed79741168e85da97ba03c4bfb` resets a failed
connection only when the user chooses **Retry** in the library. It leaves active editing
sessions alone. The launcher verified all 81 files in `v1-742e36d6fe12-78f79e1b6ddc921e325d67d2`.
The manifest SHA-256 is `e8fd9a34fbafc56fe5d024a3d496f4c24423543e50c7720ab009caa4d77b3c3d`.

Repeat the [schema 3 upgrade](#interrupted-writes-and-schema-upgrade) twice, once from the
editor root and once from a direct project URL. Choose **Retry** without reloading and open
the original project. On both paths Chromium, Firefox and WebKit preserved revision 4 and
its events, rejected the damaged backup without changing stored records and opened the
intact backup as a separate project. All three also passed the [installed lifecycle](#installed-recovery)
from `2e569655`. Seven distribution checks passed and two duplicate checks were skipped.

All 24 development browser cases in `project-file` and `projects-landing` passed. The packaged
[MCP project check](../tests/e2e/local-mcp-projects.spec.ts) passed in Chromium, including
denied and granted access to the project list. The full 192-tool run belongs to `d2da5199`.
Safari WebDriver declined to open a session because remote automation was disabled.

## Installed recovery

The [distribution suite](../tests/distribution/local-distribution.spec.ts) passed on Chromium,
Firefox and WebKit. The filesystem concurrency test ran once and skipped its two redundant
browser projections. A separate local Playwright rehearsal used the actual two versioned
installations on one loopback origin per profile. To repeat it, use the
[installation commands](local-distribution.md#install-update-and-rollback) with each package.

1. Install the previous version. Save a 33 mm wide box with depth driven by a 24 mm variable.
   Download a native backup. Start editing the width to 77 mm, install the candidate and check
   the open form still contains 77 mm. Cancel before restarting the editor.
2. Wait for **Editor available offline**, reopen the same project and check the rendered
   feature, 33 mm width and variable reference. Stop the server, reload and repeat. Terminate
   the prewarmed geometry worker and reload offline. Check the same values again.
3. Open the backup as a new project. Change the copy to 44 mm, reload and verify that the
   original still reads 33 mm. Select the previous version, restart it, unregister the offline
   worker as described in [rollback](deployment.md#offline-and-update-flow), close the tab
   and verify the original again with no controlling service worker.

All three engines passed. This exercises recovery **after reload** and a same-schema rollback.
The [two-build test](../apps/web/offline-editor.spec.ts) separately exercises a rejected asset,
a waiting update and offline reopen. Run it with
`bun run --bun playwright test --config scripts/offline.config.ts --workers=1`.

### Interrupted writes and schema upgrade

On December 13 the [packaged recovery test](../tests/distribution/write-recovery.spec.ts)
passed in Chromium, Firefox and WebKit. It aborts a visibility change after IndexedDB accepts
both the journal and snapshot requests. After reload the backup contained the original
snapshot and events. Retrying advanced exactly one revision. Undo after another reload restored
both parts. A second tab initially had read-only access. After simulated lease expiry it
committed a change, the old tab rejected an edit and the new owner's snapshot and events
survived reload. This exercises transaction abort and lease expiry, without simulating power loss.

A separate two-package rehearsal passed in the same three engines. Use disposable profiles
and keep the same loopback origin across both installations.

1. Install the schema 3 package from `6b0ef5741b246302fc79060188cafdde4ebc9c09` with
   Bun 1.3.14. Save a box driven by `#width` at 24 mm and download its native backup.
2. Switch to the candidate. Abort the IndexedDB upgrade transaction when it creates
   `assetBlobs`. The editor reported a load failure. The database stayed at native version
   30 without the new store. All four events, four snapshots and head revision 4 survived.
3. Reopen without the abort. Native version 40 included the new store. The journal and
   revision were unchanged, the box rendered and its width still referenced `#width`.
4. Change one byte of `journal/versioned-suffix.jsonl` in a copy of the old backup and
   repackage it. Import failed without changing project, event, snapshot or recovery records.
   The intact backup opened under a new ID with matching features. The original snapshot
   was unchanged.

The abort preceded the schema commit. Downgrading a migrated database remains unsupported.

## Worker and allocator

The controlled [worker benchmark](../tests/performance/occt-performance.spec.ts) ran on
Chromium 151.0.7922.34. Ten page runs produced 20 samples across initial and restarted workers.
Both p95 timings stayed below the 500 ms limits. No main-thread long task was observed.

| Measurement | Result | Limit |
| --- | ---: | ---: |
| Worker initialization p95 | 94.3 ms | 500 ms |
| Boolean-cut scenario p95 | 135.6 ms | 500 ms |
| Peak WASM capacity | 16 MiB | 64 MiB |
| Peak live allocator bytes | 598,744 | 4,194,304 |

Before the ownership fix, retained live allocations grew by 126,752–142,808 bytes after warmup.
The topology sampler and fillet edge selection now release temporary native objects on success
and failure. The seven lifecycle cases and four purge controls retained 440–456 bytes against
a 65,536-byte limit. All 55 blocks of 1,000 operations had zero net lifecycle growth. These
are measurements of the instrumented worker, separate from browser memory or a large pattern.

```sh
bun run occt:evidence:memory
bun run occt:evidence:performance
bun run topology:evidence
VIBESHAPE_CONTROLLED_OCCT=1 bun run topology:evidence
bun run occt:evidence:step
```

Both [topology runs](spikes/spk-003-toporef.md) preserved expected missing and ambiguous
references with no false confident matches. The worker suite passed 922 tests. The selected
edge browser suite exposed a WebKit focus loss when enabling variable radius. After the fix,
all 18 cases passed with the original focus assertion.

## Scale in the packaged editor

Ten sequential Chromium runs each started with a fresh context and a newly created default
box. Select the part, open [Scale](../tests/e2e/draft-scale-ui.spec.ts), wait for the initial
preview, enter 1.5 and apply about the bounding-box center. Each exported native backup retained
that factor and center. Browser event timestamps and a DOM observer measured these intervals.

| Interval | Median | Range |
| --- | ---: | ---: |
| Scale click to first enabled Apply, including source preparation | 299.7 ms | 293.4–312.2 ms |
| Factor input to Apply enabled again | 122.6 ms | 121.3–125.2 ms |
| Apply click to closed form with Saved status | 62.2 ms | 61.7–62.8 ms |

These intervals end at UI state changes. They do not measure display scanout, isolate
kernel time, establish a speedup over an earlier version or characterize complex models.

## Pattern limit

One separate packaged Chromium run started with a box and a cylinder and patterned the box.
Before each preview, a count of 257 disabled Apply. Canceling 16, 64 and 256 instances at
30 mm spacing preserved the original features and parts. Applying 256 instances produced
257 parts. Reload preserved the part records and Undo restored both
original parts and features.

Sampling the renderer process with `ps` approximately every 200 ms showed 710 MiB resident
at the first opening and a high sample of 1,380 MiB during Undo. This includes editor and
worker memory and can miss transient peaks. It cannot establish how much was retained after
cleanup. A separate four-cycle check repeated Apply, reload and Undo for 256 boxes. After
requesting page garbage collection and waiting three seconds each time, the renderer samples
were 931, 1,017, 977 and 1,020 MiB, compared with 638 MiB before the first cycle. These
process samples include history and caches.

### Source follow-up after the packaged runs

The [display budget](architecture/geometry-and-parametrics.md#pattern-display-budget)
postdates the `51a1103f` and `5734dcc5` builds. At 0.05 mm chord tolerance and 0.1 rad angular
tolerance, a two-instance linear pattern in the Bun kernel fixture gave the following
per-body sizes. The last column projects four copies of the buffers across 256 instances.
It is an estimate, not a process memory measurement.

| Sphere radius | Vertices | Triangles | Bytes per body | Estimated MiB at 256 |
| --- | ---: | ---: | ---: | ---: |
| 20 mm | 4,066 | 8,002 | 225,616 | 220.33 |
| 100 mm | 10,049 | 19,952 | 560,408 | 547.27 |

A 256 MiB ceiling accommodates the first estimate and rejects the second. The
[kernel regression](../packages/geometry-worker/src/pattern-path-engine-kernel.test.ts)
checks that rejection preserves an earlier two-instance pattern.

The next portable package, `v1-4bb1a6799f37-2878d40143333fcca07e06ad`, passed the
81-file verification and seven distribution checks. Two browsers skipped the redundant
packager check. Chromium repeated the box workflow above and a separate run with one
20 mm radius sphere at 50 mm spacing. Cancel, Apply, reload and Undo passed in both.
The highest renderer samples were 1,363 MiB for boxes and 1,444 MiB for spheres.
The latter run spent about 19 seconds in the reload and backup phase.

### Refining a cached pattern

To reproduce, save a linear pattern of 128 spheres at 250 mm spacing in `5734dcc5`.
Use a radius of 100 mm to exceed the new limit. Open the backup as a new project,
edit the pattern, reduce the count to two, update, reload and save again. Verify two
available parts and 128 captured records under [ADR-0063](adr/0063-pattern-fan-out-and-captured-count-growth.md).
The first Firefox trial missed the 60-second opening deadline. With a longer observation
window on the packaged editor above, file import through the Saved state took 109.34 s.

During progressive opening the worker was remeshing every copy to refine the initial
0.5 mm / 0.5 rad display. The source change after `4bb1a679` reuses verified face mappings
and computes one fresh seed mesh. The same Firefox repair flow passed against the
controlled production build served by Vite, reaching Saved in 4.33 s. These are individual
observations with different servers. They do not establish a cross-device latency budget.

A separate Bun kernel fixture evaluated the same 128-copy linear pattern first at the
opening tolerances and then at 0.05 mm / 0.1 rad with a cached B-rep. Each row gives the
median of three refinement calls on this Mac, excluding initial construction.

| Radius | Native face reads before → after | Time before → after | Result |
| --- | ---: | ---: | --- |
| 20 mm | 128 → 1 | 3,047 → 127 ms | 3,072,768 indices |
| 100 mm | 120 → 1 | 7,393 → 173 ms | Display budget exceeded |

The [regression](../packages/geometry-worker/src/pattern-path-engine-kernel.test.ts)
checks face identity, placement, volume, finer tessellation and rotated path copies.
Incomplete or invalidated mappings still require native meshing.

### Packaged refinement and hardware

The 2026-12-13 portable build from `2ba1b58ee51bc4a56e6b8c8bd8102054a2f954b9`
has release ID `v1-2ba1b58ee51b-a3c9f579b06eebcd6230be52` and manifest SHA-256
`c2cd46fe602b38addebb8c5179cd4bf97d10ae63d34e1dd14655ee780644769f`.
All 81 files verified. Seven distribution cases passed. Firefox and WebKit skipped
the duplicate packager check. The Firefox migration check passed once after closing
the final tab. The [intermittent failures](#keyboard-focus-and-startup) remain unexplained.

The oversized 128-sphere repair above passed in Chromium, Firefox and WebKit. Opening
through Saved took 4.35 s in Firefox, compared with 109.34 s on the previous package,
one observation each. After editing and reloading, both available parts and the 128
captured identities survived. The 256-instance box and sphere checks passed in Chromium.
The largest renderer RSS samples were 1,349 MiB and 1,608 MiB respectively. They include
rendering and history beyond the per-pattern display payload.

On the same M5, Chromium 151.0.7922.34 reported ANGLE Metal with
`--enable-gpu --use-angle=metal`. Keep the package server running. Repeat the
[Scale workflow](#scale-in-the-packaged-editor) and the [reopen check](#navigation-timings)
in ten fresh browser contexts each. All 20 passed, including the saved factor and center.

| UI interval | Median | Range |
| --- | ---: | ---: |
| Scale click to first enabled Apply | 206.2 ms | 200.5–217.3 ms |
| Factor input to enabled Apply | 76.1 ms | 75.1–77.4 ms |
| Apply click to Saved with form closed | 55.8 ms | 53.6–60.0 ms |
| Reopen to Saved with box rendered and Scale enabled | 937.5 ms | 920.5–957.0 ms |

A separate 256-sphere Undo from click initiation to Saved took 10.553 s with SwiftShader
and 0.298 s with Metal on the same build. These single observations demonstrate sensitivity
to the renderer. Browser events measure UI state, excluding display scanout.

The [local MCP matrix](product/local-mcp-capability-matrix.md) records successful calls
to every advertised ID on this package. The 102 checks below refer to the earlier build.

## CAD, automation and exchange

All 102 extended checks passed, 34 in each of Chromium, Firefox and WebKit. These counts
exclude the distribution, upgrade and two-build runs above.

| Checks per engine | Coverage |
| ---: | --- |
| 21 | Reference solids, sibling ownership, exact import, portable project files, selected edges, real stdio discovery, approval, cancellation, binary transfer and historical assets |
| 5 | [Manual approval and project-scoped auto-apply](../tests/e2e/local-mcp-auto-apply.spec.ts), bridge recovery without replay, additional CAD edits, stale topology cursors and [reviewed history](../tests/e2e/local-mcp-history.spec.ts) |
| 6 | [Hole variants](../tests/e2e/local-mcp-hole.spec.ts), [linear and circular patterns](../tests/e2e/body-pattern-ui.spec.ts), [Draft and Scale](../tests/e2e/draft-scale-ui.spec.ts) |
| 2 | Rejected visibility write and immediate export from a damaged snapshot |

These are real-client journeys for the named operations. Discovery of a tool does not prove
coverage of every input, command or transport.

The extended package checks were local Playwright runs. The stock distribution command above
covers the relocated launcher. For the larger matrix, reuse the [reference journeys](local-cad-qualification.md#runtime-and-reproduction)
and [acceptance fixtures](product/local-cad-and-mcp-development-plan.md#acceptance-models)
from the candidate commit. Use a clean browser context per case and the package root as the
working directory. Serve standalone UI tests with `./vibeshape editor --port 4769`. For paired
cases pass `{ command: absoluteLauncherPath, args: ["mcp"], cwd: packageRoot }` to
[createMcpTestClient](../apps/mcp-server/test/client.ts) and retain the test's port and recovery
directory. The migration seed page used `/offline.js` in place of the development spike URL.
The STEP import case also retained the exported bytes and selected output signature.

The [metadata quota test](../tests/e2e/authored-parts.spec.ts) and a damaged-head rehearsal
passed in all three engines. With the window's OPFS directory API disabled, create a box and a
cylinder and save a backup. In a disposable profile only, change the checksum of the revision 4
record in `snapshotsV1`, reload and export immediately. The exported snapshot matched the
original exactly. Opening it created a distinct project with the same features. The quota
case injects a failed transaction, without filling the disk.

FreeCAD 1.1.3 read each Chromium STEP file as one valid solid. Maximum bounds error across
the five files was below 0.000001 mm and relative volume error below 1e-12. For the
[STEP import](../tests/e2e/exact-source-import-ui.spec.ts), a cube and a cylinder share
the same bounds. The selected cube alone moved 30 mm along Z. The exported solid spanned
Z = 30–50 mm and its volume distinguished it from the cylinder.

| STEP file | Volume in mm³ | SHA-256 |
| --- | ---: | --- |
| Plate | 14033.564633 | `9af4ac5f8f37f3a47afb8b99803c7700711884ddee6b6cb51e8d7ffd9d149e1a` |
| Patterned bracket, second instance | 8615.536299 | `fc7ad433076f0e4e856a1d038651e0f0fef35beb39a8bce38a25e0fe6e0aadad` |
| Bushing | 4379.380159 | `34e529de4086f0054d922b791aabee1730cf07322de39c437268589e3cc26764` |
| Enclosure | 1648 | `9d8be999d73996bbd340097baf1cf09bff2a1b3d901486b32fb034f2c60553e8` |
| Selected imported cube | 8000 | `bdd10fdb37c35cc2c9afcb8937caa2c4c33d0407c799ac6f88d8c55b16ff2d23` |

PrusaSlicer 2.9.6 and Snapmaker Orca 2.4.1 repeated the [six mesh imports](local-cad-qualification.md#slicer-import)
with the same dimensions, facet counts and volumes. Both reported manifold geometry.
Orca also logged `calc_exclude_triangles` errors during import. The stable PrusaSlicer
result does not qualify 3.0.0-alpha15, which reported 1607 instead of 1608 mm³ on the
small SPK-004 fixture. Snapmaker Orca exited with signal 11 while loading settings for both
bracket files. Its import result does not establish successful slicing.

### Offline slicing

On December 13 Bambu Studio 02.09.01.70 sliced the same six files in an isolated data
directory. Resolve the bundled BBL preset inheritance and template includes before passing
the machine and process to `--load-settings` and the filament to `--load-filaments`.
Use `Bambu Lab X1 Carbon 0.4 nozzle`, `0.20mm Standard @BBL X1C` and
`Bambu PLA Basic @BBL X1C` with `--arrange 1 --slice 0`. Check the effective settings
with `--export-settings`. Passing only the leaf files produced zero filament density.

| Model | Layers in both files | Final Z (mm) | Estimated filament (mm), STL / 3MF |
| --- | ---: | ---: | ---: |
| Plate | 20 | 4 | 3267.87 / 3267.77 |
| Bracket | 20 | 4 | 2121.54 / 2121.54 |
| Enclosure | 70 | 14 | 754.30 / 754.33 |

Each slice produced one plate. Every layer advanced 0.2 mm and contained an outer-wall
XY move with positive relative extrusion. Paths differed between formats. These checks
establish file compatibility for this preset combination only. No job was sent to a printer.
Support removal, calibration and physical dimensions remain unverified.

## Keyboard focus and startup

On December 13 Firefox failed two of 54 additional layout and keyboard cases on `51a1103f`.
After using the pointer and then Home and ArrowRight, focus moved to Extrude and Revolve,
but neither button matched `:focus-visible`. The [sketch toolbar](../tests/e2e/sketch-toolbar.spec.ts)
now checks the focused command and its actual inset outline. The rail also shows the outline
when a pointer click leaves a button focused. Both dark and light Firefox captures showed the ring.

| Follow-up build | Identifier or SHA-256 |
| --- | --- |
| Source commit | `5734dcc54feb17c2100955af18426f31c274d07f` |
| Release ID | `v1-5734dcc54feb-4b7ee4713b77108d0296a244` |
| Manifest | `036f31d6c75562a5bf4adf531ec58ec3369be8aac3979c66f242778ddc7ddd25` |
| Offline worker | `355b65f9b4a938af889758ab29f8d05ac6dd100757b8c6f4393d983b71ac6fb4` |

The launcher verified all 81 files. The only runtime source change was the focus selector
in `apps/web/src/styles.css`. Browser JavaScript chunks matched the first build after
normalizing asset filenames. The offline worker inventory changed. The 102 extended checks
and independent export measurements remain results for the first package.

The distribution suite passed seven cases and skipped two redundant filesystem checks.
All three engines repeated the installed upgrade, offline recovery, independent restore and
same-schema rollback from `2e569655`. The two-package schema 3 to 4 rehearsal passed with
a blank tab reserved for reopening after the abort. In Firefox, closing the last tab and
then asking Playwright for a new one stalled before the next navigation. The diagnostic
run timed out in `newPage` and logged a script timeout in the older package's Dexie
`pagehide` handler. The log does not establish a cause. Restarting Firefox with the same
on-disk profile after backup and again after the aborted upgrade preserved revision 4,
rejected the damaged backup and restored the intact one. Keep last-tab recovery open.

The layout run covered [compact forms](../tests/e2e/compact-forms.spec.ts),
[Extrude](../tests/e2e/extrusion-compact.spec.ts), [Undo](../tests/e2e/document-undo.spec.ts),
[modal focus](../tests/e2e/editor-shell-interactions.spec.ts), [History](../tests/e2e/history-profile-sources.spec.ts)
and the sketch toolbar. All toolbar cases passed. Of 54 cases, 53 passed on the first run.
One Firefox run at 1024 px stayed in the project library after clicking New project.
The same case passed three isolated repeats and all 18 Firefox cases passed together
on rerun. The cause remains unconfirmed.

In a separate check, create eight boxes at 1024 × 720 and expand History as in the
[hover fixture](../tests/e2e/history-hover.spec.ts). A vertical wheel event moved the
track right and cleared the hover highlight. Scrolling back over Details returned it
to the start. Native horizontal wheel input still moved the track. All three engines
passed with Playwright input. A physical mouse on Windows remains untested.

### Navigation timings

Ten sequential Playwright runs used headless Chromium 151.0.7922.34 with SwiftShader on
the same Mac. Each run used a fresh context and an already running loopback server. Measure
with the page performance clock from navigation start. Create a project and a default box,
then select Box 1 after the viewport reports one rendered feature and the project reports
Saved. Stop when Scale is enabled. Export the backup, reload, repeat the selection and
compare the saved snapshots. All ten matched.

| From navigation start | Median | Range |
| --- | ---: | ---: |
| New blank project reports Saved | 878.7 ms | 872.7–888.5 ms |
| New project through box creation, selection and Scale availability | 2224.5 ms | 2127.4–2237.4 ms |
| Reload through selection and Scale availability | 973.9 ms | 966.8–1315.9 ms |

After the first backup, Chromium estimated 31,880–31,998 bytes in IndexedDB and
40,332,887 bytes in caches. After reload and the second backup it estimated 39,694–39,880
and 46,970,591 bytes respectively. Backup sizes were 2,597–2,605 bytes. These samples include
offline assets and browser overhead. They do not measure storage per feature. Timings include
automation and exclude process startup. Hardware rendering and device budgets remain open.

### Sharing an Extrude preview error

In the editor revision after `aa5a4428`, open the [missing-profile fixture](../tests/e2e/cad-error-presentation.spec.ts)
and expand **Technical details**. **Copy CAD summary** writes only the first diagnostic's
category and typed context, for example `VibeShape CAD/1 feature missingProfile inspect-feature`.
The original message, raw values, project labels and entity IDs stay out of that string.
The raw JSON and screenshots can still disclose project information.

Chromium, Firefox and WebKit passed the keyboard check against the development server.
The test intercepted the clipboard call, refused the first write and checked focus,
retry and the exact text of the successful write. It verified that Update stayed
disabled and Cancel remained available. A [component check](../apps/web/src/shell/cad-error-presentation.test.tsx)
also exercised an unrecognized code with nested private data. The controlled production
build passed four Chromium checks in dark and light themes at 1024 and 512 CSS pixels.
The 512 CSS-pixel viewport tested reflow at the narrower width. That run also used a
device scale factor of two for pixel density.

In two separate Chromium runs, one per theme, a temporary extension in a disposable
profile set the tab zoom to 200% and read it back. A 1024 × 1000 viewport became
512 × 500 CSS pixels. The compact panel scrolls vertically. Centering the entire
summary field scrolled the button out of view, so an initial simultaneous-visibility
check failed. Tab and Shift+Tab brought each control into view on focus. The button
stayed in view through rejection and retry, with no horizontal page overflow. These
checks do not establish operating-system clipboard permissions or screen reader behavior.

## Separate desktop observations

The [development Electron host](desktop-macos.md) used the same built editor in isolated
profiles. Project persistence through restart, backup, MCP attachment, Stop AI and handoff
to a fixture slicer passed. The two update fixtures initially expected startup network
requests from an unpackaged launch and offered a version older than the running app.
With a fixed test baseline of 0.1.0, both now check zero startup calls and exercise
manual updates to 0.1.1. The error and download tests and 53 update unit tests passed.
This covers simulated transport. Actual installer updates remain open.

The [full-screen transition test](../tests/desktop/application.spec.ts) initially failed with
the console locked. With the Mac unlocked and the `5734dcc5` renderer, the unchanged test
passed in the development host. It checks initial state, entry, exit and unsubscribe.

### Local desktop packages

The December 13 builds used a clean checkout of `5734dcc5`, version 0.1.14, Electron 44.9.1
and the verified OCCT source bundle. Use the [macOS](desktop-macos.md#build-and-run)
and [Windows](desktop-windows.md#build-and-package) packaging commands with separate fresh
destinations. Neither package was published.

| File | Signing | SHA-256 |
| --- | --- | --- |
| VibeShape-0.1.14-mac-arm64.dmg | Ad hoc, no notarization | `ce46a3ad6cceb4119ca5697b75657d5bc5ccd92c25689a9662d518993418a3c7` |
| VibeShape-0.1.14-win-x64.zip | Unsigned | `9477262593706e63aea371e5da321040edf7d33ef4c548c4c30852dad9f003c4` |

Both archive digests matched their receipts and checksum manifests. The copies of
`main.cjs`, `preload.cjs`, `mcp.cjs` and `jev.cjs` matched both runtime inventories.
The Windows ZIP passed `unzip -tq` and contained an x86-64 PE executable. This was a
cross-build on macOS. Launch, update, persistence and input on Windows remain open.

The DMG passed `hdiutil verify`. Mount it read-only and use `ditto` to copy the app to
a fresh directory. The extracted app passed `codesign --verify --deep --strict` and
`lipo -verify_arch arm64`. Its bundled icon matched the generated ICNS file.

After the installed app quit, the [packaged tests](desktop-macos.md#verification)
used the extracted app on port 43115 with a disposable profile. The initial run stalled
in a native modal dialog. On retry a process-local proxy denied the connection to
`api.github.com` while allowing loopback traffic. The CAD and backup test passed in
4.9 seconds, including window closure, reopening and a full app restart. This run
does not verify online updates or migration of an existing profile.

Packaged macOS fullscreen is excluded from this assessment. In the earlier attempt
with the display locked, `data-full-screen` stayed false after the entry request.
That result is inconclusive. The successful development-host run covers a different executable.
