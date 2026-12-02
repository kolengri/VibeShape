use rune::{El, ScrollSpec, TextEdit, col, row, text, text_input, tok::type_};
use vibeshape_projects::{
    Reply,
    components::{ComponentOp, ComponentReply, Item, ItemId, Pin},
};
use vibeshape_workbench::component_library::{
    ComponentEdit, ComponentLibrarySnapshot, ComponentSource, LibraryBinding,
};

use crate::{Editor, button as action_button, editor_view::theme};

pub(super) enum LibraryRequest {
    Snapshot,
    Capture(ComponentSource),
    Apply(ComponentEdit),
}

#[derive(Default)]
pub(super) struct Controls {
    visible: bool,
    storage_busy: bool,
    snapshot_requested: Option<u64>,
    snapshot_revision: Option<u64>,
    pending: Option<Pending>,
    items: Vec<Item>,
    snapshot: ComponentLibrarySnapshot,
    selected: Option<ItemId>,
    chosen_source: Option<ComponentSource>,
    reference: Option<u64>,
    verified: Option<Pin>,
    query: TextEdit,
    version: TextEdit,
    name: TextEdit,
    tags: TextEdit,
    status: String,
}

struct Publication {
    revision: u64,
    item: Option<(ItemId, u64)>,
    name: String,
    tags: Vec<String>,
}

enum Pending {
    Publish(Publication),
    Write,
    Apply,
}

#[derive(Clone, Copy)]
enum Insert {
    Copy,
    Pinned,
    Update(u64),
}

impl Controls {
    fn item(&self) -> Option<&Item> {
        self.items
            .iter()
            .find(|item| Some(item.id) == self.selected)
    }

    fn pin(&self) -> Option<Pin> {
        let item = self.item()?;
        let version: u32 = self.version.text.trim().parse().ok()?;
        (version > 0 && version <= item.latest).then_some(Pin {
            item: item.id,
            version,
        })
    }

    fn set_items(&mut self, items: Vec<Item>) {
        self.items = items;
        if self.item().is_none() {
            self.selected = None;
            self.verified = None;
        }
    }

    fn select(&mut self, id: ItemId) {
        self.selected = Some(id);
        self.verified = None;
        self.version = TextEdit::default();
        if let Some(item) = self.item() {
            let name = item.name.clone();
            let tags = item.tags.join(", ");
            self.name = TextEdit::new(name);
            self.tags = TextEdit::new(tags);
        }
        self.status.clear();
    }

    fn metadata(&self) -> (String, Vec<String>) {
        (
            self.name.text.trim().to_owned(),
            self.tags
                .text
                .split(',')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    }

    fn busy(&self) -> bool {
        self.storage_busy || self.pending.is_some() || self.snapshot_requested.is_some()
    }
}

impl Editor {
    pub(super) fn refresh_component_sources_if_stale(&mut self) {
        if self.components.snapshot_revision != Some(self.general.revision) {
            self.refresh_component_sources();
        }
    }

    pub(super) fn refresh_component_sources(&mut self) {
        if !self.components.visible
            || !self.general.active
            || self.general.busy()
            || self.file_busy
            || self.components.snapshot_requested.is_some()
        {
            return;
        }
        let revision = self.general.revision;
        if let Err(message) = self.request_component_library(LibraryRequest::Snapshot) {
            self.components.status = message;
        } else {
            self.components.snapshot_requested = Some(revision);
        }
    }

    pub(super) fn finish_component_snapshot(
        &mut self,
        result: Result<ComponentLibrarySnapshot, String>,
    ) {
        let Some(revision) = self.components.snapshot_requested.take() else {
            return;
        };
        if !self.general.active || self.general.revision != revision {
            return;
        }
        let snapshot = match result {
            Ok(snapshot) => snapshot,
            Err(message) => {
                self.components.status = message;
                return;
            }
        };
        let controls = &mut self.components;
        let old_source = controls.chosen_source.take();
        controls.chosen_source = old_source
            .filter(|source| snapshot.sources.iter().any(|entry| entry.source == *source));
        controls.reference = controls.reference.filter(|id| {
            snapshot
                .references
                .iter()
                .any(|entry| entry.definition == *id)
        });
        controls.snapshot = snapshot;
        controls.snapshot_revision = Some(revision);
        if self.general.assembly.active {
            self.component_action(Editor::refresh_assembly);
        }
    }

