#![cfg(all(unix, feature = "cad"))]

use serde_json::{Value, json};
use vibeshape_automation::{
    draft_recovery::{Book, Scope},
    local::{LocalAccess, LocalGrant, LocalOperation, LocalOutcome, LocalSession},
    project_chat_adapter::{self as chat, Role, SavedChatScope, SavedConversation, SavedMessage},
    project_organization::{self as organization, CatalogRead},
};
use vibeshape_document::{Dimensions, Document};
use vibeshape_projects::{
    Catalog, Error, LoadedProject, Operation, ProjectData, ProjectKind, ProjectStore,
    ProjectVersion, Reply,
};
use vibeshape_workbench::NativeSession;

fn catalog(store: &ProjectStore, operation: Operation) -> Catalog {
    let Reply::Catalog(catalog) = store.execute(operation).unwrap() else {
        panic!("expected a project catalog")
    };
    catalog
}

fn load(store: &ProjectStore, operation: Operation) -> LoadedProject {
    let Reply::Loaded {
        project: Some(project),
        ..
    } = store.execute(operation).unwrap()
    else {
        panic!("expected a saved project")
    };
    project
}

fn create(store: &ProjectStore, name: &str, data: ProjectData) -> ProjectVersion {
    let result = catalog(
        store,
        Operation::Create {
            name: name.into(),
            data,
        },
    );
    result.project(result.active.unwrap()).unwrap().version()
}

