//! Two-factor sign-in (#747 Q14): the password, then the code Identity mails to the account's
//! verified address. The same form signs in and re-authenticates; either way the App issues a
//! new Staff session and the old one is revoked. Secrets live only in the field until the
//! request that consumes them; the password is cleared once the code step starts.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use vink_ui::{
    ActionState, Button, ButtonKind, ButtonVariant, CompactStepper, FieldMode, FieldVariant,
    Heading, HeadingLevel, IconName, InlineNotice, OtpField, Space, Stack, TextField, TextInput,
    TextKind, Tone,
};

use crate::api::proto::{self, auth, operations};
use crate::api::{self, Failure};
use crate::identity::{OwnIdentity, PasswordHint};
use crate::session::{AdminSession, Answer};
use prost::Message;

#[derive(Serialize)]
struct Password<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<&'a str>,
    password: &'a str,
}

impl<'a> Password<'a> {
    fn login(name: &'a str, password: &'a str) -> Self {
        let email = name.contains('@');
        Self {
            email: email.then_some(name),
            username: (!email).then_some(name),
            password,
        }
    }
}

#[derive(Serialize)]
struct Reauthentication<'a> {
    password: &'a str,
}

impl proto::Encode for Reauthentication<'_> {
    fn encode(&self) -> Vec<u8> {
        auth::ReauthenticationRequest {
            password: Some(self.password.into()),
        }
        .encode_to_vec()
    }
}

#[derive(Serialize)]
struct SecondFactor<'a> {
    code: &'a str,
}

/// `202` answer of the password step: only the code's expiry (the handle is an HttpOnly cookie).
#[derive(Deserialize)]
struct CodeSent {
    expires_at: String,
}