    pub(super) fn finish_component_capture(&mut self, result: Result<Vec<u8>, String>) {
        let Some(Pending::Publish(publication)) = self.components.pending.take() else {
            return;
        };
        self.component_action(|s| {
            let source = result?;
            if !s.general.active || s.general.revision != publication.revision {
                return Err("The active model changed before publication.".into());
            }
            s.write_component_catalog(
                ComponentOp::Publish {
                    item: publication.item,
                    name: publication.name,
                    tags: publication.tags,
                    source,
                },
                "Component version published.",
            )
        });
    }

    /// The new scene is already installed when an edit completion is delivered.
    pub(super) fn finish_component_edit(&mut self, result: Result<(), String>) {
        self.components.pending = None;
        match result {
            Ok(()) => {
                self.components.status = "Component edit applied.".into();
                self.refresh_component_sources();
            }
            Err(message) => self.components.status = message,
        }
    }

    fn component_action(&mut self, action: impl FnOnce(&mut Self) -> Result<(), String>) {
        if let Err(message) = action(self) {
            self.components.status = message;
        }
    }

    fn refresh_component_catalog(&mut self) -> Result<(), String> {
        self.component_operation(ComponentOp::List, |s, result| {
            s.components.storage_busy = false;
            if !s.components.visible {
                return;
            }
            match result {
                Ok(Reply::Components(ComponentReply::Items(items) | ComponentReply::Published {items,..})) => {
                    s.components.set_items(items)
                }
                result => s.components.status = store_error(result),
            }
        })?;
        self.components.storage_busy = true;
        Ok(())
    }

    fn publish_component(&mut self, new_version: bool) -> Result<(), String> {
        if !writable(self)
            || self.components.snapshot_revision != Some(self.general.revision)
            || self.components.busy()
        {
            return Err("Refresh the available sources before publishing.".into());
        }
        let source = self
            .components
            .chosen_source
            .clone()
            .ok_or("Choose a model source to publish.")?;
        let item = if new_version {
            let item = self.components.item().ok_or("Choose an existing item.")?;
            Some((item.id, item.metadata_revision))
        } else {
            None
        };
        let (name, tags) = self.components.metadata();
        self.request_component_library(LibraryRequest::Capture(source))?;
        self.components.pending = Some(Pending::Publish(Publication {
            revision: self.general.revision,
            item,
            name,
            tags,
        }));
        self.components.status = "Rebuilding component source…".into();
        Ok(())
    }

    fn write_component_catalog(
        &mut self,
        operation: ComponentOp,
        done: &'static str,
    ) -> Result<(), String> {
        self.component_operation(operation, move |s, result| {
            s.components.pending = None;
            match result {
                Ok(Reply::Components(ComponentReply::Items(items) | ComponentReply::Published {items,..})) => {
                    s.components.set_items(items);
                    s.components.status = done.into();
                }
                result => s.components.status = store_error(result),
            }
        })?;
        self.components.pending = Some(Pending::Write);
        self.components.status = "Saving to the component library…".into();
        Ok(())
    }

    fn verify_component_version(&mut self) -> Result<(), String> {
        let pin = self.components.pin().ok_or("Choose a numbered version.")?;
        self.component_operation(ComponentOp::Load(pin), move |s, result| {
            s.components.storage_busy = false;
            if !s.components.visible || s.components.pin() != Some(pin) {
                if s.components.status == "Verifying version…" {
                    s.components.status.clear();
                }
                return;
            }
            match result {
                Ok(Reply::Components(ComponentReply::Source { pin: loaded, .. }))
                    if loaded == pin =>
                {
                    s.components.verified = Some(pin);
                    s.components.status = format!("Version {} verified.", pin.version);
                }
                result => s.components.status = store_error(result),
            }
        })?;
        self.components.verified = None;
        self.components.storage_busy = true;
        self.components.status = "Verifying version…".into();
        Ok(())
    }

