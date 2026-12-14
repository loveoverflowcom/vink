//! Form lifetimes own the inputs. Only the mounted form can display an answer;
//! the tab still reconciles any write that could have changed the browser's cookie.

mod deletion;
mod email;
mod recovery;
pub(super) use deletion::AccountDeletion;
pub(crate) use deletion::DeletionStage;
pub(in crate::account) use email::EmailSettings;

use leptos::{html::Input, prelude::*};
use unicode_normalization::UnicodeNormalization;
use vink_ui::{
    ActionState, Announce, Button, ButtonKind, ButtonVariant, FieldVariant, Heading, HeadingLevel,
    Icon, IconName, InlineNotice, Link, LinkVariant, TextField, TextInput, TextKind, Tone,
};
use vink_ui::{FieldMode, OtpField};

use super::{Command, ReaderPresentation, Reply, Session, flow::Operation};
use crate::{
    contract::PasswordCredentials,
    session::{AuthCopy, AuthError, Millis},
};

fn use_clock() -> ReadSignal<Millis> {
    #[cfg(feature = "browser")]
    {
        let (now, set_now) = signal(super::browser::now());
        if let Ok(handle) = set_interval_with_handle(
            move || set_now.set(super::browser::now()),
            std::time::Duration::from_secs(1),
        ) {
            on_cleanup(move || handle.clear());
        }
        // A reply sets its deadline (Retry-After, resend cooldown) from a fresh instant. Read the
        // clock again then: until the next tick, the stale one would show a second more than
        // the server asked for (29 s answered as “30 giây”, a 60 s cooldown as “2 phút”).
        let session = Session::current();
        Effect::new(move |_| {
            session.auth.track();
            set_now.set(super::browser::now());
        });
        now
    }
    #[cfg(not(feature = "browser"))]
    signal(0).0
}

fn instant(at: Millis) -> String {
    #[cfg(feature = "browser")]
    {
        let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(at as f64));
        format!(
            " Mã có hiệu lực đến {:02}:{:02}.",
            date.get_hours(),
            date.get_minutes()
        )
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = at;
        String::new()
    }
}

#[derive(Clone, Copy)]
struct InputValue {
    node: NodeRef<Input>,
    composing: RwSignal<bool>,
    blocked: RwSignal<bool>,
    missing: RwSignal<bool>,
    revision: StoredValue<u64>,
}

impl InputValue {
    fn new() -> Self {
        let this = Self {
            node: NodeRef::new(),
            composing: RwSignal::new(false),
            blocked: RwSignal::new(false),
            missing: RwSignal::new(false),
            revision: StoredValue::new(0),
        };
        // Drop the actual value even if a browser still holds the detached input briefly.
        #[cfg(feature = "browser")]
        on_cleanup(move || this.clear());
        this
    }

    // Read the native value on submit: autofill need not send an input event. Values are not
    // mirrored into reactive state or into the HTML value attribute.
    fn read(self) -> Option<String> {
        if self.composing.get_untracked() {
            self.missing.set(false);
            self.blocked.set(true);
            self.focus();
            return None;
        }
        self.node.get_untracked().map(|node| node.value())
    }

    fn record_edit(self, input: TextInput) {
        self.revision.update_value(|revision| *revision += 1);
        self.composing.set(input.composing);
        if !input.composing {
            self.missing.set(false);
            self.blocked.set(false);
        }
    }

    fn otp(self, error: RwSignal<Option<AuthError>>) -> Callback<TextInput> {
        let edit = self.edit_error(error, code_error);
        Callback::new(move |input: TextInput| {
            // Preserve native selection on ordinary edits. A pasted, grouped code
            // must occupy the same six positions as a typed code.
            if !input.composing
                && input.value.contains(char::is_whitespace)
                && let Some(node) = self.node.get_untracked()
            {
                node.set_value(&input.value.split_whitespace().collect::<String>());
            }
            edit.run(input);
        })
    }

    fn edit(self) -> Callback<TextInput> {
        Callback::new(move |input| self.record_edit(input))
    }

    fn edit_error(
        self,
        error: RwSignal<Option<AuthError>>,
        applies: fn(&AuthError) -> bool,
    ) -> Callback<TextInput> {
        Callback::new(move |input: TextInput| {
            let committed = !input.composing;
            self.record_edit(input);
            if committed && error.with_untracked(|error| error.as_ref().is_some_and(applies)) {
                error.set(None);
            }
        })
    }

    fn show_error(self, revision: u64) -> bool {
        if self.revision.get_value() != revision {
            return false;
        }
        self.focus();
        true
    }

    fn focus(self) {
        #[cfg(feature = "browser")]
        if let Some(Some(node)) = self.node.try_get_untracked() {
            let _ = node.focus();
        }
    }

    fn clear(self) {
        if let Some(Some(node)) = self.node.try_get_untracked() {
            node.set_value("");
        }
    }

    fn focus_on_mount(self, enabled: bool) {
        #[cfg(feature = "browser")]
        if enabled {
            let pending = StoredValue::new(true);
            Effect::new(move |_| {
                if let Some(node) = self.node.get()
                    && node.is_connected()
                    && pending.get_value()
                {
                    pending.set_value(false);
                    let _ = node.focus();
                }
            });
        }
        #[cfg(not(feature = "browser"))]
        let _ = enabled;
    }
}

