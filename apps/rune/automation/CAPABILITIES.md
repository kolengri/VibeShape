# Rune MCP coverage against the 191-tool catalog

The baseline is `localToolNameSchema.options` in `packages/automation-api/src/local-tools.ts`. Rune's browser-loopback stdio catalog exposes 190 of those 191 IDs. The sole absent ID, `upgrade_assembly`, migrated old editable files. Rune assemblies are native from their first edit, and legacy editable-file migration was waived. See the [assembly upgrade contract](assembly-library.md#baseline-assembly-upgrade).

## Discovery by scope

`tools/list` describes each attached project's Rune schemas. The counts measure exact ID matches and include the listed host's scoped tools. Earlier TypeScript arguments, results, and browser-relay translation have their own contracts.

| Stdio attachment | General tools | General baseline IDs | Template tools |
| --- | ---: | ---: | ---: |
| Local project with terminal review (`--project`) | 198 | 187 | 9 |
| Native editor (`--paired`) | 199 | 188 | 10 |
| Browser editor via loopback (`--browser`) | 201 | 190 | 10 |

Both editor attachments add `read_project_chat`, which requires a separate host review for the saved conversation. Browser loopback adds `list_recoverable_drafts` and `restore_draft` on General projects after an authenticated reconnect. Recovery restores a private proposal at its exact saved base. Publishing it requires a new review. Terminal and native socket launches have no reconnectable recovery lineage.

Pairing offers the project identity, name, kind, saved revision, and optional modification timestamp before consent. The editor releases archive bytes after approval for that exact revision. A successful automation publication advances its attachment to the newly installed revision. Switching projects in the attached tab ends its grant. Another browser tab's choice of startup project does not affect that grant. Concurrent saves still compare the exact head of the project being edited.

Template discovery includes `model_info`, `model_history_state`, `prepare_project_backup`, `read_export_chunk`, `discard_export`, `list_projects`, `create_project`, `open_project`, and `rename_project`. Editor attachments also include `read_project_chat`. Project creation, rename, and opening another project each require host review. An approved project switch expires the old grant. A normal project catalog read shows the paired project; a broader local catalog read requires separate review.

The negotiated Rune browser worker advertises 201 General tools, matching 189 baseline IDs. Its catalog replaces `export_model` with `retain_draft_for_recovery`. Use `prepare_model_export` for chunked files. The recovery tools park, list, and restore private proposals within the current lease and exact saved head. The browser relay serves `read_agent_skill` itself. The legacy browser relay publishes its separate 190-operation allowlist. See the [negotiated Rune SDK receipt](../../../artifacts/rune-lightweighting/remote-pair/web45-sdk-library-recovery.log) and [browser catalog comparison](../../../artifacts/rune-lightweighting/remote-pair/catalog.json).

## Mapped workflows and limits

`render_preview` returns the PNG in an MCP image content block on both stdio and HTTPS. The structured result retains the source revision, image dimensions and requested views.

- Draft edits are applied in order. Publishing a multi-operation draft pins the exact preview, requires separate approval, and creates one saved Undo entry. The paired editor validates scene data and history replay in an isolated CAD task before saving. An unreadable head or divergent journal leaves the saved revision intact.
- Rune's `relink_assembly_definition` accepts the same draft envelope and `parameters: {itemId, version, definitionId}` as `relink_library_definition`. Both verify the exact numbered version of the same pinned item, retain occurrence identity, and stage the same canonical `relink_library_definition` operation. The old TypeScript `relink_assembly_definition` took a full assembly `definition` object. See [component library operations](assembly-library.md#component-library).
- File uploads use a private candidate, a source SHA-256, chunks up to 90 KiB, and a 6 MiB total limit (4 MiB for SVG and DXF). Discovery accepts `step`, `step_mesh`, `stl`, `obj`, `dxf`, `svg`, `f3d`, `three_mf` (mesh), and `brep` (ASCII solid). The general upload accepts physical source units for STL, OBJ and BREP and placement for SVG/DXF. Planar aliases support physical units, SVG pixels, declared DXF units and editable XY/XZ/YZ sketches. [Upload options](README.md)
- Numerical jobs are scoped to the session and source revision. Print readiness uses committed geometry in its saved orientation. Quick, Structural, and Study jobs retain derived results for export. Picture prepares PNG. `analyze_print_optimization` measures a candidate without editing, and `request_print_optimization` stages a verified STEP candidate for the standard preview and publication review. The verified STEP can still be exported after staging.

## Baseline IDs in General terminal-review discovery

