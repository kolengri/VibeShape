# Geometry and parametrics

## Source of truth

The semantic document is the source of design intent. Its document dependency graph relates sketches and features, while the parametric **feature graph** retains B-Rep evaluation and body-input authority. Every accepted document command and replayed event now validates the resulting cross-kind graph before publishing a snapshot. Legacy schema-version-0 snapshots receive a deterministic, dependency-safe transient History order for this validation; the order is not persisted until the versioned History migration is complete. B-Rep is the computed exact body state; the triangle mesh is a derived visualization and manufacturing state.

```mermaid
flowchart LR
    PARAM["Variables + parameters"] --> SKETCH["Constrained sketches"]
    SKETCH --> DAG["Feature DAG"]
    DAG --> BREP["OCCT B-Rep bodies"]
    BREP --> MESH["Tessellation"]
    MESH --> VIEW["Viewport"]
    MESH --> CHECK["Print analysis"]
    BREP --> STEP["STEP"]
    MESH --> MF["3MF / STL"]
```

Parametrics cannot be reconstructed from a mesh, and a visually correct mesh is not proof of a valid solid.

## Geometry conventions

- Right-handed coordinate system with **Z up**.
- Internal document length unit is **millimeter**.
- Domain serialization stores angles in radians, while retaining explicit input-unit metadata.
- Calculations use `float64`.
- The tolerance policy is centralized and versioned.
- UI code never compares geometry with `===` or an arbitrary epsilon.
- Imported units are converted explicitly and recorded in the import report.

The implemented quantity schema v0 covers length, angle, and scalar dimensions. Length source values in `um`, `mm`, `cm`, `m`, `in`, or `ft` normalize to millimeters; `deg` and `rad` normalize to radians; scalar values retain unit `1`. Every record carries strict source metadata that must recompute to the canonical finite value, and negative zero is normalized before serialization. Document-variable and expression schema v0 evaluates unit literals, `#name` references, unary signs, `+ - * /`, and parentheses with dimensional checking and cycle detection. Box and cylinder handlers resolve expression-bound quantities before validating their positive `1,000,000 mm` limit. Authored source remains in the semantic document; only the resolved canonical value enters geometry identity. Revisioned project preferences select the display and bare-input length and angle units without changing canonical values, geometry identity, tolerances, or existing expressions. Rich functions, exponentiation, compound dimensions, localized numeric input, and tolerance-aware UI stepping remain separate versioned work under [ADR-0015](../adr/0015-document-variables-and-dimensional-expressions.md) and [ADR-0022](../adr/0022-project-display-unit-preferences.md).

Initial tolerance goals, subject to spike validation:

| Parameter | Initial value | Purpose |
|---|---:|---|
| Modeling linear tolerance | `1e-7 mm` or kernel default | Exact operations; never reuse blindly for meshes |
| Sketch solve tolerance | `1e-6 mm` | Constraint residuals |
| Angular tolerance | `1e-8 rad` | Parallel and perpendicular checks |
| Display chord tolerance | Adaptive, default `0.05 mm` | Viewport mesh |
| Export chord tolerance | Profile-driven, default `0.02 mm` | STL and 3MF |

These values are hypotheses. Excessively small tolerances reduce robustness and must be calibrated against the model corpus.

## Feature evaluator

Every feature is a declarative, pure-like record:

- `id`, `kind`, and `schemaVersion`;
- `parameters`;
- `inputs`;
- `references`;
- `suppressed`;
- optional user label and metadata.

The evaluator returns:

- zero or more output bodies;
- OCCT operation history where available;
- generated semantic roles;
- `TopoSignature` values for faces, edges, and vertices;
- validation metrics;
- typed diagnostics;
- content hash.

Scale, Placement, and Mirror transform copies and preserve the source geometry. The worker
reuses validity and volume across consecutive calls to these operations. Other features and
native consumers such as sectioning invalidate this evidence before accessing the registry
because OCCT may change shared subshape tolerances in place. Standalone inspections always
measure fresh values. The adapter owns copy and lifetime boundaries for mutable OCCT objects.

Solid occurrences and unique subshape counts remain separate checks. Edge-to-face adjacency
is indexed within each topology snapshot and never reused as persistent identity.

### Named body outputs

Geometry protocol 15 and canonical content identity version 1 bind an optional named body role to
each ordered dependency hash. Version 0 keeps its previous canonical bytes and whole-result input
semantics. Both the transport and the directly invoked geometry engine validate matching roles and
hashes before native lookup; a cached downstream result cannot bypass an unavailable source.

The native registry owns a root shape and explicitly declared output shapes. A successful single-solid
feature publishes `result` as an alias of its root, except Datum Planes and Datum Points. Multi-solid aggregates expose
no invented constituent roles. Explicit role lookup never falls back to the aggregate. Native wrappers
have one owner, aliases are disposed once, and failed cleanup invalidates readable entries while
retaining failed wrappers for recovery. Health counts include every live owned wrapper.

Hole feature version 2 persists a strict version-0 body reference (`featureId`, `outputRole`). Its
selected producer must match the first scheduling dependency. The application projects the authored
role into canonical input identity; dropping or substituting it fails validation. Hole version 1 keeps
its existing format. Sketch support on the same producer is supported only for `result`; a distinct
support dependency remains a whole-result input. Resolving a constituent target and whole support
through one dependency slot fails closed.

Hole version 4 adds a blind-only included `tipAngle` (60–180 degrees, radians in content). Depth is
measured to the full-diameter shoulder and the worker revolves one exact cylinder-plus-cone
meridian of total height `depth + diameter / 2 / tan(tipAngle / 2)` per center; a flat 180-degree
point keeps the version-3 cylinder cutter. Cone version 2 adds `topRadius` and revolves an exact
trapezoid meridian; a zero top radius keeps the version-1 triangle. See
[ADR-0154](../adr/0154-truncated-cones-drill-points-and-datum-points.md).

Successful geometry carries a derived body catalog. A single-solid producer publishes one `result`
entry sharing its root mesh buffers; Datum Planes, Datum Points and legacy multi-solid aggregates
publish an empty catalog. Nonempty catalogs contain at most 256 unique roles, each a valid positive-volume single
solid, and cover every root solid.

Document protocol 20 carries these catalogs. The document worker clones complete geometry before
transferring deduplicated root/body mesh buffers, retaining reusable state. The application terminal
body projection consumes only an explicitly selected role, preserving siblings and sources of failed
or suppressed consumers. STEP/STL/3MF export uses that projection; 3MF responses must match both
producer and output role. Legacy results without catalogs retain whole-result export behavior.

The web viewport, body tree, and exact preview use the same terminal-body projection. Display and
picking identity includes both producer and output role; sibling face IDs cannot alias one another.
Authored-part inspection reuses the validated geometry projection of each immutable rebuild record.
Repeated selection and hover reads do not revalidate or copy its topology polylines; replacement
records still pass the complete schema. The weakly keyed projection follows the source record's
lifetime and does not reuse geometry merely because a feature ID or revision matches.
Body selection is distinct from face selection and active feature editing. Missing selected or hovered
roles are cleared without falling back to another body. Preview styling preserves unchanged siblings.
Legacy outputs with no declared roles retain whole-result selection. Until body-bound topology
references are versioned, constituent face support authoring rejects non-`result` roles; the explicit
single-result alias must also be declared before root support can be used.

The measurement panel and local MCP body measurement query also preserve exact roles. They share
terminal-body consumption with rendering and export, retain legacy aggregate identity, and expose
historical outputs only when explicitly requested. Whole-feature measurement clients remain
compatible; see [ADR-0050](../adr/0050-constituent-body-measurements.md).

### Pattern display budget

Linear, circular and path patterns use the independent outputs described in
[ADR-0049](../adr/0049-constituent-body-identity-and-solid-patterns.md). Each evaluation
allows up to 256 MiB of display buffers across all instances, including the seed.
[The worker](../../packages/geometry-worker/src/occt-mesh.ts) charges 24 bytes per vertex
(position and normal) and 16 bytes per triangle (indices and face ID). It reserves four
copies for the named outputs, their combined mesh and the document transfer of both.
This leaves 64 MiB for the sum of the individual meshes.

