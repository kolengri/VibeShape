# Project organization, private recovery, and saved chat adapters

## Project catalog

`list_projects` returns the paired project's current saved summary by default. Set `includeLocal` to request host approval for one bounded page of names and saved revision summaries. A model or chat read still requires its own current project scope.

`create_project`, `open_project`, and `rename_project` carry the expected project and saved revision. The editor presents a separate review and rechecks the approved grant, active head, and ordinary dirty-state guards. The store uses compare-and-create, compare-and-activate, and compare-and-rename transactions. Both editors validate the target archive off the UI thread before changing the catalog. An `opening` response confirms the catalog selection. The browser delivers the receipt before starting its ordinary editor loader. A changed target revision or changed prior name invalidates the corresponding proposal. A successful switch ends the old grant. A subsequent attachment starts a fresh grant for the selected project.

## Reconnect recovery

`list_recoverable_drafts` lists a bounded sequence of accepted semantic operations after an authenticated reconnect to the same project and saved revision. The host retains at most four drafts, each with at most 64 contiguous private operations, within a 128 KiB combined budget and the original expiry. The retention object belongs to the current connection environment. Explicit Stop, revocation, project or client changes, and expiry clear its authority.

`restore_draft` names a listed recovery ID and exact base revision. It validates the complete ordered sequence in the workbench, then binds it to a new private draft ID. Failure preserves the retained sequence. Adoption consumes it. The restored draft still follows the ordinary preview and reviewed publication workflow. A successful publication creates one saved revision and one Undo checkpoint for the sequence. The local browser helper retains intent in memory for the same authenticated tab. After a heartbeat interruption, the editor resets the previous actor and requires a fresh pairing on `model_info`. A reload, Stop, project replacement, or expired lease ends recovery. A native host can enable recovery through `AutomationServer::reconnectable` when it owns a stable authenticated transport lineage. Regular CLI and native socket launches end their grant when the process or socket closes. See [ADR-0119](../../../docs/adr/0119-explicit-private-draft-recovery.md).

## Saved project chat

`read_project_chat` requires a separate host approval for the active project and grant generation. The host supplies messages from its saved project history. Each page contains at most 32 entries and 16,000 UTF-8 bytes of display text. A transcript digest binds the cursor to the saved conversation snapshot. The adapter exposes user-facing message roles and text. The host retains credentials, provider sessions, and unsaved stream state.

The host integration uses `project_organization::tool_catalog`, `draft_recovery::tool_catalog`, and `project_chat_adapter::specification` for discovery. The adapter fixture uses the real project store, saved workbench archive, and reviewed draft publication. It also checks UTF-8 paging and stale or foreign chat scope.
