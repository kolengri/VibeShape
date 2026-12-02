#![cfg(feature = "stdio")]

use std::sync::{Arc, Mutex};

use rmcp::{ServiceExt, transport::async_rw::AsyncRwTransport};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};
use tokio_util::sync::CancellationToken;
use vibeshape_automation::{AutomationServer, Host, HostFuture, Review};
use vibeshape_projects::{
    LoadedProject, Operation, ProjectData, ProjectId, ProjectKind, ProjectStore, ProjectSummary,
    ProjectVersion, Reply,
};

const BOX: &[u8] = include_bytes!("../../projects/tests/fixtures/box.archive");

struct Saved(ProjectStore);

impl Host for Saved {
    fn offer(&self, id: ProjectId) -> HostFuture<'_, ProjectSummary> {
        Box::pin(async move {
            let Reply::Catalog(catalog) = self
                .0
                .execute(Operation::List)
                .map_err(|error| error.to_string())?
            else {
                return Err("fixture catalog is unavailable".into());
            };
            catalog
                .project(id)
                .cloned()
                .ok_or_else(|| "fixture project is unavailable".into())
        })
    }

    fn load(&self, expected: ProjectVersion) -> HostFuture<'_, LoadedProject> {
        Box::pin(async move {
            match self
                .0
                .execute(Operation::LoadHead(expected))
                .map_err(|error| error.to_string())?
            {
                Reply::Loaded {
                    project: Some(project),
                    ..
                } if project.version == expected => Ok(project),
                _ => Err("fixture project is unavailable".into()),
            }
        })
    }

    fn review(&self, review: Review, _: CancellationToken) -> HostFuture<'_, bool> {
        Box::pin(async move {
            Ok(matches!(
                review,
                Review::Pair { .. } | Review::Commit { .. }
            ))
        })
    }

    fn commit(
        &self,
        version: ProjectVersion,
        data: ProjectData,
        _: CancellationToken,
    ) -> HostFuture<'_, ProjectSummary> {
        Box::pin(async move {
            match self
                .0
                .execute(Operation::Save { version, data })
                .map_err(|error| error.to_string())?
            {
                Reply::Catalog(catalog) => catalog
                    .project(version.id)
                    .cloned()
                    .ok_or_else(|| "fixture save disappeared".into()),
                _ => Err("unexpected save result".into()),
            }
        })
    }
}

struct Client {
    input: WriteHalf<DuplexStream>,
    output: BufReader<ReadHalf<DuplexStream>>,
    id: u64,
}

impl Client {
    async fn start(server: AutomationServer) -> Self {
        let (client, host) = tokio::io::duplex(128 * 1024);
        let (output, input) = tokio::io::split(client);
        let (read, write) = tokio::io::split(host);
        tokio::spawn(async move {
            server
                .serve(AsyncRwTransport::new(read, write))
                .await
                .unwrap()
                .waiting()
                .await
                .unwrap();
        });
        let mut client = Self {
            input,
            output: BufReader::new(output),
            id: 0,
        };
        let response = client.request("initialize", json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"Recovery fixture","version":"1"}})).await;
        assert_eq!(response["protocolVersion"], "2025-11-25");
        client
            .write(json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}))
            .await;
        client
    }

    async fn write(&mut self, value: Value) {
        self.input
            .write_all(format!("{value}\n").as_bytes())
            .await
            .unwrap();
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.write(json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params}))
            .await;
        let mut line = String::new();
        self.output.read_line(&mut line).await.unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], self.id);
        assert!(reply.get("error").is_none(), "{reply}");
        reply["result"].clone()
    }

    async fn tool(&mut self, name: &str, arguments: Value) -> Value {
        let response = self
            .request("tools/call", json!({"name":name,"arguments":arguments}))
            .await;
        assert_ne!(response["isError"], true, "{response}");
        response["structuredContent"]["result"].clone()
    }
}