fn operation_id() -> Option<String> {
    #[cfg(feature = "browser")]
    {
        let mut bytes = [0; 16];
        web_sys::window()?
            .crypto()
            .ok()?
            .get_random_values_with_u8_array(&mut bytes)
            .ok()?;
        Some(crate::endorsement_state::uuid_v4(bytes))
    }
    #[cfg(not(feature = "browser"))]
    None
}

fn focus(id: &str) {
    #[cfg(feature = "browser")]
    {
        use wasm_bindgen::JsCast;
        if let Some(node) = document()
            .get_element_by_id(id)
            .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = node.focus();
        }
    }
    #[cfg(not(feature = "browser"))]
    let _ = id;
}

fn empty_value() -> Signal<String> {
    Signal::stored(String::new())
}

pub(super) fn focus_within(selector: &str) -> bool {
    #[cfg(feature = "browser")]
    {
        document()
            .active_element()
            .and_then(|element| element.closest(selector).ok().flatten())
            .is_some()
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = selector;
        false
    }
}

fn field_error(
    input: InputValue,
    error: RwSignal<Option<AuthError>>,
    matches: impl Fn(&AuthError) -> bool + Send + Sync + 'static,
) -> Signal<Option<String>> {
    Signal::derive(move || {
        if input.blocked.get() {
            return Some("Bộ gõ chưa xác nhận nội dung. Hãy gõ lại ký tự cuối rồi gửi lại.".into());
        }
        error.with(|e| {
            e.as_ref()
                .filter(|error| matches(error))
                .map(AuthError::message)
        })
    })
}

fn action_error(operation: Operation, error: &AuthError) -> String {
    match error {
        AuthError::NotOpen => operation.unavailable().into(),
        AuthError::ChallengeClosed if operation == Operation::PasswordRegister => {
            "Không thể dùng mã này. Hãy lấy mã mới.".into()
        }
        error if operation == Operation::RegistrationChallenge && error.uncertain() => {
            "Chưa xác nhận được yêu cầu gửi mã. Hãy xin mã mới hoặc dùng email khác.".into()
        }
        _ => error.message(),
    }
}

fn username_error(error: &AuthError) -> bool {
    matches!(error, AuthError::InvalidUsername | AuthError::UsernameTaken)
}

fn secret_error(error: &AuthError) -> bool {
    *error == AuthError::InvalidPassword
}

fn code_error(error: &AuthError) -> bool {
    matches!(error, AuthError::InvalidCode | AuthError::CodeRejected)
}

fn password_field_error(error: &AuthError) -> bool {
    username_error(error) || secret_error(error) || code_error(error)
}

// A field revision is enough to reject a stale answer. Never retain another copy of
// the submitted password or code to compare against the edited DOM.
#[component]
fn EditedNotice(edited: RwSignal<bool>) -> impl IntoView {
    move || {
        edited.get().then(|| view! {
            <p class="vk-account-error" role="alert">
                "Lần gửi trước chưa thành công. Bạn đã sửa thông tin trong lúc chờ. Hãy kiểm tra rồi gửi lại."
            </p>
        })
    }
}

