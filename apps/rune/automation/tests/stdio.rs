#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nix::{pty::openpty, unistd::ttyname};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vibeshape_document::Document;
use vibeshape_projects::{LoadedProject, Operation, ProjectData, ProjectId, ProjectStore, Reply};
use vibeshape_workbench::{ArchiveHistory, NativeSession};

const ARCHIVE: &[u8] = include_bytes!("../../projects/tests/fixtures/box.archive");
const BARE_ZIP: &[u8] = include_bytes!("../../projects/tests/fixtures/box.zip");
const WAIT: Duration = Duration::from_secs(60);

struct Client {
    process: Child,
    stdin: Option<ChildStdin>,
    replies: Receiver<Value>,
    review: std::fs::File,
    prompts: Receiver<String>,
    _slave: std::fs::File,
    next_id: u64,
}

impl Client {
    fn start(root: &Path, id: ProjectId) -> Self {
        let terminal = openpty(None, None).unwrap();
        let tty = ttyname(&terminal.slave).unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_vibeshape-automation"))
            .env("VIBESHAPE_PROJECTS_DIR", root)
            .arg("--project")
            .arg(id.to_string())
            .arg("--review-tty")
            .arg(tty)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdout = process.stdout.take().unwrap();
        let stdin = process.stdin.take().unwrap();
        let (send, replies) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let message = serde_json::from_str(&line).expect("stdout contains only MCP JSON");
                if send.send(message).is_err() {
                    break;
                }
            }
        });
        let review = std::fs::File::from(terminal.master);
        let review_input = review.try_clone().unwrap();
        let (send, prompts) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(review_input).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            process,
            stdin: Some(stdin),
            replies,
            review,
            prompts,
            _slave: terminal.slave.into(),
            next_id: 1,
        };
        let id = client.send(
            "initialize",
            json!({"protocolVersion":"2025-11-25", "capabilities":{},
            "clientInfo":{"name":"Rune integration client","version":"1"}}),
        );
        assert_eq!(
            client.receive(id)["result"]["protocolVersion"],
            "2025-11-25"
        );
        client.notify("notifications/initialized", json!({}));
        client
    }

    fn write(&mut self, value: Value) {
        let stdin = self.stdin.as_mut().expect("connected client");
        writeln!(stdin, "{value}").unwrap();
        stdin.flush().unwrap();
    }

    fn send(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.write(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        id
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.write(json!({"jsonrpc":"2.0","method":method,"params":params}));
    }

    fn receive(&self, id: u64) -> Value {
        self.receive_skipping(id, None)
    }

    fn receive_skipping(&self, id: u64, cancelled: Option<u64>) -> Value {
        loop {
            let response = self.replies.recv_timeout(WAIT).expect("MCP reply");
            if response["id"] == id {
                return response;
            }
            assert!(
                response.get("id").is_none() || response["id"].as_u64() == cancelled,
                "unexpected response: {response}"
            );
        }
    }

    fn start_tool(&mut self, name: &str, arguments: Value) -> u64 {
        self.send("tools/call", json!({"name":name,"arguments":arguments}))
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Value {
        let id = self.start_tool(name, arguments);
        self.receive(id)
    }

    fn prompt(&self, verb: &str) -> String {
        loop {
            let line = self.prompts.recv_timeout(WAIT).expect("host review prompt");
            if let Some(command) = line
                .strip_prefix("Type ")
                .and_then(|line| line.split_once(" to approve"))
            {
                assert!(command.0.starts_with(verb), "unexpected prompt: {line}");
                return command.0.to_owned();
            }
        }
    }

    fn answer(&mut self, input: &str) {
        writeln!(self.review, "{input}").unwrap();
        self.review.flush().unwrap();
    }

    fn pair(&mut self) -> Value {
        let id = self.start_tool("model_info", json!({}));
        let approval = self.prompt("pair ");
        self.answer(&approval);
        value(self.receive(id))
    }

    fn download(&mut self, descriptor: &Value) -> Vec<u8> {
        let mut offset = 0;
        let mut bytes = Vec::new();
        loop {
            let chunk = value(self.tool(
                "read_export_chunk",
                json!({"exportId":descriptor["exportId"],"offset":offset,"length":1024}),
            ));
            let segment = STANDARD.decode(chunk["base64"].as_str().unwrap()).unwrap();
            bytes.extend_from_slice(&segment);
            assert_eq!(chunk["offset"], offset);
            offset += segment.len();
            assert_eq!(chunk["nextOffset"], offset);
            if chunk["done"] == true {
                break;
            }
        }
        assert_eq!(descriptor["bytes"], bytes.len());
        assert_eq!(descriptor["sha256"], hash(&bytes));
        bytes
    }
}

#[test]
fn real_mcp_cancellation_revokes_pending_review_and_ignores_later_approval() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(&store, "General", ProjectData::general(ARCHIVE.to_vec()));
    let mut client = Client::start(root.path(), project);
    client.pair();
    let reference = stage_box(&mut client, project);
    value(client.tool("preview_draft", reference.clone()));
    let pending = client.start_tool("commit_draft", reference);
    let approval = client.prompt("apply ");
    client.notify(
        "notifications/cancelled",
        json!({"requestId": pending, "reason": "cancel review"}),
    );
    let mut revoked = false;
    for _ in 0..12 {
        let id = client.start_tool("model_info", json!({}));
        let response = client.receive_skipping(id, Some(pending));
        if response["result"]["structuredContent"]["code"] == "busy" {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        error(response, "cancelled");
        revoked = true;
        break;
    }
    assert!(revoked, "the cancelled request should end the attachment");
    client.answer(&approval);
    let id = client.start_tool("model_info", json!({}));
    error(client.receive_skipping(id, Some(pending)), "cancelled");
    assert_eq!(load(&store, project).bytes, ARCHIVE);
}

#[test]
fn closing_stdio_ends_an_unanswered_review_without_saving() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(&store, "General", ProjectData::general(ARCHIVE.to_vec()));
    let mut client = Client::start(root.path(), project);
    client.pair();
    let reference = stage_box(&mut client, project);
    value(client.tool("preview_draft", reference.clone()));
    client.start_tool("commit_draft", reference);
    client.prompt("apply ");
    drop(client.stdin.take());
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = client.process.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "the server kept waiting for human review after disconnect"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(load(&store, project).bytes, ARCHIVE);
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn value(response: Value) -> Value {
    assert!(
        response.get("error").is_none(),
        "protocol error: {response}"
    );
    assert_ne!(
        response["result"]["isError"], true,
        "tool error: {response}"
    );
    response["result"]["structuredContent"]["result"].clone()
}

fn error(response: Value, code: &str) {
    assert_eq!(
        response["result"]["isError"], true,
        "unexpected response: {response}"
    );
    assert_eq!(
        response["result"]["structuredContent"]["code"], code,
        "unexpected response: {response}"
    );
}

fn create(store: &ProjectStore, name: &str, data: ProjectData) -> ProjectId {
    let Reply::Catalog(catalog) = store
        .execute(Operation::Create {
            name: name.into(),
            data,
        })
        .unwrap()
    else {
        panic!("expected catalog")
    };
    catalog.active.unwrap()
}

fn load(store: &ProjectStore, id: ProjectId) -> LoadedProject {
    let Reply::Loaded {
        project: Some(project),
        ..
    } = store.execute(Operation::Load(id)).unwrap()
    else {
        panic!("expected loaded project")
    };
    project
}

fn stage_box(client: &mut Client, project: ProjectId) -> Value {
    let draft = value(client.tool(
        "create_draft",
        json!({"projectId":project,"baseRevision":1}),
    ));
    let proposed = value(client.tool("create_box", json!({
        "draftId":draft["draftId"], "draftRevision":0, "widthMm":10, "depthMm":7, "heightMm":5, "label":"New box"
    })));
    json!({"draftId":proposed["draftId"],"draftRevision":proposed["draftRevision"]})
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn stdio_render_preview_emits_a_png_and_separate_model_or_draft_metadata() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "Preview fixture",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let mut client = Client::start(root.path(), project);
    client.pair();
    let draft = stage_box(&mut client, project);
    value(client.tool("preview_draft", draft.clone()));
    let saved = json!({"source":"model","projectId":project,"revision":1});
    let private =
        json!({"source":"draft","draftId":draft["draftId"],"draftRevision":draft["draftRevision"]});
    for mut args in [saved, private] {
        args["parameters"] = json!({"quality":"overview","views":["front"]});
        let response = client.tool("render_preview", args.clone());
        let result = &response["result"];
        assert_eq!(
            result["isError"], false,
            "{}",
            result["structuredContent"]["message"]
        );
        let blocks = result["content"].as_array().unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["type"], "text");
        let text: Value = serde_json::from_str(blocks[0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, result["structuredContent"]);
        let metadata = &text["result"];
        assert_eq!(metadata["source"], args["source"]);
        assert_eq!(metadata["projectId"], project);
        if args["source"] == "draft" {
            assert_eq!(metadata["draftId"], draft["draftId"]);
            assert_eq!(metadata["revision"], draft["draftRevision"]);
        } else {
            assert_eq!(metadata["revision"], 1);
        }
        let image = &metadata["image"];
        assert!(image.get("base64").is_none());
        assert_eq!(image["views"], json!(["front"]));
        assert_eq!(image["mimeType"], "image/png");
        assert_eq!(blocks[1]["type"], "image");
        assert_eq!(blocks[1]["mimeType"], image["mimeType"]);
        let bytes = STANDARD
            .decode(blocks[1]["data"].as_str().unwrap())
            .unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let frame = reader
            .next_frame(&mut vec![0; reader.output_buffer_size().unwrap()])
            .unwrap();
        assert_eq!(image["width"], frame.width);
        assert_eq!(image["height"], frame.height);
    }
}

#[test]
fn real_mcp_reviews_library_publication_and_stages_only_an_immutable_store_version() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "Library fixture",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let mut client = Client::start(root.path(), project);
    let model = client.pair();
    let source = &model["model"]["bodies"][0];
    let publish = json!({"projectId":project,"revision":1,"parameters":{
        "source":{"kind":"part","body":source},"name":"Reviewed block","tags":[]
    }});
    let denied = client.start_tool("save_library_definition", publish.clone());
    client.prompt("approve ");
    client.answer("");
    error(client.receive(denied), "review-rejected");
    let listed = value(client.tool(
        "library_items",
        json!({"projectId":project,"revision":1,"parameters":{}}),
    ));
    assert!(listed["items"].as_array().unwrap().is_empty());

    let approved = client.start_tool("save_library_definition", publish.clone());
    let challenge = client.prompt("approve ");
    client.answer(&challenge);
    let pin = value(client.receive(approved));
    assert_eq!(pin["version"], 1);
    assert_eq!(load(&store, project).bytes, ARCHIVE);

    let draft = value(client.tool(
        "create_draft",
        json!({"projectId":project,"baseRevision":1}),
    ));
    let mut insert = json!({"draftId":draft["draftId"],"draftRevision":0,"parameters":{
        "itemId":pin["itemId"],"version":2,"mode":"reference","definitionName":"Pinned copy"
    }});
    error(
        client.tool("insert_library_version", insert.clone()),
        "scoped-host",
    );
    insert["parameters"]["version"] = pin["version"].clone();
    let staged = value(client.tool("insert_library_version", insert));
    let reference = json!({"draftId":staged["draftId"],"draftRevision":staged["draftRevision"]});
    let preview = value(client.tool("preview_draft", reference.clone()));
    assert_eq!(preview["geometry"]["volumeMm3"], 96_000.0);
    let component = preview["geometry"]["details"]["component"]
        .as_u64()
        .unwrap();
    assert_eq!(load(&store, project).bytes, ARCHIVE);
    approve_commit(&mut client, reference, 2);
    let saved = load(&store, project);
    assert_eq!(preview["sha256"], hash(&saved.bytes));
    let (mut design, history) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    design.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(
        design.measurements().unwrap()["total"]["volume_mm3"],
        48_000.0
    );

    let mut next = publish;
    next["revision"] = json!(2);
    next["parameters"]["itemId"] = pin["itemId"].clone();
    next["parameters"]["expectedMetadataRevision"] = json!(1);
    let approved = client.start_tool("save_library_definition", next);
    let challenge = client.prompt("approve ");
    client.answer(&challenge);
    let replacement = value(client.receive(approved));
    assert_eq!(replacement["itemId"], pin["itemId"]);
    assert_eq!(replacement["version"], 2);

    let mut previews = Vec::new();
    for tool in ["relink_assembly_definition", "relink_library_definition"] {
        let draft = value(client.tool(
            "create_draft",
            json!({"projectId":project,"baseRevision":2}),
        ));
        let relink = value(client.tool(
            tool,
            json!({
                "draftId":draft["draftId"],"draftRevision":0,
                "parameters":{"itemId":pin["itemId"],"version":2,"definitionId":component}
            }),
        ));
        let reference =
            json!({"draftId":relink["draftId"],"draftRevision":relink["draftRevision"]});
        let preview = value(client.tool("preview_draft", reference.clone()));
        assert_eq!(
            preview["geometry"]["operation"],
            "relink_library_definition"
        );
        assert_eq!(preview["geometry"]["volumeMm3"], 96_000.0);
        previews.push(preview["sha256"].clone());
        value(client.tool("discard_draft", reference));
    }
    assert_eq!(previews[0], previews[1]);
    assert_ne!(previews[0], hash(&saved.bytes));
    assert_eq!(load(&store, project).bytes, saved.bytes);
}

