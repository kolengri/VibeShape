# Portable CAD and MCP candidate, 2026-12-12

**Decision — hold public release.** The [portable Bun package](local-distribution.md) passed
installation, offline recovery and independent file checks on one Mac. The
[release checklist](roadmap.md#release-decision) still requires other devices, interactive
performance budgets and observed user workflows. This record covers the TypeScript/OCCT
editor and local stdio MCP. Desktop installers and Rune have separate delivery paths.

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
It does not demonstrate uninterrupted recovery during a write or reversal of schema changes.
The [two-build test](../apps/web/offline-editor.spec.ts) separately exercises a rejected asset,
a waiting update and offline reopen. Run it with
`bun run --bun playwright test --config scripts/offline.config.ts --workers=1`.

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
process samples include history and caches. Keep the whole-pattern memory budget open,
especially for curved source geometry.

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
small SPK-004 fixture. No printer profile, toolpath or physical part was qualified.

## Separate desktop observations

The [development Electron host](desktop-macos.md) used the same built editor in isolated
profiles. Project persistence through restart, backup, MCP attachment, Stop AI and handoff
to a fixture slicer passed. The two update fixtures initially expected startup network
requests from an unpackaged launch and offered a version older than the running app.
With a fixed test baseline of 0.1.0, both now check zero startup calls and exercise
manual updates to 0.1.1. The error and download tests and 53 update unit tests passed.
This covers simulated transport. Packaged startup and actual installer updates remain open.

The dedicated macOS full-screen transition check failed with the console locked. The native
window returned to its original state without sending an enter event. Repeat the unchanged
[transition test](../tests/desktop/application.spec.ts) in an unlocked interactive session.
