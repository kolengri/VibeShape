# Rune exchange ingestion

`vibeshape-exchange` evaluates one chosen source file in a staged session using
the SolidCraft engine pinned by the Rune workbench. Supported inputs are
`.step` and `.stp` as exact B-rep or tessellated mesh, external ASCII OCCT
`.brep`, binary and ASCII STL, Wavefront OBJ, core 3MF, admitted Fusion F3D,
and editable DXF and SVG sketch geometry. The file picker offers source units for STL, OBJ and BREP (µm, mm, cm, m, in or ft).
Coordinates and offsets scale about the file origin. The default is millimeters.
For SVG/DXF, choose a plane to create an editable sketch on XY, XZ or YZ.
With an active sketch, Current sketch extends it. From file uses SVG physical
dimensions (96 dpi for pixels) or DXF header units (mm fallback). An explicit
SVG unit sets the physical size of unitless coordinates while the declared
physical viewport retains its size. A DXF unit overrides the header. Declared
requires a physical DXF header unit. The pinned OBJ reader consumes geometry and authored normals from the
selected file. OBJ material libraries and texture files are outside the intake
contract.

## Host integration

The Rune app depends on `vibeshape-exchange = { path = "exchange" }`. The
separate workbench workspace depends on it at `../exchange`. Both reuse the
existing staged engine checkout.

1. Mount `exchange_ui::import_actions(&Editor)` in the general workbench.
2. Route `Editor::import_general(ImportRequest)` to the CAD worker's import
   operation. The request contains the format, original display name, and the
   original selected bytes, optional source unit, and optional new-sketch plane.
3. Use `ImportRequest::execute(&mut candidate)` in the existing
   `NativeSession` scratch transaction. Validate model diagnostics and capture
   the scene before accepting the candidate. A failed operation discards the
   candidate.
4. Record the original import request for journal replay and admit the engine's
   self-contained exact and mesh import feature data on archive reopen.

The workbench's replay journal has its own byte budget. An import can fit
the intake limit and exceed the remaining journal budget. In that case the
workbench refuses the import and preserves the current design and its Undo history.

The reply carries the original source name, format, byte count and SHA-256.
The exact STEP path disables source links and uses the pinned engine's
direct insert path, which reads the staged bytes without the disk-open cache.
STEP-as-mesh evaluates the same
source in an isolated session and inserts the tessellated bodies in their
world placement. The mesh contains no exact face authority or assembly
occurrence history.

ASCII BREP uses the selected physical unit. The decoder admits OCCT
Topology V1–V3 text and recovers geometry through the pinned Rust codec. It
imports the resulting STEP only after rejecting unsupported geometry and
verifies that the imported bodies are closed positive-volume exact solids.
The receipt identifies both the original BREP and the recovered STEP.
Binary OCCT BREP and old editable documents are outside
this intake path.

3MF reads one OPC root model with its declared units and nested core component
and build transformations, including mirrored winding. It admits closed
positive-volume triangle meshes as placed mesh bodies. The adapter rejects
cross-part geometry, required extensions, non-printable items, and external root
relationships. Slicer settings and textures are outside the geometry contract.
The ZIP permits up to 512 entries, 32 MiB per expanded entry and 64 MiB total.
3MF allows at most 128 placed meshes and 300,000 triangles after expansion.

The UI reads up to 24 MiB for STEP, 8 MiB for ASCII BREP, 16 MiB for a mesh,
64 MiB for F3D, and 4 MiB for a planar drawing. It validates browser file size
before materializing its byte buffer.
The worker rechecks the envelope and uses a private native directory or a
short-lived browser VFS entry. The mesh paths allow up to 300,000 triangles
per source, and STEP admits up to 256 bodies. Existing engine geometry and
drawing limits also apply.
