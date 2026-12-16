# ADR-0167: Boolean fit clearance

- Status: Accepted
- Date: 2026-12-16
- Extends: [ADR-0083](0083-exact-body-revolve-and-subtract.md)

## Decision

Register Subtract schema version 3 for positive fit clearance. It extends the exact-body contract
with `clearanceMm`, a finite length from `0.001` to `100,000` mm. It retains the ordered target and
tool selectors, supports different roles of the same producer, and uses the existing version-2
content input slots. The gap participates in rebuild and cache identity. Tool retention remains
authored part consumption. Saving a zero gap uses the ordinary Subtract version for the selected
inputs and preserves its geometry and canonical content. Versions 1 and 2 remain readable as
authored.

The geometry worker copies the tool, constructs a closed outward OCCT skin offset with arc joins,
and subtracts the enlarged solid in the tool's existing position. This applies the gap normal to
the boundary, including the tool's ends. Arc joins supply the distance envelope at convex edges and
corners. The worker requires valid single solids for both operands, an enlarged positive-volume
offset solid, and a valid single-solid cut with strictly less volume than its target. Unsupported
offsets and invalid cuts fail the preview and retain its inputs for recovery. Preview and rebuild
use the same operation. The ordinary document command provides the transaction, replay, and
persistence boundary.

The editor authors and edits positive clearance. The named local and paired remote MCP Subtract
contracts keep their original schemas. Their update paths reject version 3 to preserve authored
clearance.

## Verification

Pinned OCCT checks the nominal and enlarged radius of a through cut, axial extension in a blind
cut, arc-joined corners of a box-shaped tool, source volumes, and rejection of empty and disjoint
cuts. Domain tests cover ordered content identity and tool retention. Chromium exercises exact
preview, suppression of Apply for an impossible gap, recovery, edit, Undo and Redo, and reopening
the persisted feature from its native archive.
