mod library;
mod stage;
mod selection;
mod style;
mod template;
mod timeline;

use super::{
    Editor, drawing_host,
    files::{FileAction, file_button},
    general_ui::{self, Primitive},
    lightweight_panel, print_panel, projects, structural_ui, viewport,
};
use rune::{Cx, El, Key, ScrollSpec, col, el, row, tok};
use style::*;

pub(super) fn theme() -> tok::Theme {
    let p = palette();
    tok::Theme {
        bg: p.well,
        card: p.panel,
        card_border: p.border,
        text: p.text,
        text_secondary: p.muted,
        separator: p.border,
        hover: p.accent,
        press: p.border,
        ..tok::theme(p.dark)
    }
}

pub(super) fn widget_kit() -> rune_kit::Kit { rune_kit::Kit::neutral(style::palette().dark) }

pub(super) fn button(key: &'static str, label: &str, enabled: bool) -> El {
    let p = palette();
    let icon_only = match key {
        "open" => Some(&FOLDER),
        "save" => Some(&SAVE),
        "export" => Some(&EXPORT),
        "project-library" => Some(&PROJECTS),
        "component-library" => Some(&COMPONENTS),
        "design-mode" => Some(&MODEL),
        "drawings-mode" if label == "Drawings" => Some(&DRAWING),
        _ => None,
    };
    if let Some(asset) = icon_only {
        return icon_control(key, label, enabled, asset).fill(p.toolbar);
    }
    let control = control(key, label, enabled).px(8.0).fill(p.well);
    let control = match key {
        "add-box" => control.child(glyph(&BODY, 18.0)),
        _ => control,
    };
    control.child(if enabled {
        p.text(label)
    } else {
        p.caption(label)
    })
}

