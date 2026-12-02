# Assembly and component library adapters

The Rune adapters use the existing exact workbench and local project store. Tool specifications define closed argument objects. Assembly tools refer to the native numeric IDs returned by `model_assembly`. Library item IDs are UUIDs and version numbers are explicit. The Rune envelope binds a saved read to `projectId` and `revision`, or a model edit to `draftId` and `draftRevision`. Tool arguments go in `parameters`.

## Assembly

`model_assembly` lists definitions, occurrences, joints, and motion studies. `model_assembly_bom` returns the saved bill of materials. `inspect_assembly` accepts a single `kind` and `id` for focused reads. `sample_assembly_motion_study` solves up to 32 ordered steps in a private copy. `inspect_motion_clearance` checks selected occurrences over up to 32 samples and reports any truncation in the solver result.

For model changes, create a draft at the saved revision. The assembly create, preview, commit, and discard names use the same draft and review as the corresponding model tools.

| Tool | Draft operation |
| --- | --- |
| `create_assembly_definition` | Create an empty definition and initial occurrence |
| `create_assembly_definition_from_body` | Transfer an exact authored body to a new component |
| `update_assembly_definition` | Rename a definition |
| `remove_assembly_definition` | Delete a definition and its occurrences after explicit cascade selection |
| `create_assembly_instance` | Copy an occurrence of an existing definition with an optional relative translation in millimeters |
| `update_assembly_instance` | Change grounding or translate an occurrence |
| `remove_assembly_instance` | Remove an occurrence |
| `create_assembly_joint` | Create an as-built rigid, revolute, slider, cylindrical, pin-slot, or ball joint |
| `update_assembly_joint` and `remove_assembly_joint` | Update a joint name or suppression, or delete the joint |
| `drive_assembly_joint` | Drive a joint using its native millimeters or degrees |
| `create_assembly_motion_study` | Create a bounded study from ordered joint keyframes |
| `update_assembly_motion_study` and `remove_assembly_motion_study` | Replace study keyframes or delete a study |

### Baseline assembly upgrade

In the TypeScript edition, a V4 `.vshape` document can contain an assembly schema v1 grounded
forest. `upgrade_assembly` stages the explicit v1-to-v2 mutation. It captures the solved world poses
as initial frames and preserves occurrence and mate IDs, driven coordinates, and frozen source
pins. Undo restores the v1 forest. See [ADR-0080](../../../docs/adr/0080-general-assembly-mates-and-topology-bound-frames.md).

Rune `.vshape-rune` workbench archives store a SolidCraft document and its replay history. They
carry native definitions, placed occurrences, and mates from the first edit. `model_assembly`
reads those records directly. `create_assembly_joint` authors the corresponding native mates:
fixed becomes `rigid`, prismatic becomes `slider`, and revolute, cylindrical, and ball retain
their names. There is no version-one forest state to upgrade inside a Rune archive, so this
workflow has no `upgrade_assembly` tool in Rune discovery.

If legacy editable-file compatibility is waived, fresh Rune assemblies begin in this native
representation. Recreating an older assembly in Rune requires reauthoring its placements and
mates. STEP can carry geometry across editions, while preserving the original `.vshape` is
needed to retain its authored mates, source pins, and history.

## Component library

`library_items` searches local names and tags. `library_version` verifies an exact numbered source and returns its digest and byte length. The host resolves these reads through the shared project store. Tool responses contain metadata suitable for tool discovery and selection.

`insert_library_version` stages a grounded copy or pinned reference. `relink_library_definition` and `relink_assembly_definition` stage a different version of the same pinned item while retaining occurrence and joint identities. `detach_library_definition` removes the binding while keeping the frozen geometry. Insert and relink resolve the immutable source before staging. The edited project embeds its source, so later open, Undo, and Redo use the ordinary archive and journal.

`save_library_definition` captures an exact saved workbench body or component definition. `update_library_metadata` changes the name and tags at an explicit metadata revision. Each operation produces a private host review proposal. The host checks the active project and revision, obtains approval, and runs the approved operation through the same component store as the editor. Library writes are independent of model history.

The transport integration uses `assembly_adapter::TOOLS`, `component_library_adapter::tool_catalog`, and `component_library_adapter::prepare`. The bounded native adapter tests cover saved revision and draft isolation, motion sampling, immutable source capture, relinking and reopening without access to the project store.
