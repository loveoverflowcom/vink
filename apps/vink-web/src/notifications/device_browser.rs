//! Browser bridge for the device switch (#940): web-sys only, no JS bridge.
//! Rust keeps session, scope and navigation; the Service Worker only shows and opens.
use js_sys::{ArrayBuffer, Promise, Reflect, Uint8Array};
use leptos::{prelude::*, task::spawn_local};
use prost::Message;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    PushEncryptionKeyName, PushSubscription, PushSubscriptionOptionsInit, RegistrationOptions,
    ServiceWorkerRegistration, ServiceWorkerUpdateViaCache,
};

use super::device::{
    Busy, Capability, Permission, Problem, SERVICE_WORKER_PATH, SERVICE_WORKER_SCOPE, Snapshot,
    Support,
};
use crate::account::Session;
use crate::contract::ApiError;
use crate::contract::proto::{common_pb, notifications_pb as pb};
use crate::contract::wire::MEDIA_TYPE_PROTOBUF;

const PUSH: &str = "/api/v1/me/notifications/push";
const VERSION: u32 = 1;
const READY_TIMEOUT_MS: i32 = 10_000;

#[derive(Clone, Copy)]
pub(super) struct Device {
    session: Session,
    snapshot: RwSignal<Snapshot>,
    busy: RwSignal<Option<Busy>>,
    problem: RwSignal<Option<Problem>>,
    /// Advances when the session scope changes. A task from an older scope settles nothing.
    epoch: StoredValue<u64>,
}

enum Failure {
    Network,
    Status(u16, String),
}

impl Device {
    pub(super) fn connect(
        session: Session,
        snapshot: RwSignal<Snapshot>,
        busy: RwSignal<Option<Busy>>,
        problem: RwSignal<Option<Problem>>,
    ) -> Self {
        let this = Self {
            session,
            snapshot,
            busy,
            problem,
            epoch: StoredValue::new(0),
        };
        let previous = StoredValue::new(None);
        Effect::new(move |_| {
            let key = session
                .profile_scope
                .get()
                .zip(session.notification_scope.get());
            if previous.get_value().as_ref() == Some(&key) {
                return;
            }
            previous.set_value(Some(key));
            this.epoch.update_value(|epoch| *epoch += 1);
            this.busy.set(None);
            this.problem.set(None);
            this.read();
        });
        // Returning from site settings does not remount the switch. Refresh only the
        // browser fact here, without a config request, prompt or opt-in.
        crate::read_events::observe(move || {
            if crate::read_events::visible()
                && this.busy.get_untracked().is_none()
                && support() == Support::Available
            {
                let current = permission();
                if current != this.snapshot.get_untracked().permission {
                    this.snapshot.update(|s| s.permission = current);
                    this.problem.set(None);
                }
            }
        });
        this
    }

    pub(super) fn recheck(self) {
        if self.busy.get_untracked().is_none() {
            self.read();
        }
    }

    fn begin(self, busy: Busy) -> Option<(u64, String)> {
        if self.busy.get_untracked().is_some() {
            return None;
        }
        let scope = self.session.notification_scope.get_untracked()?;
        self.busy.set(Some(busy));
        self.problem.set(None);
        Some((self.epoch.get_value(), scope))
    }

    fn settle(self, epoch: u64, mut next: Snapshot, problem: Option<Problem>) {
        if self.epoch.try_get_value() != Some(epoch) {
            return;
        }
        // A settings change may have arrived while the read or command was busy.
        if support() == Support::Available {
            next.permission = permission();
        }
        self.snapshot.set(next);
        self.problem.set(problem);
        self.busy.set(None);
    }

    fn problem_for(self, failure: Failure) -> Problem {
        match failure {
            Failure::Network => Problem::Network,
            Failure::Status(status, code) => {
                let problem = Problem::from_response(status, &code);
                if problem == Problem::Session {
                    super::browser::fence_session(self.session, &ApiError::Unauthenticated);
                }
                problem
            }
        }
    }

    /// Reads the browser subscription, and the binding only when a subscription exists:
    /// a device that never opted in sends no request before the member asks.
    fn read(self) {
        let support = support();
        let base = Snapshot {
            support,
            ..Snapshot::default()
        };
        if support != Support::Available {
            self.snapshot.set(base);
            return;
        }
        let base = Snapshot {
            permission: permission(),
            ..base
        };
        let Some((epoch, scope)) = self.begin(Busy::Reading) else {
            self.snapshot.set(base);
            return;
        };
        spawn_local(async move {
            let mut next = base;
            let mut problem = None;
            if let Some(registration) = registration().await {
                next.subscribed = subscription(&registration).await.is_some();
            }
            if next.subscribed {
                match config(&scope).await {
                    Ok(config) => {
                        next.capability = capability(&config);
                        next.binding_active = active(config.binding.as_ref());
                    }
                    Err(failure) => problem = Some(self.problem_for(failure)),
                }
            }
            self.settle(epoch, next, problem);
        });
    }

