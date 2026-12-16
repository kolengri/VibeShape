# Hole patterns

Open **Modify → Hole**, choose a target body and a finished sketch, then select one sketch point
as the seed. Turn on **Linear pattern** to repeat the Hole along a direction in the sketch plane.
Set **Count** to include the seed and **Pitch** to the center-to-center distance. **Pattern angle**
is measured from sketch +X toward +Y. Use **Second pattern direction** for a grid with its own
count, pitch, and angle.

All three fields accept expressions. For example, define `hole_pitch` as `20 mm` in **Variables**,
then enter `#hole_pitch` for **Pitch**. A count of 4 at that pitch spans 60 mm. The panel displays the
total hole count and the center-to-center span of each active direction. Two directions require
nonparallel angles, and a pattern may contain up to 100 holes.

Choose the diameter, hole style, and end condition as for any Hole. Inspect the exact preview
before applying. Every generated center must remove material from the selected body, and the final
result must be one valid solid.

Open the Hole in **History** to edit the seed, spacing, direction, or count. Turn off **Linear
pattern** to return to individually selected points. Each Apply creates one undoable edit.
Variable changes update the generated centers. A native `.vshape` backup retains the seed and
expressions so the pattern remains editable after import.

Pattern authoring and editing are available in the editor. MCP clients can inspect and export
models containing patterned holes.

See [ADR-0164](../adr/0164-sketch-point-hole-patterns.md) for the authored and worker contracts.
