use rune::{El, Icon, ScrollSpec, col, icon, row, text_input, tok::type_};
use vibeshape_projects::{Operation, ProjectKind, ProjectSummary, Reply};

use super::{Editor, Switch, action_button, project_list, reply_error, switch_confirmation};
use crate::{
    editor_view::theme,
    files::{FileAction, file_button},
};

static TEMPLATE: Icon = Icon::svg(
    "box",
    include_str!("../../../../packages/ui/src/icons/svg/box.svg"),
);
static DESIGN: Icon = Icon::svg(
    "model",
    include_str!("../../../../packages/ui/src/icons/svg/model.svg"),
);

pub(in crate::projects) fn entry(
    s: &Editor,
    project: &ProjectSummary,
    title: &str,
    ready: bool,
    cards: bool,
) -> El {
    let t = theme();
    let id = project.id;
    let version = project.version();
    let payload = if cards { 32.0 } else { 18.0 };
    let (kind, image) = match project.kind {
        ProjectKind::Template => ("Rectangle template", &TEMPLATE),
        ProjectKind::General => ("Part Design", &DESIGN),
    };
    let project_title = project.name.clone();
    let status = modified(project).unwrap_or_else(|| format!("Revision {}", project.revision));
    let active = s.projects.catalog.active == Some(id) || s.projects.current_project() == Some(id);
    col()
        .gap(4.0)
        .padding(if cards { 9.0 } else { 3.0 })
        .radius(5.0)
        .fill(t.bg)
        .child(
            row().gap(7.0).center_y().child(icon(image, payload)).child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(
                        action_button("library-open", title, ready)
                            .key(format!("project-{id}"))
                            .justify_start()
                            .on_press(move |s: &mut Editor| s.select_project_tab(id)),
                    )
                    .child(
                        rune::text(format!("{kind} · {status}"))
                            .font(type_::LABEL)
                            .color(t.text_secondary)
                            .truncate(),
                    ),
            ),
        )
        .child(
            row()
                .gap(5.0)
                .justify_end()
                .child(
                    action_button("project-duplicate", "Duplicate", ready)
                        .key(format!("project-duplicate-{id}"))
                        .label(format!("Duplicate {project_title}"))
                        .on_press(move |s: &mut Editor| {
                            let mut name: String = project_title.chars().take(115).collect();
                            name.push_str(" copy");
                            s.action(|s| {
                                library_command(
                                    s,
                                    Operation::Duplicate { version, name },
                                    "Project duplicated.",
                                )
                            });
                        }),
                )
                .child(
                    action_button("project-delete", "Delete", ready && !active)
                        .key(format!("project-delete-{id}"))
                        .label(format!("Delete {}", project.name))
                        .help(if active {
                            "Open another project before deleting this project"
                        } else {
                            "Delete project"
                        })
                        .on_press(move |s: &mut Editor| {
                            s.projects.delete_confirmation = Some(version)
                        }),
                ),
        )
}

fn modified(project: &ProjectSummary) -> Option<String> {
    let age = vibeshape_projects::unix_time()?.saturating_sub(project.modified_at?);
    Some(match age {
        0..60 => "Edited just now".into(),
        60..3600 => format!("Edited {} min ago", age / 60),
        3600..86400 => format!("Edited {} h ago", age / 3600),
        _ => format!("Edited {} d ago", age / 86400),
    })
}

fn library_command(s: &mut Editor, op: Operation, message: &'static str) -> Result<(), String> {
    s.project_operation(op, move |s, result| match result {
        Ok(Reply::Catalog(catalog)) => {
            s.projects.tabs.reconcile(&catalog);
            crate::project_tabs::persist(&s.projects.tabs);
            s.projects.catalog = catalog;
            s.projects.status = message.into();
        }
        result => s.project_error(reply_error(result)),
    })
}