pub(super) fn view(s: &Editor, cx: &mut Cx<Editor>) -> El {
    style::set_dark(s.settings.preferences.appearance.dark(cx.system_dark()));
    let p = palette();
    if s.assistant_host.blocks_edits() {
        return col().w_full().h_full().fill(p.panel)
            .child(row().justify_end().px(8.0).child(library::shortcut_button(s)))
            .child(crate::assistant_ui::panel(s))
            .child(crate::shortcuts::panel(s));
    }
    if s.automation_host.blocks_edits() {
        return col().w_full().h_full().fill(p.panel)
            .child(row().justify_end().px(8.0).child(library::shortcut_button(s)))
            .child(crate::automation_host::controls(s))
            .child(crate::shortcuts::panel(s));
    }
    let (width, height) = cx.window_size();
    let sheet = width < 1024.0;
    let narrow = width < 700.0;
    let draft = !s.general.active && s.has_draft();
    let available = !s.file_busy && !s.general.busy() && s.projects.opening_project().is_none();
    let has_parts = if s.general.active { !s.general.body_entries.is_empty() } else { s.solid.is_some() };
    let export_ready = available && !draft && has_parts;
    let save_ready = available && !draft && (s.general.active || s.solid.is_some());
    let (path, unsaved) = if s.general.active {
        (
            s.general.path.as_deref(),
            s.general.dirty && !s.projects.general_is_saved(s.general.revision),
        )
    } else {
        (
            s.path.as_deref(),
            draft || (s.saved != s.document && !s.projects.template_is_saved(&s.document)),
        )
    };
    let filename = s
        .projects
        .current_name()
        .or_else(|| {
            path.and_then(|path| path.file_name())
                .and_then(|name| name.to_str())
        })
        .unwrap_or("Untitled project");

    let project_chip = row()
        .h(24.0)
        .shrink()
        .gap(5.0)
        .center_y()
        .px(6.0)
        .radius(4.0)
        .fill(p.well)
        .child(glyph(&FILE, 14.0))
        .child(p.caption(filename).truncate().shrink().help_when_truncated(filename))
        .child(el().size(5.0, 5.0).radius(2.5).fill(if unsaved {
            p.primary
        } else {
            rune::Color::TRANSPARENT
        }));
    let tabs = library::project_tabs(s, if s.projects.choosing() { el() } else { project_chip });
    let split_tabs = width < 540.0 && s.projects.tab_projects().next().is_some();
    let (header_tabs, compact_tabs) = if split_tabs {
        (el().grow(1.0), Some(row().h(36.0).w_full().px(8.0).fill(p.toolbar).child(tabs)))
    } else {
        (tabs, None)
    };
    let top = row()
        .h(40.0)
        .w_full()
        .px(8.0)
        .gap(4.0)
        .center_y()
        .fill(p.toolbar)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(p.title("VibeShape").ml(6.0).mr(4.0))
        .child(header_tabs);
    let top = if s.projects.choosing() {
        top
    } else {
        top
        .child(projects::button(s))
        .child(crate::components_ui::button(s))
        .child(file_button("open", FileAction::Open, available))
        .child(file_button("save", FileAction::Save, save_ready))
        .child(
            button("export", "Export model", export_ready)
                .expanded(s.export_menu)
                .on_press(|s: &mut Editor| {
                    s.export_part = None;
                    s.export_menu = !s.export_menu;
                }),
        )
    };
    let top = top
        .child(library::settings_button(s))
        .child(library::shortcut_button(s));
    #[cfg(not(target_arch = "wasm32"))]
    let top = if let Some(notice) = crate::native_updates::notice(s) {
        top.child(notice)
    } else {
        top
    };

    let mut root = col()
        .key("editor")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(p.panel)
        .child(top);
    if let Some(tabs) = compact_tabs {
        root = root.child(tabs);
    }
    if s.projects.choosing() {
        if s.opening.is_some() {
            root = root.child(open_confirmation());
        }
        return root.child(projects::chooser(s)).child(crate::settings::panel(s, width, height))
            .child(crate::shortcuts::panel(s));
    }
    root = root
        .child(toolbar(s, draft, narrow))
        .on_key(|s: &mut Editor, event, _| {
            if event.key == Key::Escape && s.showing_structural && s.structural.cancel_pick() {
                s.preview_revision = s.preview_revision.wrapping_add(1);
                return true;
            }
            if event.key == Key::Escape && s.general.selection.open {
                s.general.selection.open = false;
                return true;
            }
            if event.key == Key::Escape && s.export_menu {
                s.export_menu = false;
                return true;
            }
            false
        });
    if s.export_menu {
        root = root.child(export_formats(s, export_ready));
    }
    if s.opening.is_some() {
        root = root.child(open_confirmation());
    }

    if s.projects.visible() || s.automation_host.is_connected() {
        root = root.child(crate::automation_host::controls(s));
    }
    if s.remote_pair.open {
        root = root.child(crate::remote_pair::panel(s));
    }
    if s.show_units {
        root = root.child(crate::units_ui::controls(s));
    }
    root = root
        .child(projects::panel(s))
        .child(crate::components_ui::panel(s));
    if s.showing_drawing {
        return root.child(drawing_host::workspace(s)).child(crate::settings::panel(s, width, height))
            .child(crate::shortcuts::panel(s));
    }
    let tool = AnalysisTool::active(s);
    let advanced = tool.is_some() || s.general.active;
    let sketching = s.general.active && s.general.sketch.is_some() && tool.is_none();
    let opening_project = s.projects.opening_project().is_some();
    let mut overlays=Vec::new();
    let panel = (tool.is_some() || s.show_model_task || sketching)
        .then(|| task_panel(s, tool, sheet,&mut overlays).disabled(opening_project));
    let workspace_size = cx
        .layout_size("workspace")
        .unwrap_or([width, height - 170.0]);
    let (viewport, grid) = if sketching && !s.general.drawing.reference_view {
        (crate::sketch_ui::stage(s, cx), None)
    } else {
        let (viewport, grid) = stage::stage(s, cx, workspace_size);
        (viewport, Some(grid))
    };
    let viewport = if opening_project {
        col().grow(1.0).min_w(0.0).min_h(0.0)
            .child(viewport)
            .child(library::opening_notice(s))
    } else {
        viewport
    };
    let mut workspace = row()
        .key("workspace")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(p.viewport);
    if let Some(grid) = grid {
        workspace = workspace.child(grid);
    }
    let desktop_height = (workspace_size[1] - 16.0).max(0.0);
    if !sheet {
        workspace = workspace.padding(8.0).gap(8.0);
    }
    if !narrow && s.settings.preferences.layout.tree_visible {
        let tree_width = if sheet { 208.0 } else { s.settings.preferences.layout.tree_width as f32 };
        let tree = template::model_tree(s, tree_width, filename);
        workspace = workspace.child(if sheet {
            tree
        } else {
            tree.self_start()
                .fill(p.panel.alpha(f32::from(s.settings.preferences.layout.tree_opacity) / 100.0))
                .max_h(desktop_height)
                .radius(8.0)
                .border(1.0, p.border)
        });
    }
    if sheet {
        let mut compact = col().grow(1.0).min_w(0.0).min_h(0.0).child(viewport);
        if narrow && s.compact_tree {
            compact = compact.child(template::model_tree(s,width,filename).w_full().h((height*0.42).clamp(150.,340.)));
        } else if let Some(panel) = panel {
            let sheet_height = if advanced || s.show_variables {
                (height * 0.36).clamp(180.0, 320.0)
            } else {
                212.0
            };
            compact = compact.child(panel.w_full().h(sheet_height));
        }
        workspace = workspace.child(compact);
    } else {
        workspace = workspace.child(viewport);
        if let Some(panel) = panel {
            let task_height: f32 = if advanced {
                desktop_height
            } else if s.show_variables {
                430.0
            } else {
                314.0
            };
            workspace = workspace.child(
                panel
                    .self_start()
                    .fill(p.panel.alpha(f32::from(s.settings.preferences.layout.task_opacity) / 100.0))
                    .w(s.settings.preferences.layout.task_width as f32)
                    .h(task_height.min(desktop_height))
                    .radius(8.0)
                    .border(1.0, p.border),
            );
        }
    }

    root = root.child(workspace)
        .child(template::history(s, draft, narrow).disabled(opening_project))
        .child(status(s, narrow, unsaved));
    for overlay in overlays { root=root.child(overlay); }
    root.child(crate::settings::panel(s, width, height))
        .child(crate::shortcuts::panel(s))
}