    pub(super) fn enable(self) {
        if !window().navigator().on_line() {
            self.problem.set(Some(Problem::Offline));
            return;
        }
        let start = self.snapshot.get_untracked();
        let Some((epoch, scope)) = self.begin(Busy::Enabling) else {
            return;
        };
        // Ask before any await so the prompt keeps the click's user activation (WebKit
        // requires it). Granted or denied permission prompts nothing.
        let prompt = (support() == Support::Available && permission() == Permission::Default)
            .then(|| web_sys::Notification::request_permission().ok())
            .flatten();
        spawn_local(async move {
            let (next, problem) = self.enabling(start, scope, prompt).await;
            self.settle(epoch, next, problem);
        });
    }

    async fn enabling(
        self,
        mut next: Snapshot,
        scope: String,
        prompt: Option<Promise>,
    ) -> (Snapshot, Option<Problem>) {
        if let Some(prompt) = prompt {
            let _ = JsFuture::from(prompt).await;
        }
        next.permission = permission();
        match next.permission {
            Permission::Denied => return (next, None),
            Permission::Default => return (next, Some(Problem::Dismissed)),
            Permission::Granted => (),
        }
        let config = match config(&scope).await {
            Ok(config) => config,
            Err(failure) => return (next, Some(self.problem_for(failure))),
        };
        next.capability = capability(&config);
        next.binding_active = active(config.binding.as_ref());
        // The Gateway names the worker; only the one fixed Product registration is accepted.
        let (Some(key), Some(installation)) = (&config.vapid_key, &config.installation_scope)
        else {
            next.capability = Capability::Unavailable;
            return (next, None);
        };
        if next.capability != Capability::Available
            || config.service_worker_path != SERVICE_WORKER_PATH
            || config.service_worker_scope != SERVICE_WORKER_SCOPE
        {
            next.capability = Capability::Unavailable;
            return (next, None);
        }
        let Some(registration) = register().await else {
            return (next, Some(Problem::Subscribe));
        };
        let existing = subscription(&registration).await;
        if next.binding_active
            && existing
                .as_ref()
                .is_some_and(|existing| key_matches(existing, &key.public_key))
        {
            next.subscribed = true;
            return (next, None);
        }
        // A subscription from another owner, key or revoked grant is never reused.
        if let Some(existing) = existing {
            unsubscribe(&existing).await;
        }
        next.subscribed = false;
        let Some(subscription) = subscribe(&registration, &key.public_key).await else {
            return (next, Some(Problem::Subscribe));
        };
        let Some(wire) = wire_subscription(&subscription, &key.version) else {
            unsubscribe(&subscription).await;
            return (next, Some(Problem::Subscribe));
        };
        let Some(command_key) = super::browser::command_key() else {
            unsubscribe(&subscription).await;
            return (next, Some(Problem::Subscribe));
        };
        let generation = config
            .binding
            .as_ref()
            .filter(|binding| active(Some(binding)))
            .map(|binding| binding.generation.clone());
        let command = pb::WebPushCommand {
            contract_version: VERSION,
            command_key,
            installation_scope: installation.clone(),
            expected_binding_generation: generation.clone(),
        };
        let send = || {
            let (method, path, body) = match &generation {
                // An active binding without this device's subscription rotates it.
                Some(_) => (
                    "PUT",
                    "update",
                    pb::WebPushUpdateRequest {
                        command: Some(command.clone()),
                        subscription: Some(wire.clone()),
                    }
                    .encode_to_vec(),
                ),
                None => (
                    "POST",
                    "register",
                    pb::WebPushRegisterRequest {
                        command: Some(command.clone()),
                        subscription: Some(wire.clone()),
                    }
                    .encode_to_vec(),
                ),
            };
            call::<pb::WebPushBinding>(method, path, &scope, body)
        };
        // One exact retry under the same command key: the Gateway returns its receipt.
        let mut result = send().await;
        if matches!(result, Err(Failure::Network)) && window().navigator().on_line() {
            result = send().await;
        }
        match result {
            Ok(binding) if active(Some(&binding)) => {
                next.binding_active = true;
                next.subscribed = true;
                (next, None)
            }
            Ok(_) => {
                unsubscribe(&subscription).await;
                (next, Some(Problem::Rejected))
            }
            Err(failure) => {
                unsubscribe(&subscription).await;
                (next, Some(self.problem_for(failure)))
            }
        }
    }

