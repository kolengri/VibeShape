# Assembly and local component library

Use the [model-write approval policy](../../vibeshape-use/references/session.md#model-write-approval)
for the current connection. Manual review instructions below apply to external MCP clients;
library publication remains separately reviewed for every connection.

Discover the named tools and their live schemas in the paired local or remote MCP session. Read
`model_info`, then `model_assembly` at its committed revision. Assembly writes have a separate owned
draft; ordinary CAD `create_draft` and its command IDs do not apply to this workflow.

## Author an assembly

1. Call `create_assembly_draft` with the current `baseRevision`. Retain the returned `draftId`, original
   `baseRevision` and private `draftVersion`. Every successful named mutation returns the next version;
   preview retains it. Always use the latest returned tuple. Drafts expire after five minutes of
   inactivity and belong to one paired actor. A document edit requires a fresh draft.
2. Use named definition, instance and joint create/update/remove tools. Obtain source part IDs and body
   roles from `model_parts`, and exact content hashes from `model_body_measurements`. Definitions capture
   frozen source authority inside the controller. Caller-supplied pins, closures, bytes, document
   snapshots, approval flags and file paths are unsupported.
3. Existing assembly v1 retains its strict grounded-forest rules. Explicit `upgrade_assembly` converts
   it to v2 with numeric frame seeds; use v2 for closed loops, multiple mates per occurrence, passive
   drives, cylindrical or ball joints. Every connected component needs a grounded occurrence.
   Instance/joint IDs use UUIDv7. Rigid poses use millimeters and normalized XYZW quaternions; angles
   use radians. Frames preserve orientation and cannot introduce reflection.
4. Run `preview_assembly_draft`. A successful preview is unsaved. Inspect occurrence bounds, local
   degrees of freedom, residual and redundant joint IDs. Passive mobility is valid; it does not prove
   global uniqueness. Conflicting mates, nonconvergence, unsupported budgets and invalid topology fail
   closed. Repair the relevant named records and preview again. Never remove unrelated constraints
   merely to obtain success.
5. Call `commit_assembly_draft` and apply the ordinary browser review. External assembly clients
   require manual Apply, including a session with CAD auto-apply enabled. Library writes require
   manual review for every connection. The exact solver runs
   again after approval before the revision CAS. Edits staged after a review starts cannot share its
   approval. A successful receipt identifies the saved revision and one Undo checkpoint.

Use `discard_assembly_draft` for unwanted proposals. Definition/instance removals expose explicit
`cascade` intent; inspect dependent instances and mates before requesting it.

## Motion studies and visible playback

The Assembly browser lists joints by endpoint and exposes Drive for revolute, prismatic and cylindrical
coordinates. The visible motion panel runs a bounded disposable sweep through the real solver; Apply
saves one solved coordinate and locks that coordinate as a drive. Seek, reverse, sample count, relative
speed and cancellable loop controls do not imply real-time physics or a promised frame rate. A loop
solves its first cycle and replays the cached solved poses, bounded to 256 poses and 64 MiB of meshes.
Reset, project changes and revision changes discard disposable results. Interference uses the saved
assembly and does not prove that an entire motion is collision-free.

The labelled **Motion studies** toolbar control opens new/saved studies and Drive actions.
**Create study from sweep** in Drive opens an unsaved two-key study on the active coordinate. It carries the entered endpoints in playback order, including Reverse. Set the duration and save the study to retain it.
**Play animation** starts playback inside an open study or Drive panel. An assembly without movable
joints explains why a study cannot start; Model bodies alone are not a kinematic assembly. The UI
labels tracks with named component endpoints and edits values in project display units (degrees by
default); MCP payloads retain radians and millimeters. Per-track graphical keys support bounded time
dragging and keyboard edits; exact key values remain available in **Edit keys**. Confirm numeric edits with Enter or blur before Save/playback. UI duration changes
rescale all key times, rejecting changes that would merge distinct times. **Copy to another joint** copies keys to an unused same-kind coordinate with a
constant angular/translation value offset, checked against target limits. Copies are independent;
this does not add a gear coupling or a general temporal phase relation. Playback and exports remain
visible-UI workflows with the ordinary preview/Apply distinction.

Use `model_assembly` to read saved `motionStudies`. In an owned assembly draft, stage
`create_assembly_motion_study`, `update_assembly_motion_study` or `remove_assembly_motion_study`, then
preview and request ordinary manual Apply. A study has stable UUIDv7 study/track IDs, a duration up to
3600 seconds and 1–64 tracks. Each track selects a stable joint and `angle` (radians) or `translation`
(millimeters), with 2–256 strictly increasing key times inside the duration. The document permits 32
studies and 16384 keys in total. Track coordinates must be unique. Linear interpolation holds the
first/last values outside their key interval. All tracks evaluate simultaneously; cylindrical angle
and translation merge into one joint replacement. Missing joints, changed joint kinds or out-of-limit
keys require repairing/removing tracks in the same transaction. Saving study intent does not apply
its pose or upgrade a legacy assembly.

Read `sample_assembly_motion_study` at the exact committed revision to solve 2–64 samples, optionally
in reverse. To inspect specific keys or one intermediate pose, supply `timesSeconds` with 1–64 strictly increasing times in the closed interval from zero to the study duration. Omit `sampleCount` and `reverse` in that mode. Select 1–32 occurrence IDs to bound the response. An optional trace selects one source
index and local point in millimeters; the returned point uses its actual solved geometry frame. Any
solver, limit, cancellation, revision or response-budget failure returns no partial sample result.
Reduce sample/occurrence counts when the 128 KiB response budget is exceeded. Sampling never saves a
pose. Apply a desired pose through ordinary owned joint updates and browser review if requested.

MCP exposes study authoring and exact sampling, not continuous UI playback or image downloads. The
visible study panel exports actual solved JSON/CSV poses and optional point traces, or up to 64 PNG
frames in a ZIP with one fixed camera and a manifest. GIF encoding, contact response, gears/cams and
new mate types are outside this animation contract.

## Worked example — opening a hinged lid

Use two source parts, a base and a lid. For this example the hinge is the world Z axis, the lid starts along +X, and its single source mesh uses the hinge origin as its local origin. For other source frames, transform the actual points into the reported source frame first.

1. In an assembly draft capture the two definitions, ground the base occurrence and leave the lid occurrence mobile. Add a revolute joint from base to lid. Put both joint frames on the same hinge axis at the closed pose. Use limits `0` to `1.5707963267948966` radians and an initial drive of zero. Retain the returned instance and joint IDs.
2. Stage `create_assembly_motion_study` in the same draft. Give the study and its track fresh UUIDv7 IDs. Use duration `2`, the lid joint ID, coordinate `angle`, and keys `[{"time":0,"value":0},{"time":2,"value":1.5707963267948966}]`. Preview and commit through the assembly workflow above. Use the resulting saved revision for sampling.
3. Call `sample_assembly_motion_study` with both instance IDs, the saved study ID, `timesSeconds: [0, 1, 2]`, and a trace on the lid's actual source index at local point `[20,0,0]` mm. With identity frames at the closed pose, the expected world points are `[20,0,0]`, approximately `[14.1421,14.1421,0]`, and `[0,20,0]`. Compare within the applicable model tolerance. Check that the base geometry frame stays fixed at all three times. Repeat the trace at the lid's local hinge origin and check it remains at the world origin.
4. If the rim point stays still, check the trace target and its distance from the axis. If its arc has the wrong center or direction, inspect the joint frames and signed drive. Report the verified poses and saved revision. Check interference separately if clearance is part of the task.

## Select topology frames

Use `inspect_assembly` at the committed revision with an explicit `topology` occurrence/source page.
It returns bounded frozen-source references without meshes or kernel indices. A binding includes that
page's source index, body, pin revision, uniquely resolved reference and analytical geometry recipe,
plus a finite origin hint and X direction. Supported recipes are planar, cylindrical and spherical
faces, circular/arc edges and vertices. Numeric parent/child frames become offsets from the resolved
geometry frame. Mesh occurrences support numeric frames only.

Missing, ambiguous, unsupported or stale topology requires explicit reselection. Relinking increments
the definition pin revision; old bindings do not silently follow the replacement. For exact interference,
request explicit instance pairs through `inspect_assembly`; overlapping meshes report unsupported.

## Reuse the local library

Read `library_items` and `library_version` at the paired committed revision. Version views contain
immutable content identity and metadata, not frozen document closures or raw bytes. Save a current
part/definition with `save_library_definition`; use `expectedMetadataRevision: null` for a new item,
or the current metadata revision for an existing item. Publication requires manual review.
`update_library_metadata` uses the same metadata CAS and does not rewrite immutable versions.

Inside an owned assembly draft, `insert_library_version` requires an explicit immutable version and
`mode: copy` or `reference`, plus definition/instance IDs, names and a grounded pose. Reference mode
retains a pinned library binding; copy mode does not. `relink_library_definition` selects a new version
for an existing reference. `detach_library_definition` removes its binding while retaining frozen
content. Neither operation follows a moving library head automatically. Preview and commit the assembly
through its ordinary review path. Source closure bytes remain repository/controller-owned throughout.

Report saved revision, local mobility and the selected immutable library version. Export an assembly
through the authorized visible editor when requested; these authoring tools do not expose a named
assembly export operation.
