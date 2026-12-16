# Gridfinity templates

Open **Application menu → Gridfinity…**. Choose an open bin, a divided tray with a pocket per
cell, or a baseplate. Set one to four columns and rows. For bins and trays, choose a height of
1–16 units and a wall thickness of 0.8–3 mm. Inspect the outside dimensions, select **Preview
geometry**, rotate the result and select **Add to project**. A single Undo removes the template.

The layout uses a 42 mm pitch. A 2 × 1 bin at four height units measures 83.5 × 41.5 × 28 mm.
Each foot has a 0.8 mm lead-in, a 1.8 mm land and a 2.15 mm upper taper. The 5 mm baseplate
cuts a socket per cell. The bins have open tops without stacking lips, magnet pockets or screws.
Print a sample to check the fit for your printer and material.

The history contains editable rounded sketches and extrusions. Change the height in Customizer
in steps of 7 mm. The wall and pocket extrusions share the variable `gridHeight`, with a suffix
when that name already exists. Rows, columns and wall thickness are generation inputs. Recreate
the template for a different grid, or edit individual profiles in history.

See the [Gridfinity specification](https://gridfinity.xyz/specification/) and
[reference dimensions](https://github.com/kennetek/gridfinity-rebuilt-openscad/blob/main/src/core/standard.scad).