#[test]
fn real_mcp_primitive_uses_expressions_and_keeps_producer_through_atomic_suppression() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let mut design = NativeSession::new();
    design
        .apply(
            "parameters.add",
            &json!({"name":"Span","expression":"10 mm"}),
        )
        .unwrap();
    let source = design.save_archive_bytes().unwrap();
    let project = create(&store, "Primitive fixture", ProjectData::general(source));
    let mut client = Client::start(root.path(), project);
    client.pair();

    let draft = value(client.tool(
        "create_draft",
        json!({"projectId":project,"baseRevision":1}),
    ));
    let staged = value(client.tool(
        "stage_primitive",
        json!({
            "draftId":draft["draftId"],"draftRevision":0,
            "parameters":{"shape":{"kind":"box","width":"#Span","depth":8,"height":4},
                "centered":true,"origin":[20,0,0],"label":"Centered","suppressed":true}
        }),
    ));
    let reference = json!({"draftId":staged["draftId"],"draftRevision":staged["draftRevision"]});
    let preview = value(client.tool("preview_draft", reference.clone()));
    let producer_id = preview["geometry"]["featureId"].as_u64().unwrap();
    assert_eq!(preview["geometry"]["measurements"]["bodyCount"], 0);
    approve_commit(&mut client, reference, 2);
    let saved = load(&store, project);
    assert_eq!(preview["sha256"], hash(&saved.bytes));
    let (design, restored) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
    assert_eq!(restored, ArchiveHistory::Restored);
    assert!(
        design
            .history()
            .features
            .iter()
            .any(|row| row.id == producer_id && row.suppressed)
    );

    let draft = value(client.tool(
        "create_draft",
        json!({"projectId":project,"baseRevision":2}),
    ));
    let staged = value(client.tool("stage_primitive", json!({
        "draftId":draft["draftId"],"draftRevision":0,
        "parameters":{"featureId":producer_id,"shape":{"kind":"box","width":"#Span + 2 mm","depth":8,"height":4},
            "centered":true,"origin":[20,0,0],"suppressed":false}
    })));
    let reference = json!({"draftId":staged["draftId"],"draftRevision":staged["draftRevision"]});
    let preview = value(client.tool("preview_draft", reference.clone()));
    assert_eq!(preview["geometry"]["featureId"], producer_id);
    assert_eq!(preview["geometry"]["volumeMm3"], 384.0);
    approve_commit(&mut client, reference, 3);
    let saved = load(&store, project);
    let (mut design, restored) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
    assert_eq!(restored, ArchiveHistory::Restored);
    let body = design.visible_meshes().unwrap().remove(0);
    assert_eq!(body.feature, producer_id);
    let xs = body.positions.iter().map(|position| position[0]);
    assert_eq!(xs.clone().fold(f64::INFINITY, f64::min), 14.0);
    assert_eq!(xs.fold(f64::NEG_INFINITY, f64::max), 26.0);
    design.apply("edit.undo", &json!({})).unwrap();
    assert!(
        design
            .history()
            .features
            .iter()
            .any(|row| row.id == producer_id && row.suppressed)
    );
    assert!(design.visible_meshes().unwrap().is_empty());

    let mut draft = value(client.tool(
        "create_draft",
        json!({"projectId":project,"baseRevision":3}),
    ));
    let shapes = [
        json!({"kind":"cylinder","radius":2,"height":"#Span"}),
        json!({"kind":"cone","radius":2,"topRadius":1,"height":"#Span"}),
        json!({"kind":"sphere","radius":2}),
        json!({"kind":"torus","majorRadius":4,"minorRadius":1}),
    ];
    for (index, shape) in shapes.into_iter().enumerate() {
        draft = value(client.tool(
            "stage_primitive",
            json!({
                "draftId":draft["draftId"],"draftRevision":draft["draftRevision"],
                "parameters":{"shape":shape,"centered":true,"origin":[40+index*15,0,0]}
            }),
        ));
    }
    let preview = value(client.tool(
        "preview_draft",
        json!({
            "draftId":draft["draftId"],"draftRevision":draft["draftRevision"]
        }),
    ));
    let edits = preview["geometry"]["operations"].as_array().unwrap();
    assert_eq!(edits.len(), 4);
    for (edit, kind) in edits.iter().zip(["cylinder", "cone", "sphere", "torus"]) {
        assert_eq!(edit["featureKind"], kind);
        assert!(edit["featureId"].as_u64().unwrap() > producer_id);
    }
    assert_eq!(preview["geometry"]["measurements"]["bodyCount"], 5);
}