#[component]
fn FormError(
    error: RwSignal<Option<AuthError>>,
    operation: Operation,
    #[prop(optional)] password_fields: bool,
    #[prop(optional)] email_field: bool,
    #[prop(optional)] waiting: Signal<Option<u32>>,
) -> impl IntoView {
    let in_cooldown = Memo::new(move |_| waiting.with(Option::is_some));
    move || {
        error.get().and_then(|error| {
            if matches!(error, AuthError::RateLimited { retry_after_seconds: Some(_) }) {
                return in_cooldown.get().then(|| view! {
                    <p class="vk-ui-visually-hidden" role="alert">"Có quá nhiều yêu cầu."</p>
                }.into_any());
            }
            // The registration code owns its closed-proof message and recovery.
            if operation == Operation::PasswordRegister && error == AuthError::ChallengeClosed {
                return Some(view! {
                    <p class="vk-ui-visually-hidden" role="alert">{action_error(operation, &error)}</p>
                }.into_any());
            }
            if (password_fields && password_field_error(&error))
                || (email_field && error == AuthError::InvalidEmail)
            {
                // Announce validation once, with visible guidance attached to its field.
                Some(view! { <p class="vk-ui-visually-hidden" role="alert">{error.message()}</p> }.into_any())
            } else {
                Some(view! { <p class="vk-account-error" role="alert">{action_error(operation, &error)}</p> }.into_any())
            }
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Recovery,
    Login,
    Register,
    Email,
}

/// Visual header only. It does not own a session, a step counter or an input.
#[component]
pub(super) fn AuthHeading(title: &'static str) -> impl IntoView {
    if use_context::<ReaderPresentation>().is_some() {
        view! { <h2 id="reader-auth-title" class="vk-auth-title">{title}</h2> }.into_any()
    } else {
        view! {
            <header class="vk-auth-heading grid justify-items-center">
                <span class="vk-brand__lockup vk-auth-brand" role="img" aria-label="Vink"></span>
                <h2 class="vk-auth-title">{title}</h2>
            </header>
        }
        .into_any()
    }
}

#[component]
pub(super) fn GuestAuth(epoch: u64) -> impl IntoView {
    let mode = RwSignal::new((Mode::Login, false));
    let now = use_clock();
    let switch = Callback::new(move |next| mode.set((next, true)));
    move || match mode.get() {
        (Mode::Login, focus) => {
            view! { <GuestPassword epoch now focus switch mode=Mode::Login /> }.into_any()
        }
        (Mode::Register, focus) => {
            view! { <email::RegistrationForm epoch now focus switch /> }.into_any()
        }
        (Mode::Recovery, _) => view! { <recovery::RecoveryForm epoch now switch /> }.into_any(),
        (Mode::Email, focus) => view! { <EmailSignIn epoch now focus switch /> }.into_any(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PasswordUse {
    Deletion,
    Login,
    Register,
}

#[component]
fn PasswordFields(
    purpose: PasswordUse,
    username: InputValue,
    password: InputValue,
    error: RwSignal<Option<AuthError>>,
) -> impl IntoView {
    let (user_id, password_id, autocomplete) = match purpose {
        PasswordUse::Deletion => (
            "account-delete-username",
            "account-delete-password",
            "current-password",
        ),
        PasswordUse::Login => (
            "password-login-username",
            "password-login-password",
            "current-password",
        ),
        PasswordUse::Register => (
            "password-register-username",
            "password-register-password",
            "new-password",
        ),
    };

    let guest = matches!(purpose, PasswordUse::Login | PasswordUse::Register);
    let variant = match purpose {
        PasswordUse::Login | PasswordUse::Register => FieldVariant::Underline,
        PasswordUse::Deletion => deletion::FIELD_VARIANT,
    };
    let user_error = field_error(username, error, username_error);
    let password_error = field_error(password, error, secret_error);
    let registering = matches!(purpose, PasswordUse::Register);
    let mut user = vink_ui::TextFieldProps::builder()
        .id(user_id)
        .name("username")
        .label("Tên đăng nhập")
        .autocomplete("username")
        .variant(variant)
        .required(true)
        .input_ref(username.node)
        .value(empty_value())
        .on_input(username.edit_error(error, |error| {
            username_error(error) || *error == AuthError::InvalidCredentials
        }))
        .error(Signal::derive(move || {
            if username.missing.get() {
                Some("Hãy nhập tên đăng nhập.".to_owned())
            } else {
                user_error.get()
            }
        }))
        .build();
    user.leading = guest.then_some(IconName::PersonOutline);
    let mut secret = vink_ui::TextFieldProps::builder()
        .id(password_id)
        .name("password")
        .label("Mật khẩu")
        .autocomplete(autocomplete)
        .kind(TextKind::Password)
        .variant(variant)
        .reveal_password(true)
        .required(true)
        .input_ref(password.node)
        .value(empty_value())
        .on_input(password.edit_error(error, |error| {
            secret_error(error) || *error == AuthError::InvalidCredentials
        }))
        .error(Signal::derive(move || {
            if password.missing.get() {
                Some("Hãy nhập mật khẩu.".to_owned())
            } else if registering
                && !password.blocked.get()
                && error.get() == Some(AuthError::InvalidPassword)
            {
                Some("Mật khẩu cần từ 10 đến 128 ký tự.".to_owned())
            } else {
                password_error.get()
            }
        }))
        .build();
    secret.leading = guest.then_some(IconName::LockOutline);
    view! { {TextField(user)} {TextField(secret)} }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GuestResult {
    Ready,
    CheckSession,
    Uncertain,
}

#[derive(Clone, Copy, Default)]
struct RegistrationProof {
    // Each accepted issuance replaces the code, even if its advisory expiry is unchanged.
    revision: u64,
    expires: Option<Millis>,
}

#[derive(Clone, Copy)]
struct RegistrationStep {
    address: RwSignal<String>,
    proof: RwSignal<RegistrationProof>,
    resend: Callback<()>,
    change: Callback<()>,
}

#[component]
fn GuestPassword(
    epoch: u64,
    now: ReadSignal<Millis>,
    focus: bool,
    switch: Callback<Mode>,
    mode: Mode,
    #[prop(optional)] registration: Option<RegistrationStep>,
) -> impl IntoView {
    let session = Session::current();
    let (operation, purpose, title, form_id, submit_id, glyph) = match mode {
        Mode::Register => (
            Operation::PasswordRegister,
            PasswordUse::Register,
            "Tạo tài khoản",
            "password-register",
            "password-register-submit",
            IconName::PersonAdd,
        ),
        _ => (
            Operation::PasswordLogin,
            PasswordUse::Login,
            "Đăng nhập",
            "password-login",
            "password-login-submit",
            IconName::Key,
        ),
    };
    let is_register = mode == Mode::Register;
    let reader = use_context::<ReaderPresentation>().filter(|_| !is_register);
    let heading = reader.map_or(title, |reader| reader.title);
    let lead = reader.and_then(|reader| reader.lead);
    let username = InputValue::new();
    let password = InputValue::new();
    let digits = InputValue::new();
    if is_register {
        digits.focus_on_mount(focus);
    } else {
        username.focus_on_mount(focus);
    }
    let error = RwSignal::new(None);
    let edited = RwSignal::new(false);
    let result = RwSignal::new(GuestResult::Ready);
    let state = session.action(operation, now);
    let can_submit = move || {
        result.get() == GuestResult::Ready
            && registration.is_none_or(|step| step.proof.with(|proof| proof.expires.is_some()))
    };
    if let Some(step) = registration {
        Effect::new(move |previous: Option<Option<u64>>| {
            let issued = step
                .proof
                .with(|proof| proof.expires.map(|_| proof.revision));
            if previous.is_some_and(|before| before != issued) {
                digits.clear();
                edited.set(false);
                if issued.is_some() {
                    digits.focus();
                    error.set(None);
                    result.set(GuestResult::Ready);
                }
            }
            issued
        });
    }
    view! {
        <AuthHeading title=heading />
        {lead.map(|lead| view! { <p id="reader-auth-lead" class="vk-reader-auth-lead m-0 wrap-anywhere">{lead}</p> })}
        <form id=form_id class="vk-account-form" method="post" novalidate
            on:input=move |_| edited.set(false)
            on:submit=move |event| {
                event.prevent_default();
                if result.get_untracked() != GuestResult::Ready { return; }
                edited.set(false);
                if registration.is_some_and(|step| step.proof.with_untracked(|proof| proof.expires.is_none())) {
                    self::focus("registration-resend");
                    return;
                }
                error.set(None);
                let Some(user) = username.read() else { return; };
                let Some(secret) = password.read() else { return; };
                let code = if let Some(step) = registration {
                    let Some(code) = code_value(digits, error) else {
                        digits.focus();
                        return;
                    };
                    Some((step.address.get_untracked(), code))
                } else { None };
                // Whitespace in a password can be significant, including for legacy credentials.
                let (no_user, no_secret) = (user.trim().is_empty(), secret.is_empty());
                username.missing.set(no_user);
                password.missing.set(no_secret);
                if no_user || no_secret {
                    if no_user {
                        username.focus();
                    } else {
                        password.focus();
                    }
                    return;
                }
                if is_register && let Err(problem) = validate_registration(&user, &secret) {
                    if username_error(&problem) { username.focus(); } else { password.focus(); }
                    error.set(Some(problem));
                    return;
                }
                let input = PasswordCredentials { username: user, password: secret };
                let command = if let Some((email, code)) = code {
                    Command::Register(crate::contract::Registration { credentials: input, email, code })
                } else { Command::Login(input) };
                let user_revision = username.revision.get_value();
                let password_revision = password.revision.get_value();
                let code_revision = digits.revision.get_value();
                session.dispatch(epoch, command, move |outcome| {
                    if result.try_get_untracked().is_none() { return; }
                    let next = match outcome {
                        Ok(_) | Err(AuthError::AlreadySignedIn) => {
                            username.clear();
                            password.clear();
                            digits.clear();
                            GuestResult::CheckSession
                        }
                        Err(error_value) if error_value.uncertain() => {
                            if let Some(step) = registration {
                                step.proof.update(|proof| proof.expires = None);
                                digits.clear();
                                password.clear();
                            }
                            GuestResult::Uncertain
                        }
                        Err(error_value) => {
                            if error_value == AuthError::ChallengeClosed && let Some(step) = registration {
                                step.proof.update(|proof| proof.expires = None);
                                digits.clear();
                                self::focus("registration-resend");
                            }
                            let current = if username_error(&error_value) {
                                username.show_error(user_revision)
                            } else if secret_error(&error_value) {
                                password.show_error(password_revision)
                            } else if code_error(&error_value) {
                                digits.show_error(code_revision)
                            } else if error_value == AuthError::InvalidCredentials {
                                username.revision.get_value() == user_revision
                                    && password.revision.get_value() == password_revision
                            } else {
                                true
                            };
                            if current {
                                error.set(Some(error_value));
                            } else {
                                edited.set(true);
                            }
                            GuestResult::Ready
                        }
                    };
                    if next != GuestResult::Ready { error.set(None); }
                    result.set(next);
                });
            }>
            {registration.map(|step| {
                let waiting = session.retry_wait(Operation::RegistrationChallenge, now);
                let resend = session.action(Operation::RegistrationChallenge, now);
                let code_problem = field_error(digits, error, code_error);
                let closed = move || step.proof.with(|proof| proof.expires.is_none());
                view! {
                    <div class="vk-code-row">
                        <span role="status" class="wrap-anywhere"><strong>{step.address}</strong></span>
                        <Button id="registration-back" variant=ButtonVariant::Text
                            on_press=move |_| step.change.run(())>"Đổi email"</Button>
                    </div>
                    <OtpField id="registration-code" label="Mã xác minh" input_ref=digits.node
                        mode=Signal::derive(move || if closed() { FieldMode::ReadOnly } else { FieldMode::Editable })
                        on_input=digits.otp(error) error=Signal::derive(move || {
                            if error.get() == Some(AuthError::ChallengeClosed) {
                                Some(action_error(operation, &AuthError::ChallengeClosed))
                            } else {
                                code_problem.get()
                            }
                        }) />
                    <div class="vk-code-row">
                        <span>{move || step.proof.get().expires.map(instant)}</span>
                        <Button id="registration-resend" variant=ButtonVariant::Text
                            leading=IconName::Mail pending_in_leading=true
                            state=Signal::derive(move || match (resend.get(), waiting.get()) {
                                (ActionState::Disabled { .. }, Some(_)) => ActionState::Disabled { reason: None },
                                (state, _) => state,
                            })
                            on_press=move |_| step.resend.run(())>
                            {move || match waiting.get() {
                                Some(seconds) => format!("Gửi lại ({seconds}s)"),
                                None if closed() => "Lấy mã mới".to_owned(),
                                None => "Gửi lại mã".to_owned(),
                            }}
                        </Button>
                    </div>
                }
            })}
            <PasswordFields purpose username password error />
            {(!is_register && crate::api::password_recovery_open()).then(|| view! {
                <div class="vk-auth-forgot">
                    <Button id="forgot-password" variant=ButtonVariant::Text attr:class="[&>button]:min-h-[48px] [&>button]:px-vk-2"
                        on_press=move |_| switch.run(Mode::Recovery)>"Quên mật khẩu?"</Button>
                </div>
            })}
            <FormError error operation password_fields=true waiting=session.retry_wait(operation, now) />
            {move || match result.get() {
                GuestResult::Ready => ().into_any(),
                GuestResult::CheckSession => view! {
                    <p role="status">"Hãy kiểm tra phiên đăng nhập để tiếp tục."</p>
                }.into_any(),
                GuestResult::Uncertain if is_register => view! {
                    <p class="vk-account-error" role="alert">
                        "Chưa xác nhận được việc tạo tài khoản. Tài khoản có thể đã được tạo. Hãy kiểm tra phiên hoặc thử đăng nhập bằng tên bạn vừa chọn."
                    </p>
                }.into_any(),
                GuestResult::Uncertain => view! {
                    <p class="vk-account-error" role="alert">"Chưa xác nhận được việc đăng nhập. Hãy kiểm tra phiên trước khi thử lại."</p>
                }.into_any(),
            }}
            <div class="vk-account-actions gap-vk-2">
                <Button id=submit_id variant=ButtonVariant::Filled kind=ButtonKind::Submit
                    leading=glyph pending_in_leading=true state=Signal::derive(move || if can_submit() {
                        state.get()
                    } else if result.get() == GuestResult::Ready {
                        ActionState::Disabled { reason: None }
                    } else {
                        ActionState::disabled("Hãy kiểm tra phiên đăng nhập để tiếp tục.")
                    })>{title}</Button>
                {move || (result.get() != GuestResult::Ready).then(|| view! {
                    <Button id="password-check-session" variant=ButtonVariant::Tonal
                        state=Signal::derive(move || if session.checking.get() {
                            ActionState::pending("Đang kiểm tra phiên…")
                        } else { ActionState::Enabled })
                        on_press=move |_| session.refresh()>"Kiểm tra phiên"</Button>
                })}
                {move || (!is_register && result.get() != GuestResult::Ready).then(|| view! {
                    <Button id="password-login-retry" variant=ButtonVariant::Text leading=IconName::Key
                        state=Signal::derive(move || if session.checking.get() || session.auth.with(|g| g.needs_check()) {
                            ActionState::Disabled { reason: None }
                        } else { ActionState::Enabled })
                        on_press=move |_| result.set(GuestResult::Ready)>"Thử đăng nhập lại"</Button>
                })}
                {(!is_register).then(|| view! {
                    <Button id="use-email-code" variant=ButtonVariant::Tonal leading=IconName::Mail
                        on_press=move |_| switch.run(Mode::Email)>"Dùng mã email"</Button>
                })}
            </div>
            <EditedNotice edited />
            {move || (is_register && (result.get() == GuestResult::Uncertain
                || error.with(|error| *error == Some(AuthError::ChallengeClosed)))).then(|| view! {
                <Button id="registration-use-email-code" variant=ButtonVariant::Text leading=IconName::Mail
                    on_press=move |_| switch.run(Mode::Email)>"Đăng nhập bằng mã email"</Button>
            })}
            <AuthAccountSwitch to_login=is_register switch />
        </form>
    }
}

#[component]
fn AuthAccountSwitch(to_login: bool, switch: Callback<Mode>) -> impl IntoView {
    let (prompt, id, label, leading, next) = if to_login {
        (
            "Đã có tài khoản?",
            "use-password",
            "Đăng nhập",
            IconName::Key,
            Mode::Login,
        )
    } else {
        (
            "Chưa có tài khoản?",
            "use-registration",
            "Tạo tài khoản",
            IconName::PersonAdd,
            Mode::Register,
        )
    };
    view! {
        <div class="vk-auth-account-switch mt-vk-3 flex min-w-0 flex-wrap items-center justify-center gap-x-vk-1 gap-y-0 text-center text-vk-label text-vk-on-surface-variant">
            <span>{prompt}</span>
            <Button id variant=ButtonVariant::Text leading
                attr:class="[&>button]:min-h-[48px] [&>button]:px-vk-2"
                on_press=move |_| switch.run(next)>{label}</Button>
        </div>
    }
}

#[derive(Clone, Copy)]
struct Challenge {
    expires: Millis,
}

// Mirror Identity EmailAddress::parse and Password::parse at the form boundary.
// Identity remains authoritative, including uniqueness and proof consumption.
fn valid_email(raw: &str) -> bool {
    let address: String = raw.trim().to_lowercase().nfc().collect();
    let Some((local, domain)) = address.split_once('@') else {
        return false;
    };
    address.len() <= 254
        && !address.chars().any(|c| c.is_whitespace() || c.is_control())
        && (1..=64).contains(&local.len())
        && !domain.contains('@')
        && domain.contains('.')
        && domain
            .split('.')
            .all(|part| !part.is_empty() && !part.starts_with('-') && !part.ends_with('-'))
}

fn validate_registration(username: &str, password: &str) -> Result<(), AuthError> {
    let name = username.trim();
    if !(3..=30).contains(&name.len())
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
    {
        return Err(AuthError::InvalidUsername);
    }
    if password.len() > 4096 || !(10..=128).contains(&password.nfkc().count()) {
        return Err(AuthError::InvalidPassword);
    }
    Ok(())
}

fn code_value(input: InputValue, error: RwSignal<Option<AuthError>>) -> Option<String> {
    let code = input
        .read()?
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>();
    if code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) {
        Some(code)
    } else {
        error.set(Some(AuthError::InvalidCode));
        None
    }
}

#[component]
fn EmailSignIn(
    epoch: u64,
    now: ReadSignal<Millis>,
    focus: bool,
    switch: Callback<Mode>,
) -> impl IntoView {
    let session = Session::current();
    session
        .auth
        .update(|gate| gate.forget_hint(Operation::EmailChallenge));
    let challenge = RwSignal::new(None::<Challenge>);
    let focus_code = StoredValue::new(false);
    let address = RwSignal::new(String::new());
    let error = RwSignal::new(None);
    let edited = RwSignal::new(false);
    let result = RwSignal::new(GuestResult::Ready);
    let email = InputValue::new();
    let code = InputValue::new();
    email.focus_on_mount(focus);
    let entered_code = Memo::new(move |_| challenge.with(Option::is_some));
    let request = move |value: String| {
        edited.set(false);
        let value = value.trim().to_owned();
        if !valid_email(&value) {
            error.set(Some(AuthError::InvalidEmail));
            email.focus();
            return;
        }
        let revision = email.revision.get_value();
        session.dispatch(
            epoch,
            Command::RequestEmailCode(value.clone()),
            move |outcome| {
                if challenge.try_get_untracked().is_none()
                    || email.revision.try_get_value() != Some(revision)
                {
                    session
                        .auth
                        .try_update(|gate| gate.forget_hint(Operation::EmailChallenge));
                    return;
                }
                match outcome {
                    Ok(Reply::Challenge(expires)) => {
                        focus_code.set_value(focus_within("#sign-in-email"));
                        address.set(value);
                        code.clear();
                        challenge.set(Some(Challenge { expires }));
                        error.set(None);
                        result.set(GuestResult::Ready);
                    }
                    Err(failure) => {
                        if failure == AuthError::InvalidEmail && !email.show_error(revision) {
                            error.set(None);
                            edited.set(true);
                            return;
                        }
                        if failure.uncertain() {
                            // A resend may have replaced the challenge cookie even without an ACK.
                            code.clear();
                            challenge.set(None);
                        }
                        if !entered_code.get_untracked() {
                            address.set(value);
                        }
                        error.set(Some(failure));
                    }
                    _ => {}
                }
            },
        );
    };
    let send_state = session.action(Operation::EmailChallenge, now);
    let complete_state = session.action(Operation::EmailCode, now);
    let email_form = move || {
        if entered_code.get() {
            code.focus_on_mount(focus_code.get_value());
            view! {
                <form id="sign-in-code" class="vk-account-form" method="post" novalidate
                    on:input=move |_| edited.set(false)
                    on:submit=move |event| {
                        event.prevent_default();
                        if result.get_untracked() != GuestResult::Ready { return; }
                        edited.set(false);
                        let Some(value) = code_value(code, error) else {
                            if !code.composing.get_untracked() { code.focus(); }
                            return;
                        };
                        let revision = code.revision.get_value();
                        session.dispatch(epoch, Command::EmailCode(value), move |outcome| {
                            if challenge.try_get_untracked().is_none() { return; }
                            match outcome {
                                Ok(_) | Err(AuthError::AlreadySignedIn) => {
                                    code.clear();
                                    error.set(None);
                                    result.set(GuestResult::CheckSession);
                                }
                                Err(failure) if failure.uncertain() => {
                                    code.clear();
                                    error.set(None);
                                    result.set(GuestResult::Uncertain);
                                }
                                Err(failure) => {
                                    if matches!(failure, AuthError::ChallengeClosed | AuthError::AccountDisabled | AuthError::Suspended) {
                                        code.clear();
                                        challenge.set(None);
                                    }
                                    if !code_error(&failure) || code.show_error(revision) {
                                        error.set(Some(failure));
                                    } else {
                                        error.set(None);
                                        edited.set(true);
                                    }
                                }
                            }
                        });
                    }>
                    <p id="sign-in-sent" role="status">
                        <strong class="wrap-anywhere">{address}</strong>
                        {move || challenge.with(|c| c.map(|value| instant(value.expires)))}
                    </p>
                    <OtpField id="sign-in-digits" label="Mã 6 chữ số"
                        input_ref=code.node on_input=code.otp(error)
                        error=field_error(code, error, code_error) />
                    <EditedNotice edited />
                    <FormError error operation=Operation::EmailCode password_fields=true
                        waiting=session.retry_wait(Operation::EmailCode, now) />
                    {move || match result.get() {
                        GuestResult::Ready => ().into_any(),
                        GuestResult::CheckSession => view! {
                            <p role="status">"Hãy kiểm tra phiên đăng nhập để tiếp tục."</p>
                        }.into_any(),
                        GuestResult::Uncertain => view! {
                            <p class="vk-account-error" role="alert">"Chưa xác nhận được việc đăng nhập. Hãy kiểm tra phiên; nếu cần đăng nhập lại, hãy xin mã mới."</p>
                        }.into_any(),
                    }}
                    <div class="vk-account-actions">
                        <Button id="sign-in-complete" variant=ButtonVariant::Filled kind=ButtonKind::Submit
                            leading=IconName::Key pending_in_leading=true state=Signal::derive(move || if result.get() == GuestResult::Ready {
                                complete_state.get()
                            } else {
                                ActionState::disabled("Hãy kiểm tra phiên đăng nhập để tiếp tục.")
                            })>"Đăng nhập"</Button>
                        {move || (result.get() != GuestResult::Ready).then(|| view! {
                            <Button id="email-check-session" variant=ButtonVariant::Tonal
                                state=Signal::derive(move || if session.checking.get() {
                                    ActionState::pending("Đang kiểm tra phiên…")
                                } else { ActionState::Enabled })
                                on_press=move |_| session.refresh()>"Kiểm tra phiên"</Button>
                        })}
                        <Button id="sign-in-resend" variant=ButtonVariant::Text
                            leading=IconName::Mail pending_in_leading=true state=send_state
                            on_press=move |_| request(address.get_untracked())>"Gửi lại mã"</Button>
                        <Button id="sign-in-change" variant=ButtonVariant::Text
                            state=Signal::derive(move || if session.auth.with(|g| g.active().is_some()) {
                                ActionState::Disabled { reason: None }
                            } else { ActionState::Enabled })
                            on_press=move |_| {
                                code.clear();
                                address.set(String::new());
                                session.auth.update(|gate| gate.forget_hint(Operation::EmailChallenge));
                                challenge.set(None);
                                edited.set(false);
                                error.set(None);
                                result.set(GuestResult::Ready);
                            }>"Dùng email khác"</Button>
                    </div>
                </form>
            }.into_any()
        } else {
            // NodeRefs belong to the whole email flow, and can be assigned a new element
            // each time the address step opens. Move focus only for an explicit mode switch.
            let first_value = Signal::stored(address.get_untracked());
            view! {
                <form id="sign-in-email" class="vk-account-form" method="post" novalidate
                    on:input=move |_| edited.set(false)
                    on:submit=move |event| {
                        event.prevent_default();
                        if let Some(value) = email.read() { request(value); }
                    }>
                    <TextField id="sign-in-address" label="Email" name="email" kind=TextKind::Email
                        autocomplete="email" required=true max_length=254 variant=FieldVariant::Underline
                        input_ref=email.node value=first_value
                        on_input=email.edit_error(error, |e| *e == AuthError::InvalidEmail)
                        error=field_error(email, error, |e| *e == AuthError::InvalidEmail) />
                    <EditedNotice edited />
                    <FormError error operation=Operation::EmailChallenge email_field=true
                        waiting=session.retry_wait(Operation::EmailChallenge, now) />
                    <div class="vk-account-actions">
                        <Button id="sign-in-send" variant=ButtonVariant::Filled kind=ButtonKind::Submit
                            leading=IconName::Mail pending_in_leading=true state=send_state>"Gửi mã đăng nhập"</Button>
                    </div>
                </form>
            }.into_any()
        }
    };
    view! {
        <AuthHeading title="Đăng nhập bằng email" />
        <div class="grid min-w-0 gap-vk-2 has-[#sign-in-code]:gap-vk-6">
            {email_form}
            <div class="vk-account-actions mt-0">
                <Button id="use-password" variant=ButtonVariant::Tonal leading=IconName::Key
                    on_press=move |_| switch.run(Mode::Login)>"Dùng mật khẩu"</Button>
            </div>
        </div>
    }
}

#[component]
pub(super) fn SignedInSettings(epoch: u64, fixture: bool) -> impl IntoView {
    let session = Session::current();
    view! {
        <section class="vk-account-settings grid w-full min-w-0 gap-vk-2" aria-labelledby="account-settings-title">
            <Heading id="account-settings-title" level=HeadingLevel::H2 role=vink_ui::TypeRole::Title>"Cài đặt"</Heading>
            <Show when=move || session.profile_scope.with(Option::is_some)>
                <Link attr:id="profile-privacy-link" attr:data-profile-return="true" attr:class="vk-account-setting-row vk-account-setting-link"
                    variant=LinkVariant::Standalone leading=IconName::VerifiedUserOutline href=crate::pages::profile::PRIVACY_PATH>
                    <span class="vk-account-setting-label">"Quyền riêng tư"</span>
                    <span class="vk-account-setting-chevron"><Icon name=IconName::ExpandMore size=vink_ui::IconSize::Small /></span>
                </Link>
            </Show>
            {if fixture {
                view! { <p class="vk-muted">"Định danh thử trên thiết bị này · Không phải tài khoản thật."</p> }.into_any()
            } else {
                view! {
                    <Link attr:id="account-management-link" attr:data-profile-return="true"
                        attr:class="vk-account-setting-row vk-account-setting-link"
                        variant=LinkVariant::Standalone leading=IconName::Person href=super::ACCOUNT_MANAGEMENT_HREF>
                        <span class="vk-account-setting-label">"Quản lý tài khoản"</span>
                        <span class="vk-account-setting-chevron"><Icon name=IconName::ExpandMore size=vink_ui::IconSize::Small /></span>
                    </Link>
                }.into_any()
            }}
            <Show when=move || session.appearance_principal.with(Option::is_some)>
                <super::AccountAppearance />
            </Show>
            {(!fixture).then(|| view! {
                <div class="vk-account-settings__session">
                    <SignOut epoch in_settings=true />
                </div>
            })}
        </section>
    }
}

#[component]
pub(super) fn PenName(epoch: u64, focus: bool) -> impl IntoView {
    let session = Session::current();
    let now = use_clock();
    let pen_name = InputValue::new();
    pen_name.focus_on_mount(focus);
    let error = RwSignal::new(None);
    let state = session.action(Operation::PenName, now);
    view! {
        <AuthHeading title="Chọn bút danh" />
        <form id="pen-name-form" class="vk-account-form" method="post" novalidate
            on:submit=move |event| {
                event.prevent_default();
                let Some(value) = pen_name.read() else { return; };
                if value.trim().is_empty() {
                    error.set(Some(AuthError::InvalidPenName));
                    pen_name.focus();
                    return;
                }
                session.dispatch(epoch, Command::PenName(value), move |result| {
                    if result.is_ok() { pen_name.clear(); }
                    error.try_set(result.err());
                });
            }>
            <TextField id="pen-name" label="Bút danh" name="pen_name" autocomplete="nickname"
                required=true max_length=80 variant=FieldVariant::Underline
                help="Tên hiển thị cùng bài viết và nhận xét của bạn. Bút danh không dùng để đăng nhập."
                input_ref=pen_name.node value=empty_value() on_input=pen_name.edit()
                error=field_error(pen_name, error, |e| *e == AuthError::InvalidPenName) />
            {move || error.get().filter(|e| *e != AuthError::InvalidPenName).map(|e| view! {
                <p class="vk-account-error" role="alert">{action_error(Operation::PenName, &e)}</p>
            })}
            <div class="vk-account-actions">
                <Button id="pen-name-save" variant=ButtonVariant::Filled kind=ButtonKind::Submit state=state>"Lưu bút danh"</Button>
            </div>
        </form>
    }
}

#[component]
pub(super) fn SignOut(epoch: u64, #[prop(optional)] in_settings: bool) -> impl IntoView {
    let session = Session::current();
    let error = RwSignal::new(None);
    let now = use_clock();
    let state = session.action(Operation::SignOut, now);
    view! {
        <div class="vk-account-actions">
            <Button id="sign-out"
                variant=if in_settings { ButtonVariant::Text } else { ButtonVariant::Tonal }
                attr:class=in_settings.then_some("vk-account-setting-action")
                leading=IconName::Logout pending_in_leading=true state=state
                on_press=move |_| {
                    session.dispatch(epoch, Command::SignOut, move |outcome| { error.try_set(outcome.err()); });
                }>
                "Đăng xuất"
            </Button>
        </div>
        {move || error.get().map(|_| view! {
            <div id="sign-out-unconfirmed" class="vk-account-form">
                <InlineNotice tone=Tone::Error announce=Announce::Assertive
                    title="Chưa đăng xuất xong."
                    message="Chưa xác nhận được việc đăng xuất. Phiên có thể vẫn còn hiệu lực trên thiết bị này; hãy thử lại." />
            </div>
        })}
    }
}

#[cfg(test)]
mod registration_tests {
    use super::*;

    #[test]
    fn email_checks_the_mailbox_and_domain_before_requesting_a_code() {
        assert!(valid_email("  Bạn+test@example.test "));
        for invalid in [
            "", "a@", "@a.vn", "a@b", "a@@b.vn", "a@b..vn", "a@-b.vn", "a b@c.vn",
        ] {
            assert!(!valid_email(invalid));
        }
    }

    #[test]
    fn registration_counts_normalized_characters_and_keeps_spaces() {
        assert_eq!(validate_registration(" A.1_ ", "123456789 "), Ok(()));
        assert_eq!(
            validate_registration("a.b", &"e\u{301}".repeat(9)),
            Err(AuthError::InvalidPassword)
        );
        assert_eq!(validate_registration("a.b", &"ế".repeat(128)), Ok(()));
        assert_eq!(
            validate_registration("a.b", &"ế".repeat(129)),
            Err(AuthError::InvalidPassword)
        );
        assert_eq!(
            validate_registration("tên", "1234567890"),
            Err(AuthError::InvalidUsername)
        );
    }
}
