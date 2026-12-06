//! Browser I/O of the auth mechanics: the App auth client, the bounded session read, the tab
//! signal and the auth feedback hook. Reactivity and copy stay with the consumer.
//!
//! - Every auth request is same-origin, `no-store`, bounded by a deadline and limited to
//!   `/api/v1/auth/`; secrets live only in the request body that consumes them.
//! - The tab signal only says "re-read the session"; it carries no credential or identity.
//! - Each resource has an owner: dropping [`TabChannel`] closes the channel, dropping
//!   [`FeedbackGuard`] removes the hook, dropping [`Deadline`] clears its timer and aborts.

use std::cell::RefCell;

use gloo_net::http::Request;
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

use crate::{
    AuthError, ChannelNamespace, Observation, PasswordCredentials, Projection, SessionAnswer,
    SessionRead, refusal_needs_session_check,
};

const AUTH_PREFIX: &str = "/api/v1/auth/";
const SESSION: &str = "/api/v1/auth/session";
/// Fallback when an active answer carries no projection; accepted only for the same principal.
const SESSION_PROJECTION: &str = "/api/v1/auth/session/account";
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
        let controller = web_sys::AbortController::new().ok()?;
        let abort = controller.clone();
        let callback = Closure::wrap(Box::new(move || abort.abort()) as Box<dyn FnMut()>);
        let timer = web_sys::window()?
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                callback.as_ref().unchecked_ref(),
                DEADLINE_MS,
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

/// An empty success body (`204`) decodes as JSON `null`, so `()` is a lawful answer.
fn decode_success<T: DeserializeOwned>(text: &str) -> Option<T> {
    if text.trim().is_empty() {
        serde_json::from_value(serde_json::Value::Null).ok()
    } else {
        serde_json::from_str(text).ok()
    }
}

/// One `/auth` request. Errors keep their kind and the server's `Retry-After`.
pub async fn request<B: Serialize, T: DeserializeOwned>(
    method: &str,
    path: &str,
    expected: &[u16],
    body: Option<&B>,
    headers: &[(&str, &str)],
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
    .header("accept", "application/json");
    let builder = headers.iter().fold(builder, |builder, (name, value)| {
        builder.header(name, value)
    });
    let request = match body {
        Some(body) => builder.json(body),
        None => builder.build(),
    }
    .map_err(|_| unexpected)?;
    let response = request.send().await.map_err(|_| AuthError::Network)?;
    let status = response.status();
    if (200..300).contains(&status) {
        if !expected.contains(&status) {
            return Err(AuthError::Unexpected { status });
        }
        let text = response.text().await.map_err(|_| AuthError::Network)?;
        return decode_success(&text).ok_or(AuthError::Unexpected { status });
    }
    let retry_after = response.headers().get("retry-after");
    let envelope = response.json::<serde_json::Value>().await.ok();
    let error = envelope.as_ref().map(|value| &value["error"]);
    Err(AuthError::from_response(
        status,
        error.and_then(|e| e["code"].as_str()),
        error.and_then(|e| e["field"].as_str()),
        retry_after.as_deref(),
    ))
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

async fn consume_preflight<P: DeserializeOwned>() -> Option<Result<SessionAnswer<P>, AuthError>> {
    let promise = call_preflight(true)?;
    let value = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
    let response = value.dyn_into::<web_sys::Response>().ok()?;
    let status = response.status();
    if status == 200 {
        let text_promise = response.text().ok()?;
        let text = wasm_bindgen_futures::JsFuture::from(text_promise)
            .await
            .ok()?
            .as_string()?;
        return Some(decode_success(&text).ok_or(AuthError::Unexpected { status }));
    }
    Some(Err(AuthError::from_response(status, None, None, None)))
}

/// Reads the presented session. One `GET /auth/session` normally settles it, because the
/// answer carries the consumer's projection (#492). Without it, the projection is a second
/// read and the cookie can change in between: a projection of another principal is never
/// combined with the first answer, and the read is retried at most once.
pub async fn observe<P: Projection + DeserializeOwned>() -> Observation<P> {
    for attempt in 0..2 {
        let answer = if attempt == 0 {
            if let Some(preflight) = consume_preflight::<P>().await {
                preflight
            } else {
                request::<(), SessionAnswer<P>>("GET", SESSION, &[200], None, &[]).await
            }
        } else {
            request::<(), SessionAnswer<P>>("GET", SESSION, &[200], None, &[]).await
        };
        let Ok(answer) = answer else {
            return Observation::Unavailable;
        };
        let id = match SessionRead::from_answer(answer) {
            SessionRead::Settled(observation) => return observation,
            SessionRead::ReadProjection(id) => id,
        };
        match request::<(), P>("GET", SESSION_PROJECTION, &[200], None, &[]).await {
            Ok(projection) if projection.principal_id() == id => {
                return Observation::Active(projection);
            }
            Ok(_) | Err(AuthError::Unauthenticated) => {}
            Err(_) => return Observation::Unavailable,
        }
    }
    Observation::Unavailable
}

/// `POST /auth/login`. The answer is the new session decision, never a credential.
pub async fn login_password<P: DeserializeOwned>(
    credentials: &PasswordCredentials,
) -> Result<SessionAnswer<P>, AuthError> {
    request("POST", "/api/v1/auth/login", &[200], Some(credentials), &[]).await
}

/// `DELETE /auth/session` answers `204` only when the session is revoked (or there was none).
/// Anything else, including no answer, is not a confirmed sign-out.
pub async fn sign_out() -> Result<(), AuthError> {
    request::<(), ()>("DELETE", SESSION, &[204], None, &[]).await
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