    fn insert_library_component(&mut self, choice: Insert) -> Result<(), String> {
        let pin = self
            .components
            .pin()
            .filter(|pin| Some(*pin) == self.components.verified)
            .ok_or("Verify the selected component version first.")?;
        if !writable(self) || self.components.busy() {
            return Err("Finish the current model operation first.".into());
        }
        let name = self
            .components
            .item()
            .ok_or("Choose a library item.")?
            .name
            .clone();
        let revision = self.general.revision;
        self.component_operation(ComponentOp::Load(pin), move |s, result| {
            s.components.pending = None;
            s.component_action(|s| {
                if !writable(s) || s.general.revision != revision {
                    return Err("The active model changed before the library edit.".into());
                }
                let source = match result {
                    Ok(Reply::Components(ComponentReply::Source {
                        pin: loaded,
                        source,
                    })) if loaded == pin => source,
                    result => return Err(store_error(result)),
                };
                let binding = LibraryBinding {
                    item: *pin.item.as_bytes(),
                    version: pin.version,
                };
                let edit = match choice {
                    Insert::Copy => ComponentEdit::Insert {
                        name,
                        source,
                        binding: None,
                    },
                    Insert::Pinned => ComponentEdit::Insert {
                        name,
                        source,
                        binding: Some(binding),
                    },
                    Insert::Update(definition) => ComponentEdit::Update {
                        definition,
                        source,
                        binding,
                    },
                };
                s.begin_component_edit(edit)
            });
        })?;
        self.components.pending = Some(Pending::Apply);
        self.components.status = "Reading frozen source…".into();
        Ok(())
    }