#[test]
fn real_mcp_exports_selected_hidden_body_or_all_committed_bodies() {
    let mut design = NativeSession::new();
    design
        .apply(
            "solid.box",
            &json!({"length":2,"width":5,"height":3,"body_name":"Visible"}),
        )
        .unwrap();
    design
        .apply(
            "solid.box",
            &json!({"length":6,"width":4,"height":3,"corner":[20,0,0],"body_name":"Hidden"}),
        )
        .unwrap();
    design
        .apply(
            "browser.visibility",
            &json!({"items":["Hidden"],"visible":false}),
        )
        .unwrap();
    assert_eq!(design.visible_meshes().unwrap().len(), 1);
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "Export fixture",
        ProjectData::general(design.save_archive_bytes().unwrap()),
    );
    let mut client = Client::start(root.path(), project);
    client.pair();
    for (body, expected_volume) in [(Some("Hidden"), 72.0), (None, 102.0)] {
        let mut input = json!({"projectId":project,"revision":1,"format":"step"});
        if let Some(body) = body {
            input["body"] = json!(body);
        }
        let descriptor = value(client.tool("prepare_model_export", input));
        let bytes = client.download(&descriptor);
        let request = vibeshape_exchange::ImportRequest::new(
            vibeshape_exchange::ImportFormat::Step,
            "test.step".into(),
            bytes,
        )
        .unwrap();
        let mut imported = NativeSession::new();
        imported.import_with_capture(&request).unwrap();
        let measurement = imported.measurements().unwrap();
        let volume = measurement["total"]["volume_mm3"].as_f64().unwrap();
        assert!((volume - expected_volume).abs() < 1e-6);
    }
}

