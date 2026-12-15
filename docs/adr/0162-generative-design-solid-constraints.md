# ADR-0162: Solid constraints and verified edge rounding in Generative Design

- Status: Accepted
- Date: 2026-12-15
- Extends [ADR-0107](0107-bounded-generative-design-studies.md) and [ADR-0108](0108-generative-design-fdm-constraints.md)
- Extends the algorithm choices and supersedes the mandatory unsmoothed editor output in [ADR-0122](0122-density-topology-and-adaptive-lattices.md)

## Decision

Reuse the structural worker, captured source, local cancellation and ordinary mesh import.
The editor captures other exact Parts as disposable world-space mesh selectors. Each selector
acts only on cells inside the source. It cannot authorize material outside the design space.
The worker validates each closed solid and checks cell contact and containment on the original
lattice before baseline analysis. Protected cells and keep-outs cannot overlap.

Default editor studies to SIMP. Offer bidirectional evolutionary structural optimization (BESO)
through the shared structural settings schema, including the paired single-scenario tools.
Keep the omitted algorithm compatible with feasible removal. All methods use the existing
elasticity and final solid checks. A failed removal may have valid alternatives at the same size.

An optional supported-print study rounds unprotected convex edges inward. Subdivide affected
cells conformingly, check oriented volumes and surface closure, preserve the original loaded
and clamped patches, and repeat elasticity on the resulting tetrahedra. The accepted mesh,
mass, stress, displacement and compliance must describe that same solid. Keep voxel target
and FDM footprint evidence explicitly separate. Reject incompatible requests. A geometric or
numerical refusal retains the verified voxel result with a reason. No persisted schema changes.

## Consequences

The default remains local CPU computation. Browser GPU acceleration of sparse solves would
require a separately qualified precision and convergence path. See the [WGSL scalar types](https://www.w3.org/TR/WGSL/#scalar-types)
and the existing double-precision residual checks. Accelerating linear solves alone would
leave meshing, assembly, selection and verification on the CPU. No GPU speedup is assumed.

Rounding adds tetrahedra and another solve. It preserves protected voxel material and leaves
concave steps in place. The result remains a faceted mesh with no exact CAD reconstruction.
The [study workflow](../product/generative-design.md) defines grid choices and limitations.