pub(in crate::projects) fn content(s: &Editor, cards: bool) -> El {
    let library = &s.projects;
    let t = theme();
    let ready = s.project_navigation_available() && library.ready;
    let mut list = project_list(s, cards)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    list = if cards {
        list.grow(1.0)
    } else {
        list.max_h(210.0)
    };
    let buttons = row()
        .gap(5.0)
        .child(
            action_button("project-new-design", "New design", ready).on_press(|s: &mut Editor| {
                let name = s.projects.name.text.trim();
                let name = if name.is_empty() {
                    "Untitled design"
                } else {
                    name
                }
                .to_owned();
                s.select_library_action(Switch::NewDesign(name));
            }),
        )
        .child(
            action_button("project-new-template", "New template", ready).on_press(
                |s: &mut Editor| {
                    let name = s.projects.name.text.trim();
                    let name = if name.is_empty() {
                        "Untitled project"
                    } else {
                        name
                    }
                    .to_owned();
                    s.select_library_action(Switch::NewTemplate(name));
                },
            ),
        )
        .child(file_button("project-import", FileAction::Open, ready));
    let buttons = if !cards {
        buttons
            .child(
                action_button("project-rename", "Rename", ready && library.bound.is_some())
                    .on_press(|s: &mut Editor| {
                        let name = s.projects.name.text.clone();
                        if let Err(message) = s.rename_library_project(name) {
                            s.project_error(message);
                        }
                    }),
            )
            .child(
                action_button("project-chooser", "Project chooser", ready)
                    .on_press(Editor::show_project_chooser),
            )
    } else {
        buttons
    };
    let mut content = col()
        .key("project-library-panel")
        .role("region")
        .label("Project library")
        .gap(8.0)
        .padding(10.0)
        .min_h(0.0)
        .child(
            text_input(&library.name, type_::BODY)
                .key("project-name")
                .label("Project name")
                .placeholder("Project name", t.text_secondary)
                .single_line()
                .h(29.0)
                .w_full()
                .max_w(330.0)
                .px(7.0)
                .fill(t.bg)
                .color(t.text)
                .border(1.0, t.card_border)
                .on_edit(|s: &mut Editor| &mut s.projects.name),
        )
        .child(buttons.scroll_x());
    if !library.status.is_empty() {
        content = content.child(
            rune::text(&library.status)
                .font(type_::BODY)
                .color(t.text)
                .wrap(),
        );
    }
    if cards && !s.message.is_empty() && s.message != library.status {
        content = content.child(
            rune::text(&s.message)
                .font(type_::BODY)
                .color(t.text)
                .wrap(),
        );
    }
    if let Some(version) = library.delete_confirmation
        && let Some(project) = library.catalog.project(version.id)
    {
        content = content.child(
            col()
                .role("group")
                .label("Delete project confirmation")
                .gap(5.0)
                .child(
                    rune::text(format!("Permanently delete {}?", project.name))
                        .font(type_::BODY)
                        .color(t.text)
                        .wrap(),
                )
                .child(
                    row()
                        .gap(6.0)
                        .child(
                            action_button(
                                "project-delete-confirm",
                                "Delete project",
                                !library.busy(),
                            )
                            .on_press(move |s: &mut Editor| {
                                s.projects.delete_confirmation = None;
                                s.action(|s| {
                                    library_command(
                                        s,
                                        Operation::Delete(version),
                                        "Project deleted.",
                                    )
                                });
                            }),
                        )
                        .child(
                            action_button("project-delete-cancel", "Cancel", true)
                                .on_press(|s: &mut Editor| s.projects.delete_confirmation = None),
                        ),
                ),
        );
    }
    content.child(switch_confirmation(s)).child(list)
}

pub(crate) fn view(s: &Editor) -> El {
    let t = theme();
    col()
        .key("startup-project-chooser")
        .role("main")
        .label("Project chooser")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .fill(t.bg)
        .padding(10.0)
        .items_center()
        .child(
            col()
                .padding(10.0)
                .gap(6.0)
                .min_h(0.0)
                .w_full()
                .max_w(680.0)
                .grow(1.0)
                .child(rune::text("Projects").font(type_::TITLE).color(t.text))
                .child(
                    content(s, true)
                        .grow(1.0)
                        .fill(t.card)
                        .radius(7.0)
                        .border(1.0, t.card_border),
                ),
        )
}