#[test]
fn real_mcp_inspects_uploaded_step_and_publishes_one_cumulative_undo() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "Import fixture",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let mut client = Client::start(root.path(), project);
    client.pair();
    let file = value(client.tool(
        "prepare_model_export",
        json!({"projectId":project,"revision":1,"format":"step"}),
    ));
    let step = client.download(&file);
    assert!(step.starts_with(b"ISO-10303-21;"));
    let upload = value(client.tool(
        "begin_import_upload",
        json!({"projectId":project,"revision":1,"filename":"second.step","format":"step",
            "byteLength":step.len(),"sha256":hash(&step)}),
    ));
    let id = &upload["uploadId"];
    let mut corrupted = step.clone();
    corrupted[0] ^= 1;
    error(
        client.tool(
            "append_import_chunk",
            json!({
                "uploadId":id,"offset":0,"base64":STANDARD.encode(corrupted)
            }),
        ),
        "upload-digest",
    );
    let progress = value(client.tool("inspect_import_upload", json!({"uploadId":id})));
    assert_eq!(progress["upload"]["receivedBytes"], 0);
    let mut offset = 0;
    for chunk in step.chunks(1024) {
        let progress = value(client.tool(
            "append_import_chunk",
            json!({
                "uploadId":id,"offset":offset,"base64":STANDARD.encode(chunk)
            }),
        ));
        offset += chunk.len();
        assert_eq!(progress["receivedBytes"], offset);
    }

    let mut reference = stage_box(&mut client, project);
    let mut stage = reference.clone();
    stage["uploadId"] = id.clone();
    let inspection = value(client.tool("inspect_import_upload", json!({"uploadId":id})));
    assert_eq!(
        inspection["geometry"]["receipt"]["source_sha256"],
        file["sha256"]
    );
    assert_eq!(inspection["upload"]["status"], "ready");
    stage["uploadVersion"] = inspection["upload"]["uploadVersion"].clone();
    let draft = value(client.tool("stage_import_upload", stage));
    assert_eq!(draft["commandCount"], 2);
    reference["draftRevision"] = draft["draftRevision"].clone();
    let preview = value(client.tool("preview_draft", reference.clone()));
    assert_eq!(preview["geometry"]["measurements"]["bodyCount"], 3);
    let volume = preview["geometry"]["volumeMm3"].as_f64().unwrap();
    assert!((volume - 96_350.0).abs() < 1e-6);
    assert_eq!(load(&store, project).bytes, ARCHIVE);
    approve_commit(&mut client, reference, 2);
    let saved = load(&store, project);
    assert_eq!(preview["sha256"], hash(&saved.bytes));
    let (mut design, history) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    design.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(
        design.measurements().unwrap()["total"]["volume_mm3"],
        48_000.0
    );
}

#[test]
fn real_mcp_runs_readiness_in_a_pinned_background_job() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "Readiness fixture",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let mut client = Client::start(root.path(), project);
    client.pair();
    let job = value(client.tool("analyze_print_readiness", json!({
        "projectId":project,"revision":1,"parameters":{"minimum_wall_mm":0.8,"overhang_angle_deg":45.0}
    })));
    assert_eq!(job["status"], "running");
    let request = json!({"jobId":job["jobId"]});
    let deadline = std::time::Instant::now() + WAIT;
    let completed = loop {
        let state = value(client.tool("get_numerical_job", request.clone()));
        if state["status"] != "running" {
            break state;
        }
        assert!(std::time::Instant::now() < deadline, "readiness timed out");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(completed["status"], "completed", "{completed}");
    assert_eq!(completed["result"]["bodies"].as_array().unwrap().len(), 1);
    assert_eq!(completed["result"]["bodies"][0]["topology"], "Closed");
    assert!(
        completed["result"]["bodies"][0]["triangle_count"]
            .as_u64()
            .unwrap()
            >= 12
    );
    assert_eq!(load(&store, project).bytes, ARCHIVE);
}