fn task_panel(s: &Editor, tool: Option<AnalysisTool>, sheet: bool, overlays:&mut Vec<El>) -> El {
    let p = palette();
    let advanced = tool.is_some() || s.general.active;
    let panel_content = match tool {
        Some(AnalysisTool::Assistant) => crate::assistant_ui::panel(s).w_full(),
        Some(AnalysisTool::Picture) => crate::picture_ui::panel(s).w_full(),
        Some(AnalysisTool::Print) => print_panel::panel(s).w_full(),
        Some(AnalysisTool::Lightweight) => lightweight_panel::panel(s).w_full(),
        Some(AnalysisTool::Structural) => structural_ui::panel(s).w_full(),
        None if s.general.selection.open && s.timeline_editable() => selection::panel(s),
        None if s.general.active => general_ui::panel(s,overlays).w_full(),
        None => template::panel(s, sheet),
    };
    col()
        .key("task-panel")
        .role("group")
        .label("Task panel")
        .min_h(0.0)
        .min_w(0.0)
        .fill(p.panel)
        .border_sides(
            if sheet {
                [1.0, 0.0, 0.0, 0.0]
            } else {
                [0.0, 0.0, 0.0, 1.0]
            },
            p.border,
        )
        .child(if advanced {
            col()
                .grow(1.0)
                .min_h(0.0)
                .child(panel_content)
                .scroll(ScrollSpec::default())
        } else {
            panel_content
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnalysisTool {
    Assistant,
    Picture,
    Print,
    Lightweight,
    Structural,
}

impl AnalysisTool {
    fn active(s: &Editor) -> Option<Self> {
        if s.assistant.open {
            Some(Self::Assistant)
        } else if s.picture.open {
            Some(Self::Picture)
        } else if s.showing_print {
            Some(Self::Print)
        } else if s.showing_lightweight {
            Some(Self::Lightweight)
        } else if s.showing_structural {
            Some(Self::Structural)
        } else {
            None
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Picture => "Create picture",
            Self::Assistant => "Project assistant",
            Self::Print => "Print preparation",
            Self::Lightweight => "Quick lightweighting",
            Self::Structural => "Structural optimization",
        }
    }

    fn close(s: &mut Editor) {
        s.close_assistant();
        if s.picture.open {
            s.close_picture();
        }
        s.showing_print = false;
        s.showing_lightweight = false;
        s.showing_structural = false;
    }

    fn toggle(self, s: &mut Editor) {
        let active = Self::active(s) != Some(self);
        if active && self == Self::Assistant {s.open_assistant();} else {s.close_assistant();}
        if active && self == Self::Picture {
            s.open_picture();
        } else if s.picture.open {
            s.close_picture();
        }
        s.showing_print = active && self == Self::Print;
        s.showing_lightweight = active && self == Self::Lightweight;
        s.showing_structural = active && self == Self::Structural;
        s.showing_drawing = false;
        s.export_menu = false;
    }
}

fn toolbar(s: &Editor, draft: bool, narrow: bool) -> El {
    let p = palette();
    let enabled = !draft && !s.general.busy() && !s.file_busy && s.projects.opening_project().is_none();
    let active = AnalysisTool::active(s);
    let mut tools = row().h(36.0).px(8.0).gap(4.0).center_y();
    if narrow {
        tools = tools.child(icon_control("compact-model-browser", "Model browser", true, &MODEL)
            .expanded(s.compact_tree).on_press(|s: &mut Editor| s.compact_tree = !s.compact_tree));
    }
    tools = tools.child(cad_commands(s, enabled)).child(divider());
    if active.is_none() && (!s.general.active || s.general.sketch.is_none()) {
        tools = tools.child(model_task_button(s));
    }
    if !s.showing_drawing {
        tools = tools.child(general_ui::switch_button(s));
        if active.is_none() && (!s.general.active || s.general.sketch.is_none()) {
            tools = tools.child(drawing_host::switch_button(s));
        }
    }
    tools = tools.child(divider());
    for (tool, key, label, asset) in [
        (AnalysisTool::Print, "print-mode", "Print", &PRINT),
        (AnalysisTool::Picture, "picture-mode", "Picture", &PICTURE),
        (AnalysisTool::Assistant, "assistant-mode", "Assistant", &ASSISTANT),
        (
            AnalysisTool::Lightweight,
            "lightweight-mode",
            "Lightweight",
            &LIGHTWEIGHT,
        ),
        (
            AnalysisTool::Structural,
            "structural-mode",
            "Structural",
            &STRUCTURAL,
        ),
    ] {
        tools = tools.child(
            mode_button(
                key,
                label,
                tool.title(),
                active == Some(tool),
                enabled,
                narrow,
                asset,
            )
            .on_press(move |s: &mut Editor| tool.toggle(s)),
        );
    }
    if narrow && active.is_none() && !s.showing_drawing && template::show_feature_tools(s) {
        tools = tools.child(template::variables_button(s, true));
    }
    let bar = col()
        .key("command-toolbar")
        .role("toolbar")
        .label("Model commands")
        .h(36.0)
        .w_full()
        .fill(p.toolbar)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(tools);
    if narrow { bar.scroll_x() } else { bar }
}

fn model_task_button(s: &Editor) -> El {
    let expanded = s.show_model_task && !s.showing_drawing;
    let (label, icon) = if expanded {
        ("Hide task panel", &CLOSE_PANEL)
    } else if s.general.active {
        ("Open Part Design", &EDIT)
    } else {
        ("Edit part dimensions", &EDIT)
    };
    icon_control("edit-model", label, true, icon)
        .expanded(expanded)
        .on_press(|s: &mut Editor| {
            s.show_model_task = s.showing_drawing || !s.show_model_task;
            s.showing_drawing = false;
        })
}

fn cad_commands(s: &Editor, enabled: bool) -> El {
    let model_commands = enabled && (!s.general.active || s.general.sketch.is_none());
    let mut commands = row().gap(4.0).center_y().child(
        icon_control("cad-sketch", "Create sketch", model_commands, &SKETCH)
            .help("Create sketch on the XY plane")
            .help_keys(["Shift", "S"])
            .on_press(begin_sketch),
    );
    for (key, label, asset, kind) in [
        ("cad-box", "Box", &BODY, Primitive::Box),
        ("cad-cylinder", "Cylinder", &CYLINDER, Primitive::Cylinder),
        ("cad-sphere", "Sphere", &SPHERE, Primitive::Sphere),
    ] {
        commands = commands.child(
            icon_control(key, label, model_commands, asset)
                .checked(s.general.active && s.general.primitive == Some(kind))
                .on_press(move |s: &mut Editor| {
                    open_part_design(s);
                    s.general.primitive = Some(kind);
                }),
        );
    }
    let edge_available =
        s.general.active && s.general.hit.as_ref().is_some_and(|hit| hit.edge.is_some());
    commands = commands.child(divider());
    for (key, label, asset, id) in [
        ("cad-fillet", "Fillet", &FILLET, "solid.fillet"),
        ("cad-chamfer", "Chamfer", &CHAMFER, "solid.chamfer"),
    ] {
        commands = commands.child(
            icon_control(key, label, model_commands && edge_available, asset)
                .help(if edge_available {
                    label
                } else {
                    "Select a model edge first"
                })
                .on_press(move |s: &mut Editor| {
                    open_part_design(s);
                    s.action(|s| general_ui::apply_selection(s, id));
                }),
        );
    }
    commands
}

pub(super) fn begin_sketch(s: &mut Editor) {
    open_part_design(s);
    s.action(|s| s.run_general("sketch.create", r#"{"plane":"XY"}"#.into()));
}

fn open_part_design(s: &mut Editor) {
    if !s.general.active {
        s.general.active = true;
        s.detach_project_from_library();
        s.structural.invalidate();
        s.lightweight.invalidate();
        s.print.result = None;
    }
    AnalysisTool::close(s);
    s.inspector = Default::default();
    if s.showing_texture || s.showing_fabrication {
        s.showing_texture = false;
        s.showing_fabrication = false;
        s.general.fabrication_frame = None;
        s.general.selection_revision = s.general.selection_revision.wrapping_add(1);
    }
    s.showing_drawing = false;
    s.show_model_task = true;
    s.export_menu = false;
    s.message.clear();
}

fn mode_button(
    key: &'static str,
    short: &'static str,
    title: &'static str,
    active: bool,
    enabled: bool,
    narrow: bool,
    asset: &'static rune::Icon,
) -> El {
    let p = palette();
    let label = if active { "Return to model" } else { title };
    let button = if narrow {
        icon_control(key, label, enabled, asset)
    } else {
        control(key, label, enabled)
            .px(8.0)
            .child(glyph(asset, 20.0).opacity(if enabled { 1.0 } else { 0.45 }))
            .child(if enabled {
                p.text(if active { "Model" } else { short })
            } else {
                p.caption(short)
            })
            .help(label)
    };
    button
        .checked(active)
        .fill(if active { p.accent } else { p.toolbar })
}

fn export_formats(s: &Editor, enabled: bool) -> El {
    let p = palette();
    let mut formats = row()
        .key("export-formats")
        .role("group")
        .label("Export format")
        .h(38.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .fill(p.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border);
    for format in s.settings.preferences.export.ordered() {
        formats = formats.child(file_button(format.key(), FileAction::Export(format.format()), enabled));
    }
    let mesh_actions = col()
        .child(formats.scroll_x())
        .child(crate::slicer_ui::model(s, enabled));
    if !s.general.active || s.general.body_entries.len() < 2 {
        return mesh_actions;
    }
    let mut scope = row().h(36.0).center_y().gap(4.0).px(8.0).fill(p.panel)
        .role("group").label("Parts to export")
        .child(p.caption("Parts"))
        .child(button("export-all", "All parts", enabled).checked(s.export_part.is_none())
            .on_press(|s: &mut Editor| s.export_part = None));
    for entry in &s.general.body_entries {
        let name = entry.name.clone();
        let selected = s.export_part.as_deref() == Some(name.as_str());
        scope = scope.child(
            button("export-one", &name, enabled).key(format!("export-part-{name}"))
                .checked(selected).fill(if selected { p.accent } else { p.well })
                .on_press(move |s: &mut Editor| s.export_part = Some(name.clone()))
        );
    }
    col().child(scope.scroll_x()).child(mesh_actions)
}

fn open_confirmation() -> El {
    let p = palette();
    col()
        .key("confirm-open")
        .role("group")
        .label("Open project confirmation")
        .padding(8.0)
        .gap(6.0)
        .fill(p.accent)
        .child(
            p.text("Discard changes and open the selected project?")
                .wrap(),
        )
        .child(
            row()
                .gap(6.0)
                .child(
                    button("discard", "Discard and open", true).on_press(|s: &mut Editor| {
                        if let Some((doc, path)) = s.opening.take() {
                            s.action(|s| s.open(doc, path));
                        }
                    }),
                )
                .child(
                    button("keep", "Keep editing", true).on_press(|s: &mut Editor| {
                        s.opening = None;
                    }),
                ),
        )
}

fn status(s: &Editor, narrow: bool, unsaved: bool) -> El {
    let p = palette();
    let volume = if s.general.active {
        s.general.volume
    } else {
        s.solid.as_ref().map(|solid| solid.volume())
    };
    let message = if s.file_busy {
        "File operation in progress…"
    } else if s.general.active && s.general.busy() {
        "Running CAD command…"
    } else if !s.message.is_empty() {
        &s.message
    } else if let Some(tool) = AnalysisTool::active(s) {
        tool.title()
    } else if unsaved {
        "Unsaved changes"
    } else {
        "Ready"
    };
    let mut bar = row()
        .key("status-bar")
        .h(24.0)
        .w_full()
        .center_y()
        .px(8.0)
        .gap(8.0)
        .fill(p.toolbar)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(
            button(
                "project-display-units",
                &if narrow {
                    s.units().length.label().to_owned()
                } else {
                    format!(
                        "Units: {} · {}",
                        s.units().length.label(),
                        s.units().angle.label()
                    )
                },
                true,
            )
            .on_press(|s: &mut Editor| s.show_units = !s.show_units),
        )
        .child(
            p.caption(message)
                .key("editor-status")
                .role("status")
                .help_when_truncated(message)
                .truncate()
                .min_w(0.0)
                .grow(1.0),
        );
    if let Some(volume) = volume {
        bar = bar.child(p.caption(format!(
            "Volume {:.3} {}³",
            s.units().length(volume, 3),
            s.units().length.label()
        )));
    }
    bar
}