fn template(width: f64) -> ProjectData {
    ProjectData::template(
        &Document::new(Dimensions {
            width,
            depth: 40.0,
            height: 20.0,
        })
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn organization_requires_current_authority_and_uses_atomic_store_operations() {
    let dir = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(dir.path().into());
    let active = create(&store, "Before", template(50.0));
    let target = create(&store, "Other", template(60.0));
    let visible = catalog(&store, Operation::Activate(active));
    let list = organization::list_projects(&visible, active, CatalogRead::PairedProject, json!({}))
        .unwrap();
    assert_eq!(list["projects"].as_array().unwrap().len(), 1);
    assert_eq!(list["projects"][0]["projectId"], active.id);
    let broader = organization::list_projects(
        &visible,
        active,
        CatalogRead::ApprovedLocalSummaries,
        json!({"limit":1}),
    )
    .unwrap();
    assert_eq!(broader["nextCursor"], active.id);

    let rename = organization::propose(
        "rename_project",
        json!({"expectedProjectId":active.id,"expectedRevision":1,"name":"Renamed"}),
        &visible,
        active,
    )
    .unwrap();
    assert_eq!(
        catalog(&store, Operation::List)
            .project(active.id)
            .unwrap()
            .name,
        "Before"
    );
    let renamed = catalog(&store, rename.into_approved_operation(None).unwrap());
    assert_eq!(renamed.project(active.id).unwrap().name, "Renamed");
    let stale_rename = organization::propose(
        "rename_project",
        json!({"expectedProjectId":active.id,"expectedRevision":1,"name":"Should fail"}),
        &renamed,
        active,
    )
    .unwrap();
    let current = catalog(
        &store,
        Operation::Rename {
            id: active.id,
            name: "New title".into(),
        },
    );
    assert!(matches!(
        store.execute(stale_rename.into_approved_operation(None).unwrap()),
        Err(Error::StaleRevision)
    ));

    let request = json!({"expectedProjectId":active.id,"expectedRevision":1,"projectId":target.id});
    let stale_open =
        organization::propose("open_project", request.clone(), &current, active).unwrap();
    let updated = catalog(
        &store,
        Operation::Save {
            version: target,
            data: template(65.0),
        },
    );
    let current_target = load(&store, stale_open.target_load().unwrap());
    assert_eq!(
        stale_open
            .into_approved_operation(Some(current_target.version))
            .unwrap_err()
            .code,
        "stale-project"
    );
    let reopen = organization::propose("open_project", request, &updated, active).unwrap();
    let sw = catalog(
        &store,
        reopen
            .into_approved_operation(Some(current_target.version))
            .unwrap(),
    );
    assert_eq!(sw.active, Some(target.id));
    let scoped =
        organization::list_projects(&sw, active, CatalogRead::PairedProject, json!({})).unwrap();
    assert_eq!(scoped["projects"].as_array().unwrap().len(), 1);
    assert_eq!(scoped["projects"][0]["projectId"], active.id);

    let new = organization::propose(
        "create_project",
        json!({"expectedProjectId":target.id,"expectedRevision":2,"name":"Blank design"}),
        &sw,
        current_target.version,
    )
    .unwrap();
    assert!(new.switches_project());
    let added = catalog(&store, new.into_approved_operation(None).unwrap());
    let blank = load(&store, Operation::LoadActive);
    assert_eq!(added.active, Some(blank.version.id));
    assert_eq!(blank.summary.name, "Blank design");
    let (design, _) = NativeSession::from_archive_bytes(&blank.bytes).unwrap();
    assert!(
        design.measurements().unwrap()["bodies"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

fn local(generation: u64, project: ProjectVersion) -> LocalSession {
    LocalSession::new(LocalGrant {
        generation,
        project_id: project.id,
        kind: ProjectKind::General,
        access: LocalAccess::Edit,
        expires_at_ms: 30_000,
    })
    .unwrap()
}

fn call(
    session: &mut LocalSession,
    generation: u64,
    now: u64,
    source: &LoadedProject,
    tool: &str,
    input: Value,
) -> Value {
    let LocalOutcome::Value(result) = session
        .dispatch(
            generation,
            now,
            source,
            LocalOperation {
                tool: tool.into(),
                input,
            },
        )
        .unwrap()
    else {
        panic!("expected a private result")
    };
    result
}

#[test]
fn authenticated_reconnect_adopts_private_intent_under_a_fresh_draft() {
    let dir = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(dir.path().into());
    let project = create(
        &store,
        "Fixture",
        ProjectData::general(NativeSession::new().save_archive_bytes().unwrap()),
    );
    let source = load(&store, Operation::LoadActive);
    let scope = Scope {
        saved: project,
        lineage: [3; 32],
    };
    let binding = json!({"projectId":project.id,"baseRevision":1});
    let mut previous = local(1, project);
    let draft = call(
        &mut previous,
        1,
        1,
        &source,
        "create_draft",
        binding.clone(),
    );
    let first = json!({"draftId":draft["draftId"],"draftRevision":0,"widthMm":6,"depthMm":4,"heightMm":3,"label":"First"});
    let second = json!({"draftId":draft["draftId"],"draftRevision":1,"widthMm":2,"depthMm":4,"heightMm":3,"label":"Second"});
    call(&mut previous, 1, 2, &source, "create_box", first.clone());
    let staged = call(&mut previous, 1, 3, &source, "create_box", second.clone());
    let mut memory = Book::new(scope);
    memory
        .capture(
            3,
            draft["draftId"].as_str().unwrap(),
            staged["draftRevision"].as_u64().unwrap(),
            30_000,
            [first, second]
                .into_iter()
                .map(|input| LocalOperation {
                    tool: "create_box".into(),
                    input,
                })
                .collect(),
        )
        .unwrap();
    assert!(memory.list(scope, 4, json!({})).is_err());
    assert!(previous.revoke(1));
    assert!(memory.resume(scope, 4));
    let list = memory.list(scope, 5, json!({})).unwrap();
    let checkpoint = list["items"][0]["recoveryId"].clone();
    assert_eq!(list["items"][0]["commandCount"], 2);
    assert_eq!(list["items"][0]["intent"][0]["parameters"]["widthMm"], 6);
    assert!(
        list["items"][0]["intent"][0]["parameters"]
            .get("draftId")
            .is_none()
    );

    let mut resumed = local(2, project);
    let reply = memory
        .restore(
            scope,
            6,
            &source,
            json!({"recoveryId":checkpoint,"baseRevision":1}),
            |intent| {
                let fresh = call(&mut resumed, 2, 6, &source, "create_draft", binding);
                let new_id = fresh["draftId"].as_str().unwrap();
                assert!(
                    intent
                        .for_new_draft(draft["draftId"].as_str().unwrap())
                        .is_err()
                );
                let operations = intent.for_new_draft(new_id)?;
                assert_eq!(operations.len(), 2);
                let mut state = fresh;
                for (index, operation) in operations.into_iter().enumerate() {
                    state = call(
                        &mut resumed,
                        2,
                        7 + index as u64,
                        &source,
                        &operation.tool,
                        operation.input,
                    );
                }
                Ok(state)
            },
        )
        .unwrap();
    assert_ne!(reply["draft"]["draftId"], draft["draftId"]);
    let preview = call(
        &mut resumed,
        2,
        9,
        &source,
        "preview_draft",
        json!({"draftId":reply["draft"]["draftId"],"draftRevision":reply["draft"]["draftRevision"]}),
    );
    assert_eq!(preview["geometry"]["volumeMm3"], 96.0);
    assert_eq!(preview["geometry"]["operations"][0]["label"], "First");
    assert_eq!(preview["geometry"]["operations"][1]["label"], "Second");
    assert_eq!(load(&store, Operation::LoadActive).bytes, source.bytes);
    let LocalOutcome::Review(review) = resumed
        .dispatch(
            2,
            10,
            &source,
            LocalOperation {
                tool: "commit_draft".into(),
                input: json!({"draftId":reply["draft"]["draftId"],"draftRevision":2}),
            },
        )
        .unwrap()
    else {
        panic!("expected independent host review")
    };
    let publication = resumed
        .resolve_review(2, 11, review.id, project, true)
        .unwrap()
        .unwrap();
    let saved = catalog(
        &store,
        Operation::CompareHeadAndSave {
            version: publication.expected,
            data: publication.data,
        },
    );
    let saved = resumed
        .finish_publication(2, review.id, Ok(saved.project(project.id).unwrap().clone()))
        .unwrap();
    assert_eq!(saved.revision, 2);
    let head = load(&store, Operation::LoadActive);
    let (mut committed, _) = NativeSession::from_archive_bytes(&head.bytes).unwrap();
    committed.apply("edit.undo", &json!({})).unwrap();
    assert!(
        committed.measurements().unwrap()["bodies"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        memory.list(scope, 9, json!({})).unwrap()["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    memory.revoke();
    assert!(!memory.resume(scope, 10));
}

#[test]
fn saved_transcript_pages_are_utf8_safe_and_bound_to_one_active_project_and_revision() {
    let prefix = "a".repeat(15_999);
    let text = format!("{prefix}é and saved only");
    let messages = [
        SavedMessage {
            role: Role::User,
            text: &text,
        },
        SavedMessage {
            role: Role::Assistant,
            text: "Done",
        },
    ];
    let paired = SavedChatScope {
        approved_project: 8,
        active_project: 8,
        approved_generation: 1,
        active_generation: 1,
    };
    let snapshot = || {
        Some(SavedConversation {
            project: 8,
            id: 3,
            messages: &messages,
        })
    };
    let first = chat::page(paired, json!({"expectedProjectId":8}), snapshot()).unwrap();
    assert_eq!(first["messages"][0]["text"], prefix);
    assert_eq!(first["messages"][0]["complete"], false);
    let cursor = json!({"expectedProjectId":8,"cursor":first["nextCursor"]});
    let second = chat::page(paired, cursor.clone(), snapshot()).unwrap();
    assert_eq!(second["messages"][0]["text"], "é and saved only");
    assert!(second["nextCursor"].is_null());
    assert!(
        chat::page(
            SavedChatScope {
                active_project: 9,
                ..paired
            },
            cursor.clone(),
            snapshot()
        )
        .is_err()
    );
    assert!(
        chat::page(
            SavedChatScope {
                active_generation: 2,
                ..paired
            },
            json!({"expectedProjectId":8}),
            snapshot()
        )
        .is_err()
    );
    let replacement = [SavedMessage {
        role: Role::User,
        text: "Updated saved chat",
    }];
    assert_eq!(
        chat::page(
            paired,
            cursor,
            Some(SavedConversation {
                project: 8,
                id: 3,
                messages: &replacement
            })
        )
        .unwrap_err()
        .code,
        "stale-chat-cursor"
    );
}
