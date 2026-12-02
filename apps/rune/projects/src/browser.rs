use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Promise, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Event, IdbDatabase, IdbObjectStore, IdbRequest, IdbTransaction, IdbTransactionMode};

use crate::components::{self, ComponentOp};
use crate::state::{Changes, Checkpoint, MAX_CATALOG_BYTES, Record, State, key};
use crate::{Catalog, Error, Operation, Reply};

const DATABASE: &str = "vibeshape-rune-project-library";
const STORE: &str = "projects";
const CATALOG: &str = "catalog.json";

type Handler = Closure<dyn FnMut(Event)>;

#[derive(Clone)]
pub struct ProjectStore {
    database: IdbDatabase,
}

impl ProjectStore {
    pub async fn open_default() -> Result<Self, Error> {
        let factory = web_sys::window()
            .ok_or_else(|| Error::Storage("the browser window is unavailable".into()))?
            .indexed_db()
            .map_err(storage)?
            .ok_or_else(|| Error::Storage("IndexedDB is unavailable".into()))?;
        let request = factory.open_with_u32(DATABASE, 1).map_err(storage)?;
        let upgrade_request = request.clone();
        let upgrade = Handler::new(move |_event| {
            let created = upgrade_request
                .result()
                .and_then(|value| value.dyn_into::<IdbDatabase>())
                .and_then(|database| database.create_object_store(STORE));
            if created.is_err()
                && let Some(transaction) = upgrade_request.transaction()
            {
                let _ = transaction.abort();
            }
        });
        request.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));

        let mut handlers = Vec::new();
        let ready = Promise::new(&mut |resolve, reject| {
            let success_request = request.clone();
            let success_reject = reject.clone();
            let success = Handler::new(move |_event| match success_request.result() {
                Ok(database) => {
                    let _ = resolve.call1(&JsValue::UNDEFINED, &database);
                }
                Err(error) => {
                    let _ = success_reject.call1(&JsValue::UNDEFINED, &error);
                }
            });
            let failure_request = request.clone();
            let failure_reject = reject.clone();
            let failure = Handler::new(move |_event| {
                let error = failure_request
                    .error()
                    .ok()
                    .flatten()
                    .map(JsValue::from)
                    .unwrap_or_else(|| JsValue::from_str("could not open IndexedDB"));
                let _ = failure_reject.call1(&JsValue::UNDEFINED, &error);
            });
            let blocked = Handler::new(move |_event| {
                let _ = reject.call1(
                    &JsValue::UNDEFINED,
                    &JsValue::from_str("another tab is blocking the project database"),
                );
            });
            request.set_onsuccess(Some(success.as_ref().unchecked_ref()));
            request.set_onerror(Some(failure.as_ref().unchecked_ref()));
            request.set_onblocked(Some(blocked.as_ref().unchecked_ref()));
            handlers.extend([success, failure, blocked]);
        });
        let database = JsFuture::from(ready).await;
        request.set_onsuccess(None);
        request.set_onerror(None);
        request.set_onblocked(None);
        request.set_onupgradeneeded(None);
        let database = database
            .map_err(storage)?
            .dyn_into::<IdbDatabase>()
            .map_err(storage)?;
        Ok(Self { database })
    }

    pub async fn execute(&self, operation: Operation) -> Result<Reply, Error> {
        let mode = match operation {
            Operation::List
            | Operation::CompareHeadAndList(_)
            | Operation::LoadActive
            | Operation::Load(_)
            | Operation::LoadHead(_)
            | Operation::Components(ComponentOp::List | ComponentOp::Load(_))
            | Operation::CompareHeadAndComponents {
                operation: ComponentOp::List | ComponentOp::Load(_),
                ..
            } => IdbTransactionMode::Readonly,
            _ => IdbTransactionMode::Readwrite,
        };
        let transaction = self
            .database
            .transaction_with_str_and_mode(STORE, mode)
            .map_err(storage)?;
        let store = transaction.object_store(STORE).map_err(storage)?;
        let context = Rc::new(Transaction {
            transaction,
            store,
            result: RefCell::new(None),
            requests: RefCell::new(Vec::new()),
        });
        let mut handlers = Vec::new();
        let done = Promise::new(&mut |resolve, _reject| {
            let abort_resolve = resolve.clone();
            let complete = Handler::new(move |_event| {
                let _ = resolve.call1(&JsValue::UNDEFINED, &JsValue::TRUE);
            });
            let aborted = Handler::new(move |_event| {
                let _ = abort_resolve.call1(&JsValue::UNDEFINED, &JsValue::FALSE);
            });
            context
                .transaction
                .set_oncomplete(Some(complete.as_ref().unchecked_ref()));
            context
                .transaction
                .set_onabort(Some(aborted.as_ref().unchecked_ref()));
            handlers.extend([complete, aborted]);
        });
        let catalog_key = if matches!(operation, Operation::Components(_)) {
            components::INDEX
        } else {
            CATALOG
        };
        if let Err(error) = context.get(catalog_key, move |context, value| {
            context.dispatch(operation, value)
        }) {
            context.fail(error);
        }
        let committed = JsFuture::from(done).await.map_err(storage)?.as_bool() == Some(true);
        context.transaction.set_oncomplete(None);
        context.transaction.set_onabort(None);
        let result = context.result.borrow_mut().take();
        match (committed, result) {
            (_, Some(Err(error))) => Err(error),
            (true, Some(Ok(reply))) => Ok(reply),
            (false, _) => Err(context
                .transaction
                .error()
                .map(JsValue::from)
                .map(storage)
                .unwrap_or_else(|| Error::Storage("the IndexedDB transaction was aborted".into()))),
            (true, None) => Err(Error::Storage(
                "the IndexedDB transaction returned no result".into(),
            )),
        }
    }
}

