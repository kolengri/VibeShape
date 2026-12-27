# Feature specification

## Priorities

Structural lightweighting is implemented as preliminary numerical feasibility and separate mesh
snapshots in the editor and paired local/remote MCP. It does not certify physical strength or
create parametric organic B-Rep geometry. See [Structural lightweighting](lightweighting.md).
[Generative Design](generative-design.md) adds multi-target SIMP or BESO studies, solid selectors
and optional FEM-verified convex rounding. The separate quick workflow provides selectable periodic lattice cells, exterior preservation,
and load-free geometry previews. Both workflows use responsive task panels and reviewed mesh
snapshots; see the same canonical contract for objectives, MCP support, and resource limits.
The editor's [Generative Design](generative-design.md) workflow compares up to nine independently
analyzed material/mass-target alternatives, including optional keep-out boxes and Pareto selection.
FDM settings add model-axis orientation, minimum feature size, and selectable support-free or
supports-allowed policies, with unsupported-area evidence in comparison.
It remains a bounded heuristic mesh search; manufacturing-method search and CAD reconstruction
are not implemented. Paired MCP continues to expose individual structural analyses.

[Joint Maker](joint-maker.md) creates a two-grip connector and seeds a BESO study.
[Connect Mounts](connect-mounts.md) separately creates an editable exact solid from captured mounting
points and numeric radii, using a minimum spanning tree or all-pairs connections. It is available in
the editor and through local/paired remote MCP create/update tools; it does not infer loads,
preserve existing mounting interfaces, or route around obstacles.

- **P0 / alpha:** required to prove the core workflow.
- **P1 / v1:** required for regular practical use.
- **P2 / later:** expansion after the core is stable.
- **Out:** intentionally outside the foreseeable scope.

## Projects and local-first behavior

Bare startup opens the project chooser without creating or restoring a model. Explicit local project
URLs open that project. Open-project tabs retain validated IDs and labels and switch through ordinary
draft, persistence and AI guards. Closing a tab does not delete its saved project. The chooser shares
its authoritative catalog, import, duplicate and confirmed-delete actions with the project dialog.
During autosave, the reserved activity icon beside the wordmark spins without moving the header. Reduced motion retains a static icon. The save status remains available to assistive
technology; failures retain visible recovery copy.

| Capability | Priority | Completion condition |
|---|---:|---|
| Local project library | P0 | Card, preview, timestamp, duplicate, and confirmed deletion |
| Autosave and crash recovery | P0 | Transaction journal restores the latest confirmed command |
| `.vshape` import/export | P0 | Round-trip without losing parametrics |
| Save/Open through system picker | P1 | Progressive enhancement with mandatory download/upload fallback |
| Committed Undo/Redo | P0 | One step per saved transaction; revision-safe persistence, replay, and separate sketch draft history |
| Named snapshots/versions | P1 | Immutable snapshot with restore |
| Branching and merge | P2 | Only after a formal operation-conflict model exists |
| Cloud synchronization | P2 | Separate opt-in adapter, never a core dependency |

The implemented persistence foundation immediately saves each accepted command through the transactional repository, recovers an interrupted page, and rebuilds the same variable-driven model after clean reopen in Chromium, Firefox, and WebKit. The visible File control puts Save project (.vshape) and Open project (.vshape) before the local library. Saving prepares a verified v3 archive for authored parts/folders or v4 for editable surface texture layers; complete v0–v4 archives open as fresh document, command, and transaction identities with a bounded imported-copy name. Existing projects and the source file remain unchanged. Checkpoint archives are refused as writable copies with an explicit explanation. Current-project file download and replacement actions are blocked during active sketch or feature drafts, pending persistence, save errors, and AI work or review; asynchronous work rechecks the active project and revision before publication, download, and activation. The library lists bounded authoritative summaries with exact-revision derived previews or placeholders, supports revisioned rename and stable-ID opening, duplicates verified history, and permanently deletes an explicitly confirmed inactive project through a revision- and lease-checked transaction. Active-project deletion, explicit same-ID restoration, backup prompts, bulk export, richer storage and multi-tab ownership UX, remain open. See [UX flows](ux-flows.md) for the file and settings contracts.

Settings uses separate categories for Appearance, Workspace, Printer, Project, Export, Connections
and About. It groups validated browser-local Dark/Light/System appearance, panel layout, automatic consumed-sketch hiding, and a preferred export format, with project display units using their existing revisioned command. Dark, automatic hiding, and 3MF are the respective defaults. Browser preferences do not alter authored geometry or grant export, printing, or AI permissions. The preferred export format appears first; every actual export remains explicit.

Committed Undo/Redo includes feature and variable changes, authored part names and visibility, organizational folders, deletion, and grouped draft commits. Navigation creates a new saved revision referencing a verified earlier revision; native backup and project copy retain the resulting journal but start fresh navigation baselines. Browser-local navigation stacks persist atomically in IndexedDB and survive reopening without a fixed step-count cap. A 32 MiB estimated serialized-size budget bounds the full-snapshot cache; historical targets load through verified journal replay on demand. MCP can restore a retained range in one reviewed publication using `targetRevision`. See [ADR-0125](../adr/0125-durable-saved-change-navigation.md) for retention, recovery, and legacy baselines.

## Authored parts and multiple bodies

Parts have stable authored identities, names, and visibility, independent of the feature that currently produces their exact body. The Parts tree selects and highlights the current semantic output, retains names through downstream changes, and distinguishes unavailable, upstream, and consumed states. Legacy aggregates without explicit constituent roles remain unmanaged rather than acquiring invented identities. Single-level History folders organize a contiguous range without changing evaluation order; rename, membership changes, and Ungroup use ordinary saved metadata commands and Undo.

Placement is an editable trusted feature with variable-aware translations and rotations about the world origin. Rotations apply around X, then Y, then Z; translation follows. Creating Placement from an available current part tip preserves its PartId. Compound retains separate solids under stable authored slot roles; Union fuses the selected bodies into one valid solid, retains the first selected part identity/name, and consumes the others. The bounded combination scope is two to eight exact bodies from distinct producing features. Several sibling outputs of one producer cannot be combined directly. Disjoint Union fails without replacing the committed sources. These are editable part operations, not assembly mates or kinematic constraints.

During an active sketch or feature edit, Part visibility uses a session presentation override without
changing revision or draft parameters. Apply/Cancel retain that override in the current editor scope;
project replacement resets it. Idle visibility changes retain the durable metadata/Undo workflow.

Export offers all parts or one authored part. Display-hidden parts remain exportable. Selected STL uses the exact current kernel body; STEP retains exact solids without promising a named assembly tree. Multipart 3MF retains named mesh resources and their world positions under one component build item; slicers may expose their own grouping controls. Print preparation creates a disposable copy of the chosen scope. [Orientation comparison](print-orientation.md) ranks support space and optional single-solid layer risk. No export alters the editable document.

## Viewport and navigation

| Capability | Priority | Notes |
|---|---:|---|
| Orbit, pan, zoom, fit, standard views | P0 | Predictable CAD mouse and trackpad presets |
| Perspective and orthographic modes | P0 | Orthographic by default in sketch mode |
| Body, face, edge, and vertex selection | P0 | Selection filters and hover preselection |
| Shaded, edges, and wireframe modes | P0 | No CAD retessellation required |
| Grid, axes, and origin planes | P0 | Visible units and grid spacing |
| Section/clipping plane | P1 | One interactive plane |
| Exploded view | P2 | Depends on assemblies |
| WebGPU renderer | P2 | Experimental adapter, not the baseline |

