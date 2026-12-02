use js_sys::{Function, Promise};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use super::{Error, Store, err};

#[wasm_bindgen(module = "/browser/bridge.js")]
extern "C" {
    pub fn writable() -> bool;

    #[wasm_bindgen(catch, js_name = readStore)]
    fn read_store() -> Result<Option<String>, JsValue>;

    #[wasm_bindgen(catch, js_name = writeStore)]
    fn write_store(expected: Option<String>, next: Option<String>) -> Result<Promise, JsValue>;

    #[wasm_bindgen(catch, js_name = watchStore)]
    fn watch_store(callback: &Function) -> Result<Function, JsValue>;

    #[wasm_bindgen(catch, js_name = openPanel)]
    fn open_panel(
        source: &str,
        expected: Option<String>,
        calculate: &Function,
    ) -> Result<Function, JsValue>;
}

pub struct BrowserStore {
    raw: Option<String>,
}

impl BrowserStore {
    /// Capture the current store separately from validation so corrupt data can still be reset.
    pub fn read() -> Result<Self, Error> {
        Ok(Self {
            raw: read_store().map_err(js_error)?,
        })
    }

    pub fn entries(&self) -> Result<Store, Error> {
        Store::from_storage(self.raw.as_deref())
    }

    /// The bridge holds the native Web Lock while comparing and writing the exact raw snapshot.
    pub async fn update(&self, next: Option<&Store>) -> Result<Self, Error> {
        let next = next.map(Store::to_storage).transpose()?;
        let promise = write_store(self.raw.clone(), next.clone()).map_err(js_error)?;
        JsFuture::from(promise).await.map_err(js_error)?;
        Ok(Self { raw: next })
    }

    pub fn open(&self, integrity: &str, command: &str) -> Result<BrowserPanel, Error> {
        let store = self.entries()?;
        let panel = store.open(integrity, command)?.clone();
        let data = serde_json::to_string(&panel).map_err(|error| err(error.to_string()))?;
        let callback = Closure::wrap(Box::new(move |message: String| -> String {
            let inputs: Result<Vec<f64>, _> = serde_json::from_str(&message);
            let result = inputs
                .map_err(|_| err("Invalid plugin input"))
                .and_then(|values| panel.calculate(&values));
            match result {
                Ok(values) => serde_json::json!({ "values": values }),
                Err(error) => serde_json::json!({ "error": error.to_string() }),
            }
            .to_string()
        }) as Box<dyn FnMut(String) -> String>);
        let dispose = open_panel(&data, self.raw.clone(), callback.as_ref().unchecked_ref())
            .map_err(js_error)?;
        Ok(BrowserPanel {
            dispose,
            _callback: callback,
        })
    }

    pub fn watch(notify: impl FnMut() + 'static) -> Result<Subscription, Error> {
        let callback = Closure::wrap(Box::new(notify) as Box<dyn FnMut()>);
        let dispose = watch_store(callback.as_ref().unchecked_ref()).map_err(js_error)?;
        Ok(Subscription {
            dispose,
            _callback: callback,
        })
    }
}

pub struct BrowserPanel {
    dispose: Function,
    _callback: Closure<dyn FnMut(String) -> String>,
}

impl Drop for BrowserPanel {
    fn drop(&mut self) {
        let _ = self.dispose.call0(&JsValue::UNDEFINED);
    }
}

pub struct Subscription {
    dispose: Function,
    _callback: Closure<dyn FnMut()>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.dispose.call0(&JsValue::UNDEFINED);
    }
}

fn js_error(error: JsValue) -> Error {
    err(error
        .as_string()
        .unwrap_or_else(|| "Browser plugin storage is unavailable".into()))
}
