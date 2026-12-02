use std::sync::Arc;

use serde_json::Value;
use solidcraft_engine::{Session, io::vfs};
use vibeshape_exchange::ImportRequest;

use crate::{Capture, Error, NativeSession, check_model, policy, scene};

impl NativeSession {
    /// Import admitted bytes into an isolated candidate, preflight its scene, then record it.
    pub fn import_with_capture(
        &mut self,
        request: &ImportRequest,
    ) -> Result<Capture<Value>, Error> {
        self.import(request, scene::capture)
    }

    pub(crate) fn import<T>(
        &mut self,
        request: &ImportRequest,
        capture: impl FnOnce(&Session, Value, u64) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.transact(
            crate::archive::EditRef::import(request),
            None,
            |_, candidate| {
                let prior = candidate.command_check();
                candidate.set_command_check(Some(Arc::new(import_command_check)));
                let result = request.execute(candidate);
                candidate.set_command_check(prior);
                let reply = result.map_err(|error| Error::Design(error.to_string()))?;
                policy::validate_design(&candidate.doc)?;
                check_model(candidate)?;
                Ok(reply)
            },
            capture,
        )
    }
}

/// The four ingress commands are reachable only inside the admitted byte request and VFS stage.
fn import_command_check(id: &str, params: &Value, _: &Session) -> Result<(), String> {
    if !matches!(
        id,
        "file.insert_step" | "file.insert_mesh" | "sketch.insert_svg" | "sketch.insert_dxf"
    ) {
        return policy::validate_command(id, params).map_err(|error| error.to_string());
    }
    let path = params["path"]
        .as_str()
        .ok_or("Import needs a staged source")?;
    if id == "file.insert_step" && params["link"] != Value::Bool(false) {
        return Err("Workbenches embed STEP sources".into());
    }
    vfs::check(path).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use vibeshape_exchange::ImportFormat;

    use super::*;
    use crate::ArchiveHistory;

    #[test]
    fn exact_step_import_is_embedded_and_replays_undo_and_redo() {
        let mut source = NativeSession::new();
        source
            .apply("solid.box", &json!({"length":4,"width":3,"height":2}))
            .unwrap();
        let request = ImportRequest::new(
            ImportFormat::Step,
            "Sample.step".into(),
            source.export_step_bytes().unwrap(),
        )
        .unwrap();
        let mut session = NativeSession::new();
        let applied = session.import_with_capture(&request).unwrap();
        assert_eq!(applied.meshes.len(), 1);
        assert_eq!(applied.source_revision, 1);
        assert_eq!(applied.reply["source_name"], "Sample.step");
        let archive = session.save_archive_bytes().unwrap();
        let (mut reopened, history) = NativeSession::from_archive_bytes(&archive).unwrap();
        assert_eq!(history, ArchiveHistory::Restored);
        assert_eq!(reopened.visible_meshes().unwrap().len(), 1);
        reopened.apply("edit.undo", &json!({})).unwrap();
        assert!(reopened.visible_meshes().unwrap().is_empty());
        reopened.apply("edit.redo", &json!({})).unwrap();
        assert_eq!(reopened.visible_meshes().unwrap().len(), 1);
        assert!(
            reopened
                .apply("file.insert_step", &json!({"path":"anything.step"}))
                .is_err()
        );
    }
}
