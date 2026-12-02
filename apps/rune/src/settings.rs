use rune::{ColorScheme, El, ScrollSpec, TextEdit, Tx, col, row, text, text_input, tok::type_};
use rune_kit::Slider;
use serde::{Deserialize, Serialize};
use vibeshape_geometry::ExportFormat;

use crate::{
    Editor, button,
    editor_view::{theme, widget_kit},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Appearance {
    #[default]
    Dark,
    Light,
    System,
}

impl Appearance {
    pub fn scheme(self) -> ColorScheme {
        match self {
            Self::Dark => ColorScheme::Dark,
            Self::Light => ColorScheme::Light,
            Self::System => ColorScheme::System,
        }
    }

    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Self::Dark => true,
            Self::Light => false,
            Self::System => system_dark,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum ExportChoice {
    #[default]
    #[serde(rename = "3mf")]
    ThreeMf,
    Step,
    Stl,
    Glb,
    Obj,
}

impl ExportChoice {
    const ALL: [Self; 5] = [Self::ThreeMf, Self::Step, Self::Stl, Self::Glb, Self::Obj];

    pub fn ordered(self) -> impl Iterator<Item = Self> {
        std::iter::once(self).chain(Self::ALL.into_iter().filter(move |choice| *choice != self))
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::ThreeMf => "3mf",
            Self::Step => "step",
            Self::Stl => "stl",
            Self::Glb => "glb",
            Self::Obj => "obj",
        }
    }

    pub fn format(self) -> ExportFormat {
        match self {
            Self::ThreeMf => ExportFormat::ThreeMf,
            Self::Step => ExportFormat::Step,
            Self::Stl => ExportFormat::Stl,
            Self::Glb => ExportFormat::Glb,
            Self::Obj => ExportFormat::Obj,
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Layout {
    pub tree_width: u16,
    pub tree_opacity: u8,
    pub tree_visible: bool,
    pub task_width: u16,
    pub task_opacity: u8,
    pub task_visible: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            tree_width: 240,
            tree_opacity: 100,
            tree_visible: true,
            task_width: 320,
            task_opacity: 100,
            task_visible: false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub appearance: Appearance,
    pub layout: Layout,
    pub export: ExportChoice,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub slicer: crate::slicer_ui::Preferences,
    pub build_volume: [f64; 4],
    pub printer_name: String,
    pub show_build_bed: bool,
    pub ground_grid_visible: bool,
    pub auto_hide_consumed_sketches: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            appearance: Appearance::Dark,
            layout: Layout::default(),
            export: ExportChoice::ThreeMf,
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            slicer: Default::default(),
            build_volume: [250.0, 250.0, 250.0, 0.0],
            printer_name: "Custom build volume".into(),
            show_build_bed: false,
            ground_grid_visible: true,
            auto_hide_consumed_sketches: true,
        }
    }
}

fn valid_volume([width, depth, height, margin]: [f64; 4]) -> bool {
    [width, depth, height]
        .into_iter()
        .all(|n| n > 0.0 && n <= 100_000.0)
        && margin.is_finite()
        && margin >= 0.0
        && 2.0 * margin < width.min(depth)
}

fn valid_printer_name(name: &str) -> bool {
    !name.is_empty() && name.encode_utf16().count() <= 128 && !name.chars().any(char::is_control)
}

impl Preferences {
    fn decode(bytes: &[u8]) -> Self {
        if bytes.len() > 4096 {
            return Self::default();
        }
        let mut prefs: Self = serde_json::from_slice(bytes).unwrap_or_default();
        prefs.layout.tree_width = prefs.layout.tree_width.clamp(200, 420);
        prefs.layout.task_width = prefs.layout.task_width.clamp(280, 480);
        prefs.layout.tree_opacity = prefs.layout.tree_opacity.min(100);
        prefs.layout.task_opacity = prefs.layout.task_opacity.min(100);
        if !valid_volume(prefs.build_volume) {
            prefs.build_volume = Self::default().build_volume;
        }
        if !valid_printer_name(&prefs.printer_name) {
            prefs.printer_name = Self::default().printer_name;
        }
        prefs
    }

    pub fn load() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let bytes = vibeshape_projects::ProjectStore::open_default()
            .and_then(|store| store.preferences())
            .ok()
            .flatten();
        #[cfg(target_arch = "wasm32")]
        let bytes = browser::read_preferences().map(String::into_bytes);
        bytes.map_or_else(Self::default, |bytes| Self::decode(&bytes))
    }

    pub(super) fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        #[cfg(not(target_arch = "wasm32"))]
        return vibeshape_projects::ProjectStore::open_default()
            .and_then(|store| store.save_preferences(text.as_bytes()))
            .map_err(|e| e.to_string());
        #[cfg(target_arch = "wasm32")]
        if browser::write_preferences(&text) {
            Ok(())
        } else {
            Err("The browser could not save preferences.".into())
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
const key = 'vibeshape.rune.preferences.v1';
export function readPreferences() {
    try { return localStorage.getItem(key) ?? undefined; } catch { return undefined; }
}
export function writePreferences(text) {
    try { localStorage.setItem(key, text); return true; } catch { return false; }
}
"#)]
    extern "C" {
        #[wasm_bindgen(js_name = readPreferences)]
        pub fn read_preferences() -> Option<String>;
        #[wasm_bindgen(js_name = writePreferences)]
        pub fn write_preferences(value: &str) -> bool;
    }

    #[cfg(not(debug_assertions))]
    #[wasm_bindgen(inline_js = r#"
export function downloadSource() {
    const link = document.createElement('a');
    link.href = './source/VibeShape-Rune-source.tar.gz';
    link.download = 'VibeShape-Rune-source.tar.gz';
    document.body.append(link);
    link.click();
    link.remove();
}
"#)]
    extern "C" {
        #[wasm_bindgen(js_name = downloadSource)]
        pub fn download_source();
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Category {
    #[default]
    Appearance,
    Workspace,
    Printer,
    Project,
    Export,
    Connections,
    About,
}

impl Category {
    const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Workspace,
        Self::Printer,
        Self::Project,
        Self::Export,
        Self::Connections,
        Self::About,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Workspace => "Workspace",
            Self::Printer => "Printer",
            Self::Project => "Project",
            Self::Export => "Export",
            Self::Connections => "Connections",
            Self::About => "About",
        }
    }
}

#[derive(Default)]
pub(super) struct Settings {
    pub preferences: Preferences,
    open: bool,
    category: Category,
    printer: [TextEdit; 4],
    printer_name: TextEdit,
    status: String,
}

impl Settings {
    pub fn open(&self) -> bool {
        self.open
    }

    fn persist(&mut self) {
        self.status = self.preferences.save().err().unwrap_or_default();
    }
}

pub(super) fn toggle(s: &mut Editor, tx: &mut Tx) {
    if s.settings.open {
        close(s, tx);
    } else {
        s.settings.open = true;
        s.settings.printer_name = TextEdit::new(&s.settings.preferences.printer_name);
        s.settings.printer = s
            .settings
            .preferences
            .build_volume
            .map(|n| TextEdit::new(n.to_string()));
        tx.focus_when_shown("settings-close", true);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn show_about(s: &mut Editor, tx: &mut Tx) {
    s.settings.category = Category::About;
    if !s.settings.open {
        toggle(s, tx);
    }
}

fn close(s: &mut Editor, tx: &mut Tx) {
    #[cfg(not(target_arch = "wasm32"))]
    s.cancel_update_download();
    s.settings.open = false;
    tx.focus_when_shown("settings", true);
}

pub(super) fn panel(s: &Editor, width: f32, height: f32) -> El {
    if !s.settings.open {
        return col().key("settings-hidden");
    }
    let t = theme();
    let category = s.settings.category;
    let mut tabs = row().role("tablist").label("Settings categories").gap(3.0);
    for tab in Category::ALL {
        tabs = tabs.child(
            button("settings-category", tab.label(), true)
                .key(format!("settings-{}", tab.label()))
                .role("tab")
                .checked(tab == category)
                .fill(if tab == category { t.hover } else { t.bg })
                .on_press(move |s: &mut Editor| {
                    #[cfg(not(target_arch = "wasm32"))]
                    if tab != Category::About {
                        s.cancel_update_download();
                    }
                    s.settings.category = tab;
                }),
        );
    }
    let page = match category {
        Category::Appearance => appearance(s),
        Category::Workspace => workspace(s, width),
        Category::Printer => printer(s),
        Category::Project if !s.projects.choosing() => col()
            .gap(6.0)
            .child(heading("Display units"))
            .child(crate::units_ui::fields(s).scroll_x()),
        Category::Project => explanation("Open a project to change its display units."),
        Category::Export => export(s),
        Category::Connections => {
            let connections = col().gap(8.0).child(crate::automation_host::controls(s));
            if s.general.active && crate::remote_pair::available() && !s.projects.choosing() {
                connections.child(crate::button("settings-remote-pair", "Remote AI", true).on_press(|s: &mut Editor| {
                    s.settings.open = false;
                    s.open_remote_pair();
                }))
            } else {
                connections
            }
        }
        Category::About => {
            let page = about();
            #[cfg(not(target_arch = "wasm32"))]
            let page = page.child(crate::native_updates::controls(s));
            page
        }
    };
    let mut dialog = col()
        .key("settings-dialog")
        .role("dialog")
        .label("Settings")
        .modal_tx(true, close)
        .pin(Some(10.0), Some(48.0), Some(10.0), None)
        .max_w(620.0)
        .h((height - 66.0).clamp(170.0, 470.0))
        .padding(10.0)
        .gap(8.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .radius(7.0)
        .child(
            row()
                .center_y()
                .child(heading("Settings").grow(1.0))
                .child(button("settings-close", "Done", true).on_press_tx(close)),
        )
        .child(tabs.scroll_x())
        .child(
            col()
                .role("tabpanel")
                .label(category.label())
                .grow(1.0)
                .min_h(0.0)
                .child(page)
                .scroll(ScrollSpec::default()),
        );
    if !s.settings.status.is_empty() {
        dialog = dialog.child(explanation(&s.settings.status).role("status"));
    }
    dialog
}

fn about() -> El {
    let panel = col()
        .gap(8.0)
        .child(heading("VibeShape"))
        .child(explanation(concat!(
            "Version ",
            env!("CARGO_PKG_VERSION"),
            " · GPL-3.0-or-later"
        )))
        .child(
            button("settings-source", "Source code and licenses", true).on_press_tx(
                |s: &mut Editor, tx| {
                    if let Err(error) = tx.open_url("https://github.com/kolengri/VibeShape") {
                        s.settings.status = error.to_string();
                    }
                },
            ),
        );
    #[cfg(all(target_arch = "wasm32", not(debug_assertions)))]
    let panel = panel.child(
        button(
            "settings-source-download",
            "Download matching source archive",
            true,
        )
        .on_press(|_: &mut Editor| browser::download_source()),
    );
    panel
}

fn heading(label: &str) -> El {
    text(label).font(type_::TITLE).color(theme().text)
}
fn explanation(label: &str) -> El {
    text(label)
        .font(type_::BODY)
        .color(theme().text_secondary)
        .wrap()
}

fn appearance(s: &Editor) -> El {
    let mut options = row().gap(5.0).role("group").label("Color theme");
    for (label, choice) in [
        ("Dark", Appearance::Dark),
        ("Light", Appearance::Light),
        ("System", Appearance::System),
    ] {
        options = options.child(
            button("settings-theme", label, true)
                .key(format!("settings-theme-{label}"))
                .checked(s.settings.preferences.appearance == choice)
                .on_press_tx(move |s: &mut Editor, tx| {
                    s.settings.preferences.appearance = choice;
                    tx.set_color_scheme(choice.scheme());
                    s.settings.persist();
                }),
        );
    }
    col().gap(7.0).child(heading("Color theme")).child(options)
}

fn export(s: &Editor) -> El {
    let mut options = row()
        .gap(4.0)
        .role("group")
        .label("Preferred export format");
    for choice in ExportChoice::ALL {
        options = options.child(
            button("settings-export", &choice.key().to_ascii_uppercase(), true)
                .key(format!("settings-export-{}", choice.key()))
                .checked(s.settings.preferences.export == choice)
                .on_press(move |s: &mut Editor| {
                    s.settings.preferences.export = choice;
                    s.settings.persist();
                }),
        );
    }
    col()
        .gap(7.0)
        .child(heading("Preferred export format"))
        .child(options.scroll_x())
        .child(explanation(
            "The preferred format appears first when you open Export model.",
        ))
}

fn workspace(s: &Editor, width: f32) -> El {
    let layout = s.settings.preferences.layout;
    let kit = widget_kit();
    let tree_width = Slider::new("settings-tree-width", layout.tree_width as f32)
        .range(200.0..=420.0)
        .step(1.0)
        .label("Model tree width")
        .value_text(format!("{} px", layout.tree_width))
        .disabled(width < 1024.0)
        .on_change(|s: &mut Editor, value, done| {
            s.settings.preferences.layout.tree_width = value as u16;
            if done {
                s.settings.persist();
            }
        })
        .build(&kit);
    let task_width = Slider::new("settings-task-width", layout.task_width as f32)
        .range(280.0..=480.0)
        .step(1.0)
        .label("Task panel width")
        .value_text(format!("{} px", layout.task_width))
        .disabled(width < 1024.0)
        .on_change(|s: &mut Editor, value, done| {
            s.settings.preferences.layout.task_width = value as u16;
            if done {
                s.settings.persist();
            }
        })
        .build(&kit);
    let tree_opacity = Slider::new("settings-tree-opacity", layout.tree_opacity as f32)
        .range(0.0..=100.0)
        .step(1.0)
        .label("Model tree background opacity")
        .value_text(format!("{}%", layout.tree_opacity))
        .disabled(width < 1024.0)
        .on_change(|s: &mut Editor, value, done| {
            s.settings.preferences.layout.tree_opacity = value as u8;
            if done {
                s.settings.persist();
            }
        })
        .build(&kit);
    let task_opacity = Slider::new("settings-task-opacity", layout.task_opacity as f32)
        .range(0.0..=100.0)
        .step(1.0)
        .label("Task panel background opacity")
        .value_text(format!("{}%", layout.task_opacity))
        .disabled(width < 1024.0)
        .on_change(|s: &mut Editor, value, done| {
            s.settings.preferences.layout.task_opacity = value as u8;
            if done {
                s.settings.persist();
            }
        })
        .build(&kit);
    col()
        .gap(6.0)
        .child(heading("Model tree"))
        .child(tree_width)
        .child(tree_opacity)
        .child(
            button("settings-tree-visible", "Show model tree", true)
                .checked(layout.tree_visible)
                .on_press(|s: &mut Editor| {
                    s.settings.preferences.layout.tree_visible =
                        !s.settings.preferences.layout.tree_visible;
                    s.settings.persist();
                }),
        )
        .child(heading("Task panel"))
        .child(task_width)
        .child(task_opacity)
        .child(
            button("settings-task-visible", "Open task panel by default", true)
                .checked(layout.task_visible)
                .on_press(|s: &mut Editor| {
                    s.settings.preferences.layout.task_visible =
                        !s.settings.preferences.layout.task_visible;
                    s.show_model_task = s.settings.preferences.layout.task_visible;
                    s.settings.persist();
                }),
        )
        .child(
            button("settings-layout-reset", "Reset panel layout", true).on_press(
                |s: &mut Editor| {
                    s.settings.preferences.layout = Layout::default();
                    s.show_model_task = false;
                    s.settings.persist();
                },
            ),
        )
}

fn printer(s: &Editor) -> El {
    let t = theme();
    let mut page = col()
        .gap(6.0)
        .child(
            button("settings-ground-grid", "Show ground grid", true)
                .checked(s.settings.preferences.ground_grid_visible)
                .on_press(|s: &mut Editor| {
                    s.settings.preferences.ground_grid_visible =
                        !s.settings.preferences.ground_grid_visible;
                    s.settings.persist();
                }),
        )
        .child(
            button("settings-build-bed", "Show build bed", true)
                .checked(s.settings.preferences.show_build_bed)
                .on_press(|s: &mut Editor| {
                    s.settings.preferences.show_build_bed = !s.settings.preferences.show_build_bed;
                    s.settings.persist();
                }),
        )
        .child(heading("Default build volume"))
        .child(explanation("Printer name"))
        .child(
            text_input(&s.settings.printer_name, type_::BODY)
                .key("settings-printer-name")
                .label("Printer name")
                .single_line()
                .h(28.0)
                .w(225.0)
                .px(6.0)
                .fill(t.bg)
                .color(t.text)
                .on_edit(|s: &mut Editor| &mut s.settings.printer_name),
        );
    for (i, label) in [
        "Bed width (mm)",
        "Bed depth (mm)",
        "Build height (mm)",
        "Bed margin (mm)",
    ]
    .into_iter()
    .enumerate()
    {
        page = page.child(explanation(label)).child(
            text_input(&s.settings.printer[i], type_::BODY)
                .key(format!("settings-printer-{i}"))
                .label(label)
                .single_line()
                .h(28.0)
                .w(145.0)
                .px(6.0)
                .fill(t.bg)
                .color(t.text)
                .on_edit(move |s: &mut Editor| &mut s.settings.printer[i]),
        );
    }
    page.child(button("settings-printer-save", "Apply build volume", true).on_press(|s: &mut Editor| {
        let volume = s.settings.printer.each_ref().map(|field| field.text.trim().parse::<f64>().unwrap_or(f64::NAN));
        if !valid_volume(volume) {
            s.settings.status = "Enter positive dimensions and a margin smaller than half the bed width and depth.".into();
            return;
        }
        let name = s.settings.printer_name.text.trim();
        if !valid_printer_name(name) {
            s.settings.status = "Enter a printer name of up to 128 characters.".into();
            return;
        }
        s.settings.preferences.build_volume = volume;
        s.settings.preferences.printer_name = name.to_owned();
        s.print.apply_build_volume(volume);
        s.settings.persist();
    })).child(button("settings-printer-reset", "Reset printer profile", true).on_press(|s: &mut Editor| {
        let defaults = Preferences::default();
        s.settings.preferences.show_build_bed = false;
        s.settings.preferences.build_volume = defaults.build_volume;
        s.settings.preferences.printer_name = defaults.printer_name;
        s.settings.printer_name = TextEdit::new(&s.settings.preferences.printer_name);
        s.settings.printer = defaults.build_volume.map(|n| TextEdit::new(n.to_string()));
        s.print.apply_build_volume(defaults.build_volume);
        s.settings.persist();
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_format_leads_and_invalid_dimensions_are_bounded() {
        let prefs = Preferences::decode(
            br#"{"export":"obj","layout":{"task_width":999},"build_volume":[0,1,1,0]}"#,
        );
        assert_eq!(
            prefs
                .export
                .ordered()
                .map(ExportChoice::key)
                .collect::<Vec<_>>(),
            ["obj", "3mf", "step", "stl", "glb"]
        );
        assert_eq!(prefs.layout.task_width, 480);
        assert_eq!(prefs.build_volume, [250.0, 250.0, 250.0, 0.0]);
        assert!(Appearance::System.dark(true) && !Appearance::System.dark(false));
    }
}