#[tokio::test]
async fn authenticated_local_owner_restores_two_operations_over_mcp() {
    let temp = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(temp.path().to_owned());
    let Reply::Catalog(catalog) = store
        .execute(Operation::Create {
            name: "Private intent".into(),
            data: ProjectData::general(BOX.to_vec()),
        })
        .unwrap()
    else {
        panic!("expected a project catalog")
    };
    let project = catalog.active.unwrap();
    let host = Arc::new(Saved(store));
    let connect = |lineage, retained| {
        AutomationServer::reconnectable(
            host.clone(),
            project,
            ProjectKind::General,
            CancellationToken::new(),
            lineage,
            retained,
        )
    };
    let owner = connect([7; 32], None);
    let mut before = Client::start(owner.clone()).await;
    before.tool("model_info", json!({})).await;
    let names = before.request("tools/list", json!({})).await;
    assert!(
        names["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "restore_draft")
    );
    let draft = before
        .tool(
            "create_draft",
            json!({"projectId":project,"baseRevision":1}),
        )
        .await;
    let original = &draft["draftId"];
    for (revision, width) in [(0, 6), (1, 2)] {
        let value = before.tool("create_box", json!({"draftId":original,"draftRevision":revision,"widthMm":width,"depthMm":4,"heightMm":3})).await;
        assert_eq!(value["draftRevision"], revision + 1);
    }
    let retained = owner.suspend().await.unwrap();
    drop(before);
    let after_owner = connect([7; 32], Some(retained));
    let mut after = Client::start(after_owner.clone()).await;
    after.tool("model_info", json!({})).await;
    let list = after.tool("list_recoverable_drafts", json!({})).await;
    assert_eq!(list["items"][0]["commandCount"], 2);
    let restored = after
        .tool(
            "restore_draft",
            json!({"recoveryId":list["items"][0]["recoveryId"],"baseRevision":1}),
        )
        .await;
    assert_ne!(restored["draft"]["draftId"], *original);
    let reference = json!({"draftId":restored["draft"]["draftId"],"draftRevision":2});
    let preview = after.tool("preview_draft", reference.clone()).await;
    assert_eq!(preview["geometry"]["volumeMm3"], 48_096.0);
    let unchanged = host.offer(project).await.unwrap().version();
    assert_eq!(host.load(unchanged).await.unwrap().bytes, BOX);
    assert_eq!(
        after.tool("commit_draft", reference).await["project"]["revision"],
        2
    );
    assert!(
        after.tool("list_recoverable_drafts", json!({})).await["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    after_owner.revoke();
    assert!(after_owner.suspend().await.is_none());
}

#[derive(Clone, Copy)]
enum PairDecision {
    Approve,
    Reject,
    AdvanceHead,
}

struct PairProbe {
    saved: Saved,
    decision: PairDecision,
    events: Mutex<Vec<(&'static str, ProjectVersion)>>,
}

impl Host for PairProbe {
    fn offer(&self, id: ProjectId) -> HostFuture<'_, ProjectSummary> {
        self.saved.offer(id)
    }

    fn load(&self, version: ProjectVersion) -> HostFuture<'_, LoadedProject> {
        self.events.lock().unwrap().push(("load", version));
        self.saved.load(version)
    }

    fn review(&self, request: Review, _: CancellationToken) -> HostFuture<'_, bool> {
        Box::pin(async move {
            let Review::Pair { project, .. } = request else {
                panic!("expected a pairing review");
            };
            let version = project.version();
            self.events.lock().unwrap().push(("review", version));
            if matches!(self.decision, PairDecision::AdvanceHead) {
                self.saved
                    .0
                    .execute(Operation::Save {
                        version,
                        data: ProjectData::general(
                            include_bytes!("../../projects/tests/fixtures/box.zip").to_vec(),
                        ),
                    })
                    .unwrap();
            }
            Ok(!matches!(self.decision, PairDecision::Reject))
        })
    }

    fn commit(
        &self,
        _: ProjectVersion,
        _: ProjectData,
        _: CancellationToken,
    ) -> HostFuture<'_, ProjectSummary> {
        panic!("the pairing fixture does not write through MCP")
    }
}

#[tokio::test]
async fn pairing_offers_metadata_then_loads_only_the_reviewed_head() {
    for (decision, expected_error) in [
        (PairDecision::Approve, None),
        (PairDecision::Reject, Some("review-rejected")),
        (PairDecision::AdvanceHead, Some("project-unavailable")),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let store = ProjectStore::at(temp.path().to_owned());
        let Reply::Catalog(catalog) = store
            .execute(Operation::Create {
                name: "Pairing boundary".into(),
                data: ProjectData::general(BOX.to_vec()),
            })
            .unwrap()
        else {
            panic!("expected a catalog")
        };
        let id = catalog.active.unwrap();
        let offered = catalog.project(id).unwrap().version();
        let host = Arc::new(PairProbe {
            saved: Saved(store),
            decision,
            events: Mutex::new(Vec::new()),
        });
        let server = AutomationServer::new(
            host.clone(),
            id,
            ProjectKind::General,
            CancellationToken::new(),
        );
        let mut client = Client::start(server).await;
        assert!(host.events.lock().unwrap().is_empty());
        let response = client
            .request("tools/call", json!({"name":"model_info","arguments":{}}))
            .await;
        let mut events = vec![("review", offered)];
        if !matches!(decision, PairDecision::Reject) {
            events.push(("load", offered));
        }
        assert_eq!(*host.events.lock().unwrap(), events);
        if let Some(code) = expected_error {
            assert_eq!(response["isError"], true);
            assert_eq!(response["structuredContent"]["code"], code);
            let retry = client
                .request("tools/call", json!({"name":"model_info","arguments":{}}))
                .await;
            assert_eq!(retry["structuredContent"]["code"], "not-paired");
            assert_eq!(*host.events.lock().unwrap(), events);
        } else {
            assert_ne!(response["isError"], true);
            assert_eq!(
                response["structuredContent"]["result"]["model"]["volumeMm3"],
                48_000.0
            );
        }
    }
}
