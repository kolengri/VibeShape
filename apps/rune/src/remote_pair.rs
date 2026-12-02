use rune::{El, col, row, text, tok::type_};

use crate::{Editor, button, editor_view::theme};

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(any(test, target_arch = "wasm32"))]
mod protocol;

#[derive(Default)]
pub(super) struct RemotePair {
    pub open: bool,
    #[cfg(target_arch = "wasm32")]
    browser: browser::State,
}

pub(super) fn available() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        browser::endpoint().is_some()
    }
    #[cfg(not(target_arch = "wasm32"))]
    false
}

impl Editor {
    pub(super) fn open_remote_pair(&mut self) {
        self.remote_pair.open = true;
    }

    fn close_remote_pair(&mut self) {
        self.remote_pair.open = false;
        #[cfg(target_arch = "wasm32")]
        self.end_remote_pair("");
    }

    pub(super) fn invalidate_remote_pair(&mut self) -> bool {
        #[cfg(target_arch = "wasm32")]
        if self.remote_pair.browser.project.is_some() {
            if self.remote_pair.browser.project != self.remote_project() {
                self.end_remote_pair("The project changed. Pair again to grant new access.");
                return true;
            }
            if self.remote_authority_revoked() {
                self.end_remote_pair("Project access ended. Pair again to reconnect.");
                return true;
            }
        }
        false
    }

    #[cfg(target_arch = "wasm32")]
    fn remote_project(&self) -> Option<u64> {
        if self.projects.choosing()
            || self.projects.opening_project().is_some()
            || !self.general.active
        {
            return None;
        }
        self.projects.current_project()
    }
}

pub(super) fn panel(s: &Editor) -> El {
    let t = theme();
    let panel = col()
        .key("remote-pair")
        .role("region")
        .label("Remote AI")
        .w_full()
        .padding(12.0)
        .gap(9.0)
        .fill(t.card)
        .child(
            row()
                .center_y()
                .gap(6.0)
                .child(text("Remote AI").font(type_::TITLE).color(t.text).grow(1.0))
                .child(
                    button("remote-pair-close", "Close", true).on_press(Editor::close_remote_pair),
                ),
        );
    #[cfg(target_arch = "wasm32")]
    {
        browser::panel(s, panel)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = s;
        panel.child(
            text("Remote AI pairs with a browser tab.")
                .font(type_::BODY)
                .color(t.text),
        )
    }
}
