# Print readiness and radial fit allowance

Local/development MCP, paired remote MCP and the connected browser assistant expose
`analyze_print_readiness`. Start with `model_info`, retain the saved `revision`, and explicitly
supply `rotationX`, `rotationY` and `rotationZ` in degrees. These describe the print copy, applied
X then Y then Z; the operation does not read or change the editor camera or authored placement.
Use zeroes only when the user intends the current model's Z-up orientation. When choosing an orientation, compare alternatives as described below.

`minimumWallMm` defaults to 0.8; `overhangAngleDeg` defaults to 45 degrees from vertical. The host
seats the shared lowest point on the bed, excludes bed-contact triangles, and checks centroid
inward-ray thickness and downward face normals. It returns compact per-body triangle counts,
sampled thin/overhang areas in mm2, minimum sampled thickness in mm, topology and unknown coverage.
No meshes, source bytes, document writes, drafts or History changes are returned or created.

Report `unknown` explicitly. Open, reversed, degenerate or over-budget meshes never establish
readiness; an over-budget source may leave every body unknown. `no-findings` means only that the
measured samples did not cross the requested thresholds. Small features between samples and
self-intersections can be missed. Never call this a proof of minimum wall thickness, slicer
acceptance, printer calibration or physical printability. Changed revision/geometry cancels the
result; reconcile `model_info` before retrying. Respect explicit cancellation rather than polling
or starting concurrent duplicate analyses.

## Choose an FDM print orientation

1. Establish the priority: finish on a named surface, general support reduction, or resistance to tension along a known model-space direction. For a strength request with an unknown load direction, ask where the part is restrained and how it is loaded. A single tensile axis is insufficient to evaluate general bending, torsion, combined loads or load capacity.
2. At one saved revision, run `analyze_print_readiness` sequentially with identical thresholds for the candidate rotations. For an axis-aligned part, start with distinct plausible seating faces: XYZ degree triples `[0,0,0]`, `[180,0,0]`, `[90,0,0]`, `[-90,0,0]`, `[0,90,0]` and `[0,-90,0]`. Include an oblique seating face when that geometry suits the part. Skip equivalent candidates only when the geometry, finish requirements and load share the symmetry.
3. Compare unsupported area (`overhangAreaMm2`), each body's projected bed contact (`bedContactAreaMm2`), and overall `heightMm`. Check for bodies with zero contact, practical bed fit and support access. For finish, prefer less support contact on the critical surface. For a named planar finish face, resolve it with `model_body_topology` at the same revision, supplying `featureId`, `outputRole` and `topologyKind: "face"`. Use its PLANE signature direction as the outward unit normal and verify the face identity by its centroid. Rotate that normal by the candidate X, Y, Z angles. A negative print-space Z component below `-sin(overhangAngleDeg)` flags a downward face beyond the threshold (convert degrees to radians). A seated face can instead pick up bed texture. This is a face-specific risk estimate; whole-body totals cannot predict local scarring. For ambiguous references or curved finish surfaces report that uncertainty.
4. For a known tensile axis, pass the same nonzero `tensileDirection`, e.g. `[0,0,1]`, in every request. Lower `tensileAcrossLayersFraction` means the axis lies closer to the layer plane. A plate can have a wider seating face lying flat and a more favorable load direction standing upright. Report that tradeoff. This fraction measures alignment only; material, infill, bonding and actual failure stress remain unmeasured.
5. Recommend the best **tested** rotation for the stated objective. Give its XYZ degrees and measurements alongside the closest alternative. Preserve ties, identify missing evidence, and exclude unknown coverage from a definitive ranking. All terminal bodies rotate together and share the lowest bed plane. Per-body reports describe that combined placement. For independently placed parts, use separate single-part projects when available; otherwise report that individual seating remains unverified. Choosing an orientation is a read-only analysis.

For shared fit clearance, use the ordinary variable draft tools to create/update a nonnegative
length named `tolerance`, preview and commit normally. Example radial allowances are 0.1, 0.2 and
0.3 mm; they require user/printer calibration. Hole diameter compensation is twice the radial
allowance (`4 mm + 2 * #tolerance`), while Thread radial `clearance` is `#tolerance`. Preserve
existing feature quantities unless the requested edit explicitly links them. `model_variables`
and `model_variable_usage` reveal saved definitions and their consumers; a label alone is not a
stable variable ID. See the [product contract](https://github.com/kolengri/VibeShape/blob/main/docs/product/print-readiness.md).
