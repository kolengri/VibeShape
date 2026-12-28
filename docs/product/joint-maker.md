# Joint Maker

Open **Generative Design → Joint Maker** in a writable project, including an empty one.
Joint Maker creates one exact connector with two through sleeves and a solid bridge.
The beams themselves stay outside the project.

## Define the grips

Choose a round or square profile independently for the **Fixed grip** and **Loaded grip**.
All linear dimensions and centers use millimeters. Rotations use degrees.

- Enter the outside diameter of a round beam or the side of a square beam. **Gap per side**
  adds twice its value to that dimension. A 16 mm round beam and 0.25 mm gap give a 16.5 mm bore.
- **Wall** adds material around the bore. **Grip length** sets the sleeve length along its axis.
- **Pin diameter** defaults to zero. A positive value cuts a transverse hole through the center
  along local Y. It must be smaller than both the beam size and grip length. Drill the matching
  beam separately. The sleeves have no split, clamping screw or thread.
- Under **Position and rotation**, set each grip center and orientation. An unrotated beam
  follows Z. The rotations act about world X, then Y, then Z, followed by translation to
  the center. Rotating a round sleeve about its axis also turns its pin hole.

**Bridge width** and **Bridge thickness** set the rectangular stock running between grip
centers. For a bridge along X they span Y and Z respectively. Both profile cuts pass through
the joined stock so the bridge cannot plug a sleeve. A conservative clearance check uses the
circumscribed radius of each sleeve, including square corners. It can reject close fits.
It checks each beam and pin path against the opposite grip. Check actual beam extensions,
insertion space, pin access, print tolerances and loads for the intended assembly.

## Preview, save and export

Choose **Preview geometry** and inspect the result. Changing a parameter invalidates the
proposal. **Add to project** requires one valid rebuilt solid, a rendered preview and the
same project revision. Cancel leaves the project unchanged. The generated Part is named
**Joint bridge**. Edit individual primitives, placements, union and cuts in History.
A single Undo removes the entire connector. There is no saved generator or new MCP command.

Export the exact Part through the ordinary STEP, STL or 3MF workflow. STEP retains the CAD
surfaces. Print formats tessellate them. Select one Part to [compare orientations](print-orientation.md). Check the fit before fabrication.

## Study the bridge

The generator opens a [Generative Design](generative-design.md) study on the saved Part.
It resolves the current bore faces from the rebuilt geometry, fixes the first bore and
applies the entered total force to the second bore in model −Z. The study protects sleeve
and pin surfaces and starts with BESO and Fine resolution. If the faces cannot be matched
uniquely, select the source and assign the study faces manually.

Choose a material, check the highlighted faces and edit the example load, direction,
retained mass targets or resolution before **Generate alternatives**. The force acts directly
on the bore. The study does not simulate a beam's lever arm, contact, friction or pin preload.

The original CAD Part and the study candidate are separate. Protected cells retain material
on the analysis grid. Voxelization can change bore dimensions or lose a thin wall before
optimization starts. Inspect source volume loss, target status and the final mesh.
Applying a candidate adds a mesh snapshot with its own Undo step. Keep the exact Part for
precise interfaces. The numerical results do not certify strength.