    fn begin_component_edit(&mut self, edit: ComponentEdit) -> Result<(), String> {
        self.request_component_library(LibraryRequest::Apply(edit))?;
        self.components.pending = Some(Pending::Apply);
        self.components.status = "Applying component edit…".into();
        Ok(())
    }
}

fn store_error(result: Result<Reply, vibeshape_projects::Error>) -> String {
    match result {
        Err(err) => err.to_string(),
        Ok(_) => "The component library returned an unexpected result.".into(),
    }
}

fn writable(s: &Editor) -> bool {
    s.general.active
        && !s.general.busy()
        && s.general.sketch.is_none()
        && !s.file_busy
        && !s.showing_drawing
        && !s.showing_texture
        && !s.showing_fabrication
        && !s.showing_print
        && !s.showing_lightweight
        && !s.showing_structural
        && !s.projects.opening_general()
}

pub(super) fn button(s: &Editor) -> El {
    action_button(
        "component-library",
        "Components",
        s.components.pending.is_none(),
    )
    .expanded(s.components.visible)
    .on_press(|s: &mut Editor| {
        s.components.visible = !s.components.visible;
        if s.components.visible {
            s.component_action(Editor::refresh_component_catalog);
            s.refresh_component_sources();
        } else {
            s.components.status.clear();
        }
    })
}

pub(super) fn panel(s: &Editor) -> El {
    let c = &s.components;
    if !c.visible {
        return col().key("component-library-hidden");
    }
    let t = theme();
    let storage_ready = !c.storage_busy && c.pending.is_none();
    let current = c.snapshot_revision == Some(s.general.revision);
    let doc_ready = writable(s) && c.pending.is_none();
    let verified = c.pin().is_some_and(|pin| Some(pin) == c.verified);
    let version = c.item().map_or_else(
        || "Choose an item".into(),
        |item| format!("1–{}", item.latest),
    );
    let header = row()
        .padding(10.0)
        .gap(6.0)
        .center_y()
        .child(
            text("Component library")
                .font(type_::TITLE)
                .color(t.text)
                .grow(1.0),
        )
        .child(
            action_button("component-library-refresh", "Refresh", storage_ready).on_press(
                |s: &mut Editor| {
                    s.component_action(Editor::refresh_component_catalog);
                    s.refresh_component_sources();
                },
            ),
        )
        .child(
            action_button("component-library-close", "Close", c.pending.is_none())
                .on_press(|s: &mut Editor| s.components.visible = false),
        );
    let mut body = col().gap(8.0).px(10.0).pb(10.0);

    body = body
        .child(field(
            &c.query,
            "component-search",
            "Search names and tags",
            |s| &mut s.components.query,
        ))
        .child(item_list(c))
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    field(&c.version, "component-version", "Version number", |s| {
                        &mut s.components.version
                    })
                    .w(120.0),
                )
                .child(
                    text(version)
                        .font(type_::LABEL)
                        .color(t.text_secondary)
                        .grow(1.0),
                )
                .child(
                    action_button(
                        "component-verify",
                        "Verify version",
                        storage_ready && c.pin().is_some(),
                    )
                    .on_press(|s: &mut Editor| {
                        s.component_action(Editor::verify_component_version)
                    }),
                ),
        );

    let insert_ready = doc_ready && storage_ready && verified;
    body = body.child(
        row()
            .gap(6.0)
            .child(
                action_button("component-insert-copy", "Insert copy", insert_ready).on_press(
                    |s: &mut Editor| {
                        s.component_action(|s| s.insert_library_component(Insert::Copy))
                    },
                ),
            )
            .child(
                action_button(
                    "component-insert-reference",
                    "Insert pinned reference",
                    insert_ready,
                )
                .on_press(|s: &mut Editor| {
                    s.component_action(|s| s.insert_library_component(Insert::Pinned))
                }),
            ),
    );

    if !s.general.active {
        body = body.child(
            text("Open Part Design to publish or insert components.")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    } else {
        if current {
            body = body.child(reference_controls(s, insert_ready));
        }
        body = body.child(publish_controls(s, doc_ready && current && !c.busy()));
    }
    let status = (!c.status.is_empty()).then_some(c.status.as_str());
    col()
        .key("component-library-panel")
        .role("region")
        .label("Component library")
        .busy(c.busy())
        .h(390.0)
        .w_full()
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(header)
        .child(
            body.key("component-library-scroll")
                .min_h(0.0)
                .grow(1.0)
                .scroll(ScrollSpec::default()),
        )
        .child(if let Some(status) = status {
            text(status)
                .role("status")
                .font(type_::LABEL)
                .color(t.text_secondary)
                .wrap()
                .padding(8.0)
        } else {
            col()
        })
}

fn item_list(c: &Controls) -> El {
    let terms = c
        .query
        .text
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    let mut items = col().gap(3.0).max_h(96.0).scroll(ScrollSpec::default());
    let mut found = false;
    for item in &c.items {
        let tags = item.tags.join(", ");
        let search = format!("{} {}", item.name, tags).to_lowercase();
        if terms.iter().any(|term| !search.contains(term)) {
            continue;
        }
        found = true;
        let id = item.id;
        let label = if tags.is_empty() {
            item.name.clone()
        } else {
            format!("{} · {tags}", item.name)
        };
        items = items.child(
            action_button("component-item", &label, c.pending.is_none())
                .key(format!("component-item-{id}"))
                .checked(c.selected == Some(id))
                .on_press(move |s: &mut Editor| s.components.select(id)),
        );
    }
    if !found {
        items = items.child(
            text("No matching components")
                .font(type_::LABEL)
                .color(theme().text_secondary),
        );
    }
    items
}

