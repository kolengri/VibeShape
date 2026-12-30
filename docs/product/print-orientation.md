# Compare print orientations

In **Export**, select the desired Part or **All parts**. Open **Prepare print**, generate a preview,
then select **Compare print orientations**. The comparison uses the export-quality mesh and omits
breakaway fins. Drag a red or green ring to rotate the part, drag the background to orbit the camera,
or adjust X, Y and Z with the keyboard-accessible sliders. Positive angles apply about world X, then
Y, then Z. The preview centers the whole selection on XY and seats its lowest point on the plate.

- **Fewest supports** minimizes estimated support space, using layer risk to break ties when available.
- **Strongest** minimizes the estimated tendency to pull layers apart under the supplied load.
- **Balanced** minimizes the distance to the best values of both objectives, normalized over the
  tradeoff between those two choices. Several choices may identify the same placement.
- **Manual** retains the last angle you set. It permits placements with very little bed contact.

The comparison shows the combined X, Y and Z dimensions of the selected bodies at the active
angle, including the space between them. Set **Settings → Printer build volume** to flag
orientations that exceed the usable bed area or height. Select a flagged row to see how far the
model extends past each boundary. The check uses the unrounded dimensions and the configured
margin on each side of the bed. It does not change the ranking or prevent you from using an angle.
Fins, slicer supports and brims are excluded, so check the prepared copy and the sliced result.

**Use orientation** generates a fresh prepared print from the selected source at those angles.
Check bed fit and contact, then download the prepared STL or 3MF, or use the slicer handoff.
The blue support columns and heat colors are display-only. The separate experimental breakaway
fin option still adds actual fin geometry when enabled and eligible. **Back to preview** discards
the study. Closing the dialog cancels its workers. Neither action changes the document.

## Layer tension

Choose a single solid for the load study. Click a triangle in the view and use **Fix selection**,
then select another triangle and use **Load selection**. Alternatively enter one-based triangle
numbers for this preview. Each contact grows across connected triangles within 30° of the picked
normal. Enter a nonzero force vector in model axes in newtons and choose **Analyze layer tension**.
The force is distributed over the loaded patch. Overlapping patches, unresolved contacts, disconnected
material and excessive strain can prevent a solution. Check the patches and geometry before trying
again. Changing the load or restraint invalidates the solved field.

The local solver uses an isotropic PLA example and a small-strain solid voxel model with up to
4,913 cells and at most 40 cells along any axis.
For each build direction the viewer maps tensile normal stress to the surface from nearby
cell samples. The color scale is fixed across rotations. The reported peak is over sampled cells,
so surface colors can miss an interior peak. The layer score compares the tested placements from
highest risk (0%) to lowest (100%). Tied risks receive the same score. Manual values beyond the
range clamp to its endpoints. This is a relative comparison. The model cannot predict a breaking
load, print reliability, adhesion, infill effects, creep or fatigue.

## Supports and limits

The worker tests up to 64 orientations, including broad faces and directions around the sphere.
It screens small projected footprints near the bed. This does not guarantee mechanical stability,
adequate first-layer contact for each body, or a globally optimal angle. The study accepts up to
eight closed, consistently wound bodies and a total of 250,000 vertices and 250,000 triangles.
Choose a coarser mesh if needed.

The estimate integrates the gap below downward surfaces beyond 45° from vertical to the next
surface or bed. The sampled volume in cm³ describes space under overhangs. Actual support filament
and removal difficulty depend on slicer settings, bridging, accessibility and material. Inspect
the sliced result before printing.

This comparison is an editor workflow. The existing MCP
[print readiness query](print-readiness.md) reports area and an optional single-axis projection.
It does not run this FEM solve or search.
