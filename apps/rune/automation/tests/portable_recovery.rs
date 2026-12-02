#![cfg(all(unix, feature = "cad"))]

use serde_json::{Value, json};
use vibeshape_automation::local::{
    LocalAccess, LocalGrant, LocalOperation, LocalOutcome, LocalSession, PrivateRecovery,
};
use vibeshape_projects::{LoadedProject, Operation, ProjectData, ProjectKind, ProjectStore, Reply};

const ARCHIVE: &[u8] = include_bytes!("../../projects/tests/fixtures/box.archive");

fn request(name: &str, input: Value) -> LocalOperation {
    LocalOperation {
        tool: name.into(),
        input,
    }
}

fn value(result: LocalOutcome) -> Value {
    let LocalOutcome::Value(value) = result else {
        panic!("expected private tool result")
    };
    value
}

fn read(store: &ProjectStore) -> LoadedProject {
    let Reply::Loaded {
        project: Some(project),
        ..
    } = store.execute(Operation::LoadActive).unwrap()
    else {
        panic!("expected the active saved project")
    };
    project
}

fn park(
    session: &mut LocalSession,
    recovery: &mut PrivateRecovery,
    saved: &LoadedProject,
    now: u64,
    width: f64,
) {
    let draft = value(
        session
            .dispatch(
                4,
                now,
                saved,
                request(
                    "create_draft",
                    json!({
                        "projectId":saved.version.id, "baseRevision":saved.version.head_revision,
                    }),
                ),
            )
            .unwrap(),
    );
    let staged = value(session.dispatch(4, now, saved, request("create_box", json!({
        "draftId":draft["draftId"],"draftRevision":0,"widthMm":width,"depthMm":7,"heightMm":5
    }))).unwrap());
    let parked = session
        .dispatch_recovery_tool(
            4,
            now,
            saved,
            recovery,
            request(
                "retain_draft_for_recovery",
                json!({
                    "draftId":staged["draftId"],"draftRevision":staged["draftRevision"]
                }),
            ),
        )
        .unwrap();
    assert_eq!(parked["retained"], true);
}

#[test]
fn private_worker_parks_and_restores_real_intent_on_the_exact_live_lease() {
    let directory = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(directory.path().into());
    store
        .execute(Operation::Create {
            name: "Recovery fixture".into(),
            data: ProjectData::general(ARCHIVE.to_vec()),
        })
        .unwrap();
    let saved = read(&store);
    let mut session = LocalSession::new(LocalGrant {
        generation: 4,
        project_id: saved.version.id,
        kind: ProjectKind::General,
        access: LocalAccess::Edit,
        expires_at_ms: 60_000,
    })
    .unwrap();
    let mut recovery = PrivateRecovery::new(4, [9; 32]);
    park(&mut session, &mut recovery, &saved, 1, 10.0);
    park(&mut session, &mut recovery, &saved, 2, 20.0);
    let list = session
        .dispatch_recovery_tool(
            4,
            3,
            &saved,
            &mut recovery,
            request("list_recoverable_drafts", json!({})),
        )
        .unwrap();
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["commandCount"], 1);
    assert_eq!(items[0]["intent"][0]["tool"], "create_box");
    let rejected = session
        .dispatch_recovery_tool(
            5,
            3,
            &saved,
            &mut recovery,
            request("list_recoverable_drafts", json!({})),
        )
        .unwrap_err();
    assert_eq!(rejected.code, "not-paired");
    let first = json!({"recoveryId":items[0]["recoveryId"],"baseRevision":1});
    let second = json!({"recoveryId":items[1]["recoveryId"],"baseRevision":1});
    let restored = session
        .dispatch_recovery_tool(
            4,
            4,
            &saved,
            &mut recovery,
            request("restore_draft", first.clone()),
        )
        .unwrap();
    assert_ne!(restored["draft"]["draftId"], items[0]["originalDraftId"]);
    assert_eq!(restored["attribution"]["type"], "current-actor");
    let reference = json!({"draftId":restored["draft"]["draftId"],"draftRevision":restored["draft"]["draftRevision"]});
    let preview = value(
        session
            .dispatch(4, 5, &saved, request("preview_draft", reference.clone()))
            .unwrap(),
    );
    assert_eq!(preview["geometry"]["volumeMm3"], 48_350.0);
    assert_eq!(read(&store).bytes, ARCHIVE);
    let LocalOutcome::Review(review) = session
        .dispatch(4, 5, &saved, request("commit_draft", reference))
        .unwrap()
    else {
        panic!("expected independent publication review")
    };
    let publication = session
        .resolve_review(4, 6, review.id, saved.version, true)
        .unwrap()
        .unwrap();
    assert_eq!(publication.sha256, preview["sha256"]);
    let Reply::Catalog(catalog) = store
        .execute(Operation::CompareHeadAndSave {
            version: publication.expected,
            data: publication.data,
        })
        .unwrap()
    else {
        panic!("expected durable publication")
    };
    let published = catalog.project(saved.version.id).unwrap().clone();
    session
        .finish_publication(4, review.id, Ok(published))
        .unwrap();
    let latest = read(&store);
    let list = session
        .dispatch_recovery_tool(
            4,
            7,
            &latest,
            &mut recovery,
            request("list_recoverable_drafts", json!({})),
        )
        .unwrap();
    assert!(list["items"].as_array().unwrap().is_empty());
    let rejected = session
        .dispatch_recovery_tool(
            4,
            7,
            &latest,
            &mut recovery,
            request("restore_draft", second),
        )
        .unwrap_err();
    assert_eq!(rejected.code, "stale-recovery");
}
