use serde_json::json;
use vibeshape_automation::wire::scope::{Action, ChatLine, ChatRole, ResultFrame, SavedChat};
use vibeshape_projects::{
    Catalog, Operation, ProjectData, ProjectKind, ProjectVersion, Reply as StoreReply,
};

use super::{
    Editor, Project, Reply, Respond, Version, fail, finish_response, now_ms, shared_response,
};

impl Editor {
    pub(super) fn automation_scoped(
        &mut self,
        generation: u64,
        version: ProjectVersion,
        action: Action,
        bytes: Vec<u8>,
        respond: Respond,
    ) {
        let reviewed = action.requires_review();
        if reviewed {
            let Some(grant) = self.automation_host.grant.take() else {
                return fail(respond, "The exact scoped action needs host approval.");
            };
            if grant.version != Version::from(version)
                || now_ms() >= grant.expires
                || action.digest(version.into(), &bytes).ok().as_deref() != Some(&grant.digest)
            {
                return fail(
                    respond,
                    "The scoped operation differs from the approved action.",
                );
            }
        }
        match action {
            Action::ReadChat => self.automation_saved_chat(generation, version, respond),
            action @ (Action::Catalog | Action::CatalogTarget { .. } | Action::LocalCatalog) => {
                self.automation_store_scope(
                    generation,
                    version,
                    Operation::CompareHeadAndList(version),
                    false,
                    respond,
                    move |_, reply| match reply {
                        StoreReply::Catalog(catalog) => action.catalog_frame(catalog, version.id),
                        _ => Err(unexpected()),
                    },
                )
            }
            Action::Rename {
                previous_name,
                name,
            } => self.automation_store_scope(
                generation,
                version,
                Operation::CompareHeadAndRename {
                    version,
                    expected_name: previous_name,
                    name,
                },
                true,
                respond,
                move |s, reply| {
                    let StoreReply::Catalog(catalog) = reply else {
                        return Err(unexpected());
                    };
                    let result = project_frame(&catalog, version.id, "renamed")?;
                    s.install_scoped_project_catalog(catalog, None)?;
                    Ok(result)
                },
            ),
            action @ (Action::Create { .. } | Action::Open { .. }) => {
                self.automation_scope_switch(generation, version, action, bytes, respond)
            }
            component => {
                let Some(operation) = component.into_component(bytes) else {
                    return fail(respond, "The scoped store action is unavailable.");
                };
                self.automation_store_scope(
                    generation,
                    version,
                    Operation::CompareHeadAndComponents { version, operation },
                    reviewed,
                    respond,
                    |_, reply| match reply {
                        StoreReply::Components(reply) => ResultFrame::component(reply),
                        _ => Err(unexpected()),
                    },
                );
            }
        }
    }

    fn automation_store_scope(
        &mut self,
        generation: u64,
        version: ProjectVersion,
        operation: Operation,
        writing: bool,
        respond: Respond,
        finish: impl FnOnce(&mut Editor, StoreReply) -> Result<ResultFrame, String> + Send + 'static,
    ) {
        let response = shared_response(respond);
        let callback = response.clone();
        if writing {
            self.automation_host.publishing = true;
        }
        if let Err(message) = self.project_operation(operation, move |s, result| {
            if writing {
                s.automation_host.publishing = false;
            }
            let result = result.map_err(|error| error.to_string()).and_then(|reply| {
                if !writing
                    && (!s.automation_owns(generation) || s.automation_check_pin() != Ok(version))
                {
                    return Err("The attachment changed before the read completed.".into());
                }
                finish(s, reply)
            });
            reply_to(callback, result);
        }) {
            if writing {
                self.automation_host.publishing = false;
            }
            reply_to(response, Err(message));
        }
    }

