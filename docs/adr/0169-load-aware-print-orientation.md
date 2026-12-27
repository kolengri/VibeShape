# ADR-0169: Load-aware print orientation

- Status: Accepted
- Date: 2026-12-27
- Related: [ADR-0140](0140-automatic-print-topology-optimization.md), [ADR-0162](0162-generative-design-solid-constraints.md), [ADR-0168](0168-native-template-replay.md)

## Decision

Keep orientation selection in the existing disposable print preparation workflow. Resolve the
selected Part through the normal revision-bound export plan. Undo the prepared rotation in reverse
order, retaining a common translation for every body. Use these same coordinates for the structural
solve, angle search and viewer. Triangle ordinals belong to this one capture only. The ordinary
document worker regenerates the export after angle selection. No document or MCP schema changes.

The structural worker accepts a separate versioned fixed-geometry request. Reuse its existing
mesh validation, voxelization, boundary conditions and equilibrium checks. Return bounded cell
positions and signed symmetric stress components. A scalar von Mises value cannot recover
directional traction. For a new layer normal n, the print-analysis worker computes positive
nᵀσn, combining peak and worst occupied-band mean via their geometric mean. Reusing the tensor
field allows interactive comparison under the same isotropic load case. An anisotropic solve
would require calibrated directional material data and a fresh solution at each orientation.

The orientation worker caches the mesh acceleration structures and nearest stress map for
one study. During drag the client queues only the newest unsolved angle. Worker messages use
runtime schemas and terminated captures cannot publish results. The viewer draws sampled support
gaps independently of the existing printable fins. The search avoids requiring a native slicer
for each candidate. Verify final supports in a slicer.

[Joint Maker](../product/joint-maker.md) uses native recipe replay for editable construction.
Generative Design reacquires the two interfaces on the committed source before offering a BESO
study. Its resulting mesh is separate from the exact connector. The same
[orientation comparison](../product/print-orientation.md) applies to either selected Part.