#[test]
fn real_mcp_exports_verified_print_step_after_it_stages_in_the_draft() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let mut design = NativeSession::new();
    design
        .apply(
            "solid.box",
            &json!({
                "body_name":"Beam","length":16,"width":8,"height":8,"corner":[0,0,0]
            }),
        )
        .unwrap();
    let body = design.visible_meshes().unwrap().remove(0);
    let face_on = |axis| {
        let triangle = body
            .triangles
            .iter()
            .position(|triangle| {
                triangle
                    .iter()
                    .all(|&vertex| body.positions[vertex as usize][axis] == 0.0)
            })
            .unwrap();
        body.triangle_faces[triangle]
    };
    let archive = design.save_archive_bytes().unwrap();
    let project = create(
        &store,
        "Print fixture",
        ProjectData::general(archive.clone()),
    );
    let mut client = Client::start(root.path(), project);
    client.pair();
    let draft = value(client.tool(
        "create_draft",
        json!({"projectId":project,"baseRevision":1}),
    ));
    let started = value(client.tool("request_print_optimization", json!({
        "draftId":draft["draftId"],"draftRevision":draft["draftRevision"],"parameters":{
            "body":{"body":body.name,"feature":body.feature},"bed_face":face_on(2),"preserve_faces":[face_on(0)],
            "options":vibeshape_derived::print_study::PrintOptions {
                cell_size_mm:1.0,
                min_feature_size_mm:1.0,
                material:vibeshape_derived::structural::StructuralMaterial {
                    young_modulus_mpa:2300.0,
                    poisson_ratio:0.35,
                    yield_strength_mpa:51.0,
                    density_kg_m3:1240.0,
                },
                ..Default::default()
            }
        }
    })));
    assert_eq!(started["status"], "running");
    let request = json!({"jobId":started["jobId"]});
    let deadline = std::time::Instant::now() + WAIT;
    let completed = loop {
        let progress = value(client.tool("get_numerical_job", request.clone()));
        if progress["status"] != "running" {
            break progress;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Print optimization timed out"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(completed["status"], "completed", "{completed}");
    assert_eq!(completed["draft"]["draftRevision"], 1);
    assert_eq!(completed["result"]["sourceVolumeMm3"], 1024.0);
    assert!(completed["result"]["resultVolumeMm3"].as_f64().unwrap() < 1024.0);
    assert_eq!(
        completed["result"]["verification"]["metrics"]["cases"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(value(client.tool("get_numerical_job", request)), completed);
    let export = value(client.tool(
        "prepare_numerical_export",
        json!({"jobId":started["jobId"],"format":"step"}),
    ));
    assert!(client.download(&export).starts_with(b"ISO-10303-21;"));
    let reference = json!({"draftId":draft["draftId"],"draftRevision":1});
    let preview = value(client.tool("preview_draft", reference.clone()));
    assert_eq!(preview["geometry"]["measurements"]["bodyCount"], 2);
    assert_eq!(load(&store, project).bytes, archive);
    approve_commit(&mut client, reference, 2);
    let saved = load(&store, project);
    assert_eq!(preview["sha256"], hash(&saved.bytes));
}

#[test]
fn real_mcp_discovers_inspects_and_commits_brep_and_three_mf_uploads() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "Exchange fixture",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let mut client = Client::start(root.path(), project);
    let tools = client.send("tools/list", json!({}));
    let tools = client.receive(tools);
    let begin = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "begin_import_upload")
        .unwrap();
    let schema = &begin["inputSchema"]["properties"];
    assert!(
        schema["sourceUnit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inch"))
    );
    assert_eq!(schema["plane"]["enum"], json!(["xy", "xz", "yz"]));
    let formats = begin["inputSchema"]["properties"]["format"]["enum"]
        .as_array()
        .unwrap();
    assert!(formats.contains(&json!("brep")) && formats.contains(&json!("three_mf")));
    client.pair();

    let model = value(client.tool(
        "prepare_model_export",
        json!({"projectId":project,"revision":1,"format":"3mf"}),
    ));
    let three_mf = client.download(&model);
    let brep = include_bytes!("../../exchange/tests/fixtures/brep/block.brep");
    for (revision, filename, format, bytes) in [
        (1, "block.brep", "brep", brep.as_slice()),
        (2, "box.3mf", "three_mf", three_mf.as_slice()),
    ] {
        let before = load(&store, project);
        let digest = hash(bytes);
        let mut args = json!({"projectId":project,"revision":revision,"filename":filename,
            "format":format,"byteLength":bytes.len(),"sha256":digest});
        if format == "brep" {
            args["sourceUnit"] = json!("inch");
        } else {
            let mut invalid = args.clone();
            invalid["sourceUnit"] = json!("inch");
            error(
                client.tool("begin_import_upload", invalid),
                "invalid-arguments",
            );
        }
        let upload = value(client.tool("begin_import_upload", args));
        let id = upload["uploadId"].clone();
        let ready = value(client.tool(
            "append_import_chunk",
            json!({
                "uploadId":id,"offset":0,"base64":STANDARD.encode(bytes)
            }),
        ));
        let inspection = value(client.tool("inspect_import_upload", json!({"uploadId":id})));
        assert_eq!(inspection["geometry"]["receipt"]["source_format"], format);
        assert_eq!(inspection["geometry"]["receipt"]["source_sha256"], digest);
        assert_eq!(load(&store, project).bytes, before.bytes);
        let commit = client.start_tool(
            "commit_import_upload",
            json!({
                "uploadId":id,"uploadVersion":ready["uploadVersion"]
            }),
        );
        let challenge = client.prompt("apply ");
        client.answer(&challenge);
        let committed = value(client.receive(commit));
        let saved = load(&store, project);
        assert_eq!(saved.version.head_revision, revision + 1);
        assert_eq!(committed["sha256"], hash(&saved.bytes));
        let (mut design, history) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
        assert_eq!(history, ArchiveHistory::Restored);
        assert_eq!(
            design.visible_meshes().unwrap().len(),
            (revision + 1) as usize
        );
        if format == "brep" {
            let meshes = design.visible_meshes().unwrap();
            assert!(meshes.iter().any(|body| {
                let max = body
                    .positions
                    .iter()
                    .map(|pos| pos[2])
                    .fold(f64::NEG_INFINITY, f64::max);
                let min = body
                    .positions
                    .iter()
                    .map(|pos| pos[2])
                    .fold(f64::INFINITY, f64::min);
                (max - min - 762.).abs() < 1e-5
            }));
        }
        design.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(design.visible_meshes().unwrap().len(), revision as usize);
    }
}

