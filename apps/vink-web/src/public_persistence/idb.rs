//! IDB callbacks call the Rust reducer synchronously while the readwrite transaction is live.
use super::{
    Envelope,
    state::{Change, Meta, Operation, Pending, transition},
};
use js_sys::{Function, Promise};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(module = "/public-cache/indexeddb.js")]
extern "C" {
    pub type IndexedDbStorage;
    #[wasm_bindgen(constructor)]
    fn new(reduce: &Function) -> IndexedDbStorage;
    #[wasm_bindgen(method, catch, js_name=run)]
    async fn run_op(this: &IndexedDbStorage, op: &JsValue) -> Result<JsValue, JsValue>;
    #[cfg(feature = "perf-probe")]
    #[wasm_bindgen(method)]
    fn close(this: &IndexedDbStorage);
    #[wasm_bindgen(js_name=listen)]
    pub(super) fn js_listen(callback: &Function);
    #[wasm_bindgen(js_name=announce)]
    pub(super) fn announce();
}

fn reduce(meta: &str, rows: &str, op: &str, now: f64, origin: &str) -> Option<Change> {
    if !now.is_finite() || now.fract() != 0.0 || now < 1.0 || now > super::MAX_SAFE_INTEGER as f64 {
        return None;
    }
    transition(
        serde_json::from_str(meta).ok()?,
        serde_json::from_str(rows).ok()?,
        serde_json::from_str::<Operation>(op).ok()?,
        now as u64,
        origin,
    )
}
type Reducer = Closure<dyn Fn(String, String, String, f64, String) -> Result<String, JsValue>>;
fn reducer() -> Reducer {
    Closure::new(
        |meta: String, rows: String, op: String, now: f64, origin: String| {
            let next = reduce(&meta, &rows, &op, now, &origin).ok_or(JsValue::NULL)?;
            serde_json::to_string(&next).map_err(|_| JsValue::NULL)
        },
    )
}
struct Connection {
    db: IndexedDbStorage,
    _reducer: Reducer,
}
impl Connection {
    fn new() -> Self {
        let callback = reducer();
        Self {
            db: IndexedDbStorage::new(callback.as_ref().unchecked_ref()),
            _reducer: callback,
        }
    }
}
thread_local! {static CONNECTION:Rc<Connection>=Rc::new(Connection::new());static QUEUE:Rc<Queue>=Rc::new(Queue::default());}
pub(super) async fn run(op: Value) -> Option<JsValue> {
    let conn = CONNECTION.with(Clone::clone);
    conn.db
        .run_op(&js_sys::JSON::parse(&op.to_string()).ok()?)
        .await
        .ok()
}

type Waiter = futures_channel::oneshot::Sender<bool>;
#[derive(Default)]
struct Queue {
    pending: RefCell<Pending<(String, Waiter)>>,
    running: Cell<bool>,
}
impl Queue {
    fn submit(
        self: &Rc<Self>,
        key: String,
        ticket: Meta,
        text: String,
        writer: Option<Function>,
    ) -> Promise {
        let (ack, reply) = futures_channel::oneshot::channel();
        if !self.pending.borrow_mut().insert(key, ticket, (text, ack)) {
            return Promise::resolve(&JsValue::FALSE);
        }
        if !self.running.replace(true) {
            let queue = self.clone();
            let first = queue.pending.borrow_mut().pop();
            // Take the executing item synchronously so the bounded FIFO means 8 pending + 1 active.
            wasm_bindgen_futures::spawn_local(async move {
                let mut next = first;
                while let Some((ticket, (text, ack))) = next {
                    let op = json!({"kind":"write","ticket":ticket,"text":text});
                    let result = if let Some(write) = &writer {
                        let op = js_sys::JSON::parse(&op.to_string()).ok();
                        let response = op.and_then(|op| write.call1(&JsValue::NULL, &op).ok());
                        if let Some(value) = response {
                            JsFuture::from(Promise::resolve(&value)).await.ok()
                        } else {
                            None
                        }
                    } else {
                        run(op).await
                    };
                    let _ = ack.send(result.and_then(|v| v.as_bool()) == Some(true));
                    next = queue.pending.borrow_mut().pop();
                }
                queue.running.set(false);
            });
        }
        wasm_bindgen_futures::future_to_promise(
            async move { Ok(reply.await.unwrap_or(false).into()) },
        )
    }
}
pub(super) async fn write(ticket: Meta, envelope: &Envelope) -> bool {
    let Some(text) = envelope.encode() else {
        return false;
    };
    let Ok(key) = serde_json::to_string(&envelope.key) else {
        return false;
    };
    let promise = QUEUE.with(|q| q.submit(key, ticket, text, None));
    JsFuture::from(promise).await.ok().and_then(|v| v.as_bool()) == Some(true)
}

#[cfg(feature = "perf-probe")]
mod qualification {
    use super::*;
    // Verification-only constructors on the same WASM instance as the hydrated app.
    #[wasm_bindgen]
    pub struct StorageProbe {
        conn: Connection,
    }
    #[wasm_bindgen]
    impl StorageProbe {
        #[wasm_bindgen(constructor)]
        pub fn open() -> Self {
            Self {
                conn: Connection::new(),
            }
        }
        pub async fn run(&self, op: JsValue) -> Result<JsValue, JsValue> {
            self.conn.db.run_op(&op).await
        }
        pub fn close(&self) {
            self.conn.db.close();
        }
    }
    #[wasm_bindgen]
    pub fn storage_transition(
        meta: &str,
        rows: &str,
        op: &str,
        now: f64,
        origin: &str,
    ) -> Option<String> {
        serde_json::to_string(&reduce(meta, rows, op, now, origin)?).ok()
    }
    #[wasm_bindgen]
    pub fn storage_limits() -> String {
        json!({"entries":super::super::state::MAX_ROWS,"bytes":super::super::state::MAX_BYTES,"record":super::super::MAX_RECORD_BYTES,"queue":super::super::state::MAX_PENDING,"retention":super::super::RETENTION_MS}).to_string()
    }
    #[wasm_bindgen]
    pub fn storage_decode(text: &str, origin: &str) -> bool {
        Envelope::decode_at_origin(text, origin).is_some()
    }
    #[wasm_bindgen]
    pub fn storage_age(text: &str, origin: &str, now: f64) -> Option<f64> {
        if !now.is_finite() || now.fract() != 0.0 || now < 0.0 {
            return None;
        }
        Envelope::decode_at_origin(text, origin)?
            .age_ms(now as u64)
            .map(|ms| ms as f64)
    }
    #[wasm_bindgen]
    pub struct QueueProbe {
        queue: Rc<Queue>,
        writer: Function,
    }
    #[wasm_bindgen]
    impl QueueProbe {
        #[wasm_bindgen(constructor)]
        pub fn new(writer: Function) -> Self {
            Self {
                queue: Rc::new(Queue::default()),
                writer,
            }
        }
        pub fn write(&self, token: &str, text: String) -> Promise {
            let Some(e) = Envelope::decode_at_origin(
                &text,
                &web_sys::window()
                    .and_then(|w| w.location().origin().ok())
                    .unwrap_or_default(),
            ) else {
                return Promise::resolve(&JsValue::FALSE);
            };
            let (Ok(key), Ok(ticket)) =
                (serde_json::to_string(&e.key), serde_json::from_str(token))
            else {
                return Promise::resolve(&JsValue::FALSE);
            };
            self.queue
                .submit(key, ticket, text, Some(self.writer.clone()))
        }
        pub fn size(&self) -> usize {
            self.queue.pending.borrow().len()
        }
    }
}
