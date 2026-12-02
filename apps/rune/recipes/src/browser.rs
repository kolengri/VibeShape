use std::rc::Rc;

use js_sys::Promise;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use super::{Error, MAX_BYTES, Recipe};

#[wasm_bindgen(module = "/browser/bridge.js")]
extern "C" {
    type Task;

    #[wasm_bindgen(catch, js_name = startRecipe)]
    fn start_recipe(source: &str) -> Result<Task, JsValue>;

    #[wasm_bindgen(catch, js_name = downloadRecipeData)]
    fn download_data(name: &str, bytes: &[u8]) -> Result<(), JsValue>;

    #[wasm_bindgen(method, getter)]
    fn result(task: &Task) -> Promise;

    #[wasm_bindgen(method)]
    fn cancel(task: &Task);
}

pub fn download(name: &str, bytes: &[u8]) -> Result<(), Error> {
    download_data(name, bytes).map_err(js_error)
}

#[derive(Clone)]
pub struct Run {
    task: Rc<Disposable>,
}

struct Disposable(Task);

impl Run {
    pub fn start(source: &str) -> Result<Self, Error> {
        if source.len() > MAX_BYTES {
            return Err(Error("The script exceeds 2 MiB".into()));
        }
        Ok(Self {
            task: Rc::new(Disposable(start_recipe(source).map_err(js_error)?)),
        })
    }

    pub fn cancel(&self) {
        self.task.0.cancel();
    }

    pub async fn result(&self) -> Result<Recipe, Error> {
        let value = JsFuture::from(self.task.0.result())
            .await
            .map_err(js_error)?;
        let output = value
            .as_string()
            .ok_or_else(|| Error("Invalid script worker response".into()))?;
        Recipe::from_json(output.as_bytes())
    }
}

impl Drop for Disposable {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

fn js_error(error: JsValue) -> Error {
    Error(
        error
            .as_string()
            .unwrap_or_else(|| "The script worker failed".into()),
    )
}