    fn automation_saved_chat(&self, generation: u64, version: ProjectVersion, respond: Respond) {
        let Some(app) = self.handle.clone() else {
            return fail(respond, "The editor has no live attachment.");
        };
        let complete = move |history: Result<vibeshape_assistant::History, String>| {
            app.update(move |s: &mut Editor, _| {
                if !s.automation_owns(generation) || s.automation_check_pin() != Ok(version) {
                    return fail(
                        respond,
                        "The attachment changed before saved chat was read.",
                    );
                }
                let frame = history.and_then(|history| {
                    let saved = history
                        .conversations
                        .into_iter()
                        .find(|row| Some(row.id) == history.active)
                        .map(|row| SavedChat {
                            id: row.id,
                            messages: row
                                .messages
                                .into_iter()
                                .map(|message| ChatLine {
                                    role: match message.role {
                                        vibeshape_assistant::Role::User => ChatRole::User,
                                        vibeshape_assistant::Role::Assistant => ChatRole::Assistant,
                                        vibeshape_assistant::Role::Tool => ChatRole::Tool,
                                    },
                                    text: message.text,
                                })
                                .collect(),
                        });
                    serde_json::to_vec(&saved)
                        .map(|bytes| ResultFrame {
                            data: json!({"kind":"chat"}),
                            bytes,
                        })
                        .map_err(|error| error.to_string())
                });
                reply_to(shared_response(respond), frame);
            });
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || complete(vibeshape_assistant::load_history(version.id)));
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            complete(vibeshape_assistant::load_history(version.id).await)
        });
    }

    fn automation_scope_switch(
        &mut self,
        generation: u64,
        version: ProjectVersion,
        action: Action,
        bytes: Vec<u8>,
        respond: Respond,
    ) {
        let response = shared_response(respond);
        match action {
            Action::Create { name } => self.validate_scoped_switch(
                generation,
                version,
                ProjectKind::General,
                bytes,
                response,
                move |bytes| Operation::CompareHeadAndCreate {
                    version,
                    name,
                    data: ProjectData::general(bytes),
                },
            ),
            Action::Open { target } => {
                let target: ProjectVersion = target.into();
                let callback = response.clone();
                if let Err(message) =
                    self.project_operation(Operation::Load(target.id), move |s, result| {
                        let project = match result {
                            Ok(StoreReply::Loaded {
                                project: Some(project),
                                ..
                            }) if project.version.head_revision == target.head_revision => project,
                            _ => {
                                return reply_to(
                                    callback,
                                    Err("The approved target project changed before validation."
                                        .into()),
                                );
                            }
                        };
                        if !s.automation_owns(generation) || s.automation_check_pin() != Ok(version)
                        {
                            return reply_to(
                                callback,
                                Err("The paired project changed before the switch.".into()),
                            );
                        }
                        s.validate_scoped_switch(
                            generation,
                            version,
                            project.summary.kind,
                            project.bytes,
                            callback,
                            move |_| Operation::CompareHeadAndActivate {
                                version,
                                target: project.version,
                            },
                        );
                    })
                {
                    reply_to(response, Err(message));
                }
            }
            _ => reply_to(response, Err(unexpected())),
        }
    }

    fn validate_scoped_switch(
        &mut self,
        generation: u64,
        version: ProjectVersion,
        kind: ProjectKind,
        bytes: Vec<u8>,
        response: super::SharedResponse,
        operation: impl FnOnce(Vec<u8>) -> Operation + Send + 'static,
    ) {
        let Some(respond) = super::take_response(response) else {
            return;
        };
        self.validate_automation_archive(
            ArchiveCheck::Project(kind),
            bytes,
            respond,
            move |s, result, respond| {
                let bytes = match result {
                    Ok(bytes) => bytes,
                    Err(error) => return fail(respond, error),
                };
                if !s.automation_owns(generation) || s.automation_check_pin() != Ok(version) {
                    return fail(respond, "The paired project changed before the switch.");
                }
                s.automation_store_scope(
                    generation,
                    version,
                    operation(bytes),
                    true,
                    respond,
                    move |s, reply| {
                        let StoreReply::Catalog(catalog) = reply else {
                            return Err(unexpected());
                        };
                        let id = catalog.active.ok_or_else(unexpected)?;
                        let result = project_frame(&catalog, id, "opening")?;
                        #[cfg(not(target_arch = "wasm32"))]
                        s.install_scoped_project_catalog(catalog, Some(id))?;
                        #[cfg(target_arch = "wasm32")]
                        if s.automation_owns(generation) {
                            s.automation_host.catalog_switch = Some((catalog, id));
                            s.automation_host.publishing = true;
                        } else {
                            s.install_scoped_project_catalog(catalog, Some(id))?;
                        }
                        Ok(result)
                    },
                );
            },
        );
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn finish_scoped_catalog_selection(&mut self) {
        if let Some((catalog, id)) = self.automation_host.catalog_switch.take() {
            self.automation_host.publishing = false;
            if let Err(message) = self.install_scoped_project_catalog(catalog, Some(id)) {
                self.message = message;
            }
        }
    }
}

