# Assembly workspace

The Model/Assembly controls switch geometry workspaces within one project. Assembly keeps ordinary
committed Undo/Redo and native Save/Open; Model authoring shortcuts and the Model export dialog are
unavailable while Assembly is active.

The Assembly browser groups instances, joints and frozen definitions. Filter by component,
definition or joint type; section disclosure preserves selection. Instance rows distinguish grounded,
joint-connected and free occurrences. Joint rows name both endpoints and open their existing editor;
movable joints also expose **Drive** directly.

Create a definition from an available Part to freeze its selected body and source dependency
closure. Reuse that definition through independent named instances with UUIDs and rigid world
poses. Editing or deleting the original Part does not change the frozen source. Explicit relinking
captures a new definition revision while keeping its occurrence identities.

Existing assembly version 1 retains grounded forests with one inbound fixed, revolute or prismatic
joint per child. **Enable general mates** explicitly upgrades to version 2, preserving old driven
poses and frozen pins. Undo restores version 1. General mates support closed loops, multiple mates
per instance, cylindrical joints and ball joints. At least one instance in each connected component
must be grounded. Passive coordinates remain free; locking a drive adds its equality constraint.
The displayed degrees of freedom describe local mobility at the solved pose. Redundant-consistent
mates can solve successfully. Conflicts and nonconvergence leave the proposed edit uncommitted.

The top command toolbar replaces Model tools with Assembly actions and a **More assembly actions**
menu. A dedicated **Motion studies** toolbar control opens new studies, saved studies and joint
Drive actions. The overflow menu keeps create/connect and selected-item actions. Icon controls have
names and tooltips; labelled menu items retain visible text.

**As-built joint** captures the inspected occurrence poses at the current project and revision. It
uses the child origin and orientation as a shared frame, converts that frame to each endpoint, and
preflights the complete edit with the ordinary worker before one guarded transaction. Version 1
supports fixed, revolute and prismatic kinds; version 2 also supports cylindrical and ball kinds.
The child becomes ungrounded; general-mate initial poses preserve the captured branch. A stale
capture, invalid graph, unavailable source or failed solve leaves the design unchanged.

**Rigid group** connects selected instances to an explicit anchor through fixed as-built joints.
The anchor keeps its grounding; other members become ungrounded. The current assembly version
continues to enforce inbound, cycle and anchoring rules. The group stores ordinary star joints in
one atomic transaction, so one Undo restores the previous assembly without a new saved-file entity.
These are UI conveniences over existing mutations; the MCP contract still uses explicit joint
frames and does not advertise new named As-built Joint or Rigid Group tools.

Parent and child frames can use explicit numeric poses or geometry from their frozen definition.
Select a planar, cylindrical or spherical face, a circle/arc edge or a vertex. An origin hint and X
direction establish a finite right-handed frame; numeric fields become offsets from that frame.
Bindings use durable topology references and pin revisions. Missing, ambiguous or stale geometry
requires explicit reselection. Mesh bodies support numeric frames but have no exact topology frame.

The worker reuses the installed SolveSpace WASM for a local static solve. Editable initial poses
select branches and seed passive motion. A solved pose does not prove global uniqueness. Passive
limits are checked after solving, never clamped; change an initial pose or lock a drive to recover
an out-of-limit branch. No physical dynamics or collision response is claimed. See
[ADR-0080](../adr/0080-general-assembly-mates-and-topology-bound-frames.md) for the mathematical and
failure contract.

## Joint motion

**Check clearance** in Drive samples the requested joint range, including both endpoints, and
measures exact transformed-solid distances and positive-volume intersections. The report identifies
the smallest sampled gap, pair, pose and minimum-gap violations. Its sample count and spacing do not
establish clearance between samples. Unsupported mesh sources, solve failures, cancellation, stale
sources and exhausted budgets produce incomplete reports. **Show** revalidates the source and pose
before displaying a disposable preview; only explicit **Apply** changes the saved assembly. See
[ADR-0148](../adr/0148-sampled-motion-clearance.md).

Choose Drive for a revolute, prismatic or cylindrical joint. Select rotation or translation where the
joint supports both, enter a coordinate in project display units, and choose **Preview coordinate**.
The ordinary frozen-source worker solves the actual constraints, including general closed loops.
Out-of-range values, conflicts and nonconvergence show an error without substituting approximate
transforms. The saved assembly remains authoritative for export and interference.

**Play animation** samples an increasing range within authored limits and solves one disposable preview
at a time. **Pause** stops the sweep, **Reset preview** restores the saved pose, and **Cancel** discards
the motion session. The camera stays stable between samples. No sample creates a document command.
**Apply** saves the displayed successfully solved coordinate through one ordinary guarded joint update
and one Undo checkpoint; applying a passive coordinate explicitly locks it as a drive. A cylindrical
joint's other coordinate keeps its authored constraint. Project/revision changes and leaving Assembly
dispose pending previews. This is a kinematic preview, without dynamics or collision response.

Display inspection and motion reuse one worker and a bounded cache of verified frozen geometry for
the current project revision. Each new pose still solves the exact constraints. Switching back to
Assembly can reuse completed geometry; leaving during inspection cancels that unfinished request.
Changing the authored revision, closing the project or a worker failure releases the derived state.
Exact interference and export build independent native sources.

## Motion studies

Choose a saved **Animation case** in the top toolbar, then **Play animation**, **Pause**, or
**Reset preview** to watch it without opening the right task panel. Switching cases, starting an
authoring task, changing the project revision, or leaving Assembly cancels disposable playback.
Playback never commits a pose or changes study keys. The camera stays stable while a case is selected.


