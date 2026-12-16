# Fit clearance for Subtract

Open **Model → Modify → Subtract**, then choose the target solid and the tool solid. Enter the
desired **Fit clearance (mm)**. The value is a gap per side, so a 5 mm radius cylindrical tool
with a 0.2 mm gap creates a 5.2 mm radius through-hole. Clearance also extends the ends of the
tool, including the bottom of a blind recess. The offset rounds convex corners and edges.

A value of `0` subtracts the original tool geometry. Positive values from `0.001` to `100,000` mm
require exact single-solid selections for both operands and a valid offset at the specified gap.
**Keep tool solid** retains the original tool as a separate solid at its authored dimensions.

Inspect the exact preview before applying. If the tool cannot be offset, the offset removes no
material, or the cut fails to leave a valid single solid, Apply stays disabled. Adjust the gap,
change the tool placement, or select a different tool to recover. Open the subtraction in History
to edit the saved gap. Undo and Redo follow the ordinary feature history, and native `.vshape`
archives persist the gap together with the original tool and its dependencies.

Positive fit clearance is authored in the editor. The existing named MCP commands cover ordinary
subtraction and direct updates of clearance-bearing features to the editor.

See [ADR-0167](../adr/0167-boolean-fit-clearance.md) for the authored and worker contracts.
