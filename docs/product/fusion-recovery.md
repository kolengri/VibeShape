# Recovering Fusion geometry

When importing an F3D archive, review the conversion report and the exact preview. If an editable
record causes problems, choose **Keep exact bodies only** before applying. This skips optional
sketch, variable and extrusion conversion while preserving the exact bodies available in the archive.
It still requires readable exact geometry.

After import, open **Application menu → Recover Fusion bodies…**. Choose a visible imported
body that is still the current output of its part. The editor proposes a reconstruction for
axis-aligned boxes, spheres, upright cylinders, centered vertical through bores in boxes or
cylinders, and matching 45° chamfers on both ends of a cylinder.

Select **Preview geometry** and check the shape. The proposal uses dimensions, volume, area,
centroid and topology counts. Different solids may share these measurements. The original
timeline, constraints and design intent cannot be inferred reliably from them.

**Add to project** creates an independent editable copy and hides the original part. Undo restores
the previous state. To compare the shapes later, show the original in the model tree. References
to the original keep their target. When no supported reconstruction matches, keep the exact solid
and add new features to it.