impl proto::Encode for Password<'_> {
    fn encode(&self) -> Vec<u8> {
        auth::LoginRequest {
            email: self.email.map(str::to_owned),
            username: self.username.map(str::to_owned),
            password: Some(self.password.into()),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for SecondFactor<'_> {
    fn encode(&self) -> Vec<u8> {
        auth::CompleteSignInRequest {
            code: Some(self.code.into()),
        }
        .encode_to_vec()
    }
}

impl proto::Decode for CodeSent {
    fn decode(status: u16, bytes: &[u8]) -> Option<Self> {
        if status != 202 {
            return None;
        }
        let auth::ChallengeSent { expires_at } = auth::ChallengeSent::decode(bytes).ok()?;
        Some(Self { expires_at })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Password,
    Code,
    /// The code can no longer be used. Only the dialog stops here; the page asks for the password
    /// again at once.
    Expired,
}

/// The re-authentication dialog around the form: it names the step and the waiting operation.
#[derive(Clone, Copy)]
pub struct InDialog {
    pub on_cancel: Callback<()>,
    pub act: RwSignal<&'static str>,
    pub step: RwSignal<Step>,
}

fn compact_code(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Six digits, spaces removed, as the App expects.
fn code_digits(raw: &str) -> Option<String> {
    let digits = compact_code(raw);
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

#[derive(Clone, Copy)]
struct NativeField {
    node: NodeRef<leptos::html::Input>,
    composing: StoredValue<bool>,
    blocked: RwSignal<bool>,
}

impl NativeField {
    fn new() -> Self {
        let field = Self {
            node: NodeRef::new(),
            composing: StoredValue::new(false),
            blocked: RwSignal::new(false),
        };
        on_cleanup(move || field.clear());
        field
    }

    fn record_edit(self, composing: bool) {
        self.composing.set_value(composing);
        if !composing {
            self.blocked.set(false);
        }
    }

    fn ready(self) -> bool {
        if self.composing.get_value() {
            self.blocked.set(true);
            self.focus();
            return false;
        }
        true
    }

    fn ime_error(self) -> Option<&'static str> {
        self.blocked
            .get()
            .then_some("Bộ gõ chưa xác nhận nội dung. Hãy gõ lại ký tự cuối rồi gửi lại.")
    }

    fn value(self) -> Option<String> {
        self.node.get_untracked().map(|node| node.value())
    }

    fn focus(self) {
        #[cfg(target_arch = "wasm32")]
        request_animation_frame(move || {
            if let Some(Some(node)) = self.node.try_get_untracked()
                && node.is_connected()
            {
                let _ = node.focus();
            }
        });
    }

    fn clear(self) {
        let _ = self.composing.try_set_value(false);
        let _ = self.blocked.try_set(false);
        if let Some(Some(node)) = self.node.try_get_untracked() {
            node.set_value("");
        }
    }
}

/// How long the page's outgoing step fades before the next one takes its place. The matching
/// animations live in `admin.css`.
#[cfg(target_arch = "wasm32")]
const STEP_LEAVE: std::time::Duration = std::time::Duration::from_millis(90);

/// Page and dialog share the same workflow. Secrets stay in the native inputs until submit.
#[component]
pub fn TwoStepSignIn(
    id: &'static str,
    #[prop(into)] on_signed_in: Callback<()>,
    #[prop(optional)] in_flight: Option<RwSignal<bool>>,
    #[prop(optional)] dialog: Option<InDialog>,
) -> impl IntoView {
    let session = AdminSession::get();
    let step = RwSignal::new(Step::Password);
    let username = NativeField::new();
    let password = NativeField::new();
    let code = NativeField::new();
    let last_name = RwSignal::new(String::new());
    let expires = RwSignal::new(None::<String>);
    let error = RwSignal::new(None::<String>);
    let code_error = RwSignal::new(None::<String>);
    let missing_name = RwSignal::new(false);
    let missing_password = RwSignal::new(false);
    let pending = in_flight.unwrap_or_else(|| RwSignal::new(false));
    let retry_wait = RwSignal::new(false);
    #[cfg(target_arch = "wasm32")]
    let retry_timeout = StoredValue::new_local(None::<TimeoutHandle>);
    #[cfg(target_arch = "wasm32")]
    on_cleanup(move || {
        if let Some(handle) = retry_timeout.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    });
    let shell = dialog;
    let dialog = shell.is_some();
    // The page slides between its two steps; the dialog swaps them in place. `None` until the
    // first change, so opening the page is still.
    let motion = RwSignal::new(None::<&'static str>);
    let leaving = move || motion.get_untracked() == Some("leave");
    #[cfg(target_arch = "wasm32")]
    let leave_timeout = StoredValue::new_local(None::<TimeoutHandle>);
    #[cfg(target_arch = "wasm32")]
    on_cleanup(move || {
        if let Some(handle) = leave_timeout.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    });
    let show_step = move |next: Step, message: Option<String>| {
        let show = move |message: Option<String>| {
            if next != Step::Code {
                expires.set(None);
            }
            step.set(next);
            // A closed challenge belongs to the new step. The outgoing form is inert.
            if message.is_some() {
                error.set(message);
            }
        };
        #[cfg(target_arch = "wasm32")]
        if !dialog {
            let delayed_message = message.clone();
            if let Ok(handle) = set_timeout_with_handle(
                move || {
                    motion.set(Some("enter"));
                    show(delayed_message);
                },
                STEP_LEAVE,
            ) {
                motion.set(Some("leave"));
                leave_timeout.set_value(Some(handle));
                return;
            }
        }
        show(message);
    };
    let wrong_password = RwSignal::new(false);
    let report_failure = move |failure: Failure| {
        if dialog && failure.ends_session() {
            session.refused(&failure);
            return;
        }
        if failure == Failure::InvalidCredentials {
            password.clear();
            password.focus();
            if dialog {
                wrong_password.set(true);
                return;
            }
        }
        error.set(Some(failure.sign_in_message()));
        #[cfg(target_arch = "wasm32")]
        if let Failure::RateLimited {
            retry_after_seconds: Some(seconds),
        } = failure
            && seconds > 0
            && let Ok(handle) = set_timeout_with_handle(
                move || {
                    retry_wait.set(false);
                    error.set(None);
                },
                std::time::Duration::from_secs(u64::from(seconds)),
            )
        {
            retry_wait.set(true);
            retry_timeout.set_value(Some(handle));
        }
    };
    // The dialog uses filled controls. The sign-in page keeps the Auth underline.
    let field_variant = if dialog {
        FieldVariant::ExternalLabel
    } else {
        FieldVariant::Underline
    };
    let on_second = Signal::derive(move || step.get() == Step::Code);

    Effect::new(move |previous: Option<Step>| {
        let current = step.get();
        // Page entry is passive. The dialog and explicit step transitions own focus.
        if dialog || previous.is_some() {
            match current {
                Step::Password if dialog => password.focus(),
                Step::Password => username.focus(),
                Step::Code => code.focus(),
                Step::Expired => crate::focus_target("reauth-new-code"),
            }
        }
        if let Some(shell) = shell {
            shell.step.set(current);
        }
        current
    });

    let can_submit = move || !pending.get_untracked() && !retry_wait.get_untracked() && !leaving();
    let send_password = move || {
        if !can_submit() || (!dialog && !username.ready()) || !password.ready() {
            return;
        }
        let Some(secret) = password.value() else {
            return;
        };
        let name = username.value().unwrap_or_default().trim().to_owned();
        let needs_name = !dialog && name.is_empty();
        missing_name.set(needs_name);
        missing_password.set(secret.is_empty());
        wrong_password.set(false);
        error.set(None);
        if needs_name || secret.is_empty() {
            if needs_name {
                username.focus()
            } else {
                password.focus()
            }
            return;
        }
        pending.set(true);
        last_name.set(name.clone());
        let generation = session.generation();
        leptos::task::spawn_local(async move {
            let reply = if dialog {
                api::request_typed::<_, CodeSent>(
                    &operations::STAFF_AUTH_REAUTHENTICATION,
                    Some(&Reauthentication { password: &secret }),
                )
                .await
            } else {
                api::request_typed::<_, CodeSent>(
                    &operations::STAFF_AUTH_LOGIN,
                    Some(&Password::login(&name, &secret)),
                )
                .await
            };
            if step.is_disposed() {
                return;
            }
            pending.set(false);
            if session.generation() != generation {
                return;
            }
            match reply {
                Ok(sent) => {
                    password.clear();
                    expires.set(Some(sent.expires_at));
                    show_step(Step::Code, None);
                }
                Err(failure) => report_failure(failure),
            }
        });
    };

    let reset_step = move |message| {
        code.clear();
        code_error.set(None);
        show_step(Step::Password, message);
    };
    let send_code = move || {
        if !can_submit() || !code.ready() {
            return;
        }
        let Some(digits) = code.value().and_then(|raw| code_digits(&raw)) else {
            code_error.set(Some("Nhập đủ 6 chữ số trong email.".into()));
            code.focus();
            return;
        };
        pending.set(true);
        error.set(None);
        code_error.set(None);
        let generation = session.generation();
        leptos::task::spawn_local(async move {
            let reply = api::request_typed::<_, Answer>(
                &operations::STAFF_AUTH_COMPLETE,
                Some(&SecondFactor { code: &digits }),
            )
            .await;
            if !step.is_disposed() {
                pending.set(false);
            }
            if step.is_disposed() || session.generation() != generation {
                // A response can set a cookie after the originating form has gone away.
                session.refresh();
                return;
            }
            match reply {
                Ok(answer @ Answer::Active { .. }) => {
                    code.clear();
                    session.signed_in(answer);
                    on_signed_in.run(());
                }
                Ok(_) => {
                    reset_step(Some(Failure::Ineligible.message()));
                }
                Err(Failure::Ineligible) if dialog => session.refused(&Failure::Ineligible),
                Err(Failure::ChallengeClosed) if dialog => {
                    reset_step(None);
                    step.set(Step::Expired);
                    session.refresh();
                }
                Err(failure @ (Failure::ChallengeClosed | Failure::Ineligible)) => {
                    reset_step(Some(failure.sign_in_message()));
                }
                Err(Failure::CodeRejected) => {
                    code_error.set(Some(Failure::CodeRejected.sign_in_message()));
                    code.focus();
                }
                Err(failure) => report_failure(failure),
            }
        });
    };

    let state = Signal::derive(move || {
        if pending.get() {
            ActionState::Pending {
                status: "Đang gửi…".into(),
            }
        } else if retry_wait.get() {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    });
    let secondary = Signal::derive(move || {
        if pending.get() {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    });
    let mode = Signal::derive(move || {
        if pending.get() {
            FieldMode::ReadOnly
        } else {
            FieldMode::Editable
        }
    });
    let cancel = move || {
        shell.map(|shell| {
            view! {
                <Button id="reauth-cancel" variant=ButtonVariant::Text state=secondary
                    on_press=move |_| shell.on_cancel.run(())>"Hủy"</Button>
            }
        })
    };
    let title = move || {
        if on_second.get() {
            "Nhập mã email"
        } else {
            "Đăng nhập quản trị"
        }
    };
    let expires_id = StoredValue::new(format!("{id}-expires"));
    let expiry = Memo::new(move |_| {
        let instant = expires.get()?;
        let clock = vink_patterns::viewer_clock_time(&instant)?;
        Some((instant, clock))
    });
    let expires_label = move || {
        let (instant, clock) = expiry.get()?;
        Some(view! {
            <p class="vk-admin-auth-expiry" id=expires_id.get_value()>
                {if dialog { "Mã hết hạn lúc " } else { "Hết hạn lúc " }}
                <time datetime=instant>{clock}</time>{dialog.then_some(".")}
            </p>
        })
    };

    view! {
        <div class="vk-admin-sign-in" data-dialog=dialog.then_some("true")
            data-motion=move || motion.get() inert=move || motion.get() == Some("leave")
            data-step=move || match step.get() {
                Step::Password => "password",
                Step::Code => "code",
                Step::Expired => "expired",
            }>
            {dialog.then(|| view! {
                <CompactStepper label="Tiến trình xác thực" first="Mật khẩu"
                    second="Mã email" on_second />
            })}
            {(!dialog).then(|| view! {
                <div class="vk-admin-auth-heading">
                    <Heading level=HeadingLevel::H1>{title}</Heading>
                </div>
            })}
            {move || error.get().map(|message| view! { <InlineNotice tone=Tone::Error message /> })}
            {move || (step.get() == Step::Expired).then(|| view! {
                <div class="vk-admin-auth-actions">
                    {cancel()}
                    <Button id="reauth-new-code" variant=ButtonVariant::Filled
                        on_press=move |_| step.set(Step::Password)>"Lấy mã mới"</Button>
                </div>
            })}
            <Show when=move || on_second.get() fallback=move || {
                (step.get() == Step::Password).then(|| view! {
                    {dialog.then(|| view! { <OwnIdentity name_id="reauth-admin-name" /> })}
                    <form id=format!("{id}-form") novalidate on:submit=move |ev| {
                        ev.prevent_default();
                        send_password();
                    }>
                        <Stack gap=Space::S4>
                            {dialog.then(|| view! { <PasswordHint /> })}
                            {(!dialog).then(|| view! {
                                <TextField id=format!("{id}-email") label="Email" inputmode="email"
                                    variant=field_variant input_ref=username.node value=last_name
                                    name="email" autocomplete="username" required=true mode leading=IconName::Mail
                                    error=Signal::derive(move || username.ime_error().or_else(|| missing_name.get().then_some("Nhập email.")))
                                    on_input=move |input: TextInput| {
                                        username.record_edit(input.composing);
                                        if !input.composing {
                                            missing_name.set(false);
                                            if !retry_wait.get_untracked() { error.set(None); }
                                        }
                                    } />
                            })}
                            <TextField id=format!("{id}-password") label="Mật khẩu"
                                variant=field_variant input_ref=password.node
                                kind=TextKind::Password reveal_password=true value=Signal::stored(String::new())
                                name="password" autocomplete="current-password" required=true mode leading=IconName::LockOutline
                                error=Signal::derive(move || password.ime_error().or_else(|| missing_password.get().then_some("Nhập mật khẩu.")).map(String::from).or_else(|| wrong_password.get().then(|| Failure::InvalidCredentials.message())))
                                on_input=move |input: TextInput| {
                                    password.record_edit(input.composing);
                                    if !input.composing {
                                        missing_password.set(false);
                                        wrong_password.set(false);
                                        if !retry_wait.get_untracked() { error.set(None); }
                                    }
                                } />
                            <div class="vk-admin-auth-actions">
                                {cancel()}
                                <Button id=format!("{id}-submit") kind=ButtonKind::Submit state=state
                                    variant=ButtonVariant::Filled>
                                    {move || match (pending.get(), dialog) {
                                        (true, _) => "Đang gửi…",
                                        (false, true) => "Gửi mã email",
                                        (false, false) => "Tiếp tục",
                                    }}
                                </Button>
                            </div>
                        </Stack>
                    </form>
                })
            }>
                <form id=format!("{id}-code-form") novalidate on:submit=move |ev| {
                    ev.prevent_default();
                    send_code();
                }>
                    <Stack gap=Space::S4>
                        <div class="vk-admin-auth-code">
                            <OtpField id=format!("{id}-code") label=if dialog { "Mã 6 chữ số" } else { "Mã email" } input_ref=code.node
                                error=Signal::derive(move || code.ime_error().map(String::from).or_else(|| code_error.get())) mode
                                described_by=expiry.with_untracked(|label| label.as_ref().map(|_| expires_id.get_value()))
                                on_input=move |input: TextInput| {
                                    code.record_edit(input.composing);
                                    if !input.composing {
                                        code_error.set(None);
                                        if let Some(node) = code.node.get_untracked() {
                                            let compact = compact_code(&input.value);
                                            if compact != input.value { node.set_value(&compact); }
                                        }
                                    }
                                } />
                            {expires_label}
                        </div>
                        {move || (dialog && code_error.get().is_some()).then(|| view! {
                            <Button id="reauth-restart" variant=ButtonVariant::Text state=secondary
                                on_press=move |_| reset_step(None)>"Lấy mã mới"</Button>
                        })}
                        <div class="vk-admin-auth-actions vk-admin-auth-actions--code">
                            {(!dialog).then(|| view! { <Button id=format!("{id}-back") variant=ButtonVariant::Text
                                leading=IconName::ArrowBack state=secondary
                                on_press=move |_| {
                                    if leaving() { return; }
                                    if !retry_wait.get_untracked() { error.set(None); }
                                    reset_step(None);
                                }>"Quay lại"</Button> })}
                            {cancel()}
                            <Button id=format!("{id}-code-submit") kind=ButtonKind::Submit state=state
                                variant=ButtonVariant::Filled>
                                {move || match shell {
                                    _ if pending.get() => "Đang gửi…",
                                    Some(shell) => shell.act.get(),
                                    None => "Xác nhận",
                                }}
                            </Button>
                        </div>
                    </Stack>
                </form>
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_login_serializes_an_identifier_in_either_codec() {
        use crate::api::proto::Encode;
        for (name, field) in [
            ("writer@example.test", "email"),
            ("legacy", "username"),
            ("@handle", "email"),
        ] {
            let body = Password::login(name, "sample");
            assert_eq!(
                serde_json::to_value(&body).unwrap(),
                serde_json::json!({(field): name,"password":"sample"})
            );
            let pb = auth::LoginRequest::decode(body.encode().as_slice()).unwrap();
            assert_eq!(pb.email.as_deref(), body.email);
            assert_eq!(pb.username.as_deref(), body.username);
        }
        let proof = Reauthentication {
            password: "valid_password_123",
        };
        assert_eq!(
            serde_json::to_value(&proof).unwrap(),
            serde_json::json!({"password":"valid_password_123"})
        );
        assert_eq!(
            proof.encode(),
            include_bytes!(
                "../../../services/vink-app/contracts/http/v1/fixtures/staff.auth.reauthentication.pb"
            )
        );
    }

    #[test]
    fn committed_password_does_not_release_an_unfinished_username() {
        Owner::new().with(|| {
            let username = NativeField::new();
            let password = NativeField::new();
            username.record_edit(true);
            password.record_edit(false);
            assert!(password.ready());
            assert!(!username.ready());
            assert!(username.ime_error().is_some());
            username.record_edit(false);
            assert!(username.ready());
            assert!(username.ime_error().is_none());
            password.record_edit(true);
            assert!(!password.ready());
            password.clear();
            assert!(password.ready());
            assert!(password.ime_error().is_none());
        });
    }

    #[test]
    fn codes_are_six_digits_after_removing_spaces() {
        assert_eq!(code_digits(" 042 917 ").as_deref(), Some("042917"));
        for bad in ["", "04291", "0429170", "04291a", "٠٤٢٩١٧"] {
            assert_eq!(code_digits(bad), None, "{bad:?}");
        }
    }

    /// The password step answers the App-owned challenge shape: only the expiry.
    #[test]
    fn the_code_sent_answer_is_the_app_owned_fixture() {
        let raw = std::fs::read_to_string(format!(
            "{}/../../services/vink-app/contracts/http/v1/fixtures/staff.login.second_factor.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let sent: CodeSent = serde_json::from_str(&raw).unwrap();
        assert_eq!(sent.expires_at, "2026-12-02T09:10:00Z");
    }
}
