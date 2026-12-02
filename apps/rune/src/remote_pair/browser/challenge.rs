use std::{cell::RefCell, rc::Rc};

use js_sys::{Function, Object, Reflect};
use rune::AppHandle;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Element, Event, HtmlElement, HtmlScriptElement};

use crate::Editor;

use super::Timer;

const SCRIPT: &str = "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";

pub(super) struct Challenge {
    overlay: Element,
    cancel: Element,
    script: Option<HtmlScriptElement>,
    widget: Rc<RefCell<Option<JsValue>>>,
    cancel_handler: Closure<dyn FnMut(Event)>,
    _loaded: Closure<dyn FnMut(Event)>,
    _failed: Closure<dyn FnMut(Event)>,
    _token: Closure<dyn FnMut(JsValue)>,
    _invalid: Closure<dyn FnMut()>,
    _deadline: Timer,
}

impl Challenge {
    pub fn open(site_key: &str, app: AppHandle<Editor>, generation: u64) -> Result<Self, JsValue> {
        let document = web_sys::window()
            .and_then(|window| window.document())
            .ok_or(JsValue::NULL)?;
        let overlay = document.create_element("div")?;
        overlay.set_attribute("style", "position:fixed;inset:0;display:grid;place-items:center;background:rgba(0,0,0,.54);z-index:2147483647")?;
        overlay.set_attribute("role", "dialog")?;
        overlay.set_attribute("aria-modal", "true")?;
        overlay.set_attribute("aria-label", "Remote AI pairing challenge")?;
        let content = document.create_element("div")?;
        content.set_attribute("style", "width:min(360px,calc(100vw - 32px));box-sizing:border-box;padding:16px;border-radius:8px;background:#fff;color:#16161a;display:grid;gap:12px;font:14px system-ui")?;
        let title = document.create_element("strong")?;
        title.set_text_content(Some("Verify this browser tab"));
        let mount = document.create_element("div")?;
        let cancel = document.create_element("button")?;
        cancel.set_attribute("type", "button")?;
        cancel.set_text_content(Some("Cancel pairing"));
        content.append_child(&title)?;
        content.append_child(&mount)?;
        content.append_child(&cancel)?;
        overlay.append_child(&content)?;
        let host = document.body().ok_or(JsValue::NULL)?;

        let token_callback = Closure::new({
            let app = app.clone();
            move |token: JsValue| notify(&app, generation, token.as_string())
        });
        let invalid = Closure::new({
            let app = app.clone();
            move || notify(&app, generation, None)
        });
        let failed = Closure::new({
            let app = app.clone();
            move |_: Event| notify(&app, generation, None)
        });
        let cancel_handler = Closure::new({
            let app = app.clone();
            move |_: Event| notify(&app, generation, None)
        });

        let options = Object::new();
        for (key, value) in [
            ("sitekey", JsValue::from_str(site_key)),
            ("action", "vibeshape-pair".into()),
            ("size", "flexible".into()),
            ("callback", token_callback.as_ref().clone()),
            ("error-callback", invalid.as_ref().clone()),
            ("expired-callback", invalid.as_ref().clone()),
        ] {
            Reflect::set(&options, &key.into(), &value)?;
        }
        let widget = Rc::new(RefCell::new(None));
        let render = {
            let widget = widget.clone();
            move || -> Result<(), JsValue> {
                let api = turnstile().ok_or(JsValue::NULL)?;
                let render: Function = Reflect::get(&api, &"render".into())?.dyn_into()?;
                let id = render.call2(&api, mount.as_ref(), options.as_ref())?;
                *widget.borrow_mut() = Some(id);
                Ok(())
            }
        };
        let render = Rc::new(render);
        let loaded = Closure::new({
            let render = render.clone();
            let app = app.clone();
            move |_: Event| {
                if render().is_err() {
                    notify(&app, generation, None);
                }
            }
        });
        let deadline = Timer::new(120_000, move || notify(&app, generation, None))?;
        cancel
            .add_event_listener_with_callback("click", cancel_handler.as_ref().unchecked_ref())?;
        host.append_child(&overlay)?;
        if let Some(button) = cancel.dyn_ref::<HtmlElement>() {
            let _ = button.focus();
        }
        let mut ui = Self {
            overlay,
            cancel,
            script: None,
            widget,
            cancel_handler,
            _loaded: loaded,
            _failed: failed,
            _token: token_callback,
            _invalid: invalid,
            _deadline: deadline,
        };
        if turnstile().is_some() {
            render()?;
        } else {
            let script: HtmlScriptElement = document.create_element("script")?.dyn_into()?;
            script.set_src(SCRIPT);
            script.set_async(true);
            script.set_onload(Some(ui._loaded.as_ref().unchecked_ref()));
            script.set_onerror(Some(ui._failed.as_ref().unchecked_ref()));
            document
                .head()
                .ok_or(JsValue::NULL)?
                .append_child(&script)?;
            ui.script = Some(script);
        }
        Ok(ui)
    }
}

impl Drop for Challenge {
    fn drop(&mut self) {
        let _ = self.cancel.remove_event_listener_with_callback(
            "click",
            self.cancel_handler.as_ref().unchecked_ref(),
        );
        if let Some(script) = &self.script {
            script.set_onload(None);
            script.set_onerror(None);
            script.remove();
        }
        if let Some(id) = self.widget.borrow_mut().take()
            && let Some(api) = turnstile()
            && let Ok(remove) = Reflect::get(&api, &"remove".into())
            && let Ok(remove) = remove.dyn_into::<Function>()
        {
            let _ = remove.call1(&api, &id);
        }
        self.overlay.remove();
    }
}

fn turnstile() -> Option<JsValue> {
    let window = web_sys::window()?;
    let api = Reflect::get(window.as_ref(), &"turnstile".into()).ok()?;
    api.is_object().then_some(api)
}

fn notify(app: &AppHandle<Editor>, generation: u64, token: Option<String>) {
    app.update(move |editor, _| editor.remote_challenge_response(generation, token));
}