#[test]
fn real_mcp_planar_aliases_inspect_and_publish_svg_and_dxf_as_sketches() {
    let svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="12mm" height="7mm" viewBox="0 0 12 7">
<path d="M0 0H12V7H0Z"/></svg>"#;
    let dxf = b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n90\n4\n70\n1\n10\n0\n20\n0\n10\n12\n20\n0\n10\n12\n20\n7\n10\n0\n20\n7\n0\nENDSEC\n0\nEOF\n";

    for (filename, source, plane) in [
        ("plate.svg", svg.as_slice(), "xz"),
        ("plate.dxf", dxf.as_slice(), "yz"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let store = ProjectStore::at(root.path().to_owned());
        let project = create(&store, filename, ProjectData::general(ARCHIVE.to_vec()));
        let mut client = Client::start(root.path(), project);
        client.pair();
        let begin = json!({"projectId":project,"revision":1,"filename":filename,
            "byteLength":source.len(),"sha256":hash(source),"unit":"in","plane":plane});
        let mut unsupported = begin.clone();
        unsupported["plane"] = json!("face");
        error(
            client.tool("begin_planar_import_upload", unsupported),
            "invalid-arguments",
        );
        let upload = value(client.tool("begin_planar_import_upload", begin));
        let id = upload["uploadId"].clone();
        let chunk = json!({"uploadId":id,"offset":0,"base64":STANDARD.encode(source)});
        error(
            client.tool("append_import_chunk", chunk.clone()),
            "upload-expired",
        );
        let ready = value(client.tool("append_planar_import_chunk", chunk));
        let commit = json!({"uploadId":id,"uploadVersion":ready["uploadVersion"]});
        error(
            client.tool("commit_planar_import_upload", commit.clone()),
            "upload-uninspected",
        );
        let inspection = value(client.tool("inspect_planar_import_upload", json!({"uploadId":id})));
        let receipt = &inspection["geometry"]["receipt"];
        assert_eq!(receipt["plane"], plane);
        assert_eq!(receipt["source_unit"], "inch");
        assert_eq!(receipt["curves"], 4);
        assert_eq!(receipt["source_sha256"], hash(source));
        let sketch = receipt["sketch"].as_u64().unwrap();

        let denied = client.start_tool("commit_planar_import_upload", commit.clone());
        client.prompt("apply ");
        client.answer("");
        error(client.receive(denied), "review-rejected");
        assert_eq!(load(&store, project).bytes, ARCHIVE);

        let approved = client.start_tool("commit_planar_import_upload", commit);
        let challenge = client.prompt("apply ");
        client.answer(&challenge);
        let publication = value(client.receive(approved));
        let saved = load(&store, project);
        assert_eq!(saved.version.head_revision, 2);
        assert_eq!(publication["sha256"], hash(&saved.bytes));
        let (mut design, history) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
        assert_eq!(history, ArchiveHistory::Restored);
        assert!(
            design
                .history()
                .features
                .iter()
                .any(|feature| feature.id == sketch && feature.kind == "sketch")
        );
        design.apply("edit.undo", &json!({})).unwrap();
        assert!(
            !design
                .history()
                .features
                .iter()
                .any(|feature| feature.id == sketch)
        );
        design.apply("edit.redo", &json!({})).unwrap();
        design
            .apply("solid.extrude", &json!({"sketch":sketch,"distance":3}))
            .unwrap();
        let meshes = design.visible_meshes().unwrap();
        // This fixture already contains a saved box. Measure the newly extruded sketch.
        let body = meshes.last().unwrap();
        let spans: [f64; 3] = std::array::from_fn(|axis| {
            let min = body
                .positions
                .iter()
                .map(|p| p[axis])
                .fold(f64::INFINITY, f64::min);
            let max = body
                .positions
                .iter()
                .map(|p| p[axis])
                .fold(f64::NEG_INFINITY, f64::max);
            max - min
        });
        // The SVG declares the viewport width/height in mm. DXF explicitly overrides its header.
        let expected = if plane == "xz" {
            [12., 3., 7.]
        } else {
            [3., 304.8, 177.8]
        };
        for (got, want) in spans.into_iter().zip(expected) {
            assert!((got - want).abs() < 1e-5, "{filename}: {got} != {want}");
        }
    }
}

#[test]
fn real_mcp_pairs_previews_reviews_commits_and_downloads() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "General bracket",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let other = create(
        &store,
        "Other project",
        ProjectData::template(&Document::default()).unwrap(),
    );
    let mut client = Client::start(root.path(), project);
    let list_id = client.send("tools/list", json!({}));
    let list = client.receive(list_id);
    let tools = list["result"]["tools"].as_array().unwrap();
    let catalog =
        vibeshape_automation::catalog::tool_catalog(vibeshape_projects::ProjectKind::General)
            .into_iter()
            .chain(vibeshape_automation::project_organization::tool_catalog())
            .chain(vibeshape_automation::component_library_adapter::tool_catalog())
            .collect::<Vec<_>>();
    assert_eq!(tools.len(), catalog.len());
    for (tool, spec) in tools.iter().zip(catalog) {
        assert_eq!(tool["name"], spec.name);
        assert_eq!(tool["inputSchema"], spec.input_schema);
        assert_eq!(tool["annotations"]["readOnlyHint"], spec.read_only);
    }
    for name in [
        "inspect_body",
        "export_design_recipe",
        "stage_design_recipe",
    ] {
        assert!(tools.iter().any(|tool| tool["name"] == name));
    }
    error(client.tool("apply_command", json!({})), "unsupported-tool");
    error(
        client.tool(
            "create_draft",
            json!({"projectId":project,"baseRevision":1}),
        ),
        "not-paired",
    );
    let initial = client.pair();
    assert_eq!(initial["project"]["projectId"], project);
    assert_eq!(initial["model"]["volumeMm3"], 48_000.0);
    error(
        client.tool(
            "export_design_recipe",
            json!({"projectId":project,"revision":1}),
        ),
        "recipe-failed",
    );
    error(
        client.tool("create_draft", json!({"projectId":other,"baseRevision":1})),
        "wrong-project",
    );
    let reference = stage_box(&mut client, project);
    error(
        client.tool("commit_draft", reference.clone()),
        "preview-required",
    );
    let preview = value(client.tool("preview_draft", reference.clone()));
    assert_eq!(preview["geometry"]["status"], "valid");
    assert!((preview["geometry"]["volumeMm3"].as_f64().unwrap() - 48_350.0).abs() < 1e-6);
    assert_eq!(load(&store, project).bytes, ARCHIVE);

    let mut forged = reference.clone();
    forged["approved"] = true.into();
    error(client.tool("commit_draft", forged), "invalid-arguments");
    let rejected = client.start_tool("commit_draft", reference.clone());
    let first = client.prompt("apply ");
    client.answer("");
    error(client.receive(rejected), "review-rejected");
    assert_eq!(load(&store, project).bytes, ARCHIVE);

    let committing = client.start_tool("commit_draft", reference);
    let second = client.prompt("apply ");
    assert_ne!(first, second);
    client.answer(&second);
    let committed = value(client.receive(committing));
    let after = load(&store, project);
    assert_eq!(committed["project"]["revision"], 2);
    assert_eq!(committed["sha256"], preview["sha256"]);
    assert_eq!(committed["sha256"], hash(&after.bytes));
    let (mut reopened, history) = NativeSession::from_archive_bytes(&after.bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    reopened.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(
        reopened.measurements().unwrap()["total"]["volume_mm3"],
        48_000.0
    );

    let read = value(client.tool("model_info", json!({})));
    assert_eq!(read["project"]["revision"], 2);
    assert_eq!(read["model"]["volumeMm3"], preview["geometry"]["volumeMm3"]);
    let step = value(client.tool(
        "prepare_model_export",
        json!({"projectId":project,"revision":2,"format":"step"}),
    ));
    assert!(client.download(&step).starts_with(b"ISO-10303-21;"));
    let backup = value(client.tool(
        "prepare_project_backup",
        json!({"projectId":project,"revision":2}),
    ));
    assert_eq!(client.download(&backup), after.bytes);
    error(
        client.tool(
            "read_export_chunk",
            json!({"exportId":step["exportId"],"offset":0,"length":1}),
        ),
        "export-unavailable",
    );
}

#[test]
fn real_mcp_refuses_a_stale_project_after_approval() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(&store, "General", ProjectData::general(ARCHIVE.to_vec()));
    let mut client = Client::start(root.path(), project);
    client.pair();
    let reference = stage_box(&mut client, project);
    value(client.tool("preview_draft", reference.clone()));
    let commit = client.start_tool("commit_draft", reference);
    let approval = client.prompt("apply ");
    let base = load(&store, project);
    store
        .execute(Operation::Save {
            version: base.version,
            data: ProjectData::general(BARE_ZIP.to_vec()),
        })
        .unwrap();
    client.answer(&approval);
    error(client.receive(commit), "stale-revision");
    assert_eq!(load(&store, project).bytes, BARE_ZIP);
}

