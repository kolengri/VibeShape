use rune::{El, Icon, Key, row};

use super::{Editor, style::*};

static CLOSE: Icon = Icon::svg(
    "close",
    include_str!("../../../../packages/ui/src/icons/svg/close.svg"),
);
static KEYBOARD: Icon = Icon::svg(
    "keyboard",
    include_str!("../../../../packages/ui/src/icons/svg/keyboard.svg"),
);
static SETTINGS: Icon = Icon::svg(
    "settings",
    include_str!("../../../../packages/ui/src/icons/svg/settings.svg"),
);

pub(super) fn project_tabs(s: &Editor, fallback: El) -> El {
    let projects: Vec<_> = s.projects.tab_projects().collect();
    if projects.is_empty() {
        return row().center_y().grow(1.0).min_w(0.0).child(fallback);
    }
    let p = palette();
    let active = s.projects.current_project();
    let opening = s.projects.opening_project();
    let available = s.project_navigation_available();
    let mut list = row().gap(4.0).center_y();
    for (index, project) in projects.iter().enumerate() {
        let id = project.id;
        let pending = opening == Some(id);
        let selected = active == Some(id) && !s.projects.choosing();
        let name = &project.name;
        let close = format!("Close project {name}");
        let before = projects[(index + projects.len() - 1) % projects.len()].id;
        let after = projects[(index + 1) % projects.len()].id;
        let first = projects[0].id;
        let last = projects[projects.len() - 1].id;
        let tab = control("project-tab", name, available)
            .key(format!("project-tab-{id}"))
            .role("tab")
            .checked(selected)
            .busy(pending)
            .justify_start()
            .max_w(148.0)
            .px(6.0)
            .child(glyph(&FILE, 14.0))
            .child(p.text(name).truncate().shrink().help_when_truncated(name))
            .on_press(move |s: &mut Editor| s.select_project_tab(id))
            .on_key(move |s: &mut Editor, event, tx| {
                if !s.project_navigation_available()
                    || event.mods.cmd
                    || event.mods.ctrl
                    || event.mods.alt
                    || event.mods.shift
                {
                    return false;
                }
                let destination = match event.key {
                    Key::Left => before,
                    Key::Right => after,
                    Key::Home => first,
                    Key::End => last,
                    _ => return false,
                };
                s.select_project_tab(destination);
                tx.focus_when_shown(format!("project-tab-{destination}"), true);
                true
            });
        list = list.child(
            row()
                .h(30.0)
                .radius(4.0)
                .fill(if selected || pending {
                    p.accent
                } else {
                    p.well
                })
                .center_y()
                .child(tab)
                .child(
                    icon_control("project-tab-close", &close, available, &CLOSE)
                        .key(format!("project-tab-close-{id}"))
                        .w(24.0)
                        .h(24.0)
                        .on_press(move |s: &mut Editor| s.close_project_tab(id)),
                ),
        );
    }
    row()
        .key("project-tabs")
        .role("tablist")
        .label("Open projects")
        .h(34.0)
        .grow(1.0)
        .min_w(0.0)
        .center_y()
        .child(list)
        .scroll_x()
}

pub(super) fn shortcut_button(s: &Editor) -> El {
    icon_control("keyboard-shortcuts", "Keyboard shortcuts", true, &KEYBOARD)
        .expanded(s.shortcuts.open())
        .help_keys(["F1"])
        .on_press_tx(crate::shortcuts::toggle)
}

pub(super) fn settings_button(s: &Editor) -> El {
    icon_control("settings", "Settings", true, &SETTINGS)
        .expanded(s.settings.open())
        .help_keys(["Cmd/Ctrl+,"])
        .on_press_tx(crate::settings::toggle)
}

pub(super) fn opening_notice(s: &Editor) -> El {
    let Some(name) = s.projects.opening_name() else {
        return rune::el().a11y_hidden();
    };
    let p = palette();
    let label = format!("Opening {name}…");
    row()
        .key("opening-project")
        .role("progressbar")
        .label(&label)
        .pin(Some(12.0), Some(12.0), None, None)
        .padding(8.0)
        .radius(4.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(p.text(label))
}
