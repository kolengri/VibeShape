# Workbench checkpoint fixtures

Both fixtures came from the same `NativeSession`. It applied `solid.box` with length 60 mm, width 40 mm, height 20 mm, and body name `Reference box`.

- `box.zip` was written by `NativeSession::save_bytes`.
- `box.archive` was written by `NativeSession::save_archive_bytes`. Before it was copied here, `NativeSession::from_archive_bytes` reopened it with `ArchiveHistory::Restored`.

The library stores both byte sequences without rewriting their authored content.