fn reference_controls(s: &Editor, can_update: bool) -> El {
    let c = &s.components;
    let mut group = col().gap(4.0);
    if c.snapshot.references.is_empty() {
        return group;
    }
    group = group.child(
        text("Pinned definitions")
            .font(type_::LABEL)
            .color(theme().text),
    );
    for entry in &c.snapshot.references {
        let definition = entry.definition;
        let title = format!("{} · version {}", entry.name, entry.binding.version);
        group = group.child(
            action_button("component-reference", &title, c.pending.is_none())
                .key(format!("component-reference-{definition}"))
                .checked(c.reference == Some(definition))
                .on_press(move |s: &mut Editor| s.components.reference = Some(definition)),
        );
        if c.reference == Some(definition) {
            let update = can_update
                && c.pin().is_some_and(|pin| {
                    entry.binding.item == *pin.item.as_bytes()
                        && entry.binding.version != pin.version
                });
            group = group.child(
                row()
                    .gap(6.0)
                    .child(
                        action_button("component-update", "Update reference", update).on_press(
                            move |s: &mut Editor| {
                                s.component_action(|s| {
                                    s.insert_library_component(Insert::Update(definition))
                                })
                            },
                        ),
                    )
                    .child(
                        action_button(
                            "component-detach",
                            "Detach library reference",
                            writable(s) && c.pending.is_none(),
                        )
                        .on_press(move |s: &mut Editor| {
                            s.component_action(|s| {
                                s.begin_component_edit(ComponentEdit::Detach { definition })
                            })
                        }),
                    ),
            );
        }
    }
    group
}

fn publish_controls(s: &Editor, ready: bool) -> El {
    let c = &s.components;
    let t = theme();
    let mut body = col().gap(5.0).child(
        text("Save a frozen component")
            .font(type_::LABEL)
            .color(t.text),
    );
    if c.snapshot_revision == Some(s.general.revision) {
        let mut sources = col().gap(3.0).max_h(90.0).scroll(ScrollSpec::default());
        for (index, entry) in c.snapshot.sources.iter().enumerate() {
            let source = entry.source.clone();
            let name = entry.name.clone();
            sources = sources.child(
                action_button("component-source", &entry.name, c.pending.is_none())
                    .key(format!("component-source-{index}"))
                    .checked(c.chosen_source.as_ref() == Some(&source))
                    .on_press(move |s: &mut Editor| {
                        if s.components.name.text.trim().is_empty() {
                            s.components.name = TextEdit::new(&name);
                        }
                        s.components.chosen_source = Some(source.clone());
                    }),
            );
        }
        if c.snapshot.sources.is_empty() {
            sources = sources.child(
                text("No available component sources")
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            );
        }
        body = body.child(sources);
    } else {
        body = body.child(
            text("Refresh to list the current model sources.")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    }

    let named = !c.name.text.trim().is_empty();
    let publish = ready && named && c.chosen_source.is_some();
    body.child(field(&c.name, "component-name", "Component name", |s| {
        &mut s.components.name
    }))
    .child(field(
        &c.tags,
        "component-tags",
        "Tags, separated by commas",
        |s| &mut s.components.tags,
    ))
    .child(
        row()
            .gap(6.0)
            .child(
                action_button("component-publish", "Publish new item", publish)
                    .on_press(|s: &mut Editor| s.component_action(|s| s.publish_component(false))),
            )
            .child(
                action_button(
                    "component-publish-version",
                    "Publish new version",
                    publish && c.item().is_some(),
                )
                .on_press(|s: &mut Editor| s.component_action(|s| s.publish_component(true))),
            ),
    )
    .child(
        action_button(
            "component-save-metadata",
            "Save name and tags",
            named && !c.busy() && c.item().is_some(),
        )
        .on_press(|s: &mut Editor| {
            s.component_action(|s| {
                let item = s.components.item().ok_or("Choose an item to edit.")?;
                let (name, tags) = s.components.metadata();
                s.write_component_catalog(
                    ComponentOp::Rename {
                        item: item.id,
                        expected: item.metadata_revision,
                        name,
                        tags,
                    },
                    "Component metadata saved.",
                )
            })
        }),
    )
}

fn field(
    value: &TextEdit,
    key: &'static str,
    name: &'static str,
    state: impl Fn(&mut Editor) -> &mut TextEdit + Send + Sync + 'static,
) -> El {
    let t = theme();
    text_input(value, type_::BODY)
        .key(key)
        .label(name)
        .placeholder(name, t.text_secondary)
        .single_line()
        .h(28.0)
        .w_full()
        .px(7.0)
        .fill(t.bg)
        .color(t.text)
        .border(1.0, t.card_border)
        .on_edit(state)
}
