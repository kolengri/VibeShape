use rune::{El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, row, text, text_input, tok::type_};

use crate::{Editor, button, editor_view::theme};

#[derive(Default)]
pub(super) struct Controls {
    open: bool,
    query: TextEdit,
}

impl Controls {
    pub fn open(&self) -> bool {
        self.open
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SketchAction {
    Tools,
    Select,
    Point,
    Line,
    Rectangle,
    CenterRectangle,
    Circle,
    Arc,
    TangentArc,
    Trim,
    Construction,
    Dimension,
    Offset,
    External,
    Delete,
    Normal,
    Orbit,
}

#[derive(Clone, Copy)]
enum Action {
    Help,
    Settings,
    Palette,
    Undo,
    Redo,
    CreateSketch,
    Measure,
    Sketch(SketchAction),
}

#[derive(Clone, Copy)]
enum Trigger {
    Function(u8),
    Letter(char),
    Delete,
}

struct Binding {
    trigger: Trigger,
    command: bool,
    shift: bool,
    title: &'static str,
    action: Action,
}

impl Binding {
    fn matches(&self, ev: &KeyEvent) -> bool {
        if ev.mods.alt
            || ev.mods.shift != self.shift
            || self.command != (ev.mods.cmd || ev.mods.ctrl)
            || (ev.mods.cmd && ev.mods.ctrl)
        {
            return false;
        }
        match (self.trigger, &ev.key) {
            (Trigger::Function(expected), Key::Function(actual)) => expected == *actual,
            (Trigger::Delete, Key::Backspace | Key::Delete) => true,
            (Trigger::Letter(expected), Key::Command(actual)) => {
                expected.eq_ignore_ascii_case(actual)
            }
            (Trigger::Letter(expected), Key::Text(actual)) => {
                let mut chars = actual.chars();
                chars
                    .next()
                    .is_some_and(|c| expected.eq_ignore_ascii_case(&c))
                    && chars.next().is_none()
            }
            _ => false,
        }
    }

    fn label(&self, platform_command: &str) -> String {
        let command = if self.command { platform_command } else { "" };
        let shift = if self.shift { "Shift+" } else { "" };
        let key = match self.trigger {
            Trigger::Function(key) => format!("F{key}"),
            Trigger::Letter(letter) => letter.to_ascii_uppercase().to_string(),
            Trigger::Delete => "Delete / Backspace".into(),
        };
        format!("{command}{shift}{key}")
    }
}

fn platform_command() -> &'static str {
    #[cfg(target_arch = "wasm32")]
    {
        let platform = js_sys::Reflect::get(&js_sys::global(), &"navigator".into())
            .and_then(|navigator| js_sys::Reflect::get(&navigator, &"platform".into()))
            .ok()
            .and_then(|platform| platform.as_string());
        if platform.is_some_and(|platform| platform.starts_with("Mac")) {
            return "Cmd+";
        }
    }
    if cfg!(target_os = "macos") {
        "Cmd+"
    } else {
        "Ctrl+"
    }
}

const fn key(
    letter: char,
    command: bool,
    shift: bool,
    title: &'static str,
    action: Action,
) -> Binding {
    Binding {
        trigger: Trigger::Letter(letter),
        command,
        shift,
        title,
        action,
    }
}

const fn sketch(letter: char, shift: bool, title: &'static str, action: SketchAction) -> Binding {
    key(letter, false, shift, title, Action::Sketch(action))
}

const BINDINGS: &[Binding] = &[
    Binding {
        trigger: Trigger::Function(1),
        command: false,
        shift: false,
        title: "Keyboard shortcuts",
        action: Action::Help,
    },
    key(',', true, false, "Settings", Action::Settings),
    key('k', true, false, "Command palette", Action::Palette),
    key('z', true, false, "Undo", Action::Undo),
    key('z', true, true, "Redo", Action::Redo),
    key(
        's',
        false,
        true,
        "Create sketch on the XY plane",
        Action::CreateSketch,
    ),
    key('m', false, true, "Measure", Action::Measure),
    sketch('s', false, "More sketch tools", SketchAction::Tools),
    sketch('v', false, "Select", SketchAction::Select),
    sketch('p', false, "Point", SketchAction::Point),
    sketch('l', false, "Line", SketchAction::Line),
    sketch('g', false, "Rectangle", SketchAction::Rectangle),
    sketch(
        'r',
        false,
        "Center rectangle",
        SketchAction::CenterRectangle,
    ),
    sketch('c', false, "Circle", SketchAction::Circle),
    sketch('a', false, "3-point arc", SketchAction::Arc),
    sketch('a', true, "Tangent arc", SketchAction::TangentArc),
    sketch('m', false, "Trim", SketchAction::Trim),
    sketch(
        'd',
        false,
        "Dimension selected geometry",
        SketchAction::Dimension,
    ),
    sketch('o', false, "Offset selected curves", SketchAction::Offset),
    sketch('u', false, "Use external geometry", SketchAction::External),
    sketch(
        'x',
        false,
        "Toggle construction of selected curves",
        SketchAction::Construction,
    ),
    sketch('n', false, "Return to sketch plane", SketchAction::Normal),
    sketch('n', true, "Inspect model in 3D", SketchAction::Orbit),
    Binding {
        trigger: Trigger::Delete,
        command: false,
        shift: false,
        title: "Delete selected sketch geometry",
        action: Action::Sketch(SketchAction::Delete),
    },
];

pub(super) fn toggle(s: &mut Editor, tx: &mut Tx) {
    if s.shortcuts.open {
        close(s, tx);
    } else {
        s.shortcuts.open = true;
        s.shortcuts.query = TextEdit::default();
        tx.focus_when_shown("shortcut-search", true);
    }
}

fn close(s: &mut Editor, tx: &mut Tx) {
    s.shortcuts.open = false;
    tx.focus_when_shown("keyboard-shortcuts", true);
}

pub(super) fn capture(s: &mut Editor, event: &KeyEvent, tx: &mut Tx) -> bool {
    if crate::history_ui::deletion::key(s,event,tx) { return true; }
    if s.shortcuts.open && event.key == Key::Escape {
        close(s, tx);
        return true;
    }
    let Some(binding) = BINDINGS.iter().find(|binding| binding.matches(event)) else {
        return false;
    };
    if tx.key_repeat() {
        return false;
    }
    if matches!(binding.action, Action::Help) {
        if s.settings.open() {
            return false;
        }
        toggle(s, tx);
        return true;
    }
    if matches!(binding.action, Action::Settings) {
        if s.shortcuts.open || s.assistant_host.blocks_edits() || s.automation_host.blocks_edits() {
            return false;
        }
        crate::settings::toggle(s, tx);
        return true;
    }
    if tx.text_focused()
        || s.shortcuts.open
        || s.settings.open()
        || s.projects.choosing()
        || s.opening.is_some()
        || s.projects.confirming_switch()
    {
        return false;
    }
    if s.showing_recipes
        || s.showing_extensions
        || s.picture.open
        || s.assistant.open
        || s.assistant_host.blocks_edits()
        || s.automation_host.blocks_edits()
        || tx.focus_within("assistant-panel")
    {
        return false;
    }
    if s.file_busy || s.general.busy() || s.projects.opening_project().is_some() {
        return false;
    }
    let model_workspace = !s.showing_drawing
        && !s.showing_print
        && !s.showing_lightweight
        && !s.showing_structural
        && !s.showing_texture
        && !s.showing_fabrication
        && !s.general.assembly.active;
    match binding.action {
        Action::Undo | Action::Redo => history(s, matches!(binding.action, Action::Redo)),
        Action::CreateSketch
            if model_workspace
                && s.general.sketch.is_none()
                && (s.general.active || !s.has_draft()) =>
        {
            crate::editor_view::begin_sketch(s);
            true
        }
        Action::Palette if model_workspace && s.general.active && s.general.sketch.is_none() => {
            s.show_model_task = true;
            s.general.show_palette = !s.general.show_palette;
            if s.general.show_palette {
                tx.focus_when_shown("cad-command", true);
            }
            true
        }
        Action::Measure
            if model_workspace
                && s.general.active
                && s.general.sketch.is_none()
                && !s.general.names.is_empty() =>
        {
            s.show_model_task = true;
            crate::inspect_ui::toggle(s);
            true
        }
        Action::Sketch(action)
            if model_workspace && s.general.active && s.general.sketch.is_some() =>
        {
            crate::sketch_ui::keymap::apply(s, action, tx)
        }
        _ => false,
    }
}

fn history(s: &mut Editor, redo: bool) -> bool {
    let (undo_available, redo_available) = if s.general.active {
        let history = &s.general.history.snapshot;
        (history.can_undo, history.can_redo)
    } else if s.has_draft() {
        return false;
    } else {
        (s.document.can_undo(), s.document.can_redo())
    };
    if (!redo && !undo_available) || (redo && !redo_available) {
        return false;
    }
    s.action(|s| {
        if s.general.active {
            s.run_general(if redo { "edit.redo" } else { "edit.undo" }, "{}".into())
        } else {
            s.navigate(redo)
        }
    });
    true
}

pub(super) fn panel(s: &Editor) -> El {
    if !s.shortcuts.open {
        return col().key("keyboard-help-hidden");
    }
    let t = theme();
    let platform_command = platform_command();
    let words: Vec<_> = s
        .shortcuts
        .query
        .text
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    let mut list = col()
        .gap(4.0)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    let mut last_group = None;
    for binding in BINDINGS {
        let group = if matches!(binding.action, Action::Sketch(_)) {
            "Sketch"
        } else {
            "Editor"
        };
        let keys = binding.label(platform_command);
        let haystack = format!("{} {keys} {group}", binding.title).to_lowercase();
        if words.iter().any(|term| !haystack.contains(term)) {
            continue;
        }
        if last_group != Some(group) {
            list = list.child(
                text(group)
                    .font(type_::LABEL)
                    .color(t.text_secondary)
                    .mt(5.0),
            );
            last_group = Some(group);
        }
        list = list.child(
            row()
                .gap(8.0)
                .center_y()
                .min_h(24.0)
                .child(
                    text(binding.title)
                        .font(type_::BODY)
                        .color(t.text)
                        .grow(1.0)
                        .wrap(),
                )
                .child(text(keys).font(type_::BODY.mono()).color(t.text_secondary)),
        );
    }
    if last_group.is_none() {
        list = list.child(
            text("No matching shortcuts")
                .font(type_::BODY)
                .color(t.text_secondary),
        );
    }
    col()
        .key("keyboard-help")
        .role("dialog")
        .label("Keyboard shortcuts")
        .modal_tx(true, close)
        .pin(Some(10.0), Some(48.0), Some(10.0), None)
        .max_w(420.0)
        .h(360.0)
        .padding(10.0)
        .gap(8.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .radius(7.0)
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    text("Keyboard shortcuts")
                        .font(type_::TITLE)
                        .color(t.text)
                        .grow(1.0),
                )
                .child(button("keyboard-help-close", "Close", true).on_press_tx(close)),
        )
        .child(
            text_input(&s.shortcuts.query, type_::BODY)
                .key("shortcut-search")
                .label("Search shortcuts")
                .placeholder("Search shortcuts", t.text_secondary)
                .single_line()
                .h(29.0)
                .px(7.0)
                .fill(t.bg)
                .color(t.text)
                .border(1.0, t.card_border)
                .on_edit(|s: &mut Editor| &mut s.shortcuts.query),
        )
        .child(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    #[test]
    fn undo_redo_and_letter_bindings_match_their_exact_modifiers() {
        let event = |key, cmd, shift, alt| KeyEvent {
            key,
            mods: Mods {
                cmd,
                shift,
                alt,
                ..Mods::default()
            },
        };
        assert!(matches!(
            BINDINGS
                .iter()
                .find(|b| b.matches(&event(Key::Command('z'), true, false, false)))
                .map(|b| b.action),
            Some(Action::Undo)
        ));
        assert!(matches!(
            BINDINGS
                .iter()
                .find(|b| b.matches(&event(Key::Command('Z'), true, true, false)))
                .map(|b| b.action),
            Some(Action::Redo)
        ));
        assert!(
            BINDINGS
                .iter()
                .all(|b| !b.matches(&event(Key::Command('z'), true, false, true)))
        );
        assert!(matches!(
            BINDINGS
                .iter()
                .find(|b| b.matches(&event(Key::Text("S".into()), false, true, false)))
                .map(|b| b.action),
            Some(Action::CreateSketch)
        ));
    }
}