    pub(super) fn disable(self) {
        if !window().navigator().on_line() {
            self.problem.set(Some(Problem::Offline));
            return;
        }
        let start = self.snapshot.get_untracked();
        let Some((epoch, scope)) = self.begin(Busy::Disabling) else {
            return;
        };
        spawn_local(async move {
            let (next, problem) = self.disabling(start, scope).await;
            self.settle(epoch, next, problem);
        });
    }

    async fn disabling(self, mut next: Snapshot, scope: String) -> (Snapshot, Option<Problem>) {
        let config = match config(&scope).await {
            Ok(config) => config,
            Err(failure) => return (next, Some(self.problem_for(failure))),
        };
        next.capability = capability(&config);
        let local = match registration().await {
            Some(registration) => subscription(&registration).await,
            None => None,
        };
        if let Some(binding) = config.binding.as_ref().filter(|b| active(Some(b))) {
            let Some(installation) = config.installation_scope.clone() else {
                return (next, Some(Problem::Unavailable));
            };
            let Some(command_key) = super::browser::command_key() else {
                return (next, Some(Problem::Rejected));
            };
            let body = pb::WebPushRevokeRequest {
                command: Some(pb::WebPushCommand {
                    contract_version: VERSION,
                    command_key,
                    installation_scope: installation,
                    expected_binding_generation: Some(binding.generation.clone()),
                }),
            }
            .encode_to_vec();
            let mut result =
                call::<pb::WebPushBinding>("POST", "revoke", &scope, body.clone()).await;
            if matches!(result, Err(Failure::Network)) && window().navigator().on_line() {
                result = call::<pb::WebPushBinding>("POST", "revoke", &scope, body).await;
            }
            match result {
                Ok(binding) if active(Some(&binding)) => {
                    return (next, Some(Problem::Rejected));
                }
                // Not found is the same answer as an already revoked or foreign binding.
                Ok(_) | Err(Failure::Status(404, _)) => (),
                Err(failure) => return (next, Some(self.problem_for(failure))),
            }
        }
        if let Some(local) = local {
            unsubscribe(&local).await;
        }
        next.binding_active = false;
        next.subscribed = false;
        (next, None)
    }
}

fn has(target: &JsValue, key: &str) -> bool {
    Reflect::has(target, &JsValue::from_str(key)).unwrap_or(false)
}

fn support() -> Support {
    let window = window();
    let navigator = window.navigator();
    if window.is_secure_context()
        && has(&window, "PushManager")
        && has(&window, "Notification")
        && has(&navigator, "serviceWorker")
    {
        return Support::Available;
    }
    let agent = navigator.user_agent().unwrap_or_default();
    let ios = ["iPhone", "iPad", "iPod"]
        .iter()
        .any(|device| agent.contains(device))
        || (agent.contains("Macintosh") && navigator.max_touch_points() > 1);
    let home_screen = window
        .match_media("(display-mode: standalone)")
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
        || Reflect::get(&navigator, &JsValue::from_str("standalone"))
            .ok()
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
    if ios && !home_screen {
        Support::NeedsHomeScreen
    } else {
        Support::Unsupported
    }
}

fn permission() -> Permission {
    match web_sys::Notification::permission() {
        web_sys::NotificationPermission::Granted => Permission::Granted,
        web_sys::NotificationPermission::Denied => Permission::Denied,
        _ => Permission::Default,
    }
}

async fn resolve(promise: Result<Promise, JsValue>) -> Option<JsValue> {
    JsFuture::from(promise.ok()?).await.ok()
}

async fn registration() -> Option<ServiceWorkerRegistration> {
    let container = window().navigator().service_worker();
    resolve(Ok(
        container.get_registration_with_document_url(SERVICE_WORKER_SCOPE)
    ))
    .await?
    .dyn_into()
    .ok()
}

async fn register() -> Option<ServiceWorkerRegistration> {
    let container = window().navigator().service_worker();
    let options = RegistrationOptions::new();
    options.set_scope(SERVICE_WORKER_SCOPE);
    // Fetch the worker script past the HTTP cache so a rollback reaches devices.
    options.set_update_via_cache(ServiceWorkerUpdateViaCache::None);
    resolve(Ok(
        container.register_with_options(SERVICE_WORKER_PATH, &options)
    ))
    .await?;
    // `ready` waits for an active worker. It never settles if activation fails.
    let timeout = Promise::new(&mut |done, _| {
        let _ =
            window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, READY_TIMEOUT_MS);
    });
    let ready = container.ready().ok()?;
    resolve(Ok(Promise::race(&js_sys::Array::of2(&ready, &timeout))))
        .await?
        .dyn_into()
        .ok()
}