#[cfg(test)]
pub(super) fn validate_project(kind: ProjectKind, bytes: &[u8]) -> Result<(), String> {
    validate_archive(ArchiveCheck::Project(kind), bytes, || false)
}

#[derive(Clone, Copy)]
pub(super) enum ArchiveCheck {
    Project(ProjectKind),
    ReviewedCandidate,
}

pub(super) fn validate_archive(
    check: ArchiveCheck,
    bytes: &[u8],
    cancelled: impl Fn() -> bool,
) -> Result<(), String> {
    if cancelled() {
        return Err("Archive validation cancelled.".into());
    }
    if bytes.is_empty() || bytes.len() > vibeshape_automation::wire::MAX_PAYLOAD_BYTES {
        return Err("The target exceeds the scoped operation limits.".into());
    }
    match check {
        ArchiveCheck::Project(ProjectKind::Template) => {
            vibeshape_document::Document::from_bytes(bytes).map_err(|error| error.to_string())?;
        }
        ArchiveCheck::Project(ProjectKind::General) | ArchiveCheck::ReviewedCandidate => {
            let reviewed = matches!(check, ArchiveCheck::ReviewedCandidate);
            let design = if reviewed {
                vibeshape_workbench::NativeSession::from_reviewed_archive(bytes, &cancelled)
                    .map_err(|error| error.to_string())?
            } else if bytes.starts_with(&vibeshape_workbench::ARCHIVE_MAGIC) {
                vibeshape_workbench::NativeSession::from_archive_bytes(bytes)
                    .map_err(|error| error.to_string())?
                    .0
            } else {
                vibeshape_workbench::NativeSession::from_bytes(bytes)
                    .map_err(|error| error.to_string())?
            };
            if cancelled() {
                return Err("Archive validation cancelled.".into());
            }
            design.measurements().map_err(|error| error.to_string())?;
            if reviewed {
                design.display_meshes().map_err(|error| error.to_string())?;
                let _: Option<crate::sketch_ui::Sketch> = design
                    .inspect_active_sketch()
                    .map_err(|error| error.to_string())?
                    .map(serde_json::from_value)
                    .transpose()
                    .map_err(|error| error.to_string())?;
                design.body_entries().map_err(|error| error.to_string())?;
                design
                    .content_fingerprint()
                    .map_err(|error| error.to_string())?;
                design.display_units().map_err(|error| error.to_string())?;
            }
        }
    }
    Ok(())
}

fn project_frame(catalog: &Catalog, id: u64, status: &str) -> Result<ResultFrame, String> {
    let project = catalog.project(id).ok_or_else(unexpected)?;
    Ok(ResultFrame::data(
        json!({"status":status,"project":Project::from_summary(project.clone(),project.version())}),
    ))
}

fn reply_to(response: super::SharedResponse, result: Result<ResultFrame, String>) {
    match result {
        Ok(frame) => finish_response(response, Reply::Scoped { data: frame.data }, frame.bytes),
        Err(message) => finish_response(response, Reply::Error { message }, Vec::new()),
    }
}

fn unexpected() -> String {
    "The shared store returned an unexpected response.".into()
}
