# Local CAD and MCP qualification, 2026-12-12

The TypeScript/OCCT editor passed the model and exchange checks below on macOS 27.2.1
(arm64, Apple M5, Bun 1.4.3, Playwright 1.62.1). The [roadmap](roadmap.md#release-decision)
tracks outstanding platform and release checks. These are engineering results for an unpackaged
build. See the [packaged candidate](local-release-candidate.md) for the subsequent run with
a rebuilt kernel. The earlier [MVP report](local-mvp-evidence.md) describes a separate build.

## Runtime and reproduction

Application commit `2c81b43088635e6a95bf488b1a199e1e024c51bf` includes the offline editor.
The qualification tests in this change ran through a real stdio client, the local HTTP launcher,
browser approval and production worker. The controlled kernel was reused after verifying its
JavaScript and WASM against the [pinned outputs](spikes/spk-001-occt-worker.md). SolveSpace
runtime and corresponding source passed `bun run solvespace:verify:runtime`.

| Input | SHA-256 |
| --- | --- |
| OCCT WASM | `7195d6866a895c6648bba4dc04e8b49edb76f52d531b29972343c3c076ff36dd` |
| SolveSpace WASM | `4f11c532844b963910bf9bf5aebabe67aed7926d1307195cc2d4fcc9f06dee82` |
| Built editor HTML | `306c650369be48ba649f7eb53a20cc3223e989697cf6e9bc99ed2d6558f42f27` |
| Service worker with asset digests | `dbe400a6435032ee6577f3a57c5896d6191a0d78e3305b3fca2090c166037c4e` |

With the [controlled package](spikes/spk-001-occt-worker.md) staged locally, run the four
reference journeys together. Keep the two-build browser check separate because it creates
its own builds with distinct HTML and JavaScript identities.

```sh
bun run --cwd apps/web build --mode controlled-occt
bun run test:e2e --workers=1 tests/e2e/local-mcp-cad.spec.ts tests/e2e/local-mcp-bracket.spec.ts tests/e2e/local-mcp-printing-journey.spec.ts tests/e2e/local-mcp-draft-shell.spec.ts -g 'drilled L bracket|bored and chamfered|editable MCP mounting plate|selects unsaved Extrude faces'
bun run --bun playwright test --config scripts/offline.config.ts --workers=1
```

The plate files land under `.artifacts/printing-journey/<browser>/`. The bracket, bushing and enclosure
files use Playwright's per-test output directories. Retain the files before running another suite
with the same output directory. STEP headers can differ between exports. Compare dimensions,
topology and volume for equivalent models.

## Reference solids

All four journeys passed in Chromium, Firefox and WebKit. FreeCAD 1.1.3 independently read
each Chromium STEP file as one valid solid. The [reader](../scripts/verify-step-with-freecad.py)
checks the input digest, solid count, relative volume error (at most 1e-8) and maximum bounds
difference (at most 1e-5 mm).

| Model | Regeneration and recovery | Size in mm | Faces | FreeCAD volume in mm³ |
| --- | --- | --- | ---: | ---: |
| [Mounting plate](../tests/e2e/local-mcp-printing-journey.spec.ts) | Preserve a manual width change from 80 to 90 while changing four hole diameters from 4.4 to 5.4. Reopen, pair again and inspect revision 15. | 90 × 40 × 4 | 10 | 14033.564633 |
| [Mounting bracket](../tests/e2e/local-mcp-bracket.spec.ts) | Remove a corner from the drilled plate. Reject a missing edge, repair the chamfer and reject a stale revision. Widen from 80 to 90, Undo, Redo, create two instances and reopen. Export only the second instance. | 90 × 40 × 4 | 12 | 8615.536299 |
| [Turned bushing](../tests/e2e/local-mcp-cad.spec.ts) | Revolve the constrained radial section about Y. Increase the wall from 5 to 7, keeping the 10 mm bore and four 1 mm chamfers. Reopen and verify the volume and two cylindrical and four conical STEP surfaces. | 24 × 12 × 24 | 8 | 4379.380159 |
| [Open enclosure](../tests/e2e/local-mcp-draft-shell.spec.ts) | Reject an unresolved opening. Repair it against the new extrusion, change the wall from 1 to 2, commit once, export and Undo. The cavity measures 16 × 6 × 12. | 20 × 10 × 14 | 11 | 1648 |

The two bracket legs are 20 mm wide. Three 4.4 mm clearance holes and one 1 mm corner bevel
survive the cut. The second instance spans X = 100–190 mm. Check both instances separately and
verify the beveled corner in the exported 3MF. Overall dimensions and volume alone would miss
a chamfer that had moved to another corner.

For the bushing, a full turn of the offset section creates the bore. With outer radius R,
inner radius r, height h and 45° chamfer distance d, the finished volume is
π[(R² − r²)h − 2d²(R + r)]. The enclosure uses the outer volume minus the open cavity.

| STEP input | SHA-256 |
| --- | --- |
| Plate | `7af09787d84a8e82279d422fb0a0a4f358c1ced91c5112e201493fc5e89e65e8` |
| Bracket | `0aaef4351a833f380a2d5450cc3fee5ff5be6ef927933f76f5a677c959ce7452` |
| Bushing | `8d0a115321a72c2d9d8a8c96fca3bf0a95db6826f2712a55666805397aaa1a8b` |
| Enclosure | `ab9feebff8bd83c34c02b156de38a6a9550af85e3319b5695dee5d496893b42d` |

The independent kernel fixture also passed `bun run occt:evidence:step` with FreeCAD 1.1.3.
The evidence schema now requires the same `spike-controlled-2` adapter as the worker.
It rejects the retired controlled adapter and both development variants tested.

## Slicer import

PrusaSlicer 2.9.6 and Snapmaker Orca (macOS bundle version 2.4.1) reported manifold geometry
and the expected sizes for the Chromium files. The slicers can center the part, so the comparison
uses extents. Export-space placement is checked independently in the browser tests.

| File | Facets in each reader | PrusaSlicer volume in mm³ | Snapmaker Orca volume in mm³ |
| --- | ---: | ---: | ---: |
| Plate 3MF | 2044 | 14033.743164 | 14033.743164 |
| Plate STL | 2044 | 14033.734375 | 14033.735352 |
| Bracket 3MF | 1548 | 8615.617188 | 8615.617188 |
| Bracket STL | 1548 | 8615.615234 | 8615.615234 |
| Enclosure 3MF | 28 | 1648 | 1648 |
| Enclosure STL | 28 | 1648 | 1648 |

The smaller [SPK-004 fixture](spikes/spk-004-3mf.md) also passed `bun run formats:evidence:3mf`
in both families. PrusaSlicer 3.0.0-alpha15 failed that separate check. Its `--info` reported
1607 mm³, while integrating the triangles of its re-exported STL yielded the expected 1608 mm³.
The volume tolerance remains unchanged. Keep this alpha outside the passing matrix.

Snapmaker Orca also logged `calc_exclude_triangles:Unable to create exclude triangles`
during import. Its geometry reports do not establish that a print profile can slice the files.
Slicing, physical calibration, support removal, packaged upgrades and device-specific interaction
remain separate release checks.