async fn subscription(registration: &ServiceWorkerRegistration) -> Option<PushSubscription> {
    let manager = registration.push_manager().ok()?;
    resolve(manager.get_subscription()).await?.dyn_into().ok()
}

async fn subscribe(
    registration: &ServiceWorkerRegistration,
    key: &[u8],
) -> Option<PushSubscription> {
    let manager = registration.push_manager().ok()?;
    let options = PushSubscriptionOptionsInit::new();
    options.set_user_visible_only(true);
    options.set_application_server_key(&Uint8Array::from(key).into());
    resolve(manager.subscribe_with_options(&options))
        .await?
        .dyn_into()
        .ok()
}

async fn unsubscribe(subscription: &PushSubscription) {
    let _ = resolve(subscription.unsubscribe()).await;
}

fn bytes(buffer: Option<ArrayBuffer>) -> Option<Vec<u8>> {
    let buffer: JsValue = buffer?.into();
    Some(Uint8Array::new(&buffer).to_vec())
}

fn key_matches(subscription: &PushSubscription, key: &[u8]) -> bool {
    bytes(
        subscription
            .options()
            .application_server_key()
            .ok()
            .flatten(),
    )
    .is_some_and(|current| current == key)
}

fn wire_subscription(
    subscription: &PushSubscription,
    version: &str,
) -> Option<pb::WebPushSubscription> {
    let endpoint = subscription.endpoint();
    let p256dh = bytes(subscription.get_key(PushEncryptionKeyName::P256dh).ok()?)?;
    let auth = bytes(subscription.get_key(PushEncryptionKeyName::Auth).ok()?)?;
    let expires_at_rfc3339 = Reflect::get(subscription, &JsValue::from_str("expirationTime"))
        .ok()
        .and_then(|value| value.as_f64())
        .map(|ms| String::from(js_sys::Date::new(&JsValue::from_f64(ms)).to_iso_string()));
    (!endpoint.is_empty()).then(|| pb::WebPushSubscription {
        endpoint,
        p256dh,
        auth,
        expires_at_rfc3339,
        vapid_key_version: version.to_owned(),
        service_worker_scope: SERVICE_WORKER_SCOPE.to_owned(),
    })
}

fn capability(config: &pb::WebPushConfig) -> Capability {
    match pb::WebPushCapability::try_from(config.capability) {
        Ok(pb::WebPushCapability::Available) if config.contract_version == VERSION => {
            Capability::Available
        }
        _ => Capability::Unavailable,
    }
}

fn active(binding: Option<&pb::WebPushBinding>) -> bool {
    binding.is_some_and(|binding| binding.state == pb::WebPushBindingState::Active as i32)
}

async fn config(scope: &str) -> Result<pb::WebPushConfig, Failure> {
    let body = pb::WebPushConfigRequest {
        contract_version: VERSION,
    }
    .encode_to_vec();
    call("POST", "config", scope, body).await
}

/// Protobuf-only Product call. Error bodies are read for their fixed code, never shown.
async fn call<T: Message + Default>(
    method: &str,
    suffix: &str,
    scope: &str,
    body: Vec<u8>,
) -> Result<T, Failure> {
    use gloo_net::http::Request;
    let deadline = vink_web_auth::browser::Deadline::new().ok_or(Failure::Network)?;
    let path = format!("{PUSH}/{suffix}");
    let builder = if method == "PUT" {
        Request::put(&path)
    } else {
        Request::post(&path)
    };
    let response = builder
        .abort_signal(Some(&deadline.signal()))
        .cache(web_sys::RequestCache::NoStore)
        .header("accept", MEDIA_TYPE_PROTOBUF)
        .header("content-type", MEDIA_TYPE_PROTOBUF)
        .header("x-vink-notification-scope", scope)
        .body(Uint8Array::from(body.as_slice()))
        .map_err(|_| Failure::Network)?
        .send()
        .await
        .map_err(|_| Failure::Network)?;
    let status = response.status();
    let bytes = response.binary().await.map_err(|_| Failure::Network)?;
    if status == 200 {
        return T::decode(bytes.as_slice()).map_err(|_| Failure::Status(502, String::new()));
    }
    let code = common_pb::ErrorEnvelope::decode(bytes.as_slice())
        .ok()
        .and_then(|envelope| envelope.error)
        .map(|error| error.code)
        .unwrap_or_default();
    Err(Failure::Status(status, code))
}