#[test]
fn real_mcp_reviews_catalog_writes_and_never_grants_the_target() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let unrelated = create(
        &store,
        "Hidden project",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let project = create(
        &store,
        "Paired project",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let mut client = Client::start(root.path(), project);
    client.pair();

    let list = value(client.tool("list_projects", json!({})));
    assert_eq!(list["projects"].as_array().unwrap().len(), 1);
    assert_eq!(list["projects"][0]["projectId"], project);
    let id = client.start_tool("list_projects", json!({"includeLocal":true}));
    let challenge = client.prompt("approve ");
    client.answer(&challenge);
    let approved = value(client.receive(id));
    assert_eq!(approved["projects"].as_array().unwrap().len(), 2);
    assert_eq!(
        value(client.tool("list_projects", json!({})))["projects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let binding = json!({"projectId":project,"revision":1,"parameters":{}});
    let library = value(client.tool("library_items", binding));
    assert!(library["items"].as_array().unwrap().is_empty());
    error(
        client.tool(
            "rename_project",
            json!({"expectedProjectId":unrelated,"expectedRevision":1,"name":"Blocked"}),
        ),
        "stale-project",
    );

    let rename = json!({"expectedProjectId":project,"expectedRevision":1,"name":"Renamed project"});
    let id = client.start_tool("rename_project", rename.clone());
    client.prompt("approve ");
    client.answer("deny");
    assert_eq!(client.receive(id)["result"]["isError"], true);
    assert_eq!(load(&store, project).summary.name, "Paired project");
    let id = client.start_tool("rename_project", rename);
    let challenge = client.prompt("approve ");
    client.answer(&challenge);
    let result = value(client.receive(id));
    assert_eq!(result["status"], "renamed");
    assert_eq!(load(&store, project).summary.name, "Renamed project");
    assert_eq!(load(&store, project).bytes, ARCHIVE);

    let id = client.start_tool(
        "open_project",
        json!({"expectedProjectId":project,"expectedRevision":1,"projectId":unrelated}),
    );
    let challenge = client.prompt("approve ");
    client.answer(&challenge);
    let result = value(client.receive(id));
    assert_eq!(result["status"], "opened");
    error(client.tool("model_info", json!({})), "not-paired");
    let Reply::Catalog(catalog) = store.execute(Operation::List).unwrap() else {
        panic!("expected catalog")
    };
    assert_eq!(catalog.active, Some(unrelated));
}

#[test]
fn real_mcp_template_discovery_exposes_backup_and_project_tools_without_cad_writes() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "Template",
        ProjectData::template(&Document::default()).unwrap(),
    );
    let mut client = Client::start(root.path(), project);
    let id = client.send("tools/list", json!({}));
    let list = client.receive(id);
    let names = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "model_info",
            "prepare_project_backup",
            "read_export_chunk",
            "discard_export",
            "model_history_state",
            "list_projects",
            "create_project",
            "open_project",
            "rename_project",
        ]
    );
    assert_eq!(client.pair()["model"]["dimensionsMm"]["width"], 60.0);
    error(
        client.tool(
            "create_draft",
            json!({"projectId":project,"baseRevision":1}),
        ),
        "unsupported-tool",
    );
    let file = value(client.tool(
        "prepare_project_backup",
        json!({"projectId":project,"revision":1}),
    ));
    assert_eq!(
        Document::from_bytes(&client.download(&file)).unwrap(),
        Document::default()
    );
}

#[test]
fn real_mcp_exports_inspects_and_appends_a_recipe_with_durable_undo() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let mut source = NativeSession::new();
    source
        .apply(
            "solid.box",
            &json!({"length": 60, "width": 40, "height": 20}),
        )
        .unwrap();
    source
        .apply(
            "solid.sphere",
            &json!({"radius": 3, "center": [80, 0, 0], "operation": "new"}),
        )
        .unwrap();
    let source_volume = source.measurements().unwrap()["total"]["volume_mm3"]
        .as_f64()
        .unwrap();
    assert!(source_volume > 48_000.0);
    let archive = source.save_archive_bytes().unwrap();
    let project = create(
        &store,
        "Recipe fixture",
        ProjectData::general(archive.clone()),
    );
    let mut client = Client::start(root.path(), project);
    let info = client.pair();
    let body = info["model"]["bodies"][0]
        .as_str()
        .expect("discoverable body");
    let measured = value(client.tool(
        "inspect_body",
        json!({"projectId":project,"revision":1,"body":body}),
    ));
    assert_eq!(measured["measurements"]["faces"], 6);
    assert_eq!(measured["measurements"]["volume_mm3"], 48_000.0);
    let exported = value(client.tool(
        "export_design_recipe",
        json!({"projectId":project,"revision":1}),
    ));
    assert_eq!(exported["recipe"]["format"], "vibeshape.recipe");
    assert_eq!(load(&store, project).bytes, archive);
    let draft = value(client.tool(
        "create_draft",
        json!({"projectId":project,"baseRevision":1}),
    ));
    let mut invalid = exported["recipe"].clone();
    invalid["version"] = json!(2);
    error(
        client.tool(
            "stage_design_recipe",
            json!({"draftId":draft["draftId"],"draftRevision":0,"recipe":invalid}),
        ),
        "recipe-failed",
    );
    let staged = value(client.tool(
        "stage_design_recipe",
        json!({"draftId":draft["draftId"],"draftRevision":0,"recipe":exported["recipe"]}),
    ));
    let reference = json!({"draftId":staged["draftId"],"draftRevision":staged["draftRevision"]});
    let preview = value(client.tool("preview_draft", reference.clone()));
    assert_eq!(preview["geometry"]["operation"], "appendRecipe");
    assert!(
        (preview["geometry"]["volumeMm3"].as_f64().unwrap() - source_volume * 2.0).abs() < 1e-6
    );
    assert_eq!(load(&store, project).bytes, archive);
    let committing = client.start_tool("commit_draft", reference);
    let approval = client.prompt("apply ");
    client.answer(&approval);
    let committed = value(client.receive(committing));
    let saved = load(&store, project);
    assert_eq!(committed["sha256"], preview["sha256"]);
    assert_eq!(preview["sha256"], hash(&saved.bytes));
    let (mut design, history) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    design.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(
        design.measurements().unwrap()["total"]["volume_mm3"],
        source_volume
    );
    error(
        client.tool(
            "export_design_recipe",
            json!({"projectId":project,"revision":1}),
        ),
        "stale-revision",
    );
}

