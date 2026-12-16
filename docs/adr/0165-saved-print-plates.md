# ADR-0165: Saved print plates

- Status: Accepted
- Date: 2026-12-16
- Extends [ADR-0006](0006-3mf-primary-print-export.md) and
  [ADR-0128](0128-saved-authored-part-appearance.md).

## Decision

An optional `printPlates` collection in V6 document authority records up to 32 named rectangular
beds with up to 64 part assignments each. A plate has a stable UUID and owns its bed dimensions
and printable edge margin. Assignments use document-local `PartId` values. XYZ Euler rotations
are stored in degrees, and the final rotated XY bounding box center is stored in millimeters
relative to the bed center. Z is derived by placing the lowest mesh vertex on the bed.

The editor uses revision-checked `print-plates.replace` metadata commands. The first save
adopts V6 when needed. One event replaces the collection atomically, supporting Undo, Redo,
and deterministic replay. Model edits preserve assignments, including IDs whose current
body has disappeared. Only an existing assignment can retain a now-missing ID. Rebinding
and removal are explicit edits. Model projection omits plate metadata.

The V7 native archive serializes the optional collection and the metadata events in the existing
snapshot and journal entries. Unchanged projects continue to preserve their original payload
shapes. Strict snapshot and journal checks reject incompatible archives in V7 readers lacking
plate support. Local heads record the first print plate revision to prevent fallback past
adoption. The strict head shape also prevents an earlier application build from treating the
project as writable. The existing database and archive layouts carry this state.

The editor resolves part availability at the captured revision and derives a footprint preview
from display meshes. The worker verifies explicit terminal body selection, meshes export bodies
with their surface texture layers, applies the same placement math, and refuses an out-of-volume
mesh. The export shifts the origin to the lower-left bed corner. The existing 3MF Core writer
emits one mesh object per assigned part and groups multiple meshes in one build item to preserve
relative spacing when a slicer moves the plate as a unit. Ordinary model and print-preparation
exports keep their existing behavior. Print plate editing and export are editor workflows.
