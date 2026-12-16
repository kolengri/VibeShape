# ADR-0164: Sketch-point Hole patterns

- Status: Accepted
- Date: 2026-12-16
- Related: [ADR-0048](0048-sketch-point-holes.md),
  [ADR-0015](0015-document-variables-and-dimensional-expressions.md),
  [ADR-0154](0154-truncated-cones-drill-points-and-datum-points.md)

## Decision

Extend Part Design Hole with authored schema version 5. V5 requires an exact target body, one
sketch-point ID, and a pattern with one direction and an optional independent second direction.
Each direction carries a scalar count, a positive length pitch, and a sketch-plane angle. Count
includes the seed, and the product of active counts may not exceed 100. The existing dimensional
expression engine resolves and revalidates the quantities before rebuild. Blind v5 holes retain the
v4 drill-point and recess rules. Through-all v5 holes retain recesses and omit depth and tip angle.

The document worker solves the existing point sketch and derives pattern offsets with the same
planar translation logic as Linear Sketch Pattern. It transforms the resulting centers into world
coordinates using the resolved sketch frame, then sorts them for canonical geometry identity.
The geometry worker accepts the v4 prepared shape for v5 and uses the existing Hole evaluation.
Every requested center must cut material, and invalid, empty, or multi-solid results fail the
feature. The native format stores the seed and quantity expressions through ordinary feature
commands and replay. It derives positions again when rebuilding.

Prior authored schemas keep their existing meanings. Turning off the pattern in the editor
authors the ordinary Hole version appropriate to the remaining fields. The named MCP Hole tools
keep their existing parameter schemas. `update_hole` requires inspection of the saved draft feature
and rejects v5 so an ordinary Hole edit cannot discard pattern intent.

The editor uses the shared exact preview and Apply/Cancel lifecycle. The feature adds one History
operation, uses the current undo and backup paths, and retains the existing target-first and sketch
support dependency declarations.
