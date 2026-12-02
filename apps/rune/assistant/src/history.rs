use std::collections::BTreeSet;

use crate::{History, MAX_HISTORY_BYTES, MAX_REPLY_BYTES};

fn encode(history: &History) -> Result<Vec<u8>, String> {
    validate(history)?;
    let bytes = serde_json::to_vec(history).map_err(|error| error.to_string())?;
    if bytes.len() > MAX_HISTORY_BYTES {
        return Err("Chat history exceeds the 16 MiB project storage limit.".into());
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Result<History, String> {
    if bytes.len() > MAX_HISTORY_BYTES {
        return Err("Chat history exceeds the 16 MiB project storage limit.".into());
    }
    let history = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    validate(&history)?;
    Ok(history)
}

fn validate(history: &History) -> Result<(), String> {
    let mut identities = BTreeSet::new();
    if history.conversations.len() > 1024
        || history.conversations.iter().any(|chat| {
            !identities.insert(chat.id)
                || chat
                    .native_session
                    .as_ref()
                    .is_some_and(|session| session.is_empty() || session.len() > 4096)
                || chat.messages.len() > 20_000
                || chat
                    .messages
                    .iter()
                    .any(|message| message.text.len() > MAX_REPLY_BYTES)
        })
        || history.active.is_some_and(|id| !identities.contains(&id))
    {
        return Err("The stored chat history is invalid.".into());
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use std::{
        fs,
        io::{Read, Write},
        path::PathBuf,
    };

    fn directory() -> Result<PathBuf, String> {
        let path = |name| {
            std::env::var_os(name)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
        };
        if let Some(root) = path("VIBESHAPE_PROJECTS_DIR") {
            return Ok(root.join("assistant"));
        }
        let home = || path("HOME");
        #[cfg(target_os = "macos")]
        let root = home().map(|path| path.join("Library").join("Application Support"));
        #[cfg(target_os = "windows")]
        let root =
            path("LOCALAPPDATA").or_else(|| home().map(|path| path.join("AppData").join("Local")));
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let root = path("XDG_DATA_HOME")
            .filter(|path| path.is_absolute())
            .or_else(|| home().map(|path| path.join(".local").join("share")));
        root.map(|root| {
            root.join("VibeShape")
                .join("Rune Projects")
                .join("assistant")
        })
        .ok_or_else(|| "The assistant storage directory is unavailable.".into())
    }

    pub fn load_history(project: u64) -> Result<History, String> {
        let path = directory()?.join(format!("{project}.json"));
        let file = match fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(History::default());
            }
            Err(error) => return Err(error.to_string()),
        };
        let mut bytes = Vec::new();
        file.take(MAX_HISTORY_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        decode(&bytes)
    }

    pub fn save_history(project: u64, history: &History) -> Result<(), String> {
        let bytes = encode(history)?;
        let directory = directory()?;
        fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        let mut temporary =
            tempfile::NamedTempFile::new_in(&directory).map_err(|error| error.to_string())?;
        temporary
            .write_all(&bytes)
            .and_then(|_| temporary.as_file().sync_all())
            .map_err(|error| error.to_string())?;
        temporary
            .persist(directory.join(format!("{project}.json")))
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{load_history, save_history};

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use js_sys::{Promise, Uint8Array};
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Event, IdbDatabase, IdbRequest, IdbTransactionMode};

    const STORE: &str = "conversations";
    type Handler = Closure<dyn FnMut(Event)>;

    pub async fn load_history(project: u64) -> Result<History, String> {
        let database = open().await?;
        let result = async {
            let tx = database.transaction_with_str(STORE).map_err(storage)?;
            let request = tx
                .object_store(STORE)
                .map_err(storage)?
                .get(&project.to_string().into())
                .map_err(storage)?;
            let value = result(&request).await?;
            if value.is_undefined() {
                return Ok(History::default());
            }
            let bytes = value.dyn_into::<Uint8Array>().map_err(storage)?;
            if bytes.length() as usize > MAX_HISTORY_BYTES {
                return Err("Chat history exceeds the 16 MiB project storage limit.".into());
            }
            decode(&bytes.to_vec())
        }
        .await;
        database.close();
        result
    }

    pub async fn save_history(project: u64, history: &History) -> Result<(), String> {
        let bytes = encode(history)?;
        let database = open().await?;
        let result = async {
            let tx = database
                .transaction_with_str_and_mode(STORE, IdbTransactionMode::Readwrite)
                .map_err(storage)?;
            let request = tx
                .object_store(STORE)
                .map_err(storage)?
                .put_with_key(
                    &Uint8Array::from(bytes.as_slice()),
                    &project.to_string().into(),
                )
                .map_err(storage)?;
            let _ = request;
            let mut callbacks = Vec::new();
            let settled = Promise::new(&mut |resolve, reject| {
                let success = Handler::new(move |_| {
                    let _ = resolve.call0(&JsValue::UNDEFINED);
                });
                let failure = Handler::new(move |_| {
                    let _ = reject.call0(&JsValue::UNDEFINED);
                });
                tx.set_oncomplete(Some(success.as_ref().unchecked_ref()));
                tx.set_onabort(Some(failure.as_ref().unchecked_ref()));
                callbacks.extend([success, failure]);
            });
            let saved = JsFuture::from(settled).await.map_err(storage);
            tx.set_oncomplete(None);
            tx.set_onabort(None);
            saved.map(|_| ())
        }
        .await;
        database.close();
        result
    }

    async fn open() -> Result<IdbDatabase, String> {
        let window = web_sys::window().ok_or("The browser storage window is unavailable.")?;
        let factory = window
            .indexed_db()
            .map_err(storage)?
            .ok_or("IndexedDB is unavailable.")?;
        let request = factory
            .open_with_u32("vibeshape-rune-assistant", 1)
            .map_err(storage)?;
        let upgrade = request.clone();
        let create = Handler::new(move |_| {
            let store = upgrade
                .result()
                .and_then(|value| value.dyn_into::<IdbDatabase>())
                .and_then(|database| database.create_object_store(STORE));
            if store.is_err()
                && let Some(tx) = upgrade.transaction()
            {
                let _ = tx.abort();
            }
        });
        request.set_onupgradeneeded(Some(create.as_ref().unchecked_ref()));
        let value = result(&request).await;
        request.set_onupgradeneeded(None);
        value?.dyn_into::<IdbDatabase>().map_err(storage)
    }

    async fn result(request: &IdbRequest) -> Result<JsValue, String> {
        let mut handlers = Vec::new();
        let promise = Promise::new(&mut |resolve, reject| {
            let success_request = request.clone();
            let error = reject.clone();
            let success = Handler::new(move |_| match success_request.result() {
                Ok(value) => {
                    let _ = resolve.call1(&JsValue::UNDEFINED, &value);
                }
                Err(value) => {
                    let _ = error.call1(&JsValue::UNDEFINED, &value);
                }
            });
            let failure = Handler::new(move |_| {
                let _ = reject.call0(&JsValue::UNDEFINED);
            });
            request.set_onsuccess(Some(success.as_ref().unchecked_ref()));
            request.set_onerror(Some(failure.as_ref().unchecked_ref()));
            handlers.extend([success, failure]);
        });
        let value = JsFuture::from(promise).await.map_err(storage);
        request.set_onsuccess(None);
        request.set_onerror(None);
        value
    }

    fn storage(_: JsValue) -> String {
        "Could not read or save this project's assistant transcript.".into()
    }
}

#[cfg(target_arch = "wasm32")]
pub use browser::{load_history, save_history};
