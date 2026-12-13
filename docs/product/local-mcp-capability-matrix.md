# Local MCP capability matrix v1

On 2026-12-13 the [portable package](../local-release-candidate.md#packaged-refinement-and-hardware)
at `2ba1b58e` advertised **192 tools** over stdio. The Chromium suite passed 57 distinct cases
in 40 files. Of those, 55 cases in 38 files contributed successful SDK calls covering
**192 of 192 IDs**. The [visual check](../../tests/e2e/local-mcp-visual.spec.ts) and
[protocol check](../../tests/e2e/local-mcp-protocol.spec.ts) contributed no successful
calls. Ten targeted cases also passed in both Firefox and WebKit. Of the advertised IDs,
191 are [local operations](../../packages/automation-api/src/local-tools.ts).
[`read_agent_skill`](../../packages/automation-api/src/agent-skills.ts) reads bundled guidance
before pairing. This snapshot covers the browser-owned TypeScript edition on one Mac.
It does not qualify every parameter combination, third-party client, desktop policy,
remote transport or Rune.

The [repeat run on `d2da5199`](../local-release-candidate.md#portable-verification-on-d2da5199)
matched this catalog byte for byte and confirmed successful calls for all 192 IDs in Chromium.

## Reading the matrix

Use the tool name as the stable wire ID. Discover the current schemas with `tools/list`
and check the active session before calling a tool. The hint column records
[`readOnlyHint` and `destructiveHint`](../../packages/automation-api/src/tool-metadata.ts).
Read can include temporary state such as upload chunks or an analysis job. Write includes
private drafts. Destructive marks a potentially destructive call. Hints grant no permissions.

| Boundary | Rules for this package |
| --- | --- |
| Access | The [browser owns the document](../adr/0043-local-stdio-mcp-browser-session.md). Pair explicitly. Project management has a separate grant. Check the document ID and saved revision after reconnecting. |
| Editing | Supply the current base revision and fresh command IDs. Keep referenced items earlier in History. Preview exact geometry, repair failures and commit once. Manual review is the default. [CAD auto-apply](../adr/0052-session-cad-auto-apply.md) covers eligible commands only. |
| Queries | Read length values in mm and angles in radians unless a field specifies another unit. Follow cursors at the same revision. Dependency and variable usage pages contain up to 100 entries. [Solved sketch pages](../architecture/automation-and-mcp.md#solved-sketch-inspection) allow 200 entries and 128 KiB. |
| Geometry | Use feature and output-role identities from queries. Loft accepts 2–24 sections and up to 2,000 curves. Sweep requires an aligned profile and an open tangent-continuous path. The [pattern display limit](../architecture/geometry-and-parametrics.md#pattern-display-budget) is 256 MiB per pattern. |
| Files | [Native and planar imports](../mcp-quickstart.md) accept up to 6 MiB in chunks of up to 90 KiB decoded. Read an export resource in the owning session or retrieve prepared bytes by offset. Verify the revision and the downloaded content. |
| Jobs | A receipt identifies a job. Poll for a completed result and inspect its success flag. A cancellation request can return while cancellation is pending. A reviewed snapshot must identify the resulting saved revision. |

## How to repeat the check

1. Verify the [distribution](../local-distribution.md) and run the linked Playwright specs in
   `tests/e2e/local-mcp*.spec.ts` with isolated editor profiles. The recorded run used Chromium
   with ANGLE Metal, three workers and no retries. For a package run, pass
   `{ command: absolutePackageLauncher, args: ["mcp"], cwd: packageRoot }` as the second
   argument to the [test client](../../apps/mcp-server/test/client.ts), retaining each test's
   port and recovery options. Its default launcher tests the source checkout.
2. Collect the list from the running adapter. Record only the case ID, test name, file, tool
   ID and outcome for each call. Exclude failed cases, protocol errors, diagnostics and
   discovery alone. Require `ok: true` and validate the structured result against the tool's
   schema. The [adapter](../../apps/mcp-server/src/mcp-adapter.ts) returns image metadata
   with PNG content and an export descriptor with a resource link. Check both parts.
3. Join calls to the Playwright report by case ID, then compare successful IDs with the
   distinct advertised IDs. Each row links to one passing example. Supporting helpers and
   parameterized cases can issue the call. The initial 53 cases and targeted follow-ups
   overlap. The first Sweep edit referenced a profile later in History and failed preflight.
   Only the corrected case with both profiles before Sweep contributed evidence for that edit.
4. For each row hash the UTF-8 bytes of
   `JSON.stringify([name, inputSchema, outputSchema, annotations])` in received key order
   using SHA-256. The table shows the first 12 hex digits. Sort the tuples by ASCII tool
   name and hash the JSON array of those tuples using the same procedure. The catalog hash
   is `d9e23f000e7e75e424501b867dc8f0e4b3343967ad2adb964dd0d67b2b0d1ac0`.
   A different key order also changes this digest. Review differences against the live
   contract and repeat the affected cases before updating this record.

## Successful calls

| Tool ID | Hint | Contract | Example |
| --- | --- | --- | --- |
| `analyze_lightweighting` | Read | `31fa1b93d097` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `analyze_print_optimization` | Read | `f0392a7d1e61` | [print-optimization](../../tests/e2e/local-mcp-print-optimization.spec.ts) |
| `analyze_print_readiness` | Read | `0616583b86ee` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `analyze_quick_lightweighting` | Read | `5df18252174b` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `append_import_chunk` | Read | `261a27a2c111` | [native-import](../../tests/e2e/local-mcp-native-import.spec.ts) |
| `append_planar_import_chunk` | Read | `f69ad902f469` | [planar-import](../../tests/e2e/local-mcp-planar-import.spec.ts) |
| `begin_import_upload` | Read | `ceb6fdaad3cf` | [native-import](../../tests/e2e/local-mcp-native-import.spec.ts) |
| `begin_planar_import_upload` | Read | `d2980f81e43c` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `cancel_numerical_job` | Write | `05a5b7b4b1b8` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `change_metadata` | Write | `c0b0ac60bddf` | [metadata](../../tests/e2e/local-mcp-metadata.spec.ts) |
| `commit_assembly_draft` | Destructive | `70ba02a9cc1d` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `commit_draft` | Destructive | `0631420f822e` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `commit_import_upload` | Destructive | `5f95c9888ac2` | [native-import](../../tests/e2e/local-mcp-native-import.spec.ts) |
| `commit_planar_import_upload` | Destructive | `2165c0c74aa6` | [planar-import](../../tests/e2e/local-mcp-planar-import.spec.ts) |
| `create_assembly_definition` | Write | `b9d6c5eddcce` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `create_assembly_draft` | Write | `76f76b25fa5e` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `create_assembly_instance` | Write | `d09f5ce9c9e6` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `create_assembly_joint` | Write | `0b0541693f9d` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `create_assembly_motion_study` | Write | `8455e6bec9a8` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `create_body_pattern` | Write | `3b524042966c` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_body_revolve` | Write | `f7c88c336c1f` | [exact-bodies](../../tests/e2e/local-mcp-exact-bodies.spec.ts) |
| `create_body_subtract` | Write | `9f2f58fa5846` | [exact-bodies](../../tests/e2e/local-mcp-exact-bodies.spec.ts) |
| `create_boolean` | Write | `927241d1133e` | [render-preview](../../tests/e2e/local-mcp-render-preview.spec.ts) |
| `create_box` | Write | `54a8321b34dc` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_chamfer` | Write | `30a2262a425a` | [variables](../../tests/e2e/local-mcp-variables.spec.ts) |
| `create_coil` | Write | `b4cdc7bcb248` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_compound` | Write | `6c48f688273b` | [reference-combination](../../tests/e2e/local-mcp-reference-combination.spec.ts) |
| `create_cone` | Write | `684d583a4ccd` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `create_connect_mounts` | Write | `5615f1679036` | [connect-mounts](../../tests/e2e/local-mcp-connect-mounts.spec.ts) |
| `create_cylinder` | Write | `0d3c790ed091` | [render-preview](../../tests/e2e/local-mcp-render-preview.spec.ts) |
| `create_datum_plane` | Write | `580880be3fd8` | [reference-combination](../../tests/e2e/local-mcp-reference-combination.spec.ts) |
| `create_datum_point` | Write | `89b36fa78f0d` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_draft` | Write | `0f17ab745e79` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_extrude` | Write | `599e56eb2b61` | [auto-apply-cad-lifecycle](../../tests/e2e/local-mcp-auto-apply-cad-lifecycle.spec.ts) |
| `create_face_aligned_placement` | Write | `cfad428d6475` | [agent-tools](../../tests/e2e/local-mcp-agent-tools.spec.ts) |
| `create_face_draft` | Write | `79fb80611a0b` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_face_extent_extrude` | Write | `c4150bd67fc0` | [curved-extrusion](../../tests/e2e/local-mcp-curved-extrusion.spec.ts) |
| `create_fdm` | Write | `80430b3de457` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_fillet` | Write | `671ab2e7deaa` | [auto-apply](../../tests/e2e/local-mcp-auto-apply.spec.ts) |
| `create_hole` | Write | `3c20ad1e7163` | [bracket](../../tests/e2e/local-mcp-bracket.spec.ts) |
| `create_loft` | Write | `433e78f82af6` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_mirror` | Write | `e3fcd3859327` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_placement` | Write | `748e43713d25` | [text-placement](../../tests/e2e/local-mcp-text-placement.spec.ts) |
| `create_press_pull` | Write | `38d284157e5d` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_project` | Write | `9329faa339c5` | [projects](../../tests/e2e/local-mcp-projects.spec.ts) |
| `create_pyramid` | Write | `43009188d457` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `create_reference_body_pattern` | Write | `961c232b86b9` | [reference-frames](../../tests/e2e/local-mcp-reference-frames.spec.ts) |
| `create_reference_mirror` | Write | `e43f870f2f84` | [reference-frames](../../tests/e2e/local-mcp-reference-frames.spec.ts) |
| `create_reference_split` | Write | `ca9cb369ee66` | [reference-frames](../../tests/e2e/local-mcp-reference-frames.spec.ts) |
| `create_revolve` | Write | `bf641c4e0af8` | [cad](../../tests/e2e/local-mcp-cad.spec.ts) |
| `create_scale` | Write | `18a771087492` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_shell` | Write | `cd8320e69e31` | [auto-apply-cad-lifecycle](../../tests/e2e/local-mcp-auto-apply-cad-lifecycle.spec.ts) |
| `create_sketch` | Write | `825ef0cc925e` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_sketch_text` | Write | `5de0c71d83c2` | [text-placement](../../tests/e2e/local-mcp-text-placement.spec.ts) |
| `create_sphere` | Write | `a4a3081cf07c` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `create_split` | Write | `fb11eb84ac6a` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_surface_texture` | Destructive | `a2da521eed38` | [surface-texture](../../tests/e2e/local-mcp-surface-texture.spec.ts) |
| `create_sweep` | Write | `4101864686bf` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_thicken` | Write | `9e8e78e80de4` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `create_thread` | Write | `afc341fc2d49` | [extents-fasteners](../../tests/e2e/local-mcp-extents-fasteners.spec.ts) |
| `create_torus` | Write | `f1cf797658e2` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `create_union` | Write | `0834c0b1e46a` | [reference-combination](../../tests/e2e/local-mcp-reference-combination.spec.ts) |
| `create_variable` | Write | `c59a9d80b486` | [auto-apply](../../tests/e2e/local-mcp-auto-apply.spec.ts) |
| `detach_library_definition` | Write | `5410def19424` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `detach_sketch_text` | Destructive | `2a559bb0de75` | [text-placement](../../tests/e2e/local-mcp-text-placement.spec.ts) |
| `discard_assembly_draft` | Write | `d960d54b93ae` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `discard_draft` | Write | `f68114a416ee` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `discard_export` | Read | `9b395a350932` | [binary-export](../../tests/e2e/local-mcp-binary-export.spec.ts) |
| `discard_import_upload` | Read | `a908d1594411` | [native-import](../../tests/e2e/local-mcp-native-import.spec.ts) |
| `discard_planar_import_upload` | Read | `d310f5fb348f` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `draft_body_measurements` | Read | `e465cfa6d0ef` | [draft-inspection](../../tests/e2e/local-mcp-draft-inspection.spec.ts) |
| `draft_body_topology` | Read | `739e3934f75c` | [agent-tools](../../tests/e2e/local-mcp-agent-tools.spec.ts) |
| `draft_edges` | Read | `bc35542b6bb2` | [bracket](../../tests/e2e/local-mcp-bracket.spec.ts) |
| `draft_entity` | Read | `e4143cf322f2` | [draft-inspection](../../tests/e2e/local-mcp-draft-inspection.spec.ts) |
| `draft_measurements` | Read | `8e5992978947` | [draft-inspection](../../tests/e2e/local-mcp-draft-inspection.spec.ts) |
| `draft_sketch_solution` | Read | `7cb2a97894ef` | [agent-tools](../../tests/e2e/local-mcp-agent-tools.spec.ts) |
| `draft_tree` | Read | `bb732110a543` | [draft-inspection](../../tests/e2e/local-mcp-draft-inspection.spec.ts) |
| `draft_variables` | Read | `4816d4aeb0ea` | [draft-inspection](../../tests/e2e/local-mcp-draft-inspection.spec.ts) |
| `export_design_recipe` | Read | `9435dbd105a1` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `export_model` | Read | `cae5bf464ee5` | [stdio](../../tests/e2e/local-mcp.spec.ts) |
| `get_numerical_job` | Read | `293c410c9e49` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `insert_library_version` | Write | `fde4226fd14d` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `inspect_assembly` | Read | `c4e43ca10bab` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `inspect_import_upload` | Read | `903671a3ef1b` | [native-import](../../tests/e2e/local-mcp-native-import.spec.ts) |
| `inspect_motion_clearance` | Read | `5fa44f937086` | [derived-reads](../../tests/e2e/local-mcp-derived-reads.spec.ts) |
| `inspect_planar_import_upload` | Read | `d8834ed36075` | [planar-import](../../tests/e2e/local-mcp-planar-import.spec.ts) |
| `library_items` | Read | `5dd10cb3e728` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `library_version` | Read | `2dac844744e3` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `list_lightweighting_materials` | Read | `f6435f6132ef` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `list_projects` | Read | `bf4776319538` | [auto-apply](../../tests/e2e/local-mcp-auto-apply.spec.ts) |
| `list_recoverable_drafts` | Read | `8a928ef633b3` | [auto-apply](../../tests/e2e/local-mcp-auto-apply.spec.ts) |
| `measure_model` | Read | `6a996b8d483b` | [agent-tools](../../tests/e2e/local-mcp-agent-tools.spec.ts) |
| `model_assembly` | Read | `34111d8fba79` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `model_assembly_bom` | Read | `e9966d7e423a` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `model_body_measurements` | Read | `ff75cf0c5459` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `model_body_topology` | Read | `cfa29d091ed3` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `model_dependencies` | Read | `e6789557da55` | [variables](../../tests/e2e/local-mcp-variables.spec.ts) |
| `model_edges` | Read | `916f6599ab37` | [body-topology](../../tests/e2e/local-mcp-body-topology.spec.ts) |
| `model_entity` | Read | `3d537b5d9594` | [variables](../../tests/e2e/local-mcp-variables.spec.ts) |
| `model_folders` | Read | `0ebb546f9165` | [metadata](../../tests/e2e/local-mcp-metadata.spec.ts) |
| `model_history` | Read | `ba4d2eb33482` | [agent-tools](../../tests/e2e/local-mcp-agent-tools.spec.ts) |
| `model_history_state` | Read | `1cde3e973bef` | [history](../../tests/e2e/local-mcp-history.spec.ts) |
| `model_info` | Read | `666f05dd83c6` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `model_measurements` | Read | `0d62c6ae75d1` | [history-assets](../../tests/e2e/local-mcp-history-assets.spec.ts) |
| `model_parts` | Read | `6f639a7e3f8d` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `model_sketch_solution` | Read | `8ef827630617` | [planar-import](../../tests/e2e/local-mcp-planar-import.spec.ts) |
| `model_surface_textures` | Read | `734cd3683b56` | [surface-texture](../../tests/e2e/local-mcp-surface-texture.spec.ts) |
| `model_tree` | Read | `1c1dcbb90cc6` | [cad](../../tests/e2e/local-mcp-cad.spec.ts) |
| `model_variable_usage` | Read | `f70cb7208f76` | [variables](../../tests/e2e/local-mcp-variables.spec.ts) |
| `model_variables` | Read | `d976ca9a784a` | [auto-apply](../../tests/e2e/local-mcp-auto-apply.spec.ts) |
| `move_history_item` | Destructive | `28c873f306b3` | [agent-tools](../../tests/e2e/local-mcp-agent-tools.spec.ts) |
| `open_project` | Write | `8e557bd11830` | [projects](../../tests/e2e/local-mcp-projects.spec.ts) |
| `prepare_drawing_export` | Read | `3fb5afb894c7` | [binary-export](../../tests/e2e/local-mcp-binary-export.spec.ts) |
| `prepare_model_export` | Read | `d4646042468a` | [binary-export](../../tests/e2e/local-mcp-binary-export.spec.ts) |
| `prepare_picture_render` | Read | `ee38e5876ee5` | [derived-reads](../../tests/e2e/local-mcp-derived-reads.spec.ts) |
| `prepare_project_backup` | Read | `d9a804d1efa7` | [binary-export](../../tests/e2e/local-mcp-binary-export.spec.ts) |
| `preview_assembly_draft` | Write | `945984917886` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `preview_draft` | Write | `ab2913d3d59d` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `read_agent_skill` | Read | `ffc8c153ca08` | [stdio](../../tests/e2e/local-mcp.spec.ts) |
| `read_export_chunk` | Read | `23856380c7f7` | [binary-export](../../tests/e2e/local-mcp-binary-export.spec.ts) |
| `read_project_chat` | Read | `bd4e4406d20c` | [project-chat](../../tests/e2e/local-mcp-project-chat.spec.ts) |
| `redo_model` | Destructive | `f5890a9c6e30` | [history-assets](../../tests/e2e/local-mcp-history-assets.spec.ts) |
| `relink_assembly_definition` | Write | `5e004f3efb52` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `relink_library_definition` | Write | `ad6380dadb00` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `remove_assembly_definition` | Write | `9e65fac40eca` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `remove_assembly_instance` | Write | `4a2044856f21` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `remove_assembly_joint` | Write | `d72da1e4fe8d` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `remove_assembly_motion_study` | Write | `d03b019f2881` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `remove_feature` | Destructive | `7a0e581d38e9` | [auto-apply-cad-lifecycle](../../tests/e2e/local-mcp-auto-apply-cad-lifecycle.spec.ts) |
| `remove_sketch` | Destructive | `6110e0108e73` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `remove_surface_texture` | Destructive | `bd6887afc09d` | [surface-texture](../../tests/e2e/local-mcp-surface-texture.spec.ts) |
| `remove_variable` | Write | `ef38ba094828` | [variables](../../tests/e2e/local-mcp-variables.spec.ts) |
| `rename_project` | Write | `83fcb61bbd92` | [auto-apply](../../tests/e2e/local-mcp-auto-apply.spec.ts) |
| `rename_variable` | Write | `9755437da53f` | [variables](../../tests/e2e/local-mcp-variables.spec.ts) |
| `render_preview` | Read | `c2f666d45552` | [render-preview](../../tests/e2e/local-mcp-render-preview.spec.ts) |
| `replace_variable_table` | Write | `f2303ed96b51` | [variables](../../tests/e2e/local-mcp-variables.spec.ts) |
| `request_lightweighting` | Destructive | `aa9167c355e8` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `request_print_optimization` | Destructive | `5ebb2148fb10` | [print-optimization](../../tests/e2e/local-mcp-print-optimization.spec.ts) |
| `request_quick_lightweighting` | Destructive | `7311a61c171a` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `restore_draft` | Write | `cbfa5b1f5f9a` | [auto-apply](../../tests/e2e/local-mcp-auto-apply.spec.ts) |
| `sample_assembly_motion_study` | Read | `8471a73a06b2` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `save_library_definition` | Destructive | `5f11b92db124` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `set_feature_suppressed` | Write | `50760f0d7301` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `set_variable_expression` | Write | `06048ad632ca` | [variables](../../tests/e2e/local-mcp-variables.spec.ts) |
| `treat_sketch_corner` | Destructive | `252e44e36a4c` | [agent-tools](../../tests/e2e/local-mcp-agent-tools.spec.ts) |
| `undo_model` | Destructive | `8e9d22e547bd` | [agent-tools](../../tests/e2e/local-mcp-agent-tools.spec.ts) |
| `update_assembly_definition` | Write | `ceb127f8e68d` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `update_assembly_instance` | Write | `f04f03cda57d` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `update_assembly_joint` | Write | `2d67168c623b` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `update_assembly_motion_study` | Write | `fbf645301afb` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `update_body_pattern` | Write | `dc548ee61cf3` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_body_revolve` | Write | `2df4948bf328` | [exact-bodies](../../tests/e2e/local-mcp-exact-bodies.spec.ts) |
| `update_body_subtract` | Write | `5bb1397a35a0` | [exact-bodies](../../tests/e2e/local-mcp-exact-bodies.spec.ts) |
| `update_boolean` | Write | `c62b76d24e29` | [reference-combination](../../tests/e2e/local-mcp-reference-combination.spec.ts) |
| `update_box` | Write | `607005d51911` | [render-preview](../../tests/e2e/local-mcp-render-preview.spec.ts) |
| `update_chamfer` | Write | `218b3f102795` | [variables](../../tests/e2e/local-mcp-variables.spec.ts) |
| `update_coil` | Write | `f91443b4c5e1` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_compound` | Write | `cfc7c4ca5b0d` | [reference-combination](../../tests/e2e/local-mcp-reference-combination.spec.ts) |
| `update_cone` | Write | `c55d27a0a8dd` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `update_connect_mounts` | Write | `5d021c349045` | [connect-mounts](../../tests/e2e/local-mcp-connect-mounts.spec.ts) |
| `update_cylinder` | Write | `3786933aa850` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `update_datum_plane` | Write | `12c6de263ba9` | [reference-combination](../../tests/e2e/local-mcp-reference-combination.spec.ts) |
| `update_datum_point` | Write | `61dbe66dec6f` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_extrude` | Write | `edbbd866a8d6` | [auto-apply-cad-lifecycle](../../tests/e2e/local-mcp-auto-apply-cad-lifecycle.spec.ts) |
| `update_face_draft` | Write | `9a83f8731648` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_face_extent_extrude` | Write | `6cb2932c36df` | [curved-extrusion](../../tests/e2e/local-mcp-curved-extrusion.spec.ts) |
| `update_fdm` | Write | `045a9581e74d` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_fillet` | Write | `175f28ee0e09` | [auto-apply](../../tests/e2e/local-mcp-auto-apply.spec.ts) |
| `update_hole` | Write | `453242d1a642` | [extents-fasteners](../../tests/e2e/local-mcp-extents-fasteners.spec.ts) |
| `update_library_metadata` | Destructive | `560bb28dedd2` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
| `update_loft` | Write | `3c48243d7a53` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_mirror` | Write | `4ce83c074bb9` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_placement` | Write | `c49393343c45` | [text-placement](../../tests/e2e/local-mcp-text-placement.spec.ts) |
| `update_press_pull` | Write | `baad9656f4d1` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_pyramid` | Write | `e2dc7ec843bd` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `update_reference_body_pattern` | Write | `c0903eb7b007` | [reference-frames](../../tests/e2e/local-mcp-reference-frames.spec.ts) |
| `update_reference_mirror` | Write | `0378e09d41d6` | [reference-frames](../../tests/e2e/local-mcp-reference-frames.spec.ts) |
| `update_reference_split` | Write | `65a51af50140` | [reference-frames](../../tests/e2e/local-mcp-reference-frames.spec.ts) |
| `update_revolve` | Write | `fd15e22d5588` | [cad](../../tests/e2e/local-mcp-cad.spec.ts) |
| `update_scale` | Write | `d5ebcf1dcc70` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_shell` | Write | `b88f79e25f46` | [draft-shell](../../tests/e2e/local-mcp-draft-shell.spec.ts) |
| `update_sketch` | Write | `43f1c020394e` | [cad](../../tests/e2e/local-mcp-cad.spec.ts) |
| `update_sketch_text` | Destructive | `c718d33cdb1d` | [text-placement](../../tests/e2e/local-mcp-text-placement.spec.ts) |
| `update_sphere` | Write | `6e7003f500f4` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `update_split` | Write | `7a3247523a42` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_surface_texture` | Destructive | `ff1082c37dcc` | [surface-texture](../../tests/e2e/local-mcp-surface-texture.spec.ts) |
| `update_sweep` | Write | `1af8825ebaf8` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_thicken` | Write | `60bdb60cab30` | [feature-edits](../../tests/e2e/local-mcp-feature-edits.spec.ts) |
| `update_thread` | Write | `e02b2618dfa6` | [extents-fasteners](../../tests/e2e/local-mcp-extents-fasteners.spec.ts) |
| `update_torus` | Write | `3f22e4b50468` | [primitive-lifecycle](../../tests/e2e/local-mcp-primitive-lifecycle.spec.ts) |
| `update_union` | Write | `10f5d7a4a6e5` | [reference-combination](../../tests/e2e/local-mcp-reference-combination.spec.ts) |
| `upgrade_assembly` | Write | `2d3fd4c9517f` | [assembly](../../tests/e2e/local-mcp-assembly.spec.ts) |