- `analyze_lightweighting`
- `analyze_print_optimization`
- `analyze_print_readiness`
- `analyze_quick_lightweighting`
- `append_import_chunk`
- `append_planar_import_chunk`
- `begin_import_upload`
- `begin_planar_import_upload`
- `cancel_numerical_job`
- `change_metadata`
- `commit_assembly_draft`
- `commit_draft`
- `commit_import_upload`
- `commit_planar_import_upload`
- `create_assembly_definition`
- `create_assembly_draft`
- `create_assembly_instance`
- `create_assembly_joint`
- `create_assembly_motion_study`
- `create_body_pattern`
- `create_body_revolve`
- `create_body_subtract`
- `create_boolean`
- `create_box`
- `create_chamfer`
- `create_coil`
- `create_compound`
- `create_cone`
- `create_connect_mounts`
- `create_cylinder`
- `create_datum_plane`
- `create_datum_point`
- `create_draft`
- `create_extrude`
- `create_face_aligned_placement`
- `create_face_draft`
- `create_face_extent_extrude`
- `create_fdm`
- `create_fillet`
- `create_hole`
- `create_loft`
- `create_mirror`
- `create_placement`
- `create_press_pull`
- `create_project`
- `create_pyramid`
- `create_reference_body_pattern`
- `create_reference_mirror`
- `create_reference_split`
- `create_revolve`
- `create_scale`
- `create_shell`
- `create_sketch`
- `create_sketch_text`
- `create_sphere`
- `create_split`
- `create_surface_texture`
- `create_sweep`
- `create_thicken`
- `create_thread`
- `create_torus`
- `create_union`
- `create_variable`
- `detach_library_definition`
- `detach_sketch_text`
- `discard_assembly_draft`
- `discard_draft`
- `discard_export`
- `discard_import_upload`
- `discard_planar_import_upload`
- `draft_body_measurements`
- `draft_body_topology`
- `draft_edges`
- `draft_entity`
- `draft_measurements`
- `draft_sketch_solution`
- `draft_tree`
- `draft_variables`
- `export_design_recipe`
- `export_model`
- `get_numerical_job`
- `insert_library_version`
- `inspect_assembly`
- `inspect_import_upload`
- `inspect_motion_clearance`
- `inspect_planar_import_upload`
- `library_items`
- `library_version`
- `list_lightweighting_materials`
- `list_projects`
- `measure_model`
- `model_assembly`
- `model_assembly_bom`
- `model_body_measurements`
- `model_body_topology`
- `model_dependencies`
- `model_edges`
- `model_entity`
- `model_folders`
- `model_history`
- `model_history_state`
- `model_info`
- `model_measurements`
- `model_parts`
- `model_sketch_solution`
- `model_surface_textures`
- `model_tree`
- `model_variable_usage`
- `model_variables`
- `move_history_item`
- `open_project`
- `prepare_drawing_export`
- `prepare_model_export`
- `prepare_picture_render`
- `prepare_project_backup`
- `preview_assembly_draft`
- `preview_draft`
- `read_export_chunk`
- `redo_model`
- `relink_assembly_definition`
- `relink_library_definition`
- `remove_assembly_definition`
- `remove_assembly_instance`
- `remove_assembly_joint`
- `remove_assembly_motion_study`
- `remove_feature`
- `remove_sketch`
- `remove_surface_texture`
- `remove_variable`
- `rename_project`
- `rename_variable`
- `render_preview`
- `replace_variable_table`
- `request_lightweighting`
- `request_print_optimization`
- `request_quick_lightweighting`
- `sample_assembly_motion_study`
- `save_library_definition`
- `set_feature_suppressed`
- `set_variable_expression`
- `treat_sketch_corner`
- `undo_model`
- `update_assembly_definition`
- `update_assembly_instance`
- `update_assembly_joint`
- `update_assembly_motion_study`
- `update_body_pattern`
- `update_body_revolve`
- `update_body_subtract`
- `update_boolean`
- `update_box`
- `update_chamfer`
- `update_coil`
- `update_compound`
- `update_cone`
- `update_connect_mounts`
- `update_cylinder`
- `update_datum_plane`
- `update_datum_point`
- `update_extrude`
- `update_face_draft`
- `update_face_extent_extrude`
- `update_fdm`
- `update_fillet`
- `update_hole`
- `update_library_metadata`
- `update_loft`
- `update_mirror`
- `update_placement`
- `update_press_pull`
- `update_pyramid`
- `update_reference_body_pattern`
- `update_reference_mirror`
- `update_reference_split`
- `update_revolve`
- `update_scale`
- `update_shell`
- `update_sketch`
- `update_sketch_text`
- `update_sphere`
- `update_split`
- `update_surface_texture`
- `update_sweep`
- `update_thicken`
- `update_thread`
- `update_torus`
- `update_union`

## Rune-specific IDs

- `create_assembly_definition_from_body`
- `drive_assembly_joint`
- `inspect_body`
- `model_fabrication_features`
- `model_variable_customizer`
- `prepare_numerical_export`
- `rename_feature`
- `set_variable_customizer`
- `stage_design_recipe`
- `stage_import_upload`
- `stage_primitive`

## Verification

- The [stdio integration tests](tests/stdio.rs) exercise JSON-RPC discovery, pinned readiness, and exact print optimization on a 1,024 mm³ source with four structural cases. They verify STEP download after staging, preview digest at publication, and reviewed STEP, SVG, DXF, BRep, and 3MF import with saved Undo. The relink test resolves both names through the same immutable store version and compares the resulting draft digests.
- The [browser-loopback receipt](../../../artifacts/rune-automation-pairing/browser-approval-job.txt) records live editor pairing, readiness, approved exact publication, and Stop. The [scoped browser receipt](../../../artifacts/rune-assembly-automation/browser-scoped.log) records separate chat approval, immutable component publication, same-head recovery and approval, and reviewed project transitions.
- The [two-tab authority receipt](../../../artifacts/rune-automation-pairing/two-tab-authority.log) covers two independent saved models on one origin, a rejected cross-project edit, preserved pairing across another tab's project selection, and revocation when the paired tab navigates.
- The [Web47 import receipt](../../../artifacts/rune-automation-pairing/import-options-web47.log) records the SVG and DXF planes, inch scale, and saved source geometry, along with ASCII BRep inch conversion. The [publication regression tests](../../../artifacts/rune-automation-pairing/rune09-native-validation.txt) verify exact publication, stale revision refusal, and preserved durable history after unreadable or divergent archive proposals.
- The [native editor receipt](../../../artifacts/rune-automation-pairing/native-editor-current.txt) records 199 tools, pinned readiness, a declined review that preserved revision 1, an approved publication of revision 2 with the exact preview SHA-256, a checksummed STEP export, and Stop.