Open **Motion studies** in the Assembly toolbar and choose **New study** or a saved study. A new study
starts with a bounded sweep of the first movable coordinate. From Drive, **Create study from sweep**
instead copies the active joint, coordinate and endpoints into a two-second editable draft. Reverse
swaps the keys. Cancel discards the draft, and Save study retains the motion without applying a pose.
MCP clients can sample a saved study at 1–64 explicit increasing `timesSeconds` or on the existing
uniform grid. Playback and the time scrubber appear
before the track editor; optional playback settings and solved-motion exports use separate disclosures.
Loop and Playback speed (0.1–10×) remain editable during both joint animation and motion-study
playback. Speed changes take effect at the next pose interval; disabling Loop finishes the current
cycle. Reverse and Sample count remain locked until playback stops. These controls change only
the disposable preview, and repeated cycles reuse solved poses.
Saving a study preserves its keys, while **Apply** separately commits the successfully solved pose.

Each track identifies a joint by its type and named component endpoints. Values and limits use the
project's display units, including degrees by default; stored and MCP angles remain radians and
lengths remain millimeters. Numeric edits preserve incomplete text, commit valid values on blur or
Enter, and block playback/save while invalid or still awaiting field confirmation. Escape restores the last committed numeric field value.
Adding or removing keys resets unfinished numeric text to the canonical study draft. Changing a
track's coordinate kind also resets its numeric editors, copy target and copy offset.

Each track exposes a graphical time lane. Drag a key to move its time without changing its value;
release commits the draft edit, while Escape or pointer cancellation discards the drag. Left/Right
move by 1% of duration, Shift by 10%, and Home/End reach the available bounds. Keys remain strictly
ordered. **Edit keys** exposes exact time/value fields and removal. **Add key** inserts an interpolated
key in the largest interval. Changing study duration proportionally rescales all key times and rejects durations that would
merge distinct keys through floating-point rounding.

**Copy to another joint** copies all keys to an unused coordinate of the same kind, with an explicit
angular or translation offset added to every value. The copy gets an independent identity; it has no
persistent linkage to its source. The UI rejects copies outside the target's authored limits and
prevents duplicate coordinates. An angular offset is not a general time-phase transformation for
nonuniform motion. These are UI conveniences over existing study tracks, not new gear mates,
physical coupling or changes to the MCP study schema.

The viewport renders already placed occurrence meshes and selects instances independently of Model
Parts. Interference checks use native transformed exact solids; bounds only reject separated pairs.
Touching faces are clear. Overlapping triangle meshes report unsupported. No approximate overlap
is presented as exact material intersection.

Export Assembly chooses all instances or one selected occurrence. STEP preserves independent exact
solids and their placements; STL, 3MF, GLB and OBJ export placed meshes, with named 3MF objects. STEP is
unavailable for a mesh selection. The print panel creates a disposable combined copy, preserving
relative instance placement before its explicit rotation, centering and seating. Bed-fit warnings
include support geometry. Preparation supports at most eight source bodies; ordinary export remains
available for larger bounded selections. Changing scope, revision or settings invalidates a prior
prepared download. No export modifies the design.

GLB and OBJ assembly exports write each placed occurrence as its own node or group named after the
instance, numbered per source for multi-body definitions. Frozen definitions keep no display data,
so materials use the live appearance of each source Part at the exported revision; asset-output
sources use the default material. Neither format preserves assembly hierarchy or instancing.

## Bill of materials

**Show bill of materials** in the idle Assembly panel opens a table with one row per frozen
definition that has at least one instance. **Qty** counts its instances; the assembly model is flat,
so there are no nested sub-assemblies or patterned occurrences to expand. **Appearance** lists the
live display presets of the definition's source Parts. Choose a catalog **Material** per row to show
unit and total mass from exact source solid volume × catalog density. Without a material, or when a
source is a triangle mesh or exact volume evidence is unavailable, mass shows "—" (a failed
inspection states its reason); display appearance never implies density, and catalog densities
assume solid material, not print infill.
Material choices are view state and are not saved with the project.

**Download CSV** writes UTF-8 RFC 4180 CSV with a byte-order mark (CRLF records, quoted names
containing commas, quotes or line breaks, and an apostrophe before text that a spreadsheet would
otherwise evaluate as a formula) with item, part, quantity, appearance, material, density (kg/m³),
unit volume (mm³) and unit and total mass (g); unknown values are empty. The table has column and row headers and keyboard
reachable material selects. Paired MCP clients read the same rows with `model_assembly_bom`, passing
explicit `materials` per definition. See
[ADR-0153](../adr/0153-gltf-obj-export-and-assembly-bom.md).

The [local component library](local-component-library.md) inserts frozen copies or explicit pinned
references into this workspace. See [ADR-0069](../adr/0069-frozen-assembly-source-authority.md) and
[ADR-0072](../adr/0072-derived-assembly-geometry-and-exact-interference.md) for authority and geometry
boundaries. Native tests, browser workflow tests and integrated code review provide separate evidence;
they do not prove a physical assembly, printer operation or manufactured fit.

Applicable surface texture layers cannot currently be frozen into an assembly or library pin.
Capture fails with an explicit diagnostic: remove the layers or choose an untextured source.
Ordinary Model STL/3MF exports still include enabled relief; STEP exports the exact base B-Rep.
No capture silently replaces a textured source with its untextured shape.

Paired local and remote MCP can author definitions, instances and general mates through owned assembly
drafts, inspect bounded frozen topology and exact interference, and publish/insert explicit immutable
local-library versions. All writes require manual browser review and ordinary revision/metadata CAS.
See the [assembly/library workflow](../../.agents/skills/vibeshape-modeling/references/assembly-and-library.md)
and [ADR-0089](../adr/0089-owned-assembly-and-library-mcp-drafts.md).
