//! Browser I/O of the auth mechanics: the App auth client, the bounded session read, the tab
//! signal and the auth feedback hook. Reactivity and copy stay with the consumer.
//!
//! - Every auth request is same-origin, `no-store`, bounded by a deadline and limited to
//!   `/api/v1/auth/`; secrets live only in the request body that consumes them.
//! - The tab signal only says "re-read the session"; it carries no credential or identity.
//! - Each resource has an owner: dropping [`TabChannel`] closes the channel, dropping
//!   [`FeedbackGuard`] removes the hook, dropping [`Deadline`] clears its timer and aborts.

use std::cell::RefCell;

use gloo_net::http::{Request, Response};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

use crate::{
    AuthError, ChannelNamespace, Observation, Projection, SessionAnswer, SessionRead,
    refusal_needs_session_check,
};

const AUTH_PREFIX: &str = "/api/v1/auth/";
const DEADLINE_MS: i32 = 30_000;

/// One timer per physical HTTP attempt. Dropping it clears the timer and aborts the fetch; an
/// expired or aborted write is [`AuthError::Network`] (uncertain), never a definite refusal.
pub struct Deadline {
    controller: web_sys::AbortController,
    timer: i32,
    _callback: Closure<dyn FnMut()>,
}

impl Deadline {
    pub fn new() -> Option<Self> {
        Self::after(DEADLINE_MS)
    }

    /// A deadline of its own length, for a request that carries a file.
    pub fn after(milliseconds: i32) -> Option<Self> {
        let controller = web_sys::AbortController::new().ok()?;
        let abort = controller.clone();
        let callback = Closure::wrap(Box::new(move || abort.abort()) as Box<dyn FnMut()>);
        let timer = web_sys::window()?
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                callback.as_ref().unchecked_ref(),
                milliseconds,
            )
            .ok()?;
        Some(Self {
            controller,
            timer,
            _callback: callback,
        })
    }

    pub fn signal(&self) -> web_sys::AbortSignal {
        self.controller.signal()
    }
}

impl Drop for Deadline {
    fn drop(&mut self) {
        if let Some(window) = web_sys::window() {
            window.clear_timeout_with_handle(self.timer);
        }
        self.controller.abort();
    }
}

/// One same-origin, no-store auth request. The consumer selects and decodes the wire format.
pub async fn request<T>(
    method: &str,
    path: &str,
    accept: &str,
    body: Option<(&str, Vec<u8>)>,
    headers: &[(&str, &str)],
    read: impl AsyncFnOnce(Response) -> Result<T, AuthError>,
) -> Result<T, AuthError> {
    let unexpected = AuthError::Unexpected { status: 0 };
    if !path.starts_with(AUTH_PREFIX) {
        return Err(unexpected);
    }
    let deadline = Deadline::new().ok_or(AuthError::Network)?;
    let signal = deadline.signal();
    let builder = match method {
        "GET" => Request::get(path),
        "POST" => Request::post(path),
        "DELETE" => Request::delete(path),
        _ => return Err(unexpected),
    }
    .abort_signal(Some(&signal))
    .credentials(web_sys::RequestCredentials::SameOrigin)
    .cache(web_sys::RequestCache::NoStore)
    .header("accept", accept);
    let builder = headers.iter().fold(builder, |builder, (name, value)| {
        builder.header(name, value)
    });
    let request = match body {
        Some((content_type, bytes)) => builder
            .header("content-type", content_type)
            .body(js_sys::Uint8Array::from(bytes.as_slice())),
        None => builder.build(),
    }
    .map_err(|_| unexpected)?;
    let response = request.send().await.map_err(|_| AuthError::Network)?;
    read(response).await
}

/// Takes or discards the single-use `GET /api/v1/auth/session` preflight started in `<head>`
/// while WASM downloaded and hydrated. Returns `None` if no preflight exists or if it was
/// already consumed/cancelled (e.g. by a cross-tab `BroadcastChannel` signal).
fn call_preflight(consume: bool) -> Option<js_sys::Promise> {
    let window = web_sys::window()?;
    let key = JsValue::from_str("__vinkSessionPreflight");
    let func = js_sys::Reflect::get(&window, &key)
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    let value = func.call1(&window, &JsValue::from_bool(consume)).ok()?;
    if !consume {
        return None;
    }
    value.dyn_into::<js_sys::Promise>().ok()
}