On a cache hit, the worker can reuse each copy's rigid transform and native face mapping.
The exact output wrapper is the weak key. Each evaluation gets a fresh budget and
tessellates the seed again at the requested quality. It projects only when the mapped
faces still match the output topology. Operations that may modify their dependencies
and external borrows invalidate the mapping. Missing history falls back to native meshing.

Projected copies reserve space before allocating their arrays. Native tessellation,
including cache hits and projection fallback, reserves each face before reading its data
into JavaScript. An overrun fails the evaluation before replacing the previous exact result.
A saved pattern above the limit can fail to rebuild even when its count is valid. Reduce
the count or simplify the source body. The worker does not lower mesh quality to fit.

This accounting excludes temporary arrays, transform bases, native geometry, topology,
GPU resources, other features and history. Measure those separately when qualifying a device.
See the [calibration and recovery checks](../local-release-candidate.md#pattern-limit).

## Sketch representation

Sketch schema v0 stores analytical entities, not sampled polylines:

- point `(x, y)`;
- line segment;
- circle;
- arc;
- exact full ellipse through three stable axis points;
- exact elliptical arc through stable center, axis, start, and end points; B-spline later;
- construction flag;
- constraint records referencing entities and sub-elements;
- dimensional constraints linked to variables or expressions.

The implemented document record binds each sketch to one immutable origin plane (`xy`, `xz`, or `yz`), uses stable UUIDv7 identities for sketches, entities, and constraints, and caps one document at 256 sketches. A sketch accepts at most 4,990 authored entities and 10,000 constraints; the entity limit reserves the remaining native capacity for the workplane and projected axes. Entity-reference compatibility is validated in the pure domain before a command can create an event. Add, update, and remove use the ordinary revisioned command path and retain exact prior records for tamper-resistant replay.

The solver receives normalized parameters and constraints and returns solved coordinates, degrees of freedom, residuals, and stable conflict IDs. Length and angle dimensions reuse the document Quantity grammar, so a constraint can retain an authored expression such as `#width` while the worker sends only a dimensionally validated canonical value to SolveSpace. The committed document does not store native handles or require solved coordinates for recovery; a solver-version change or worker replacement triggers a fresh solve from semantic state.

ADR-0014 selects the pinned SolveSpace v3.2 subset behind a Zod-validated flat typed-array ABI. Native execution is stateless per solve: parameters, entities, constraints, scalar values, and dragged handles are copied in; solved values, normalized status inputs, residual, and failed constraint handles are copied out. No SolveSpace or C++ pointer is stored in the document or exposed to UI code. Horizontal and vertical dimensions project against immutable sketch axes, concentric constraints share coincident centers, and radius input is converted to the native diameter equation. Primary- and secondary-axis ellipse diameters retain authored axis identity and compile to native point-to-point distances from the center to the corresponding axis endpoint at half the authored diameter. A full-ellipse Quadrant record retains the selected primary or secondary axis and positive or negative side. The adapter seeds that exact branch and compiles one solver-private trammel locus plus one selected-axis equation: four auxiliary entities, four parameters, and six native constraints all map back to the single authored constraint identity. A generic Point on ellipse record reuses the same exact solver-private trammel locus without the selected-axis equation: four auxiliary entities, four parameters, and five native constraints map to its one authored identity. ADR-0029 adds distinct Point on elliptical arc intent: it reuses the five-equation trammel, adds one private oriented-chord half-plane equation and slack parameter, maps all six equations to one authored identity, and validates the solved positive parameter sweep fail-closed.

`@vibeshape/sketch-solver` now compiles the production record to that ABI. Stable IDs become ephemeral handles for one solve and map the result back to stable point, circle, and constraint identities. A continuation carries the prior solved values plus source revision; matching values replace authored guesses before the next solve, and explicit drag targets replace continuation values last. External point, line, circle, arc, ellipse, and elliptical-arc inputs are resolved by the document worker before compilation. Curve references persist source type, projected type, one stable projected entity ID, and stable role-ordered point IDs. The application computes the exact affine map between orthonormal support frames: non-degenerate round curves remain round or become ellipses, ellipse axes are decomposed analytically, reflections preserve the intended arc segment, and rank-degenerate or type-changing rebuilds fail closed. When an earlier source sketch has its own references, the worker recursively resolves and solves that source through one request-scoped cache; document-graph ordering makes the chain acyclic and deterministic without persisting disposable solved coordinates. A semantic line-chain Offset owns one signed Quantity, ordered source/offset line pairs with stable direction scales, and both endpoint pairs for an open chain. The adapter emits one native parallel and signed point-to-line distance per line pair plus two absolute endpoint distances for an open chain; all emitted handles map back to the one stable constraint ID. The adapter alone reverses SolveSpace's point-to-line sign convention so domain geometry, pointer preview, authored expressions, and solved coordinates share one orientation. Document protocol v17 keeps solving inside the existing document worker and requires the exact rebuilt document, revision, and generation. It can solve either the committed record or a complete schema-valid request-owned draft with the same requested sketch identity; variables remain committed authority and the draft is never persisted or retained by the worker. A recoverable solve failure replaces the worker, rebuilds the last successful committed snapshot, and retries once. The browser bundle contains the exact reviewed module (`60c8714fbd5d94a50bdfcde7bd1658cfb2a180ad44be124997905ece7be545c7`) and WASM (`4f11c532844b963910bf9bf5aebabe67aed7926d1307195cc2d4fcc9f06dee82`) outputs and verifies both SHA-256 values before normal repository checks.

Selection-first line Pierce reuses that worker-owned external-point boundary. The semantic reference stores
the earlier sketch, source line, and stable projected point identities. Before each solve, the worker
intersects the current solved finite world-space line with the target support and supplies the exact fixed
point to SolveSpace; Coincident then attaches the authored point. Parallel, coplanar, degenerate, non-finite,
and outside-segment sources fail closed instead of persisting derived coordinates or display samples.

## Sketch profiles

Elliptical Arc is a first-class analytical entity. Because SolveSpace has no native ellipse locus,
each visible endpoint is constrained by a solver-owned Archimedes-trammel construction composed of
native points, lines, point-on-line, equal-length, and parallel equations. Auxiliary identities do
not enter the document or protocol. Profile extraction computes exact endpoint connectivity, area,
bounds, intersections, and sampled perimeter, while extrusion transports validated on-ellipse
endpoints and preserves axis handedness, authored sweep, major/minor-axis selection, and reversed
hole traversal when creating the OCCT edge.

After every valid solve, the implemented pure topology builder:

1. Collects non-construction analytical lines, circular arcs, circles, full ellipses, and elliptical arcs from stable solved identities.
2. Sorts curves by stable entity ID and snaps endpoints within `1e-7 mm`.
3. Rejects coincident overlaps and curves with unsplit interior intersections.
4. Builds a planar half-edge graph and extracts positive closed loops.
5. Computes analytical area and perimeter, then determines outer, hole, and island nesting.
6. Returns strict protocol-v11 derived data or bounded diagnostics for invalid values, budget overflow, degenerate entities, duplicates, intersections, and open chains.

One extraction accepts at most 2,000 non-construction curves and 2,000 diagnostics. Output loop and profile indices are transient response ordering, never persistent model identity. Domain selector schema v0 stores the stable owning sketch plus canonical outer and hole boundary entity-ID sets. Its pure resolver survives transient index reordering and fails closed with `missing` or `ambiguous` when the selected boundary no longer resolves uniquely. The real-browser worker fixture solves a `#width` by `#height` rectangle and returns one `360 mm²`, `84 mm` profile. The product editor uses pure domain operations to build a complete transient Point/Line/Midpoint Line/corner Rectangle/Center Rectangle/Aligned Rectangle/Centered Aligned Rectangle/center-point and three-point Circle/Center-point Ellipse/center-point, three-point, and Tangent Arc/Straight Slot/Centered Slot/selected-line Slot sketch with stable identities, solves that draft through document protocol v18 without publishing a document revision, and commits exactly once through the ordinary revisioned sketch add or update path on Finish. A full ellipse stores a center plus two stable axis endpoints. Because SolveSpace has no native ellipse entity, compilation creates two solver-owned line segments over those authored points and one internal Perpendicular constraint with no semantic constraint identity; exact SVG, profile, protocol, and OCCT consumers continue to treat it as one analytical ellipse. Moving either visible axis point changes the corresponding radius while the internal equation preserves orthogonality. Full ellipses and elliptical arcs accept independent variable-ready Primary axis diameter and Secondary axis diameter constraints; their canvas labels anchor at the corresponding visible endpoints. Full-ellipse Trim converts the retained complement to an elliptical arc, full-ellipse Split creates two complementary analytical arcs, and elliptical-arc Trim, Split, and Extend preserve the retained identity against bounded line intersections. Complementary arcs share stable axis and endpoint identities; the SolveSpace adapter emits each hidden axis and endpoint locus only once, avoiding redundant equations. Round and ellipse modification boundaries remain follow-up work. A center rectangle stores one center point, four non-profile construction spokes, horizontal and vertical outline intent, and one nonredundant opposite-spoke equal/parallel pair; the other diagonal relationship follows from the axis-aligned rectangle and is not duplicated as an over-constraint. Aligned Rectangle derives a signed perpendicular offset from the third pick and stores explicit perpendicular and parallel intent instead of depending on initial coordinates. Centered Aligned Rectangle derives four corners from a center, symmetric half-axis, and signed perpendicular half-width; one construction axis plus midpoint constraints attach the center and both opposite side midpoints to the analytical outline. Each Slot variant persists one construction centerline, two side lines, and two analytical semicircular arcs. Straight Slot authors the centerline directly, Centered Slot adds midpoint symmetry, and selected-line Slot converts exactly one existing line to construction geometry. Shared end points and analytical arc centers/radii imply tangent end caps and equal radii; one boundary-parallel constraint is the minimal nonredundant solver intent. Three-point Arc computes a circumcenter from two stable endpoints and a transient point-on-arc pick, rejects collinear input, and orders its endpoint references so the existing positive-sweep arc schema passes through the authored third position without a schema migration. Tangent Arc derives its analytical center from a referenced line endpoint and tangent direction, reuses that stable endpoint, and persists the existing line-arc tangent constraint. Offset adds the protocol-v16 compound constraint; the other listed tools reuse existing sketch records. Pure automatic inference ranks existing points, bounded segment intersections, segment midpoints, point-on-line projections, and line direction candidates deterministically. Accepted midpoint, point-on-line, horizontal, vertical, parallel, perpendicular, and tangent candidates become ordinary stable constraints; existing-point placement reuses identity, while point dragging records a coincidence only at release. The viewport excludes the dragged point and its incident lines from candidates, coalesces raw pointer samples before inference, and keeps intermediate drag state outside the semantic document. Per-frame solves reuse the unchanged schema-valid sketch and pass the latest stable-ID drag target separately, avoiding full-record cloning and Zod parsing in the pointer hot path. The application session exposes both transient and committed solves through the same rebuilt document-worker port used for geometry and export, so the accessible orthographic SVG presents exact-revision live geometry, conflict identities, and stable selectable regions without persisting solver output.

The first selector consumer is extrusion. The semantic feature persists one stable selector or a canonical bounded selector set (same-sketch in versions 3–7; multi-sketch in version 8), distance `Quantity`, symmetric flag, and operation intent; it does not persist solved coordinates, native geometry, or transient profile indices. `New` has no B-Rep body input, while Add, Remove, and Intersect store exactly one explicit target-feature dependency. A sketch may additionally reference a planar support face through a stable `TopoRef`; its owner is an evaluation dependency but is excluded from terminal-body ownership. Before canonical geometry hashing, the document worker resolves distance and angle variables, solves each referenced sketch at most once, resolves every selector and the support fail-closed, derives an exact right-handed world frame from origin-plane semantics or a uniquely resolved oriented planar support, and materializes exact analytical line, arc, circle, and ellipse loops from stable solved entity IDs. Geometry protocol v12 independently validates this bounded transient content, positive perpendicular ellipse axes, ordered content references, support dependency, frame, and rebuild-local exact vertex, linear-edge, circle-edge, arc-edge, ellipse-edge, and elliptical-arc-edge reference geometry. The geometry worker maps local sketch coordinates through that frame, constructs exact OCCT edges, wires, and faces, and creates exact prisms or revolutions with deterministic temporary ownership. Multi-profile Extrude and Revolve tools are combined in canonical selector order before one Fuse, Cut, or Common operation; modifying results must contain exactly one valid positive-volume solid, while multi-profile New retains its bounded one-to-many exception. Revolve resolves one exact shared origin, sketch-line, or model-edge axis and keeps a distinct model-edge source after target and support dependencies. Extrusion chooses the longer authored ellipse axis as OCCT's required major radius while preserving the authored 3D axis direction. Identical prepared content and ordered dependency hashes reuse successful geometry even though selector preparation runs for every document rebuild. Start and end Extrusion caps receive semantic roles, and a uniquely attributable side receives `extrusion.side.<SketchEntityId>`. The Chromium corpus proves the `3,600 mm³` prism plus exact Add, Remove, and Intersect volumes and bounds against a box target, an exact `π × 5 × 10 × 12 mm³` ellipse prism with semantic caps, side, mesh, ownership, and disposal, an independently colored new body extruded from a selected Box face, and target-first multi-profile Extrude and Revolve create/edit/reopen flows. Create and edit forms publish a debounced, schema-valid draft into an isolated ephemeral document-worker session, reuse the production preparation and OCCT path, ignore stale results, and never mutate the authoritative document or worker. Each draft change clears the previous preview acknowledgement; feature submission remains unavailable until the latest exact candidate succeeds, so a loading, invalid, or failed preview cannot be persisted as semantic intent. Terminal meshes whose content hashes differ from committed geometry render with non-selectable preview appearance. Extrude v8 retains each selected sketch’s resolved frame, evaluates the shared extent relative to each normal, and includes every sketch/support in its semantic dependency and cache identity. Dynamic ends resolve independently per frame and fail the whole feature if any region cannot terminate. Revolve retains its one-sketch restriction; general support repair and interior-intersection splitting remain later increments. Revolve v8 resolves symmetric, two-sided, and reversed angles into one directed sweep: the worker rotates the exact profile face to the interval start and calls `BRepPrimAPI_MakeRevol` once per profile. Up-to-body and up-to-face sweep an overlong 359-degree tool, cut it by the endpoint body, and keep the unique component with the complete start cap and no overrun cap; up-to-face also requires every new face to lie on the strictly resolved selected face. Multi-profile New v8 publishes one merged `result` or one `revolve.profile.<hash>` output per separate profile solid (named by its complete outer boundary), cached and restored together by role. Endpoint caps are matched as half-planes on the profile's side of the axis. See [ADR-0157](../adr/0157-revolve-end-conditions-and-per-profile-outputs.md). See [ADR-0112](../adr/0112-multi-sketch-extrude.md). See [ADR-0018](../adr/0018-deterministic-sketch-profile-extraction.md), [ADR-0019](../adr/0019-selector-backed-new-body-extrusion.md), [ADR-0023](../adr/0023-explicit-target-extrusion-operations.md), [ADR-0024](../adr/0024-stable-planar-face-sketch-support.md), [ADR-0034](../adr/0034-versioned-multi-profile-feature-input.md), [ADR-0036](../adr/0036-multi-profile-modifying-extrusion.md), and [ADR-0037](../adr/0037-multi-profile-modifying-revolve.md).

Current whole-result planar faces, including Boolean, treatment and placed results, are valid sketch
and datum supports under [ADR-0132](../adr/0132-current-planar-face-sketch-support.md). Preserve known
analytical frame conventions; otherwise resolve the persisted reference against current exact
topology and project its authored anchor onto the uniquely resolved oriented plane. The stored
signature centroid supplies the anchor when no explicit near-point exists. New selection references
do not invent explicit intent from that same signature, so exact face precedence remains available
for adjacent coplanar lands. This derived geometry is threaded through display, solving,
external-reference projection, datum preparation and downstream features, never persisted in place
of semantic intent. Missing, duplicated, non-planar and unoriented candidates fail closed. Named
constituent outputs still require a separately versioned body-bound support contract.

## Topological naming problem

An index such as `Face3` or the OCCT edge order is unstable after booleans, fillets, and parameter changes. An index-only reference leads to broken or, worse, incorrectly reassigned features.

### `TopoRef`

A reference contains:

- owning or producing `FeatureId`;
- sub-shape kind;
- semantic role when the operation can provide one, such as `extrude.side(profileEdgeId)` or `extrude.cap.start`;
- kernel history lineage such as `generated`, `modified`, and `deleted`, where available;
- geometry signature;
- adjacency signature;
- user-intent hints such as near point, expected normal/axis, and selection context;
- latest confidence and repair history.

The implemented schema is `TopoRef` version `0`. It validates finite normalized signatures with Zod and carries one authoritative semantic role or lineage token when available. Candidate IDs are evaluation-local diagnostics only. OCCT `HashCode` values may join native history to candidates inside one worker evaluation, but MUST NOT cross the worker boundary or enter a saved document. The domain resolver can prepare one validated candidate index per rebuild result, reuse exact semantic-role and lineage lookup across many references, and retain bounded signature ranking only as the conservative fallback. Geometry protocol v12 additionally carries rebuild-local exact positions for vertex candidates, exact endpoints for linear edges, analytical center, radius, right-handed frame, and bounded-arc points for circular edges, plus analytical center, orthonormal right-handed axes, major/minor radii, and bounded-arc points for elliptical edges. Box vertices and linear edges derive semantic roles from analytical axis boundaries; Cylinder rim edges use stable start/end roles. Fully polygonal Extrusion vertices and linear edges derive roles from transient prepared sketch point and entity IDs, so ordinary dimension and distance edits preserve identity; distinct coincident point IDs receive no role. Sketch model references persist only the `TopoRef`, expected analytical source/projected types, and stable projected entity IDs; document protocol v18 resolves the current candidate and projects its disposable payload into the target support frame before solving. Missing, ambiguous, mismatched, unsupported, type-changing, or rank-degenerate model geometry fails closed.

A face signature MAY include surface type, normalized analytical parameters, area, centroid, normal or axis, bounding box, loop count, and neighboring edge signatures. An edge signature may include curve type, length, endpoints, center or axis, and adjacent face roles. Values are quantized according to the tolerance policy.

Topology signature bounds come from the exact B-Rep with triangulation disabled. Display or export
tessellation must not alter an edge or face signature: a selection made in a meshed document must
resolve against a fresh preview worker with the same exact geometry. Native bounds wrappers are
released deterministically. Missing and ambiguous references retain the ordinary repair contract;
mesh-dependent bounds are not a reason to relax the resolver's confidence margin.

### Resolution algorithm

1. Filter candidates by topology kind.
2. Resolve an exact semantic role. A missing or duplicated authoritative role returns `missing` or `ambiguous`; it never falls through to a similar shape.
3. Resolve an exact immediate lineage token. A missing token returns `missing`; multiple descendants are ranked only within that lineage set.
4. Before approximate edge or face ranking, a reference without an explicit intent hint resolves one identical full geometric/adjacency signature within the eligible candidate set. Duplicate identical signatures remain ambiguous. This does not override authoritative semantic roles, lineage or output-body scope. See [ADR-0120](../adr/0120-exact-edge-signature-resolution.md) and [ADR-0131](../adr/0131-exact-face-signature-resolution.md).
5. Otherwise filter by geometry class and score measure, centroid or intent point, direction, bounds, boundary count, and adjacency.
6. If one candidate passes the versioned score threshold and confidence margin, return `resolved`.
7. If candidates are close, return `ambiguous`; never evaluate downstream features silently.
8. If no compatible candidate exists or the best score exceeds the threshold, return `missing` and identify the first broken feature.

Thresholds and weights are versioned. A user repair stores a new intent hint and event without rewriting old history.

SPK-003 implements policy version `1` with a `0.22` maximum score and `0.035` ambiguity margin. Its weights are measure `0.20`, centroid or near-point intent `0.25`, direction `0.20`, bounds `0.15`, boundary count `0.10`, and adjacency `0.10`. These values pass the bounded spike corpus; changing them requires new corpus evidence, not UI tuning.

### Robust-modeling rules

- By default, attach sketches to origin or datum planes, not arbitrary faces.
- Signed offset and support-local angular datum planes are implemented. Mid-plane, arbitrary line-at-angle and axis reference modes remain future work; see [ADR-0114](../adr/0114-versioned-angular-datum-planes.md). Datum Points are implemented by coordinates, stable vertex or circular-edge center; see [ADR-0154](../adr/0154-truncated-cones-drill-points-and-datum-points.md).
- Face attachment is allowed, but the UI shows reference stability.
- Pattern and mirror operations preserve semantic IDs from source elements.
- Path patterns reuse the Sweep sketch-path selector. The document worker resolves the solved path
  into directed analytical curves; the geometry worker measures arc length by adaptive Gauss–Legendre
  integration over OCCT curve adaptors and turns stations into rigid placements, using the planar
  rotation-minimizing frame for follow orientation. See
  [ADR-0156](../adr/0156-path-pattern.md).
- Fillet and chamfer select edge sets through reference collections, never positional indices.

## Dirty propagation and partial rebuild

Each rebuild indexes authored inputs and source assets once. Content preparers share a frozen
list of geometry records until the geometry index changes. A superseded generation stops
dispatching new kernel evaluations and publishing progress. The worker validates the complete
response, then copies the mesh buffers for transfer, preserving aliases between a root and its
named bodies. The original buffers stay with the worker for later rebuilds.

Exact topology-reference resolvers index complete geometric signatures within their own validated
candidate set. Repeated reference projections reuse that index instead of serializing every candidate
again for each query. Semantic and lineage precedence, duplicate ambiguity, explicit intent and
approximate vertex matching keep their existing rules; the index is disposable and never persisted.

Snapshot dependency-graph construction shares one parsed record set and collected relation set with
legacy History derivation. The derived order still passes History coverage, cycle and forward-reference
validation before graph publication. This reuse is local to one invocation; it adds no cross-revision
cache and leaves opaque dependency-model diagnostics and full-preview fallback intact.

Reference-frame, extrusion-target and Sweep/Loft catalogues are retained while their immutable
snapshot, rebuild and editing scope remain current. Localized catalogues also follow the current
locale. Replacing any source invalidates the corresponding options. Sweep does not prepare Loft-only
support faces. These caches do not change geometry tolerances or permit stale references.

Boolean, Revolve, FDM and History repair share mounted-task exact-body preparation. Invocation-local
indexes retain the first geometry record, any successful evaluation matching its hash, and ambiguous
part ownership. Boolean command availability applies the same terminal-body, consumption and schema
checks without allocating display labels or option references. Locale, parts, editing scope, snapshot
and rebuild replacements invalidate the corresponding task options.

Reference-frame catalogues validate complete body evidence before screening for usable oriented
planar faces or directed straight edges. Projectors and resolvers retain the complete candidate set,
including ineligible peers, so semantic/lineage uniqueness and ambiguity remain authoritative. Local
feature and graphical-ID indexes preserve the original first-match rules; empty support sets do not
construct unused reference projectors or resolvers.

Extrusion builds face options only after the existing body-consumption pass selects the available
outputs. Each retained body's graphical face IDs are indexed once; duplicate or missing mesh face IDs
leave the stable reference available without enabling an ambiguous viewport hit. Exact body evidence,
reference projection and resolution still validate ownership and ambiguity. Indexed signature matches
also avoid serializing the same query signature again before resolution; history fallback keeps its
existing signature comparison.

Interactive feature previews use the complete document dependency graph to select the changed
feature, its downstream features and sketches, and every required upstream input. Unrelated branches
reuse geometry only from the exact committed document ID and revision. The combined viewport still
uses the full candidate document's terminal-body projection; a failed or suppressed scoped output
never falls back to its saved geometry. Missing current committed evidence, invalid graphs, and opaque
dependency models retain full-document evaluation. Preview workers remain disposable and isolated
from committed native shapes. This reduces independent-branch work without changing kernel tolerances
or promising constant-time evaluation of a large affected branch.

Edge-treatment forms retain target options for the same immutable snapshot, rebuild, part names and
editing scope. Form validation and graphical fields share one projected topology catalogue; changing
only a radius or distance does not validate and allocate every body's catalogue again. Replacing the
geometry or target options invalidates the catalogue before another selection can be authored.

Repeated treatment queries share a prepared resolver within one invocation or mounted candidate
owner. Each feature, topology kind, output role and optional target restriction is prepared lazily;
unqueried scopes remain unvalidated. Complete same-body peers participate even when a peer has no
display polyline. Only displayed edges are offered for picking. Candidate validation still precedes
reference parsing, and candidate replacement discards the prepared scopes.

- Editing a feature marks all downstream nodes dirty.
- Independent upstream branches retain their caches.
- The evaluator processes nodes in topological order.
- The first failure blocks only dependent descendants; independent bodies remain available.
- The last valid result may be shown as a ghost, but MUST be visibly marked stale and excluded from export by default.

`@vibeshape/domain/feature-graph` now implements the pure scheduling boundary. Feature schema v0 binds a stable feature and type identity to bounded JSON parameters, explicit dependencies, declared `TopoRef` inputs, suppression, and optional normalized labels. Graph creation preserves presentation order separately from a deterministic stable topological order and fails closed on invalid records, duplicates, missing dependencies, self-dependencies, undeclared reference owners, and cycles.

`@vibeshape/domain/document-graph` is the whole-document integrity boundary for feature dependencies, topology references, extrusion profiles, sketch supports, and external sketch references. Commands use its incoming-edge queries for deletion protection, and both command reduction and event replay reject missing cross-kind owners or cycles. The separate pure `sketch-reference-health` projection inspects stable sketch entity identity, distinguishes direct failures from failures inherited through projected-reference chains, and fails closed on malformed cycles. Model-backed references remain unknown until the caller supplies exact current-generation worker evidence; that bounded evidence can mark a direct reference resolved or broken and the pure projection propagates the result through later sketch-backed references. Schema-version-0 snapshots derive a bounded stable topological merge from the existing sketch and feature ordinals only for transient validation. Journal-aware migration, persisted interleaved History, and History-driven UI eligibility remain separate delivery slices under [ADR-0026](../adr/0026-document-dependency-graph-and-interleaved-history.md).

The injected evaluator receives only the current immutable feature record, ordered dependency results, and its previous result. It may complete asynchronously, but the scheduler awaits one node at a time to preserve deterministic dependency order. Missing cache records and explicit edits mark transitive descendants dirty; independent successful or failed results are reused. A failed or suppressed feature blocks only its dependent branch, while independent branches continue. Rejected, thrown, and malformed evaluator results become stable diagnostics rather than leaking implementation details. The domain also assembles canonical feature-content identity version `0` from handler-projected semantic parameters, ordered input hashes, slot-relative topology references, and exact runtime/provider metadata. An injected digest port keeps hashing environment-neutral and validates lowercase SHA-256 output.

`@vibeshape/application/feature-rebuild` is the port-driven document and graph coordinator. Its document entry point runtime-validates the committed snapshot, evaluates the variable DAG, resolves trusted feature parameters, and constructs the derived DAG internally without rewriting the authored snapshot. It validates a complete previous rebuild state against its resolved source features, successful graph hashes, document identity, non-future revision, worker generation, exact geometry environment, and mesh policy. Missing geometry or cross-document state fails closed; environment, tessellation-policy, or generation changes rebuild every derived record. Otherwise it derives dirty roots by comparing canonical resolved feature scheduling fingerprints, excluding presentation-only labels and expression edits that produce the same value. Parameter-expression failures become stable owning-feature diagnostics and block only descendants. It asks the domain scheduler for dirty or reusable nodes, constructs each canonical identity from ordered successful dependency records, invokes a geometry port sequentially, verifies that returned engine metadata matches the requested environment, contains rejected hash and port operations as stable diagnostics, and returns geometry only for final successful matching hashes in presentation order. A failed branch cannot publish stale geometry as authoritative, while independent branches continue. The coordinator remains independent of the DOM, worker clients, persistence, and the kernel.

`@vibeshape/document-worker` owns the production browser composition under ADR-0002. Document protocol v17 carries a bounded committed snapshot, including project display units, authored variables, sketches, typed orphan model-reference intent for circular and elliptical model curves, and compound signed line-chain Offset constraints, plus mesh policy, revision, and worker generation across the structured-clone boundary. A successful rebuild also carries bounded per-sketch model-reference evidence. Live records use the same topology, geometry-kind, projection, and exact planar-intersection materialization used for solving. Typed orphans become `broken` without a topology or section probe. Failures never expose kernel messages, while a failed or stale rebuild publishes no current evidence and remains unknown to History.

The runtime keeps the last successful rebuild state per document, serializes document operations, rejects stale queued generations, initializes the geometry engine lazily, and invokes the application coordinator through a direct in-worker geometry port. It clones every returned typed mesh before transferring buffers, preserving the worker-owned cache for clean reuse. After a successful current-generation rebuild, it synchronizes the adapter-owned native registry to the exact successful `(featureId, contentHash)` set; removed, suppressed, failed, and superseded entries are deleted without touching another document. An `exportDocument` request must match the exact document, revision, and generation of that successful state. The runtime exports successful terminal solid bodies through the application body projection; named consumers remove only their selected role, while legacy consumers retain whole-result semantics. For STEP or STL, one terminal B-Rep is written directly while multiple terminal B-Reps are attached to a temporary, explicitly disposed OCCT compound. STEP preserves exact B-Rep data and binary STL uses the worker-owned exact shapes rather than display-mesh reconstruction. For 3MF, each exact terminal body is retessellated at a fixed `0.02 mm` chord and `0.1 rad` angular tolerance, its temporary attached triangulation is cleared, and the document worker verifies feature and output-role identity before deterministic per-object welding and Core packaging. Every response transfers a non-empty owned `Uint8Array`. `disposeDocument` removes both rebuild state and document-scoped native shapes; `healthCheck` exposes initialization, active-document, shape-count, and WASM-heap diagnostics.

The browser client validates response schema, type correlation, and the exact document, revision, and generation envelope before routing progress or settling a request. A document-scoped session detects worker errors, structured-clone message failures, timeouts, and retryable worker failures; it terminates the old client, increments generation, creates a new worker, rebuilds the latest successfully rebuilt semantic snapshot including display units, variables, and sketches, and retries one recoverable solve, export, or rebuild. Session operations are serialized so recovery cannot race a later revision. The real-browser SolveSpace harness proves exact runtime identity, committed and transient variable-backed solving, stable-ID continuation and drag precedence, interactive variable-driven profile authoring, and the initial 1,000-point budget. The real-browser OCCT harness proves explicit hard restart, full generation-change rebuild, subsequent descendant-only rebuild, and multi-object 3MF and multi-body STEP/STL export. Persistence-backed page reload and clean save/reopen rebuild are also covered; persistent derived geometry caches remain open.

Protocol v8 implements the dependency-aware geometry consumer without importing the domain or application package. The engine revalidates and canonically serializes the feature identity, compares the exact active host/adapter/kernel/tolerance/provider environment, recomputes SHA-256 with Web Crypto, and verifies that each request dependency preserves the canonical hash-slot order before invoking OCCT. Box, cylinder, and new-body extrusion have no feature inputs; Add, Remove, and Intersect extrusion require exactly one target input and Boolean/Subtract requires exactly two ordered inputs. Every dependency resolves only from an exact same-document content-hash entry. Evaluation is transactional: an ordinary new shape must produce exactly one valid positive-volume solid and a successful tessellation before it replaces the prior feature entry. Versioned multi-profile New Extrude and Revolve are the bounded exception: they admit between one and the selected profile count of valid positive-volume solids in one feature geometry record. An empty, over-count, disjoint modifying-operation, or invalid Boolean result is released and cannot evict the prior valid result. Successful entries are owned per document and feature and reused only on an exact content-hash match; document disposal releases only that document's feature shapes. The result carries B-Rep hit status, invariant measurements, topology candidates, timings, and four mesh buffers. Primitive and extrusion faces have semantic roles; Boolean-derived output currently has conservative geometric candidates but no persisted OCCT lineage. Persisted sessions rebuild semantic snapshots without native cache state after reload. Persistent cache records, user-driven cancellation, stale-geometry presentation, lineage repair, and repair events remain integration work.

### Reference geometry execution

The accepted `org.vibeshape.core.reference-geometry` module owns first-class Datum Plane features. Strict offset-only feature schema v1 remains registered; v2 adds an optional angle around the support-local X or Y axis. New planes and explicit updates use v2; reading or previewing a legacy plane does not rewrite its persisted version. Semantic support is either an origin plane or one stable planar-face `TopoRef`; the latter declares exactly one matching evaluation dependency but never a body dependency. Offset and angle expressions resolve through the same Quantity boundary as solid features, with canonical millimeters and radians and an inclusive ±360-degree angle bound.

The document worker resolves an exact right-handed support frame, translates its origin along the original normal by the offset, then rotates its basis around the selected support-local axis through that translated origin. Positive angles follow the right-hand rule; absent and zero rotations preserve the exact prior frame. Both feature versions use the existing orthonormal frame protocol and a bounded ultra-thin OCCT display plate. Reference geometry shares native cache, topology, tessellation, selection and disposal contracts while remaining outside body-terminal traversal, thumbnails and STEP/STL/3MF export. The viewport renders translucent selectable geometry with independent visibility. Downstream sketches use the logical frame; changing its normal can invalidate an authored oriented `datum.plane` cap reference and require explicit reselection. Neither transient face order nor plate thickness repairs that reference. [ADR-0114](../adr/0114-versioned-angular-datum-planes.md) supersedes the offset-only frame contract from [ADR-0025](../adr/0025-first-class-offset-datum-planes.md) and retains its ownership and support-health rules.

Datum Point v1 (`datum-point`) persists coordinates or one body-bound vertex/CIRCLE-edge reference
and depends only on that reference's producer. The document worker resolves the reference against
the producer's current exact topology through the application reference resolver; missing,
ambiguous or non-circular evidence fails as `org.vibeshape.feature.datum-point-reference-unresolved`
without rebinding. The geometry worker receives only the resolved position and draws a 4 mm marker
sphere with role `datum.point`. Reference features never contribute bodies, measurements,
inspection topology or export bodies.

### Helical construction

Coil and helical Sweep v2 share one helix contract ([ADR-0155](../adr/0155-exact-helix-coil-and-helical-sweep.md)).
The domain stores the reference axis, handedness, radius, pitch, turns-or-height extent and start
angle as expression-capable quantities; the document worker resolves the axis through the same
reference-frame resolver as Pattern v2 and Thread v2 and emits unit-free `helix` content with a
`supportInputIndex` instead of a UUID. The geometry worker builds the helix from straight PCurves on a
cylinder, chained in edges of at most four turns, and sweeps one section wire with
`BRepOffsetAPI_MakePipeShell` in Frenet mode, so the section is a rigid screw image of the start
section. Coil applies Add/Remove/Intersect to its exact named target through the shared Boolean
helpers. Overlapping turns (pitch not above the meridian span of the section) and sections reaching
the axis are rejected in the schemas and again before native construction; every native wrapper is
released through a shared ownership scope on success and failure.

## Tessellation

Each body has at least two levels of detail:

- interactive/display;
- print/export using the configured chord and angular tolerances.

Mesh payload:

- positions and normals as `Float32Array`;
- indices as `Uint32Array`, or `Uint16Array` where possible;
- triangle-to-face mapping;
- edge polylines in separate buffers;
- body and face material IDs;
- bounding box and revision/hash.

Tessellation runs in the worker. The UI never builds an OCCT mesh. Changing display quality invalidates display mesh cache independently of B-Rep.

Scale, Placement, and Mirror can reuse one private display mesh for a known source wrapper.
Coordinate, normal, and index buffers in that cache are bounded to 16 MiB. Points stay in double
precision until projection. The worker uses the OCCT transform matrix and its face history to
map triangles to the new exact faces, reversing winding for reflections. Missing or ambiguous
correspondence falls back to native tessellation. Reuse requires compatible angular tolerance
and a scaled chord tolerance within the requested limit. When enlarging a body, the first
rebuild can request finer triangles for nearby edits. When a final literal Scale above 1 and
up to 2 immediately follows its single result source, the document worker can request half
the chord tolerance while building that source. Clean sources stay clean. If refinement fails,
the worker retries at the requested tolerance. Exact validation, topology capture and
export meshing remain independent of this display cache.

Pattern uses a separate cache for one evaluation. It builds the display mesh of the compound
from its independently selectable bodies in authored order, retaining the native face IDs of
the constituent shapes. Every copy still owns and validates its own exact solid. Within that
evaluation, a named body can reuse measurements of compound subshapes after OCCT confirms
identity, location and orientation. Each body rebuilds local IDs, adjacency and vertex samples
and applies its own display and curve budgets.

The viewer keeps rendering and picking on the main thread. A single non-pickable preview with at
most 64 triangles and 192 vertices prepares crease edges in the same frame as the surface.
Other meshes use one reusable viewer-owned worker. Both paths use the same validated 28-degree
crease algorithm. For pickable bodies with at least 10,000
triangles, the same job also builds an indirect `three-mesh-bvh` picking index. Its serialized roots
and triangle indirection are transferred back with the edges and installed on that exact surface;
original indices and triangle-to-face mapping remain unchanged. Each surface uses an instance-local
accelerated raycast, retaining all hits for section filtering and Select Other, including stock
triangle ordering for equal-distance seam hits. Preview surfaces and edge-only historical highlights
do not request an index. Picking uses the
ordinary Three.js implementation until preparation completes or if preparation fails. Index construction
never runs in the click handler; disposal and superseded-owner checks release or discard obsolete indexes. Surface geometry is available
immediately. The worker receives owned copies, never transferred live display arrays; its bounded queue,
owner cancellation and generation checks reject obsolete results. Displayed-body highlights borrow the
current surface and edge geometry. Historical highlights own their fallback geometry and release it
independently. A preparation failure reports a notification and leaves surfaces and picking available;
it does not retry the expensive constructor synchronously on the UI thread.

Section fill extraction runs in a separate lazy viewer worker, using the same closed-manifold,
welding, contour, and triangulation predicates as the synchronous geometry routine. It retains only
the current displayed source buffers, with at most one active computation and the latest pending
plane. Source replacement, hiding the section, and disposal invalidate old results and release the
worker. Plane clipping and handle motion remain immediate on the main thread; only current cap
triangles are installed asynchronously. Live render buffers are never detached.

Sampled model-edge candidates retain conservative world-space bounds for their installed geometry.
Picking projects each bound to a screen rectangle before testing individual segments at the unchanged
six-CSS-pixel tolerance. Section clipping, occlusion, exact hit distances and overlap ordering remain
in the existing narrow phase. Unsupported or numerically unsafe bounds and projections keep the
unpruned path; replacing candidates replaces their bounds.

Face ordinals are indexed per immutable metadata snapshot. Ordinary hover picks are coalesced to one
animation frame and stop at the first eligible, section-visible hit; activation remains synchronous and
candidate cycling retains the complete eligible stack. Re-selecting an equivalent face preserves
editor-session state identity after clearing any competing selection, avoiding redundant application
renders without suppressing tool-specific selection callbacks. Explicit face picks clear the edge
callback only when a viewport edge was actually selected, so an empty edge reset cannot clear and
republish an otherwise unchanged face. The tree resolves authored parts once per exact
immutable authority/report pair, so History rows share the same projection. Replacement authority or
geometry, including a Before presentation, invalidates that reuse rather than matching by revision alone.

Model diagnostics and measurement projections share one fully schema-validated, snapshot-bound response
within an invocation. This avoids validating the same rebuild twice without caching mutable caller input
or weakening stale, coverage, content-hash or semantic diagnostic checks.

### Surface relief meshes

Authored texture layers are separate from feature-content identity and source B-Rep geometry.
The application resolves enabled selected-face layers against the exact current body-scoped
semantic topology evidence, then passes transient face masks to the worker. Missing or ambiguous
references and another body's output role fail closed. Whole-body layers retain the explicit output
role. The same bounded displacement processor derives preview meshes and STL/3MF export meshes;
STEP exports the unchanged exact source body.

Noise, Ridges, Dots, Knurling, Hexagons, Wood, or locally decoded grayscale maps use triplanar, planar,
cylindrical, or spherical projection. Ordered displacement combines map sampling, axis and U/V
placement, height/direction/inversion, boundary fade, and normal-aware paint/erase masks. Refinement
is limited by mesh edge length, triangle count, allocation, and processing budgets. Sharp CAD joins
stay fixed. Zero-area analytic pole/seam triangles are discarded only when the retained mesh proves
positive volume and a closed, consistently oriented manifold; detected folds or collapsed triangles
refuse output.

This is digital relief-mesh validation. Global self-intersections and minimum wall thickness remain
unproven, and no digital mesh check establishes physical fit, strength, slicer acceptance, or print
success. Source documents remain editable through V4 authority/native format 5. See
[ADR-0059](../adr/0059-editable-surface-texture-layers.md).

## B-Rep validation

After every committed modeling operation, check:

- kernel algorithm completion and error status;
- non-null result;
- allowed shape type;
- `BRepCheck` or equivalent shape validity;
- absence of unexpected zero-volume solids;
- expected body and solid count;
- finite metrics;
- optional shape healing only as an explicit operation or import policy.

Healing must not hide material geometry changes. The import report records every applied correction.

## Kernel memory policy

Emscripten/C++ objects requiring `.delete()` have an explicit owner. Persistent document shapes use an adapter-owned registry; operation temporaries use lexical `try/finally` scopes:

- Register persistent or ownership-transferred shapes immediately after creation.
- Delete temporary builders, explorers, progress ranges, locations, transforms, mesh values, and exchange handles in reverse order in `finally`.
- Do not rely on `FinalizationRegistry` as an operation-lifetime boundary.
- Clear OCCT caches that outlive their consumer, including attached display triangulation after STL export and reader/writer-owned STEP state.
- Explicitly remove transferred or disposed shapes from the persistent registry.
- Index permanent document objects by opaque IDs.
- Controlled builds report live allocator bytes and fail post-warmup and per-operation budgets.

## Phase 0 corpus

Minimum models:

- bracket with holes, pattern, and fillet;
- enclosure with shell, lid clearance, and bosses;
- flange with revolve and circular pattern;
- lofted adapter;
- imported STEP plus a mating part;
- intentionally failing boolean and fillet;
- symmetric model with intentionally ambiguous topology;
- large mesh import.

Compare invariants rather than B-Rep bytes: validity, body count, expected topology counts where stable, volume, area, bounding box, semantic reference outcomes, and export round-trip.

## All-edge treatments

[ADR-0038](../adr/0038-all-edge-fillet-and-chamfer.md) registers distinct schema-version-1 Fillet and
Chamfer types in Part Design. One explicit dependency owns the target body; no topology references
are stored. Canonical radius/distance content is evaluated inside the geometry worker using owned
OCCT builders. Builders, cloned targets, edge wrappers, and progress ranges are disposed on both
success and failure. A result must remain one valid positive-volume solid, and terminal-body
selection consumes the target.

[ADR-0040](../adr/0040-selected-edge-treatments.md) adds schema version 2 with 1–256 persisted
`EdgeTopoRef` selections. The application injects the shared domain resolver into the document-worker
composition; the geometry adapter maps its results to native keys in the exact dependency snapshot.
No renderer index, candidate ID, or OCCT hash becomes persistent identity. Owner mismatches, missing
or ambiguous references, and duplicate native selections fail closed. Geometry protocol 13 and
document protocol 18 carry disposable edge display polylines, limited to 1,025 points per edge and
65,536 per feature. Exact reference geometry and modeling do not depend on these display points.

[ADR-0118](../adr/0118-body-bound-directional-chamfer.md) adds body-bound Chamfer V3 with explicit
side-face intent, measured asymmetric modes, direction overrides and native tangent-contour checks.
Offset/Tangent coincide on planar supports. [ADR-0121](../adr/0121-circular-offset-chamfer.md)
additionally admits equal-distance Offset on exact closed circular plane/cylinder rims, with measured
axial/radial setbacks and annular volume. [ADR-0149](../adr/0149-rounded-opening-edge-treatments.md)
extends this case to trimmed corner arcs and verifies complete rounded-opening contours from one
selected edge. Curved Tangent, directional modes and other curved support
pairs remain unsupported in V3. Legacy V1/V2 execution remains unchanged. Named output roles are
resolved against their exact native body snapshot. No native mode name is treated as proof of another
CAD product's semantics, and a valid selection does not guarantee an oversized treatment can cross a
neighboring face.

## Sketch-point holes

The Hole form now creates named body targets as v2 and recognizes both v1 and v2 for editing.
Options come from validated current rebuild evidence and terminal body consumption: cutting one
role keeps its unconsumed siblings available. Editing excludes the feature and its descendants
from target eligibility. A legacy single-solid whole-result target remains v1 unless the user
explicitly chooses a named body; explicitly choosing a legacy target emits v1. Missing roles stay
visible and block preview/save without fallback. See the Hole authoring increment in
[ADR-0049](../adr/0049-constituent-body-identity-and-solid-patterns.md).

[ADR-0048](../adr/0048-sketch-point-holes.md) registers a schema-version-1 Hole in the existing
Part Design owner. Authored sketch point IDs and dimension expressions remain document intent.
The document worker solves the selected sketch once, validates its revision and point identities,
and projects centers through the exact support frame. Prepared geometry contains canonical world
coordinates and an optional support input index, without authored UUIDs. Only the first dependency
consumes a body; sketch support and external references still participate in rebuild scheduling.

The geometry worker cuts frame-aligned cylinders into one solid. Blind depth starts at the sketch
plane; through-all starts at each center and extends in the chosen direction to the projected target
bound. Each center must remove material while preserving one valid, nonempty solid. Failed cuts
release intermediate objects and preserve the cached source. The editor now creates and edits Hole
through the same disposable preview, command, and persistence path. Named MCP tools use ordinary
drafts and browser-owned review. See the current delivery evidence in ADR-0048.

Document protocol 19 adds optional `solvedPoints` display metadata. The producer emits stable authored
point IDs and exact world positions only from a successful solve with matching sketch and revision,
complete point coverage, unique solver IDs, and finite coordinates. It never pairs IDs with render
buffer indices, external geometry, or fallback authored guesses. The Hole picker requires complete
metadata from the current rebuild and revalidates live task eligibility before accepting a click.
The metadata is disposable and is excluded from native feature intent and geometry content hashes.
Geometry protocol 13 and the Hole feature schema remain unchanged by this display contract.

Whole-shape measurement uses OCCT `BRepBndLib.AddOptimal` with triangulation disabled and shape
tolerance retained. The previous general `Add` bound overstated a 20 mm body's extent by about
0.707 mm after an oblique Hole, despite correct volume and solid count. This correction follows the
[OCCT bounding-box contract](https://github.com/Open-Cascade-SAS/OCCT/blob/master/src/ModelingAlgorithms/TKTopAlgo/BRepBndLib/BRepBndLib.hxx).
It changes derived measurement metadata, including cache-hit measurements, without changing B-Rep
identity or topology signature construction. Large-feature performance budgets remain a separate gate.

## Body topology inspection

[ADR-0051](../adr/0051-body-bound-topology-inspection.md) adds a separate body TopoRef v1 for derived
edge/face inspection. Application evidence selects an exact named body's existing topology catalog
only after worker response, coverage, hash, and count validation. The scoped resolver verifies both
producer and body role before applying the legacy conservative matcher. Congruent sibling topology
never substitutes for a missing body. Ordinary persisted TopoRef v0, canonical identity, native file
schemas, and worker protocols remain unchanged by this read-only increment.

Reference-frame, Extrude-body and Loft-support catalogues create one synchronous invocation-local
evidence resolver. It fully validates the unknown rebuild response and indexes evaluation, geometry
and exact body roles once, retaining each target's shape, hash, count and candidate checks. The
resolver is discarded with the catalogue invocation; it does not reuse evidence across rebuilds.

Sketch-reference health similarly indexes one committed source graph per inspection. Iterative
reverse-tree traversal and source-path intervals avoid repeated ancestor walks and copied visited
sets. Draft targets remain distinct from committed sources even when their IDs match; model evidence
is memoized only within that inspection by both owner sketch and reference-object identity.

Body-bound Chamfer V3 and Fillet V3 use per-output native topology snapshots and explicit feature
versions; both resolve their semantic references through one shared body-bound resolver into
evaluation-local native keys. Fillet V1/V2 retain their legacy single-solid whole-result contract.
Fillet V3 follows complete native tangent contours. Its per-edge linear variable radius names the
start endpoint by sorting the edge endpoints by x, then y, then z in model coordinates, with
coordinates within 1e-3 mm treated as equal, never by
native orientation, and rejects tangent chains and closed edges
([ADR-0151](../adr/0151-body-bound-variable-radius-fillet.md)). Sketch supports, persistent repair, and a real native multi-copy producer remain
open gates; synthetic coincident-body tests are isolation evidence, not native pattern delivery.

Constant-radius Fillet V1/V2 failures retain actionable diagnostics through document evaluation,
editor preview and paired MCP. Fillet V3 failures report reduce-radius or reselection guidance
without the smaller-radius probe. A failed native build can run up to four disposable retries at half,
quarter, eighth and sixteenth of the requested radius on the unchanged edge scope. A suggestion is
reported only after exact validation proves one valid positive-volume solid; no substitute result
is published and the authored radius remains unchanged. This bounded search does not establish a
maximum radius or monotonic feasibility. Invalid topology selections and ineligible sharp-edge
contours do not trigger radius retries. The normal worker termination and native ownership paths
remain authoritative for cancellation and cleanup.

## Draft and uniform Scale

[ADR-0152](../adr/0152-draft-and-uniform-scale-features.md) adds two body-modifying Part Design
features. Draft persists 1–256 body-bound face references, a shared reference-plane neutral plane, an
expression-aware angle and a flip flag. The document worker resolves the neutral plane into an origin,
unit normal and pull direction (the reverse outward normal for a planar face, then flipped on
request); the geometry worker resolves each face through the exact/durable body-face resolver and
feeds `BRepOffsetAPI_DraftAngle` in authored order. The pinned WASM build leaves `Draft_ErrorStatus`
unbound, so `AddDone`/`IsDone` are the only failure signals: a rejected face fails the feature with its
selection index and is never skipped. Scale persists a unitless factor and an origin, bounding-box or
explicit center; the worker copies the source through `gp_Trsf.SetScale` and
`BRepBuilderAPI_Transform` and computes bounding-box centers with `BRepBndLib::AddOptimal`.
`BRepBuilderAPI_GTransform` is absent from the build, so non-uniform scale is unavailable. Both
operations validate one positive-volume input and result solid and release native temporaries on
success and failure.

## Thicken and curved-face offset

[ADR-0159](../adr/0159-thicken-and-curved-face-offset.md) adds Thicken and Press Pull version 2.
Thicken persists 1–256 body-bound faces, an expression-aware thickness, a side and a new/add/remove
operation; New keeps the source body unconsumed. The geometry worker resolves the faces through the
exact/durable body-face resolver shared with Draft, requires one edge-connected patch, and rejects an
offset that reaches the smallest concave principal curvature radius sampled from
`BRepAdaptor_Surface::D2`. Each signed offset slab is built from its own deep copy of the body (with
the selected faces' body orientation restored) by `BRepOffsetAPI_MakeThickSolid`: the simple
construction first, accepted only within an edge-tolerance bound, then the joined construction with
every non-selected face closing the slab. Symmetric halves are fused; Add and Remove fuse or cut the
slab with the source and must change its volume. Closed selections (a shell of the faces that `BRep_Tool::IsClosed` reports closed) are rejected in favour of Shell, and
simple slabs must fall within Steiner volume bounds. Press Pull authors version 1 for planar faces
(unchanged prism path) and version 2 for curved faces, which add or cut the same slab and are
accepted only when `ShapeUpgrade_UnifySameDomain` reports an unchanged face count and the Boolean
history shows that no body face was deleted and every slab face at a moved edge is internal or merges
into that edge's own neighbour; in practice perpendicular planar neighbours follow, and slanted ones only
on an isolated body. A slab that touches a non-bordering face reports "reaches another feature".
`BRepOffset_MakeOffset` and `BRepAlgoAPI_Defeaturing` are unbound in the pinned build, so a general
per-face offset with arbitrary neighbour extension is unavailable. Native temporaries are released on
success and failure.

## FDM feature family and export mesh quality

Part Design owns FDM feature v1 validation, dependencies, semantic inputs, and quantity resolution. The document worker resolves saved sketch lines/support and reference planes into bounded content; the geometry worker owns exact OCCT construction and disposal. All kinds return one exact connected solid or a diagnostic, copying borrowed target geometry before Boolean operations. See [Editable FDM features](../product/fdm-tools.md) for the supported constructions and explicit limitations.

Document worker protocol v26 adds optional bounded mesh quality to geometry export, assembly export, and print-copy preparation. Omission preserves each path's previous tessellation tolerances. Display meshes and authored feature hashes do not acquire export-quality state. Native export tests verify changed tessellation and serialized STL/3MF results.

Document worker protocol v29 adds `projectDrawing`: exact `HLRBRep_Algo` hidden-line projection of the export body selection into orthographic and isometric view frames. Lines and circles stay exact, other curves become polylines within 0.01 mm chordal deviation, hidden edges coincident with visible ones are dropped, and only coordinates cross the worker boundary. Sheet composition and the SVG/DXF/PDF writers run in `@vibeshape/formats`; see [ADR-0160](../adr/0160-derived-engineering-drawings.md).

## Structural lightweighting

The separate numerical worker analyzes conservative full-solid hexahedral cells from a pristine
source tessellation. Loads/supports are frozen to baseline geometry, candidate removal is gated by
every supplied constraint, and the final exported surface is exactly the repeated analyzed solid.
The constrained elasticity system uses SciPy conjugate gradients with diagonal preconditioning
instead of sparse LU factorization. Convergence status, finite displacement and the independent
original-system equilibrium residual gate acceptance for both relaxed SIMP and full-solid solves.
FEM assembly translates its mesh to a local origin to keep inverse facet mapping accurate for
small cells at large world coordinates; returned surfaces retain their original placement.
The shared [precise mesh contract](../adr/0139-precise-imported-mesh-coordinates.md) preserves
analyzed double coordinates through 3MF snapshots when binary STL rounding is unsuitable.
It introduces no B-Rep feature or new computation authority. Numerical work has no fixed
resource rejection ceiling; ordinary validated local mesh import owns result persistence under
[ADR-0134](../adr/0134-local-geometry-resource-policy.md). See
[Structural lightweighting](../product/lightweighting.md) for limitations and snapshot semantics.

[ADR-0122](../adr/0122-density-topology-and-adaptive-lattices.md) extends the same numerical owner
with filtered SIMP and baseline-FEM-graded TPMS lattices. Relaxed densities guide reconstruction only;
accepted metrics describe the repeated full-solid solve of the exported occupied-cell surface.

[ADR-0162](../adr/0162-generative-design-solid-constraints.md) adds BESO and editor-only solid
selectors and convex edge rounding. When rounding succeeds, the output surface and structural
metrics come from conforming tetrahedra. Voxel counts remain search evidence.

[ADR-0140](../adr/0140-automatic-print-topology-optimization.md) adds optional compound traction
patterns and per-case baseline-relative stiffness/stress gates to that same worker/client contract.
Automatic print setup captures a rigid analysis frame, generates normalized end-clamped scenarios
independently of the print bed, and restores the validated surface to source coordinates before
import. The editor's automatic setup is separate from paired MCP's explicit settings; both share
the numerical compound-load and relative-performance validation. Isotropic elasticity remains the
material model; print direction affects conservative manufacturing checks, not layer adhesion.

[ADR-0141](../adr/0141-exact-preserved-print-interfaces.md) adds exact preserved-face reconstruction
for the automatic editor task through document protocol 28. The active native cache resolves captured
face hashes, protects their exact distance skins, and proves unchanged faces after a non-destructive
batch cut. It returns STEP and double-precision verification geometry without document mutation.
Aligned fixed-design FEM checks the reconstructed body against original-case retention; ordinary
STEP inspection/import owns final preview, atomic publication and Undo. Private numerical lattice
options and this native operation do not establish paired MCP support for exact reconstruction.