struct Transaction {
    transaction: IdbTransaction,
    store: IdbObjectStore,
    result: RefCell<Option<Result<Reply, Error>>>,
    requests: RefCell<Vec<(IdbRequest, Handler)>>,
}

impl Drop for Transaction {
    fn drop(&mut self) {
        for (request, _) in self.requests.get_mut() {
            request.set_onsuccess(None);
        }
    }
}

impl Transaction {
    fn get(
        self: &Rc<Self>,
        key: &str,
        action: impl FnOnce(&Rc<Self>, JsValue) -> Result<(), Error> + 'static,
    ) -> Result<(), Error> {
        let request = self.store.get(&JsValue::from_str(key)).map_err(storage)?;
        let current = request.clone();
        let context = Rc::downgrade(self);
        let mut action = Some(action);
        let handler = Handler::new(move |_event| {
            if let (Some(context), Some(action)) = (context.upgrade(), action.take()) {
                // Schedule follow-up operations inside the request's active transaction callback.
                if let Err(error) = current
                    .result()
                    .map_err(storage)
                    .and_then(|value| action(&context, value))
                {
                    context.fail(error);
                }
            }
        });
        request.set_onsuccess(Some(handler.as_ref().unchecked_ref()));
        self.requests.borrow_mut().push((request, handler));
        Ok(())
    }

    fn fail(&self, error: Error) {
        *self.result.borrow_mut() = Some(Err(error));
        let _ = self.transaction.abort();
    }

    fn finish(&self, reply: Reply) {
        *self.result.borrow_mut() = Some(Ok(reply));
    }

    fn put(&self, key: &str, bytes: &[u8]) -> Result<(), Error> {
        self.store
            .put_with_key(&Uint8Array::from(bytes), &JsValue::from_str(key))
            .map_err(storage)?;
        Ok(())
    }

