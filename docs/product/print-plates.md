# Print plates

Open **Application menu → Print plates…** in a project with parts. Add a plate, name it, fill in
the bed dimensions, and assign parts from the project. Each plate has its own bed width, depth,
height, and edge margin in millimeters. A new plate starts with the current printer dimensions
or a 220 × 220 × 250 mm bed when no printer is set. Changing your printer settings later leaves
existing plates at their saved dimensions.

Enter X and Y in millimeters from the center of the bed. These coordinates locate the center
of each rotated part's bounding box. Rotations apply in X, Y, Z order, in degrees. The lowest
point of the rotated part rests at bed height zero. The top view shows the footprints as bounding
boxes and flags parts that exceed the saved print volume. A part can be assigned once per plate
and reused on several plates. Set distinct positions when packing multiple parts onto one bed.

Select **Save plates** to commit all changes as one project revision. This creates one Undo step.
Use **Save project (.vshape)** to include the saved layouts in a portable backup. Reopen the backup
with a build that supports print plates to recover the names, bed dimensions, assignments, and
poses. Closing the plate editor discards unsaved edits.

Select a saved plate and choose **Export plate (.3mf)**. VibeShape meshes its current terminal parts
at the chosen export quality, applies the saved layouts to the export, and checks the print volume
on the export mesh. A missing or unprintable assigned part blocks export until the part is restored
or its assignment is removed. CAD geometry stays in its modeled position.

Exports contain one selected plate as a standard 3MF build. The file measures XY from the
lower-left bed corner and groups multiple objects to preserve their relative placement. Review
placement and spacing in the slicer, which may center the build on import. The plate tool
provides numeric placement and a volume check. Automatic packing, part collision checks,
vendor-specific printer settings, and slicing remain separate workflows.
