use rune::{Color, El, Icon, TextStyle, el, icon, oklch, row, text, tok};

macro_rules! cad_icons {
    ($($name:ident => $file:literal),+ $(,)?) => {
        $(pub(super) static $name: Icon = Icon::svg(
            $file,
            include_str!(concat!("../../../../packages/ui/src/icons/svg/", $file, ".svg")),
        );)+
    };
}

cad_icons! {
    MODEL => "model",
    SEARCH => "search",
    VISIBLE => "sketch-visibility",
    HIDDEN => "hide",
    PLANE => "datum-plane",
    SKETCH => "sketch",
    EXTRUDE => "extrude",
    BODY => "box",
    CYLINDER => "cylinder",
    SPHERE => "sphere",
    FILLET => "fillet",
    CHAMFER => "chamfer",
    EDIT => "modify",
    CLOSE_PANEL => "panel-bottom-close",
    DRAWING => "drawing",
    VARIABLES => "grid",
    FOLDER => "folder-open",
    SAVE => "backup",
    EXPORT => "export",
    PRINT => "print",
    PICTURE => "image",
    ASSISTANT => "assistant",
    LIGHTWEIGHT => "quick-lightweighting",
    STRUCTURAL => "generative-design",
    PROJECTS => "files",
    COMPONENTS => "library",
    FIRST => "skip-back",
    BACK => "step-back",
    NEXT => "step-forward",
    LAST => "skip-forward",
    UNDO => "undo",
    REDO => "redo",
    ISO => "fit-view",
    ORBIT => "orbit-view",
    SECTION => "section-view",
    NAVIGATE => "navigate-view",
    PLUS => "add",
    MINUS => "remove",
    ACCEPT => "accept",
    FILE => "file-text",
}

thread_local! {
    static CURRENT_PALETTE: std::cell::Cell<Option<Palette>> = const { std::cell::Cell::new(None) };
}

pub(super) fn set_dark(dark: bool) {
    if CURRENT_PALETTE
        .get()
        .is_none_or(|palette| palette.dark != dark)
    {
        CURRENT_PALETTE.set(Some(Palette::new(dark)));
    }
}

pub(super) fn palette() -> Palette {
    CURRENT_PALETTE.get().unwrap_or_else(|| Palette::new(true))
}

// Oklch values follow the shared CAD tokens in packages/ui/src/styles/globals.css.
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub dark: bool,
    pub toolbar: Color,
    pub panel: Color,
    pub well: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub primary: Color,
    pub primary_text: Color,
    pub viewport: Color,
    pub axes: [Color; 3],
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                toolbar: oklch(0.18, 0.006, 285.89),
                panel: oklch(0.19, 0.006, 285.89),
                well: oklch(0.22, 0.007, 285.83),
                border: oklch(0.29, 0.009, 285.83),
                text: oklch(0.94, 0.004, 286.32),
                muted: oklch(0.68, 0.012, 285.76),
                accent: oklch(0.28, 0.025, 255.1),
                primary: oklch(0.70, 0.15, 252.9),
                primary_text: oklch(0.17, 0.02, 252.9),
                viewport: oklch(0.13, 0.012, 260.73),
                axes: [
                    oklch(0.72, 0.18, 25.5),
                    oklch(0.71, 0.15, 151.5),
                    oklch(0.72, 0.16, 255.5),
                ],
            }
        } else {
            Self {
                dark,
                toolbar: oklch(0.975, 0.002, 247.84),
                panel: oklch(0.965, 0.003, 286.35),
                well: oklch(0.94, 0.004, 286.32),
                border: oklch(0.88, 0.006, 286.29),
                text: oklch(0.18, 0.006, 285.89),
                muted: oklch(0.50, 0.012, 285.76),
                accent: oklch(0.92, 0.008, 255.5),
                primary: oklch(0.55, 0.16, 252.9),
                primary_text: oklch(0.985, 0.0, 0.0),
                viewport: oklch(0.93, 0.007, 260.73),
                axes: [
                    oklch(0.61, 0.20, 25.5),
                    oklch(0.58, 0.15, 151.5),
                    oklch(0.58, 0.18, 255.5),
                ],
            }
        }
    }

    pub(super) fn text(self, value: impl Into<String>) -> El {
        text(value).font(tok::type_::BODY).color(self.text)
    }

    pub(super) fn title(self, value: impl Into<String>) -> El {
        text(value)
            .font(TextStyle::new(14.0, 600.0))
            .color(self.text)
    }

    pub(super) fn caption(self, value: impl Into<String>) -> El {
        text(value)
            .font(TextStyle::new(12.0, 400.0))
            .color(self.muted)
    }
}

pub(super) fn glyph(asset: &'static Icon, size: f32) -> El {
    icon(asset, size).a11y_hidden()
}

pub(super) fn control(key: &'static str, label: &str, enabled: bool) -> El {
    let p = palette();
    row()
        .key(key)
        .role("button")
        .label(label)
        .disabled(!enabled)
        .focusable(enabled)
        .h(30.0)
        .center()
        .gap(4.0)
        .radius(4.0)
        .hover(p.accent)
        .press(p.border)
        .focus_ring(2.0, 0.0, p.primary)
}

pub(super) fn icon_control(
    key: &'static str,
    label: &str,
    enabled: bool,
    asset: &'static Icon,
) -> El {
    control(key, label, enabled)
        .w(32.0)
        .help(label)
        .child(glyph(asset, 20.0).opacity(if enabled { 1.0 } else { 0.45 }))
}

pub(super) fn divider() -> El {
    el().w(1.0).h(20.0).fill(palette().border)
}