    fn dispatch(self: &Rc<Self>, operation: Operation, value: JsValue) -> Result<(), Error> {
        if let Operation::Components(op) = operation {
            let current = if value.is_undefined() {
                None
            } else {
                Some(
                    checked_bytes(value, components::INDEX_LIMIT)
                        .ok_or_else(|| Error::InvalidData("Invalid component catalog".into()))?,
                )
            };
            match components::prepare(op, current.as_deref())? {
                components::Work::Read(pin, record) => {
                    return self.get(&components::key(pin), move |context, value| {
                        let reply = record.verify(pin, checked_bytes(value, record.bytes))?;
                        context.finish(Reply::Components(reply));
                        Ok(())
                    });
                }
                components::Work::Complete {
                    result,
                    index,
                    data,
                } => {
                    if let Some((pin, bytes)) = data {
                        self.put(&components::key(pin), &bytes)?;
                    }
                    if let Some(bytes) = index {
                        self.put(components::INDEX, &bytes)?;
                    }
                    self.finish(Reply::Components(result));
                    return Ok(());
                }
            }
        }
        let current = if value.is_undefined() {
            None
        } else {
            Some(checked_bytes(value, MAX_CATALOG_BYTES).ok_or_else(|| {
                Error::InvalidCatalog("invalid stored catalog type or size".into())
            })?)
        };
        let mut state = State::decode(current.as_deref())?;
        match operation {
            Operation::CompareHeadAndComponents { version, operation } => {
                state.check_exact_head(version)?;
                self.get(components::INDEX, move |context, value| {
                    context.dispatch(Operation::Components(operation), value)
                })
            }
            Operation::LoadActive => {
                if let Some(record) = state.active_record() {
                    self.load(state.catalog(), record.clone(), record.head)
                } else {
                    self.finish(Reply::Loaded {
                        catalog: state.catalog(),
                        project: None,
                    });
                    Ok(())
                }
            }
            Operation::Load(id) => {
                let record = state.record(id)?.clone();
                let head = record.head;
                self.load(state.catalog(), record, head)
            }
            Operation::LoadHead(version) => {
                let record = state.record(version.id)?.clone();
                let head = record.exact_head(version)?;
                self.get(&key(record.id, head.revision), move |context, value| {
                    let bytes =
                        checked_bytes(value, head.bytes).ok_or(Error::Unrecoverable(record.id))?;
                    let project = record.load(head, bytes)?;
                    context.finish(Reply::Loaded {
                        catalog: state.catalog(),
                        project: Some(project),
                    });
                    Ok(())
                })
            }
            Operation::Duplicate { version, name } => {
                let record = state.record(version.id)?.clone();
                let head = record.exact_head(version)?;
                self.get(&key(record.id, head.revision), move |context, value| {
                    let bytes =
                        checked_bytes(value, head.bytes).ok_or(Error::Unrecoverable(record.id))?;
                    let source = record.load(head, bytes)?;
                    let changes = state.copy(&name, source)?;
                    context.commit(state, changes)
                })
            }
            other => {
                let changes = state.change(other)?;
                self.commit(state, changes)
            }
        }
    }

    fn commit(&self, state: State, changes: Changes) -> Result<(), Error> {
        if changes.changed {
            let catalog = state.encode()?;
            if let Some((key, bytes)) = changes.write {
                self.put(&key, &bytes)?;
            }
            self.put(CATALOG, &catalog)?;
            for key in changes.remove {
                self.store
                    .delete(&JsValue::from_str(&key))
                    .map_err(storage)?;
            }
        }
        self.finish(Reply::Catalog(state.catalog()));
        Ok(())
    }

    fn load(
        self: &Rc<Self>,
        catalog: Catalog,
        record: Record,
        checkpoint: Checkpoint,
    ) -> Result<(), Error> {
        self.get(
            &key(record.id, checkpoint.revision),
            move |context, value| {
                if let Some(project) = checked_bytes(value, checkpoint.bytes)
                    .and_then(|bytes| record.load(checkpoint, bytes).ok())
                {
                    context.finish(Reply::Loaded {
                        catalog,
                        project: Some(project),
                    });
                    return Ok(());
                }
                if checkpoint == record.head
                    && let Some(previous) = record.previous
                {
                    return context.load(catalog, record, previous);
                }
                Err(Error::Unrecoverable(record.id))
            },
        )
    }
}

fn checked_bytes(value: JsValue, max: usize) -> Option<Vec<u8>> {
    let bytes = value.dyn_into::<Uint8Array>().ok()?;
    if bytes.length() as usize > max {
        return None;
    }
    Some(bytes.to_vec())
}

fn storage(value: JsValue) -> Error {
    let message = value
        .as_string()
        .or_else(|| {
            value
                .dyn_ref::<web_sys::DomException>()
                .map(|error| error.message())
        })
        .unwrap_or_else(|| "IndexedDB operation failed".into());
    Error::Storage(message)
}