The first product viewport displays terminal authoritative meshes and selectable translucent Datum Plane reference geometry from a successful document rebuild through raw Three.js `0.185.1` and WebGL2. It provides shaded faces, derived feature edges, Z-up orthographic orbit/pan/zoom, automatic fit, an explicit Fit view action, responsive sizing, localized states, face preselection, exact rendered-face selection, accessible selection summaries, deterministic GPU disposal, and independent feature/datum visibility. Color-coded XY, XZ, and YZ origin planes remain visible by default, can be toggled independently, and can be selected before **Create sketch** so the command enters editing directly on that support. Command-first creation still supports viewport picking and the synchronized accessible select. A model face takes pointer-selection priority over an origin plane, and hiding a selected origin plane clears the transient selection. Rendered face IDs remain transient; persistent face and datum support use semantic `TopoRef` records. A compact icon-only camera control with accessible labels and tooltips exposes isometric, front, back, left, right, top, and bottom views while preserving the current orbit target, orthographic scale, and camera distance; the same control remains available while a sketch is orbited in 3D context. Perspective switching, body/edge/vertex picking, selection filters, general stable-selection repair, display-mode switching, clipping, and render-performance budgets remain open P0/P1 work.

The viewport context menu and Properties button provide selection actions, exact body properties,
selected-part STL/3MF export, dependency-aware deletion, Browser/Timeline reveal, and saved visual
materials with custom colors. Press Pull is a registered, editable exact operation (Q), with signed
extend/cut distance and ordinary preview/Undo. Version 2 also moves curved faces along their normals
when its neighbours are planar faces at right angles (slanted caps only on an isolated body) and stay
attached; chamfers, fillets and other curved neighbours fail closed. See
[Press Pull](press-pull.md).
See [selection actions](ux-flows.md#viewport-selection-actions).

## Sketcher

| Capability | P0 | P1 | P2 |
|---|:---:|:---:|:---:|
| Point, line/polyline, rectangle | ✓ |  |  |
| Circle, center-point arc | ✓ |  |  |
| Three-point arc |  | ✓ |  |
| Elliptical arc |  | ✓ |  |
| Midpoint line, center/aligned/centered-aligned rectangle, three-point circle, tangent arc |  | ✓ |  |
| Construction geometry | ✓ |  |  |
| Trim and extend |  | ✓ |  |
| Straight, centered, and selected-line slot |  | ✓ |  |
| Polygon, full ellipse, spline |  | ✓ |  |
| Project/use edge |  | ✓ |  |
| Text and SVG contours |  | ✓ |  |
| Offset sketch entities |  | ✓ |  |
| Sketch patterns and mirror |  | ✓ |  |
| 3D sketch |  |  | ✓ |

Required P0 constraints:

- coincidence;
- horizontal/vertical;
- parallel/perpendicular;
- equal;
- tangent;
- concentric;
- midpoint and symmetric;
- point-on-line/curve;
- fixed;
- horizontal, vertical, and general distance;
- angle;
- radius/diameter.

The solver MUST report `under-constrained`, `fully-constrained`, and `over-constrained`, including the conflicting constraint set where possible. Automatically deleting constraints without confirmation is prohibited.

The implemented domain boundary covers every listed analytical entity and P0 constraint schema, variable-backed dimensions, exact-revision worker solving, continuation and drag, conflict IDs, deterministic endpoint-connected line, circular-arc, elliptical-arc, and circle profiles plus standalone exact full-ellipse profiles with outer, hole, and island nesting, and stable boundary selectors that fail closed on missing or ambiguous resolution. The product editor authors Point, Line/Polyline, Midpoint Line, corner Rectangle, Center Rectangle, Aligned Rectangle, Centered Aligned Rectangle, center-point and three-point Circle, Center-point Ellipse, Elliptical Arc, center-point, three-point, and Tangent Arc, Straight Slot, Centered Slot, and Slot from selected line, plus Construction geometry on XY, XZ, or YZ; supports the complete [mandatory sketch precision toolset](sketch-toolset.md), including Midpoint and Symmetric, selection-driven icon constraints and dimensions, selectable drawing glyphs, direct selected-line length dimensions, stable-identity dimension editing, constraint removal, point dragging, cascade deletion, local undo/redo, pan, zoom, live SolveSpace state, and visible solver conflicts; and preserves stable entity, constraint, plane, expression, and user-authored sketch-label identities through Finish, edit, rename, variable refactor, and reload. Center-point Ellipse stores a center and two perpendicular stable axis endpoints, renders one exact rotated analytical curve, and supports direct axis-point resizing, exact profile selection, Transform, Mirror, patterns, and extrusion. Elliptical Arc adds exact start and end loci through solver-owned trammels, follows the four-pick Onshape-oriented construction-ellipse workflow, participates in profiles, Transform, Mirror, patterns, and extrusion, and supports exact Trim, Split, and Extend against bounded line intersections while preserving retained identity and shared stable axes. Selecting either ellipse type now exposes variable-ready Primary axis diameter and Secondary axis diameter constraints; authored axis identity remains stable even when their relative lengths cross. Center Rectangle can reuse an inferred stable center point, shows a symmetric two-click preview, stores construction diagonals outside profile extraction, and records one undoable draft edit. Aligned Rectangle accepts a first side and signed perpendicular-width pick, then stores the four analytical sides with perpendicular and parallel intent in one edit. Centered Aligned Rectangle accepts a center, symmetric half-axis, and signed perpendicular half-width pick, then persists one construction axis plus three midpoint relations in one edit. Straight Slot accepts two centerline endpoints and a signed half-width; Centered Slot mirrors the centerline around its first center pick; Slot from selected line reuses exactly one selected line as its construction centerline. Every variant creates two analytical line sides and two analytical semicircular end caps. The endpoint topology and arc equations imply the end-cap tangency and equal radii; one nonredundant parallel constraint retains the boundary orientation without making SolveSpace report an over-constraint. Three-point Arc reuses inferred stable endpoints, renders the exact positive-sweep circumcircle preview after the second click, rejects collinear input, and records one undoable analytical arc edit. Tangent Arc requires an existing line endpoint, computes its analytical center from the authored tangent direction, stores a shared endpoint plus tangent constraint, and returns to Line after one edit. Point and line placement plus point dragging provide deterministic existing-point, line and positive-sweep circular-arc midpoint, bounded segment-intersection, point-on-line, distant horizontal/vertical point-alignment, exact circle or bounded-arc quadrant, full-ellipse quadrant and perimeter, and positive-sweep elliptical-arc perimeter inference; arc midpoints persist one dedicated constraint, follow endpoint edits, and win over a coincident quadrant; quadrants preserve point-on-curve intent plus center alignment. Line additionally persists horizontal, vertical, parallel, perpendicular, or endpoint-tangent intent. `Shift` suppresses inference, and drag inference/render work is limited to the latest sample per animation frame. The drag hot path sends the unchanged validated sketch plus a separate target instead of cloning or reparsing the full record on every sample. Ordinary drafts stream bounded exact dependent-geometry updates, dense drafts request them only after a pointer pause, and very dense drafts solve only on release; every mode keeps at most one solve in flight and one latest pending target. The viewport renders inference and applied-constraint glyphs plus authored dimension expressions. Saved sketches can be renamed from their model-tree icon or `F2` without changing geometry identity; Rename is blocked only while the same sketch draft is being edited. Solver-produced closed regions are selectable by stable boundary identity, including multiple profiles and holes, and one selected profile can drive exact new/add/remove/intersect extrusion. Automatic wake-up from visible earlier sketches and uniquely resolved coplanar model vertices, lines, circles, bounded circular arcs, full ellipses, or bounded elliptical arcs is implemented for Point and Line placement and for dragging an existing authored point. Acceptance atomically materializes one stable external reference plus the inferred relation; `Shift` suppresses the disposable candidate, and analytical drag candidates use a prebuilt spatial index instead of scanning every curve per pointer frame. Horizontal and vertical point alignment, curve quadrants, arc midpoints, and exact ellipse loci can materialize external point and curve identities without activating Use or duplicating one persisted curve reference. Non-coplanar or non-analytical model-topology wake-up, general projected geometry, curve-chain slots, ellipse-axis and offset reference measurements, remaining round and ellipse modification boundaries, guided conflict repair, and interior-intersection splitting remain open.

Extrude and Revolve can use a bounded set of profiles from one solved sketch. A normal click replaces the selection and `Shift`-click toggles another region. One-profile records preserve the existing operation contracts. Multi-profile New records are versioned separately, solve the source sketch once, build every selected analytical region transactionally, and may contain from one through the selected-profile count of positive-volume solids. Distinct target-first multi-profile Add/Remove/Intersect versions combine the canonical tools before one Boolean operation and accept only one valid positive-volume result solid, so each modifying result remains an ordinary downstream target. Revolve resolves one shared exact origin, sketch-line, or model-edge axis and orders a distinct axis source after target and support dependencies. Exact-body Revolve v7 Add/Remove/Intersect selects a stable producer/output role and consumes only that body; siblings and support remain available. Subtract v2 selects exact ordered target/tool roles, including distinct bodies from one producer, with optional tool retention. UI and additive named MCP adapters share the ordinary command and preview path. Legacy versions and tool names retain replay semantics. See [ADR-0083](../adr/0083-exact-body-revolve-and-subtract.md). Revolve v8 multi-profile New publishes one `revolve.profile.<hash>` output per separate profile solid, which downstream exact-body tools can target; merged profiles publish `result`, and a partial merge fails closed. Older multi-profile New versions keep their untargetable compound result. See [ADR-0157](../adr/0157-revolve-end-conditions-and-per-profile-outputs.md).

Blind Extrude depth is directly editable through one 3D handle aligned to the selected support frame normal. The handle and exact project-unit-aware distance field remain bidirectionally synchronized during disposable create and edit previews; symmetric mode presents half of the authored total distance on each side. Drag cancellation restores the gesture start, and only the ordinary Apply path persists the resulting feature record.

Visible earlier sketch points and analytical curves now remain as muted normal-view context during downstream sketch editing and obey model-tree visibility. Curve centers use fixed-screen crosshair controls that cannot be mistaken for duplicate geometry. **Use** promotes earlier points, lines, circles, arcs, ellipses, and elliptical arcs plus exact model vertices, linear edges, circles, circular arcs, ellipses, and elliptical arcs in the normal or persistent 3D view. Model candidates come only from visible committed bodies; normal view projects them analytically onto the active support, while orbit view samples their exact world-space definition only for display and hit testing. The persisted reference keeps a stable semantic role, unambiguous lineage, geometric signature, expected source type, and projected identities instead of renderer-local candidate IDs, samples, or coordinates. Analytical curves project exactly across non-degenerate support-frame transforms, retain stable source and projected identities, and recursively resolve earlier solved source intent through the document graph. Used geometry replaces its passive or selectable overlay with one read-only referenced presentation. When normal-view Use candidates overlap, a bounded labeled chooser commits only the graphically chosen stable source. Compatible model-backed and sketch-backed references can be replaced graphically while preserving reference, projected-entity, and constraint identities across save and reopen. A source-entity edit may leave persisted broken intent; the dependent sketch labels the missing geometry explicitly and filters replacement picks to compatible earlier-sketch candidates. Sketch support can likewise be replaced graphically with an earlier origin plane, Datum Plane, or supported planar face while preserving the complete authored sketch and one-step local undo. Constraint annotations resolve anchors from both authored entities and solved read-only projected geometry. Relations that consume a projected identity remain selectable, carry a link marker and external-relation accessible name, and use the semantic reference-context color after Finish and reopen. Normal-view **Use** also accepts B-spline and Bezier model edges whose certified cubic Bezier chain lies in a plane parallel to the sketch; the reference persists only the stable `EdgeTopoRef` and chained projected identities, recomputes from the current edge on every authoritative solve, and accepts constraints only on its two end points, while tilted, spatial, over-budget, uncertified, and other non-analytical edges fail closed (see [ADR-0158](../adr/0158-interpolating-splines-and-model-spline-references.md)). Orbit-view and passive wake-up spline candidates, general ambiguous-reference repair, and multi-link chain failure navigation remain open.

The **Spline** tool authors a smooth curve through picked points as one chain of cubic Beziers that share their through-points. Solver-enforced `tangent-join` constraints keep every interior and closing join G1 while through-points and handles are dragged, dragging a through-point carries both adjacent unfixed handles, and a solve that would leave a cusp or a collapsed handle fails that join closed. Closed splines form exact profiles for Extrude, Revolve, and Sweep and survive save and reopen. The four-click control-point tool remains available as **Bezier curve** in the same family. Curvature-continuous (G2) joins, free-form NURBS editing, and spline Trim, Split, Extend, and Offset remain unsupported. See [ADR-0158](../adr/0158-interpolating-splines-and-model-spline-references.md).

Selection-first **Pierce** is implemented for an authored point and a visible earlier-sketch line on a
different support. The orbitable picker exposes only finite lines with one exact transverse crossing, stores
stable source-line and projected-point identities, adds Coincident, and recomputes the crossing after source
edits and reopen. Parallel, coplanar, degenerate, and outside-segment cases fail closed. Curved and model-edge
Pierce remain open.

Saved-sketch visibility is browser presentation state rather than authored model intent. By default, a sketch is hidden only when a current, successfully evaluated, unsuppressed committed Extrude consumes it. The derived decision is recomputed after edit, suppression, Undo, and Redo rather than retained as a sticky effect. Manual Show/Hide choices take precedence and persist in this browser for the current document; editing temporarily shows the active sketch without erasing that choice. The model-tree header and shared `Shift+H` command toggle current saved sketches through the same overrides. Settings can turn automatic hiding off globally for this browser. The effective visibility filters analytical normal-view context and saved Three.js orbit displays without changing geometry, history, suppression, rollback, or the active draft.

The exact ellipse inference slice extends the sketch baseline above: authored full ellipses,
earlier-sketch full ellipses, and uniquely resolved coplanar model circles projected as ellipses expose
all four exact axis extrema and the complete analytical perimeter. Quadrant acceptance persists the selected
primary or secondary axis plus positive or negative side, so a later axis reversal cannot switch the intended
endpoint. Generic perimeter acceptance persists one exact Point on ellipse locus. Authored and earlier-sketch
elliptical arcs expose only their positive bounded sweep and persist one exact Point on elliptical arc locus.
Both perimeter relations are also available deliberately by selecting one point and the compatible curve and
invoking Point on curve.

Sketch fillet and Sketch chamfer treat two authored lines sharing one corner. They retain stable
line IDs and virtual-corner dimensions through construction guides, then add tangent/radius or
independent setback constraints. Disposable preview, cancel, one-step draft undo/redo and committed
sketch persistence use the ordinary sketch workflow. Collinear, branched and oversized corners fail
closed. See [ADR-0079](../adr/0079-exact-sweep-hollow-loft-and-sketch-corners.md).

## Parametric 3D features

The Primitives toolbar and command palette provide Box, Cylinder, Sphere, Cone, Torus, and Pyramid.
Sphere uses a radius and center; Cone uses a base radius, an optional top radius, height, and
optional centered height;
Torus uses a major radius and a smaller tube radius, centered on its placement origin with a Z axis.
Pyramid uses 3 to 64 regular base sides, a circumradius, height, and optional centered height.
All six support expression-aware dimensions and signed placement, disposable exact preview,
create/edit, committed undo/redo, and persisted reopening through the existing Part Design owner.
Cone v2 adds a top radius: 0 keeps the pointed apex, any other bounded value that differs from
the base builds an exact truncated cone, and a larger top radius inverts the taper. Saved pointed
cones keep Cone v1 ([ADR-0154](../adr/0154-truncated-cones-drill-points-and-datum-points.md)).
Horn and spindle tori are not supported.

Dedicated sketch-point Hole is implemented under [ADR-0048](../adr/0048-sketch-point-holes.md).
Create/edit supports graphical and keyboard center selection, one explicit solid target,
variable-aware diameter/depth, forward/reverse direction, blind or directional through-all,
exact preview, and explicit missing-point repair. Apply uses ordinary committed undo/redo.
Named `create_hole` / `update_hole` MCP tools share the same intent and draft/review path.
Native backup/reopen and STEP/STL/3MF export are covered by the Hole delivery evidence.
Hole v3 adds counterbore and countersink geometry on an exact constituent body; modeled Thread
uses its separate custom-groove contract. Hole v4 adds an opt-in drill point to blind holes: an
expression-aware included tip angle from 60 to 180 degrees (118 by default, 180 flat). Depth stays
the full-diameter depth to the shoulder, and the cone of height diameter / 2 / tan(angle / 2) is
added beyond it; counterbore and countersink are unchanged, and through-all holes take no tip
([ADR-0154](../adr/0154-truncated-cones-drill-points-and-datum-points.md)).

Datum Point places a reference point by expression-aware coordinates, at a stable model vertex, or
at the center of a circular edge. Vertex and circle-center points persist only body-bound semantic
references, follow their producer, and fail with an explicit repair diagnostic instead of rebinding
when the reference is missing or ambiguous. Points render as small selectable reference markers
with independent visibility, support create/edit, exact preview, undo/redo, native persistence and
the `create_datum_point`/`update_datum_point` MCP tools, and stay out of bodies, measurements and
export. Using a datum point as an explicit Pattern or Placement center is not yet supported.

Fillet and Chamfer schema version 1 treat all edges of one explicit solid target. The task panel
accepts a variable-aware radius or equal chamfer distance, requires the latest exact preview before
saving, and restores the same expression and target on edit/reopen. Invalid sizes preserve the
committed model. Schema version 2 adds 1–256 selected edges with graphical and keyboard picking,
explicit missing/ambiguous reference repair, committed undo/redo, and native-history persistence.
Changing the target retains old references as broken until they are removed and replaced; it never
silently maps them onto congruent geometry. See [ADR-0040](../adr/0040-selected-edge-treatments.md).

Chamfer V3 and Fillet V3 bind to an exact body, including named and multiple outputs such as
Pattern instances and Split halves, and accept edge and face targets. Chamfer V3 adds two-distance
and distance-angle modes, Offset/Tangent measurement, a tangent propagation control and direction
overrides. Fillet V3 always follows native tangent contours and adds a per-edge linear variable
radius with a durable start-endpoint rule. See [ADR-0118](../adr/0118-body-bound-directional-chamfer.md)
and [ADR-0151](../adr/0151-body-bound-variable-radius-fillet.md). Still open: curved Tangent and
directional Chamfer measurement on non-planar supports, variable radius over multi-edge tangent
chains or closed edges, non-linear radius laws, setback/corner-blend controls and partial Fillet
contours.

Path Pattern (Pattern v3) distributes copies of one exact body along a tangent-continuous sketch
path, open or closed, or a single circle. It supports fit-to-path or fixed arc-length spacing, a
start offset, keep-orientation or follow-path orientation and reverse, with viewport and keyboard
path picking, exact preview, undo/redo, native persistence and the reference body pattern MCP tools.
The seed stays in place, and instances keep the `pattern.instance.N` roles. Model-edge chains and
paths with corners are not accepted
([ADR-0156](../adr/0156-path-pattern.md)).

| Operation | P0 | P1 | P2 |
|---|:---:|:---:|:---:|
| Extrude: new/add/remove/intersect | ✓ |  |  |
| Revolve: new/add/remove/intersect | ✓ |  |  |
| Boolean union/cut/common | ✓ |  |  |
| Fillet/chamfer | ✓ |  |  |
| Mirror feature/body |  | ✓ |  |
| Linear/circular pattern |  | ✓ |  |
| Pattern along a sketch path |  | ✓ |  |
| Shell |  | ✓ |  |
| Draft faces about a neutral plane |  | ✓ |  |
| Uniform scale |  | ✓ |  |
| Thicken faces into a solid (new/add/remove) |  | ✓ |  |
| Press Pull curved faces with perpendicular planar neighbours |  | ✓ |  |
| Sweep/pipe |  | ✓ |  |
| Coil/helix and helical sweep |  | ✓ |  |
| Loft |  | ✓ |  |
| Split, delete/replace face, non-uniform scale |  |  | ✓ |
| General direct face move with neighbour extension, face delete |  |  | ✓ |
| Surface modeling |  |  | ✓ |

Draft tapers 1–256 body-bound faces of one exact solid about an origin, Datum, explicit or same-body
planar neutral plane by an expression-aware angle below 89 degrees; a face OCCT cannot draft fails
the feature instead of being skipped. Scale resizes one exact solid uniformly by a factor from 0.001
to 1000 about its bounding-box center, the origin or an explicit point. Delete/replace face and
non-uniform scale are blocked: the pinned OpenCascade WASM build lacks the face-removal modules and
`BRepBuilderAPI_GTransform`. See [Draft](draft.md), [Scale](scale.md) and
[ADR-0152](../adr/0152-draft-and-uniform-scale-features.md).

Thicken builds a solid of uniform thickness from 1–256 connected body-bound faces, outward, inward or
split across both sides, as a new body or added to or removed from the part; a thickness that reaches
a concave curvature radius fails, and a closed selection (no free boundary edge) is rejected in favour
of Shell. Press Pull version 2 moves a curved face along its normals when its neighbours are perpendicular planes and
Boolean history proves it stayed attached; planar faces keep version 1. A general face move whose arbitrary neighbours extend or trim is
blocked because the build lacks `BRepOffset_MakeOffset` and `BRepAlgoAPI_Defeaturing`. See
[Thicken](thicken.md), [Press Pull](press-pull.md) and
[ADR-0159](../adr/0159-thicken-and-curved-face-offset.md).

Shell version 2 supports open or closed cavities with expression-aware thickness and inward/outward direction. Opening faces can be toggled in the viewport or selected from the task list. Unique durable face identities survive source edits within the same exact body; missing or ambiguous identities require explicit repair. Version 1 retains strict source binding until updated. See [ADR-0076](../adr/0076-closed-shells-and-durable-opening-identity.md).
Sweep accepts exact open lines, circular arcs, cubic Bezier curves and bounded elliptical arcs with
an explicit start point and G1-compatible joins. Loft v1 preserves hole-free replay; v2 adds explicit
stable hole tracks across ordered sections. Every hole must be matched once, and crossing or
escaping inner solids fail exact preview. Section ordering and correspondence remain authored
intent. Guide curves and independent end continuity are outside v2. See
[ADR-0079](../adr/0079-exact-sweep-hollow-loft-and-sketch-corners.md). The separate
[Loft v3 native contract](../adr/0081-constrained-loft-native-patch-networks.md) adds explicit outer
correspondence, named C0 guides, and independently measured G1/G2 support-face constraints. Its bounded
kernel contract is exposed by the Loft task panel and named local/paired remote MCP create/update tools.
Matching hole-free open-segment boundaries are required; unsupported seams, unavailable exact support
faces and native convergence failures require explicit repair. Version 2 retains hollow correspondence.

[Coil](coil.md) sweeps an expression-capable circular or rectangular section along an exact right- or
left-handed helix (origin axis, datum axis, stable straight edge or explicit axis; turns or height up
to 50 turns) as a new body or Add/Remove/Intersect on one exact target body. Sweep v2 accepts the same
helix as its path for a hole-free profile placed at the helix start, normal to its tangent; planar
paths keep writing Sweep v1. Overlapping turns and sections reaching the axis fail with the minimum
pitch. Both are available in the editor and through local/paired remote MCP. See
[ADR-0155](../adr/0155-exact-helix-coil-and-helical-sweep.md).


Every feature requires:

- a stable `FeatureId`;
- typed parameters with units;
- inputs referenced through `TopoRef`/`EntityRef`;
- `active`, `suppressed`, or `error` state;
- a diagnostic message;
- a deterministic input hash;
- atomic apply and cancel behavior.

Persisted feature labels are editable through an icon-only model-tree action and `F2`. Rename uses the ordinary revisioned feature-update path, retains the stable feature ID and complete parameter/reference payload, and survives browser reload and `.vshape` round-trip.

The first sketch-driven operation implements exact new/add/remove/intersect extrusion from one stable `SketchProfileSelector` or a bounded same-sketch selector set. The semantic feature stores stable selectors, a literal or `#variable` distance `Quantity`, symmetric state, and operation intent. An origin plane, a stable planar-face `TopoRef`, or a first-class signed offset Datum Plane supplies the sketch frame. Model-face support accepts uniquely resolved oriented planar whole-result faces, including Boolean, Fillet, Chamfer, and Placement results, plus `datum.plane`; missing, ambiguous, curved, or constituent-body references fail closed. `New` has no B-Rep body dependency but may have support evaluation dependencies, while every modifying operation stores exactly one explicit terminal-feature target plus any distinct support dependency. Each rebuild solves the referenced sketch once, resolves every selector and the support fail-closed, and passes bounded transient analytical curves plus an exact right-handed frame to geometry protocol v12. The same protocol publishes rebuild-local exact vertex, linear-edge, circle-edge, arc-edge, ellipse-edge, and elliptical-arc-edge geometry for fail-closed model references without persisting transient topology IDs. The sketcher exposes those records graphically in normal and orbit views and persists only stable `TopoRef` intent. OCCT creates one or more exact prisms, combines a multi-profile tool canonically, then applies Fuse, Cut, or Common once for a modifying operation. The product supports operation and target editing, variable-driven rebuild, preview, reload, and dependency-safe deletion. Datum Plane features accept an origin plane or selected supported face, retain signed literal or `#variable` offsets, rebuild dependent sketches, render as selectable translucent reference geometry with independent visibility, and remain excluded from body ownership, project thumbnails, and STEP/STL/3MF export. Non-analytical edges publish a fitted world-space cubic Bezier chain (at most 64 segments, verified within 1e-4 mm) for planar spline references per [ADR-0158](../adr/0158-interpolating-splines-and-model-spline-references.md); additional datum construction modes and general topology repair remain open. See [ADR-0019](../adr/0019-selector-backed-new-body-extrusion.md), [ADR-0023](../adr/0023-explicit-target-extrusion-operations.md), [ADR-0024](../adr/0024-stable-planar-face-sketch-support.md), [ADR-0025](../adr/0025-first-class-offset-datum-planes.md), [ADR-0034](../adr/0034-versioned-multi-profile-feature-input.md), and [ADR-0036](../adr/0036-multi-profile-modifying-extrusion.md).

Version 8 extends Extrude to bounded profile sets from multiple saved sketches, including different support planes. Each sketch retains its own evaluated frame and extrudes along its own normal using the shared depth, direction and operation. The selected-profile field supports mouse toggling and individual removal. Missing profiles, supports or dynamic end-condition intersections fail the whole preview instead of silently omitting a tool. See [ADR-0112](../adr/0112-multi-sketch-extrude.md).

Planar support retains existing analytic frames for primitive faces, distance-based Extrusion caps, and logical datums. Other eligible faces resolve the existing stable version-0 topology signature against current exact geometry, without requiring a semantic role. The persisted selection anchor projects onto the current plane; its authored tangent stabilizes the right-handed frame through small normal changes. Extrusion sides, dynamic end-condition caps, and face-supported offset or angled Datum Planes share this resolver. No mesh face ID or OCCT face order persists, and ambiguous topology requires reselection. Constituent-body support still requires a separate body-aware contract. See [ADR-0132](../adr/0132-current-planar-face-sketch-support.md).

Exact Revolve uses one stable selected sketch profile around the sketch support frame's X or Y origin axis. It retains a literal or `#variable` angle from greater than zero through a full revolution, reuses the deterministic outer/hole profile materialization from Extrude, and passes only transient world-axis and analytical-loop data to the geometry worker. `New` creates an independent body; `Add`, `Remove`, and `Intersect` use version 7 to select one exact body role as the first ordered dependency plus distinct sketch-support and model-edge axis owners. OCCT builds one disposable revolved tool and applies Fuse, Cut, or Common for a modifying operation. The single-solid, positive-volume invariant rejects invalid, axis-crossing, disjoint, or empty results without replacing the last valid derived model. Create and edit expose operation and cycle-safe target selection with reactive preview, single-flight submission, History identity, reload, and dependency-safe deletion. Older versions remain readable with their existing replay semantics; modifying UI authoring uses the exact-body version-7 contract. Revolve v8 adds variable-aware symmetric (total angle split across the sketch plane), two-sided (independent first and second angles totalling at most 360 degrees), and reversed sweeps, plus up-to-body and body-bound up-to-face endpoints for New and modifying revolves. Endpoints bind an exact body revision, stop at the first contact within 359 degrees, and fail on stale bindings, unreachable or partially covering endpoints, or a face that is not the first contact. Edits keep their saved schema unless a v8 option is chosen. See [ADR-0157](../adr/0157-revolve-end-conditions-and-per-profile-outputs.md), [ADR-0028](../adr/0028-selector-backed-origin-axis-revolve.md) and [ADR-0030](../adr/0030-explicit-target-revolve-operations.md).

## Surface textures

Surface texture layers author non-destructive relief on an explicit body or selected semantic faces.
The task offers Noise, Ridges, Dots, Knurling, Hexagons, Wood, and locally converted grayscale images.
Projection, axis, height, U/V size and offset, rotation, direction, inversion, boundary fade, and ordered
add/replace blending remain editable. Paint and Erase restrict the region using normal-aware brush
masks. Four layers per feature, 256 by 256 custom maps, and 2,048 brush dabs per layer bound the saved
intent. Disposable preview and original/relief comparison precede one Apply transaction; Cancel
preserves the committed document, and Undo/Redo restores layers with the source model.

Native v4 retains editable V3 texture authority. STL/3MF include derived relief; STEP retains the
exact source B-Rep. Missing or ambiguous selected surfaces require repair. Sharp joins stay fixed,
and worker limits or invalid mesh/displacement produce actionable failure. Global self-intersection,
minimum wall thickness, physical fit, and print success are separate verification claims. Domain,
native, worker, and Chromium/Firefox/WebKit Apply/reopen/export checks pass.
See [ADR-0059](../adr/0059-editable-surface-texture-layers.md) and [UX flows](ux-flows.md).

Local and paired remote MCP expose bounded layer summaries and named create/update/remove proposals.
Custom maps use lossless packed 8-bit grayscale up to 256 by 256. Updates preserve omitted maps,
targets and masks and can append ordered brush dabs within the existing total limit. Native relief
preflight runs before and after manual browser review; CAD auto-apply does not cover these changes.
The same viewport preview and ordinary V3/V4 command, Undo and portable replay path are used.
See [ADR-0090](../adr/0090-owned-surface-texture-mcp-proposals.md).

## Variables and expressions

P1 includes:

- named document variables;
- arithmetic with `+ - * / ^` and parentheses;
- literals using `mm`, `cm`, `m`, `in`, `deg`, and `rad`;
- `min`, `max`, `abs`, `round`, `sin`, `cos`, and `tan`;
- dimensional checking: a length cannot be added to a dimensionless number;
- cycle detection;
- `.` as the serialized decimal separator, with localized UI input.

Arbitrary JavaScript is prohibited in documents. Native files must not be executable.

The implemented foundation is intentionally narrower: document variables have stable UUIDv7 identity, case-sensitive ASCII names, arbitrary DAG dependencies, `#name` references, unit literals, unary signs, `+ - * /`, parentheses, dimensional checking, cycle detection, revisioned add/update/remove/rename and whole-table replacement commands, persistence acceptance, interrupted-page recovery, clean save/reopen rebuild, and document-worker recovery. Revisioned project preferences select any supported length display unit (`um`, `mm`, `cm`, `m`, `in`, or `ft`) and angle display unit (`deg` or `rad`) without changing canonical millimeter/radian geometry. The preference survives reload and `.vshape` round-trip, converts derived values and new-field defaults, and makes the active unit explicit when a dimensionally known field commits a bare numeric literal. The product Variables panel provides a semantic table, an uncontrolled raw-input contract with TanStack Form integration, live resolved results in the current project unit, adjacent validation, referenced-removal protection, async single-flight Apply, and an explicit async rename mode. Rename preserves the variable UUID and atomically refactors exact references in variable formulas and project Quantity feature parameters before IndexedDB persistence and geometry rebuild. Shared state-agnostic parameter and sketch-dimension fields keep presentation independent of form state, while Box, Cylinder, Sketch Dimension, and Extrusion TanStack Form adapters preserve authored Quantity expressions, resolve literals or committed `#variables`, report adjacent dimensional/range errors, guard asynchronous double submission, and serve their owning create or edit workflow. Direct Box and Cylinder records additionally store an authored `{ x, y, z }` placement origin. Old records normalize to the world origin; new and edited records preserve signed literals or `#variables`, include resolved placement in geometry identity, and rebuild OCCT geometry at that exact position. Their create/edit tasks also provide disposable exact geometry preview and a world-space X/Y/Z translation gizmo whose movement updates the paired origin fields without committing until Apply. Non-centered height starts at placement Z, while centered height straddles it. Feature creation emits the ordinary persisted feature-add command. The interactive sketcher creates a complete transient analytical draft through pure domain operations, solves it through document protocol v17, and commits only on Finish through the ordinary sketch-add or sketch-update command. Activating an existing record restores exact entity, constraint, plane, and expression identities. Centered primitive state and placement, sketch geometry, compound line-chain Offset intent and dimensions, and extrusion selector/symmetric state are retained through edit and reload. The product Boolean/Subtract workflow selects ordered target and tool solids through a native uncontrolled select composition and separate TanStack adapter, excludes duplicate and cycle-forming inputs, persists the two dependency slots through the same add/update path, and restores them after reload. An edit task can remove a leaf feature through the ordinary revisioned destructive command; direct dependents block removal with their visible labels, and the controlled AlertDialog closes only after persistence and rebuild succeed. Referenced sketches cannot be removed until their extrusion features are removed. The removal events retain exact prior records for tamper-resistant replay, while the geometry worker prunes any native shape not represented by a successful current content hash. Every implemented mutation rebuilds only after semantic persistence, while geometry reuse compares resolved values, prepared sketch-profile content, and ordered dependency hashes. Arbitrary primitive rotation and scaling, Boolean union/common, exponentiation, functions, compound dimensions, localized authoring, declared extension refactor contributions, committed document undo/redo, and spreadsheet-style interaction remain P1 completion work. See [ADR-0015](../adr/0015-document-variables-and-dimensional-expressions.md), [ADR-0017](../adr/0017-atomic-variable-rename-and-reference-refactor.md), [ADR-0019](../adr/0019-selector-backed-new-body-extrusion.md), and [ADR-0022](../adr/0022-project-display-unit-preferences.md).

## Bodies, parts, and assemblies

| Capability | Priority |
|---|---:|
| Multiple bodies in one document | P0 |
| Visibility, color, name, material label | P0 |
| Multi-body boolean | P0 |
| Components/instances | P1 |
| Simple rigid transforms | P1 |
| Assemblies and mates | P2 |
| BOM | Implemented (assembly workspace and MCP) |
| Drawings | Implemented (projected views, auto dimensions, SVG/DXF/PDF; editor and MCP) |

## Measurement and analysis

Implemented: the Measure task reports exact volume, surface area, world-aligned bounding dimensions,
and solid count for each current body output. It uses the registered revision-bound body query,
converts metrics to project display units, supports read-only projects and bounded output paging, and
hides stale or failed results. Consumed history inputs are omitted by default; explicit earlier solid
outputs remain inspectable. Construction-plane display plates cannot be measured as solid outputs.
Named constituent roles remain distinct in selection and measurements, including the read-only
local MCP tool `model_body_measurements`. Legacy unnamed aggregates retain their original identity.
Whole-feature query clients remain compatible. Aggregate unions and printability reports are not
part of this read model. See [ADR-0041](../adr/0041-revision-bound-model-measurements.md) and
[ADR-0050](../adr/0050-constituent-body-measurements.md).

- P0: point-to-point and minimum distance, edge length, angle, radius/diameter, face area, body volume, bounding box, and center of mass.
- P0: OCCT shape validity and closed-solid checks.
- P0: mesh manifoldness, inverted/degenerate triangles, and disconnected shells.
- P1: approximate minimum wall, minimum hole/feature, overhang visualization, build-volume collision, and clearance/interference.
- P2: tolerance stack, draft analysis, material-density mass, and basic FEA adapter.

A printability warning is a heuristic, not a guarantee of a successful print.

## Import and export

| Format | Import | Export | Role |
|---|---:|---:|---|
| `.vshape` | P0 | P0 | Parametric native project |
| STEP AP242/AP214 | P0 | P0 | Exact B-Rep exchange |
| Binary STL | P0 | P0 | Mesh compatibility |
| 3MF Core | P1 in alpha, P0 for v1 | P0 | Primary printing exchange |
| SVG/DXF 2D | P1 | P1 | Editable exact Sketch curves through editor and paired MCP source review |
| OBJ (with MTL, ZIP) | P2 | Implemented | Visual mesh workflows |
| glTF 2.0 binary (GLB) | P2 | Implemented | Colored visual mesh workflows |
| IGES | P2, blocked | P2, blocked | Legacy CAD; the bundled WASM build has no IGES module |
| Proprietary CAD | Out | Out | Requires commercial SDKs or converters |

STL import creates a `MeshBody`, not a fake exact `SolidBody`. Automatic mesh-to-B-Rep conversion is not promised.

The implemented export dialog downloads successful terminal bodies as deterministic multi-object 3MF with fixed print tessellation, exact B-Rep STEP, binary STL, binary glTF (GLB) or OBJ with an MTL color library in a ZIP. GLB and OBJ reuse the 3MF print meshes, write one node/object per Part and carry Part appearance as display materials; GLB is in meters with Y up, OBJ in millimeters with Z up. Pure TypeScript writers replace the RWGltf/RWObj modules absent from the WASM build; see [ADR-0153](../adr/0153-gltf-obj-export-and-assembly-bom.md). It can also send that 3MF to a remembered OrcaSlicer, Bambu Studio, PrusaSlicer, Snapmaker Orca, or UltiMaker Cura choice through the explicitly paired local bridge in ADR-0020, with an honest download fallback. Signed bridge installers, configurable print profiles, placement, reports, and deeper slicer integration remain later work.

## Undo, redo, and history

- P0: undo/redo at user-command granularity, not per pointer event.
- P0: edit an early feature and rebuild downstream features.
- P0: suppress/unsuppress through a separate persisted History-row action, with downstream rebuild, single-flight commit, and document undo/redo (implemented).
- P1: adjacent History reorder with DAG validation, stable item identity, single-flight persistence, undo/redo, and reload retention (implemented).
- P1: compare two snapshots by feature, parameter, and geometry metrics.
- P2: branch/merge.

## Interface and accessibility

- All interface work follows the normative [Design and UX Guidelines](design-and-ux-guidelines.md) and the vertical delivery order in the [Editor experience implementation plan](editor-experience-plan.md).
- Desktop-first, minimum working width of 1024 px.
- Every core action is available through commands/shortcuts and the command palette.
- Focus indicators, semantic labels, and keyboard-operable dialogs.
- State color is reinforced with shape, iconography, or text.
- Save, export, rebuild, solver, and topology failures remain persistent and recoverable rather than toast-only.
- Application chrome targets WCAG 2.2 AA; free-form canvas-authoring limitations are documented explicitly.
- Touch/tablet authoring comes later; phones are view/export-only.
- The architecture supports localization, but alpha may ship with one language.

## Assembly motion studies

Named studies retain simultaneous joint-coordinate keyframes in the ordinary project authority. The editor supports scrubbing, reverse playback, looping, relative speed, solved pose application and JSON/CSV/point-trace export. PNG sequences use a fixed camera and download as a ZIP. The first loop solves a bounded set of poses; subsequent loops reuse those exact results. MCP exposes study authoring and sampling through the existing reviewed assembly drafts. Gear/cam links, contact response, additional mate kinds and GIF encoding remain separate capabilities. See [ADR-0113](../adr/0113-assembly-motion-studies.md).

## Engineering drawings

Create Drawing projects committed exact solids with OCCT hidden-line removal into front, back,
top, bottom, right, left and isometric views, lays them out in first- or third-angle projection on
ISO A4–A0 or US Letter/Tabloid sheets with automatic or explicit ISO 5455 scale, adds overall
dimensions, diameter callouts and an ISO 7200-style title block, and downloads deterministic SVG,
R12 DXF or vector PDF. Paired automation prepares the same files through `prepare_drawing_export`.
Drawings are derived; a per-device preset remembers dialog settings. Manual dimensions, section and
detail views and drawings stored in the project remain open. See [drawings](drawings.md) and
[ADR-0160](../adr/0160-derived-engineering-drawings.md).

## Model pictures and sampled motion clearance

Render Picture provides procedural scenes, per-body finishes, current/auto-framed cameras and PNG
output from visible committed bodies. Draft is rasterized; Standard and High use progressive
path tracing. Settings are temporary and rendering does not edit the design. Paired automation
prepares the same output as an actor-owned PNG artifact for chunked transfer. See
[ADR-0147](../adr/0147-derived-model-picture-rendering.md).

Joint Drive inspects exact distances and positive-volume intersections at bounded solved positions.
Reports show the smallest sampled gap, problematic pairs, sample spacing and incomplete states.
Show is disposable; only explicit Apply changes the saved pose. Continuous collision detection
and contact physics remain outside scope. See [ADR-0148](../adr/0148-sampled-motion-clearance.md).

## Modules, extensions, and automation

The microkernel, extension, and automation boundaries are designed during Phase 0. [Local declarative UI plugins](ui-plugins.md) now provide explicitly installed commands and isolated calculator panels under [ADR-0109](../adr/0109-local-declarative-ui-plugins.md), without document or executable package access. Installed [recipe commands](../adr/0163-local-design-recipe-plugins.md) reuse the isolated script runner. SPK-006 accepts only a reduced extension sandbox boundary. General third-party controllers remain post-alpha until the production modeling, memory, document, and recovery gates pass. The first local MCP slice passes its pairing and real-client draft/preview/commit gate under [ADR-0043](../adr/0043-local-stdio-mcp-browser-session.md). Its original nine tools cover model information, drafts, box and all-edge fillet authoring/correction, preview, review/commit, discard, and export. [ADR-0044](../adr/0044-local-mcp-cad-authoring-and-inspection.md) adds sketch/Extrude/Revolve creation and editing plus bounded feature/sketch inspection, bringing discovery to seventeen tools. [ADR-0045](../adr/0045-local-mcp-variables-and-chamfer.md) adds variable inspection and mutation, all-edge Chamfer creation/editing, and variable expressions for treatment sizes, bringing discovery to twenty-five tools. [ADR-0046](../adr/0046-local-mcp-selected-edge-inspection.md) adds rebuild-bound edge inspection and selected Fillet/Chamfer authoring/repair, bringing discovery to twenty-six tools. [ADR-0047](../adr/0047-local-mcp-draft-inspection.md) adds owned draft tree/entity/variable/edge inspection, bringing discovery to thirty tools and enabling source creation plus selected treatment repair before one approval. Full CAD tool coverage and packaged release gates remain open.

| Capability | Priority | Completion condition |
|---|---:|---|
| Stable built-in feature and command registries | P0 | Core types use owned identifiers and registry metadata without a public plugin runtime |
| Cohesive first-party module descriptors | P0 | Sketch, part-design, exchange, print-analysis, and measurement ownership is explicit and acyclic without a package-per-feature requirement |
| Automation-ready query and command contracts | P0 | Bounded revisioned views, machine-readable schemas, drafts, previews, revision preconditions, cancellation, and actor provenance pass domain tests |
| Preserve extension locks and unknown feature payloads | P0 | `.vshape` can open, inspect, and re-export safely without executing or installing code |
| Restricted-mode document open | P1 | Missing or disabled extensions preserve the document and visibly block affected DAG nodes |
| Deterministic parametric feature modules | P2 | Accepted no-import WebAssembly seam gains a modeling ABI, hard memory policy, exact document locks, and recovery rebuild |
| Local declarative UI plugins | Implemented, experimental | Manual install/review, immutable packages, isolated calculator panels, disable/remove and bounded browser-local persistence |
| Local design recipe plugins | Implemented, experimental | Package a script or recorded macro, inspect installed commands, validate geometry and apply in one undoable step |
| Capability-based executable workspace extensions | P2 | Declarative and opaque iframe contributions pass; any executable controller requires a stronger isolation design |
| Compute and codec modules | P2 | Dedicated worker/WASM host passes hostile-input and termination tests |
| Local or self-hosted package catalogs | P2 | Immutable package retrieval, integrity verification, and offline retention pass |
| Official public marketplace | P2 | Publisher governance, review, signing, revocation, abuse, and update policy exist |
| Local MCP attachment | Implemented | Native stdio attaches to the open desktop editor; browser development retains explicit local pairing. Both retain bounded resources, review, cancellation and provenance. |
| Project AI chat | Implemented | Desktop ACP subprocesses reuse the person's explicit MCP approval policy; browser direct API calls require manual Apply. Both use the existing project session without a hosted AI worker or VibeShape proxy. |

Extension rules:

- Parametric feature modules have no network, time, randomness, DOM, file, storage, clipboard, or raw-kernel access.
- Interactive extensions cannot mount React components into the application tree or mutate application state directly.
- For parametric extension features, exact package versions and integrity hashes are part of document and feature identity. Calculator and recipe plugin installations remain separate from projects.
- Updates, permissions, installation, and enablement are always explicit and reversible.
- Opening a project never executes embedded code or silently retrieves a missing extension.
- Extension commands follow the same preview, busy, double-activation, validation, cancellation, undo, localization, and accessibility contracts as built-in commands.
- First-party modules share contribution and command semantics with extensions without pretending trusted kernel services are optional packages.
- MCP uses the same command path, exposes no generic execution tool, and never grants an extension additional authority.

See [Extension architecture](../architecture/extensions.md), [Automation and MCP architecture](../architecture/automation-and-mcp.md), [ADR-0012](../adr/0012-capability-based-extension-platform.md), and [ADR-0013](../adr/0013-microkernel-modules-and-mcp-automation.md).

Registered Box, Cylinder, Cone, Sphere, Torus and Pyramid primitives have named MCP create/update
tools with authored quantities and placement (Cone accepts an optional top radius); legacy Box
creation keeps its millimeter shorthand.
Feature/sketch removal, explicit feature suppression and project rename use their existing
registered domain commands in owned drafts. Dependencies block removal without cascading;
supported CAD lifecycle changes use an existing explicit auto-apply grant; project rename retains
manual browser review. Unknown, extension and import feature targets remain outside the CAD grant.
They retain normal replay, Undo/Redo and persistence. See
[ADR-0088](../adr/0088-named-primitive-and-lifecycle-mcp-commands.md) and
[ADR-0099](../adr/0099-complete-session-cad-auto-apply.md).

Extrusion v6 adds through-all, up-to-body, and planar up-to-face termination, signed start offset,
and signed draft from the shifted sketch neutral plane. Add/Remove/Intersect select one exact
body output. End supports retain their captured content hash; changed, missing, ambiguous,
unreachable, or partially covering endpoints block the preview. Up-to-face validates the selected
finite planar face. Extrusion v7 separately adds exact finite curved-face endpoints using native
CUT history and complete cap coverage; partial or neighboring boundaries fail closed. The editor
and additive face-extent MCP tools retain v7 during planar endpoint edits and require manual
review for upgrades. See [ADR-0094](../adr/0094-finite-curved-face-extrusion.md). Hole v3 adds exact counterbores and countersinks
with expression-aware recess dimensions and included angle. Thread v2 adds shared selected/authored
axes and a tested 20-turn single-start budget while preserving the 16-turn multi-start and v1
bounds. See [ADR-0078](../adr/0078-extrusion-end-conditions-and-fastener-recesses.md).

## Explicitly deferred

- Executable third-party extensions and a public marketplace until the SPK-006 production follow-ups and stable command/feature contracts pass.
- Real-time multi-user editing.
- Direct G-code delivery to printers.
- Unbounded AI CAD execution without deterministic commands, a draft/preview boundary, pairing, and sandboxed authority.
- Full generative manufacturing-method search and automatic parametric CAD reconstruction.
- Claims of complete compatibility with Onshape, FreeCAD, or SolidWorks.

Authored endpoint identities determine traversal direction. The profile must pass through the path start
and be normal to its analytical tangent; singular curves and non-G1 joins fail closed before OCCT.

Named local and paired remote MCP sketch inspection now returns exact-revision native SolveSpace
status, DOF, conflicts, solved authored coordinates/radii and stable profile selectors through
`model_sketch_solution` and `draft_sketch_solution`. These disposable reads preserve authored
intent and use bounded section paging; see [ADR-0085](../adr/0085-disposable-solved-sketch-inspection.md).

## History dependency inspection

Feature and sketch action menus offer **Inspect dependencies**. **Used by** shows direct consumers;
**Depends on** shows upstream inputs. **Include indirect links** traverses the same validated domain
graph and reports shortest hop distance. Suppressed operations remain included. Inspection reads
saved intent without rebuilding or changing the model; it works when geometry has failed.
Selecting a related item closes the inspector, reveals and focuses its exact History row, and
projects selection onto available geometry without opening an editor or changing saved intent.

Local/development and paired remote MCP expose the same semantic query as `model_dependencies`,
bound to a committed revision and stable feature/sketch entity. Pages contain up to 100 entries,
with explicit totals and `nextCursor`. Invalid graphs fail rather than implying no dependents;
opaque feature semantics report partial coverage. Variable usage, assembly constraints and deletion
eligibility remain separate. See the [inspection workflow](../../.agents/skills/vibeshape-inspection/SKILL.md).

## Variable usage inspection

Saved variable rows offer **Where is #name used?** inside the Variables dialog. The inline inspector
shows direct formulas, typed feature parameter locations and sketch dimensions, with an option to
include indirect consumers through other variables. Results identify each expression, exact
parameter path and stable sketch constraint where applicable; suppressed parameters remain visible.
The saved revision is explicit, and inspection preserves unapplied table edits.

Local/development and paired remote MCP expose the same bounded query as `model_variable_usage`,
using a stable variable ID, exact revision, optional transitive traversal and cursor pagination.
Unreadable expressions report partial coverage. Arbitrary strings and geometry-only downstream
dependencies are outside its expression scope; this does not establish deletion eligibility.

## Editable FDM features

The Model FDM tools panel and local/paired remote `create_fdm`/`update_fdm` draft commands implement twelve editable exact-geometry kinds, including Web/Rib, reliefs, teardrop holes, fit and fastener pockets, enclosure joints, sacrificial supports, and calibration coupons. See [Editable FDM features](fdm-tools.md) for targeting, units, bounded wall extension/plane termination, ownership, and process limitations. Metric thread size presets select diameter/pitch while retaining custom groove parameters; STL/3MF quality controls affect export tessellation only.

## Parameter templates and print readiness

[Customizer](customizer.md) exposes selected variables as grouped sliders with bounded canonical
ranges and named numeric configurations. Metadata and presets travel with native projects; each
apply uses the existing variable-table transaction and one Undo step.

[Print readiness](print-readiness.md) adds orientation-aware overhang shading and approximate
ray-measured wall thickness before export. Unknown, open, invalid or incompletely sampled meshes
are reported explicitly. Opt-in radial print clearance uses the ordinary `#tolerance` variable and
explicit Hole/Thread preset actions; it does not rewrite existing features automatically.

Fillet failures may report a smaller radius that was actually rebuilt and validated for the same
edge scope. The requested feature still fails until the user explicitly changes it. The suggestion
is not a maximum-radius claim and is shared by the editor and automation diagnostics.

[Scripts and macros](scripts-and-macros.md) export supported modeling History as TypeScript recipes,
execute explicitly requested TypeScript in an isolated QuickJS worker, and record new History
identities for replay. Apply expands validated results into ordinary editable features in one saved
transaction; source is downloadable and is not an associative procedural feature. The exact-revision
read-only `export_design_recipe` is available through local and paired remote MCP. Unsupported assets,
topology and preservation-sensitive metadata refuse recipe export explicitly.

F3D source import uses bounded archive/record decoding and the ordinary source review transaction.
Faithfully supported constants/sketches/operations become editable records; validated recovered
solids become exact fallback imports. Unsupported or omitted semantics are reported before Apply.
See [ADR-0145](../adr/0145-bounded-f3d-source-import.md) for the conservative mapping boundary.

## Modeling and print preparation in the editor

- [Hole patterns](hole-patterns.md) support up to 100 instances with editable pitch and angle.
- [Subtract](boolean-clearance.md) accepts an optional per-side tool clearance.
- [Fusion recovery](fusion-recovery.md) reconstructs supported solids as editable copies.
- [Gridfinity](gridfinity.md) generates open bins, divided trays and baseplates.
- [Print plates](print-plates.md) preserve named layouts in a project and export one plate per 3MF.
- [Controls](navigation-controls.md) store mouse and keyboard preferences locally and connect to a SpaceMouse through WebHID.