/// Discards any unconsumed startup session preflight (e.g. on a cross-tab signal or refusal).
pub fn discard_preflight() {
    let _ = call_preflight(false);
}

/// Consumes the preflight response once. The consumer decodes the actual Content-Type.
pub async fn take_preflight() -> Option<Response> {
    let promise = call_preflight(true)?;
    let value = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
    value
        .dyn_into::<web_sys::Response>()
        .ok()
        .map(Response::from)
}

/// The session answer normally carries the consumer's projection (#492). Without it, the
/// projection is a second read and the cookie can change in between. Never combine a projection
/// of another principal with the first answer, and retry the read at most once.
pub async fn observe<P: Projection>(
    mut read_session: impl AsyncFnMut(bool) -> Result<SessionAnswer<P>, AuthError>,
    mut read_projection: impl AsyncFnMut() -> Result<P, AuthError>,
) -> Observation<P> {
    for attempt in 0..2 {
        let Ok(answer) = read_session(attempt == 0).await else {
            return Observation::Unavailable;
        };
        let id = match SessionRead::from_answer(answer) {
            SessionRead::Settled(observation) => return observation,
            SessionRead::ReadProjection(id) => id,
        };
        match read_projection().await {
            Ok(projection) if projection.principal_id() == id => {
                return Observation::Active(projection);
            }
            Ok(_) | Err(AuthError::Unauthenticated) => {}
            Err(_) => return Observation::Unavailable,
        }
    }
    Observation::Unavailable
}

/// The tab signal of one surface. Any message only means "re-read the session".
pub struct TabChannel {
    channel: web_sys::BroadcastChannel,
    _heard: Closure<dyn FnMut(web_sys::MessageEvent)>,
}

impl TabChannel {
    /// Opens the consumer's namespace. Only one channel object per document should exist:
    /// `BroadcastChannel` excludes the sending object, not the sending document.
    pub fn open(namespace: ChannelNamespace, mut heard: impl FnMut() + 'static) -> Option<Self> {
        let channel = web_sys::BroadcastChannel::new(namespace.as_str()).ok()?;
        let heard =
            Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_: web_sys::MessageEvent| {
                heard()
            });
        channel.set_onmessage(Some(heard.as_ref().unchecked_ref()));
        Some(Self {
            channel,
            _heard: heard,
        })
    }

    /// Tells the other tabs of this namespace that the session may have changed.
    pub fn announce(&self) {
        let _ = self.channel.post_message(&JsValue::from_str("changed"));
    }
}

impl Drop for TabChannel {
    fn drop(&mut self) {
        self.channel.set_onmessage(None);
        self.channel.close();
    }
}

/// The installed hook and the id of the guard that owns it.
type Feedback = Option<(u64, Box<dyn Fn()>)>;

thread_local! {
    static FEEDBACK: RefCell<Feedback> = const { RefCell::new(None) };
    static FEEDBACK_SERIAL: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Removes its hook on drop, unless a newer owner installed another one.
pub struct FeedbackGuard(u64);

impl Drop for FeedbackGuard {
    fn drop(&mut self) {
        FEEDBACK.with_borrow_mut(|slot| {
            if slot.as_ref().is_some_and(|(id, _)| *id == self.0) {
                slot.take();
            }
        });
    }
}

/// Installs the session owner's hook for business refusals that concern the session.
pub fn on_session_refusal(hook: impl Fn() + 'static) -> FeedbackGuard {
    let id = FEEDBACK_SERIAL.with(|serial| {
        serial.set(serial.get() + 1);
        serial.get()
    });
    FEEDBACK.with_borrow_mut(|slot| *slot = Some((id, Box::new(hook))));
    FeedbackGuard(id)
}

/// Called by a business request owner with a refusal's status and error code. Only an
/// authority refusal reaches the session owner; the business result stays the caller's.
pub fn report_refusal(status: u16, code: Option<&str>) {
    if refusal_needs_session_check(status, code) {
        FEEDBACK.with_borrow(|slot| {
            if let Some((_, hook)) = slot {
                hook();
            }
        });
    }
}