#[test]
fn real_mcp_semantic_edits_and_reads_share_the_reviewed_revision() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "Semantic fixture",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let mut client = Client::start(root.path(), project);
    client.pair();

    let draft = value(client.tool(
        "create_draft",
        json!({"projectId":project,"baseRevision":1}),
    ));
    let stage = |parameters: Value| json!({"draftId":draft["draftId"],"draftRevision":0,"parameters":parameters});
    error(
        client.tool("create_sphere", stage(json!({"radiusMm":-2}))),
        "invalid-arguments",
    );
    let staged = value(client.tool(
        "create_sphere",
        stage(json!({"radiusMm": 3,"centerMm":[80,0,0],"label":"Sphere"})),
    ));
    let reference = json!({"draftId":staged["draftId"],"draftRevision":staged["draftRevision"]});
    error(
        client.tool("draft_measurements", reference.clone()),
        "preview-required",
    );
    value(client.tool("preview_draft", reference.clone()));
    let geometry = value(client.tool("draft_measurements", reference.clone()));
    let added = 36.0 * std::f64::consts::PI;
    assert!(
        (geometry["data"]["total"]["volume_mm3"].as_f64().unwrap() - 48_000.0 - added).abs() < 1e-6
    );
    let tree = value(client.tool("draft_tree", reference.clone()));
    let features = tree["data"]["features"].as_array().unwrap();
    assert_eq!(features.len(), 2);
    assert_eq!(features[1]["name"], "Sphere");
    let sphere = features[1]["id"].as_u64().unwrap();
    assert_eq!(load(&store, project).bytes, ARCHIVE);
    approve_commit(&mut client, reference, 2);

    let read = |revision| json!({"projectId":project,"revision":revision});
    error(client.tool("model_history", read(1)), "stale-revision");
    let state = value(client.tool("model_history_state", read(2)));
    assert_eq!(state["data"]["canUndo"], true);

    publish_edit(
        &mut client,
        project,
        2,
        "create_variable",
        json!({"name":"wall","expression":"2.5 cm"}),
    );
    let vars = value(client.tool("model_variables", read(3)));
    assert_eq!(vars["data"]["variables"][0]["expression"], "2.5 cm");
    assert_eq!(vars["data"]["variables"][0]["value"], 25.0);

    let slider = json!({"dimension":"length","group":"Sizes","min":10,"max":40,"step":1,"configurations":{"Light":15}});
    publish_edit(
        &mut client,
        project,
        3,
        "set_variable_customizer",
        json!({"name":"wall","slider":slider}),
    );
    let customizer = value(client.tool("model_variable_customizer", read(4)));
    assert_eq!(
        customizer["data"]["customizer"]["wall"]["configurations"]["Light"],
        15.0
    );

    publish_edit(
        &mut client,
        project,
        4,
        "change_metadata",
        json!({"action":"createFolder","name":"Solids","featureIds":[sphere]}),
    );
    let folders = value(client.tool("model_folders", read(5)));
    assert_eq!(folders["data"]["folders"][0]["features"], json!([sphere]));
    assert_eq!(folders["data"]["folders"][0]["name"], "Solids");

    publish_edit(&mut client, project, 5, "undo_model", json!({}));
    assert_eq!(
        value(client.tool("model_folders", read(6)))["data"]["folders"],
        json!([])
    );
    assert_eq!(
        value(client.tool("model_history_state", read(6)))["data"]["canRedo"],
        true
    );
    publish_edit(&mut client, project, 6, "redo_model", json!({}));
    assert_eq!(
        value(client.tool("model_folders", read(7)))["data"]["folders"][0]["name"],
        "Solids"
    );
}

fn publish_edit(
    client: &mut Client,
    project: ProjectId,
    revision: u64,
    name: &str,
    parameters: Value,
) {
    let draft = value(client.tool(
        "create_draft",
        json!({"projectId":project,"baseRevision":revision}),
    ));
    let edit = value(client.tool(
        name,
        json!({"draftId":draft["draftId"],"draftRevision":0,"parameters":parameters}),
    ));
    let reference = json!({"draftId":edit["draftId"],"draftRevision":edit["draftRevision"]});
    value(client.tool("preview_draft", reference.clone()));
    approve_commit(client, reference, revision + 1);
}

fn approve_commit(client: &mut Client, reference: Value, revision: u64) {
    let commit = client.start_tool("commit_draft", reference);
    let approval = client.prompt("apply ");
    client.answer(&approval);
    assert_eq!(
        value(client.receive(commit))["project"]["revision"],
        revision
    );
}

#[test]
fn real_mcp_builds_and_cuts_a_dimensioned_sketch_extrusion() {
    let root = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let project = create(
        &store,
        "Profile fixture",
        ProjectData::general(ARCHIVE.to_vec()),
    );
    let mut client = Client::start(root.path(), project);
    client.pair();
    publish_edit(
        &mut client,
        project,
        1,
        "create_sketch",
        json!({"plane":"XY","label":"Cut profile","profile":{"kind":"rectangle","widthMm":10,"depthMm":7}}),
    );
    let history = value(client.tool("model_history", json!({"projectId":project,"revision":2})));
    let profile = history["data"]["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|feature| feature["name"] == "Cut profile")
        .expect("authored sketch");
    assert_eq!(profile["kind"], "sketch");
    publish_edit(
        &mut client,
        project,
        2,
        "create_extrude",
        json!({"sketchId":profile["id"],"distanceMm":5,"label":"Cut tool extrusion"}),
    );
    let additive = value(client.tool("model_info", json!({})));
    assert!((additive["model"]["volumeMm3"].as_f64().unwrap() - 48_350.0).abs() < 1e-6);
    let tool = additive["model"]["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|body| body.as_str().filter(|name| *name != "Reference box"))
        .expect("native extrusion body");
    publish_edit(
        &mut client,
        project,
        3,
        "create_body_subtract",
        json!({"target":"Reference box","tools":[tool]}),
    );
    let cut = value(client.tool("model_info", json!({})));
    assert!((cut["model"]["volumeMm3"].as_f64().unwrap() - 47_650.0).abs() < 1e-6);
    let saved = load(&store, project);
    let (mut design, history) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    design.apply("edit.undo", &json!({})).unwrap();
    assert!(
        (design.measurements().unwrap()["total"]["volume_mm3"]
            .as_f64()
            .unwrap()
            - 48_350.0)
            .abs()
            < 1e-6
    );
}
