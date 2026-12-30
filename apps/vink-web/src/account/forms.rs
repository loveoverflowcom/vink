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
    ActionState, Announce, Button, ButtonKind, ButtonVariant, FieldVariant, Icon, IconName,
    InlineNotice, Link, LinkVariant, TextField, TextInput, TextKind, Tone,
};
use vink_ui::{FieldMode, OtpField};

use super::{
    Command, ReaderPresentation, Reply, Session,
    flow::{AuthNoteTone, GoogleHint, Operation},
};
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

    fn reset(self) {
        let _ = self.composing.try_set(false);
        let _ = self.blocked.try_set(false);
        let _ = self.missing.try_set(false);
    }

    fn clear(self) {
        if let Some(Some(node)) = self.node.try_get_untracked() {
            node.set_value("");
        }
        self.reset();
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
        AuthError::ChallengeClosed
            if matches!(
                operation,
                Operation::PasswordRegister | Operation::RegistrationVerify
            ) =>
        {
            "Không thể dùng mã này. Hãy lấy mã mới.".into()
        }
        error if operation == Operation::RegistrationChallenge && error.uncertain() => {
            "Chưa xác nhận được yêu cầu gửi mã. Hãy xin mã mới hoặc dùng email khác.".into()
        }
        _ => error.message(),
    }
}

fn secret_error(error: &AuthError) -> bool {
    matches!(
        error,
        AuthError::InvalidPassword | AuthError::InvalidPasswordLength
    )
}

fn code_error(error: &AuthError) -> bool {
    matches!(error, AuthError::InvalidCode | AuthError::CodeRejected)
}

fn password_field_error(error: &AuthError) -> bool {
    secret_error(error) || code_error(error)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LoginIdentifierInput {
    Email(String),
    LegacyUsername(String),
}

impl LoginIdentifierInput {
    fn into_credentials(self, password: String) -> PasswordCredentials {
        match self {
            Self::Email(email) => PasswordCredentials::email(email, password),
            Self::LegacyUsername(username) => {
                PasswordCredentials::legacy_username(username, password)
            }
        }
    }

    fn into_deletion_pair(self) -> (Option<String>, Option<String>) {
        match self {
            Self::Email(email) => (Some(email), None),
            Self::LegacyUsername(username) => (None, Some(username)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoginIdentifierError {
    Empty,
    InvalidEmail,
}

impl LoginIdentifierError {
    const fn message(self) -> &'static str {
        match self {
            Self::Empty => "Hãy nhập email.",
            Self::InvalidEmail => "Email chưa đúng. Hãy kiểm tra lại.",
        }
    }
}

fn parse_login_identifier(raw: &str) -> Result<LoginIdentifierInput, LoginIdentifierError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(LoginIdentifierError::Empty);
    }
    if trimmed.contains('@') {
        if valid_email(trimmed) {
            Ok(LoginIdentifierInput::Email(trimmed.to_owned()))
        } else {
            Err(LoginIdentifierError::InvalidEmail)
        }
    } else {
        Ok(LoginIdentifierInput::LegacyUsername(trimmed.to_owned()))
    }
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
            // The registration code/session steps own their closed/expired messages and recovery.
            if matches!(
                operation,
                Operation::PasswordRegister | Operation::RegistrationVerify
            ) && matches!(
                error,
                AuthError::ChallengeClosed
                    | AuthError::RegistrationSessionExpired
                    | AuthError::EmailAlreadyRegistered
            ) {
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

#[derive(Clone, PartialEq, Eq)]
pub(super) struct VerifiedRegistrationSeed {
    pub(super) email: String,
    pub(super) masked_email: String,
    pub(super) session_expires: Millis,
}

/// One sentence under the heading after Google sent the person back or refused a start.
#[derive(Clone, PartialEq, Eq)]
enum AuthNote {
    Message {
        text: String,
        tone: AuthNoteTone,
    },
    /// The server gave a `Retry-After` for this operation: count down from the auth lane.
    Waiting(Operation),
}

impl AuthNote {
    fn hint(hint: GoogleHint) -> Option<Self> {
        hint.notice().map(|(text, tone)| Self::Message {
            text: text.to_owned(),
            tone,
        })
    }

    /// The note for an answer that ends this Google attempt.
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    fn refusal(operation: Operation, error: &AuthError) -> Option<Self> {
        match error {
            AuthError::RateLimited {
                retry_after_seconds: Some(_),
            } => Some(Self::Waiting(operation)),
            AuthError::RateLimited {
                retry_after_seconds: None,
            } => Self::hint(GoogleHint::Limited),
            AuthError::ChallengeClosed => Self::hint(GoogleHint::Closed),
            AuthError::Suspended => Self::hint(GoogleHint::Suspended),
            AuthError::AccountDisabled => Self::hint(GoogleHint::Disabled),
            AuthError::GoogleAlreadyLinked => Some(Self::Message {
                text: error.message(),
                tone: AuthNoteTone::Error,
            }),
            // The session read that follows shows who is signed in.
            AuthError::AlreadySignedIn => None,
            _ => Self::hint(GoogleHint::Unavailable),
        }
    }
}

/// How long the Google button keeps its spinner once the browser was told to leave the page.
#[cfg(feature = "browser")]
const NAVIGATION_PATIENCE: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Clone, PartialEq, Eq)]
enum Mode {
    Recovery,
    Login,
    Register(Option<VerifiedRegistrationSeed>),
    Email,
    GoogleConfirm,
}

#[component]
fn AuthNoteView(note: RwSignal<Option<AuthNote>>, now: ReadSignal<Millis>) -> impl IntoView {
    let session = Session::current();
    // Focus once when returning from Google or showing a new auth-level notice.
    Effect::new(move |previous: Option<Option<AuthNote>>| {
        let current = note.get();
        if current.is_some() && current != previous.flatten() {
            #[cfg(feature = "browser")]
            request_animation_frame(move || {
                if note.try_get_untracked().flatten().is_some() {
                    focus("auth-note");
                }
            });
        }
        current
    });
    move || {
        note.get().map(|current| match current {
            AuthNote::Message { text, tone } => {
                let (icon, tone) = match tone {
                    AuthNoteTone::Error => (IconName::Error, "error"),
                    AuthNoteTone::Info => (IconName::Info, "info"),
                };
                view! {
                    <div id="auth-note" class="vk-auth-note" data-tone=tone role="status" tabindex="-1">
                        <Icon name=icon />
                        <p class="vk-auth-note__body">{text}</p>
                    </div>
                }
                .into_any()
            }
            AuthNote::Waiting(operation) => {
                view! { <RetryNote id="auth-note" waiting=session.retry_wait(operation, now) /> }
                    .into_any()
            }
        })
    }
}

/// The remaining seconds change on screen only; a screen reader hears the refusal once.
#[component]
fn RetryNote(id: &'static str, waiting: Signal<Option<u32>>) -> impl IntoView {
    view! {
        <div id=id class="vk-auth-note" data-tone="info" tabindex="-1">
            <Icon name=IconName::Info />
            <div class="vk-auth-note__body">
                <span class="vk-ui-visually-hidden" role="alert">"Có quá nhiều yêu cầu."</span>
                <p aria-live="off">
                    {move || match waiting.get() {
                        Some(seconds) => format!(
                            "Có quá nhiều yêu cầu. Hãy thử lại sau {}.",
                            crate::session::wait_text(seconds)
                        ),
                        None => "Có quá nhiều yêu cầu. Bạn có thể thử lại.".to_owned(),
                    }}
                </p>
            </div>
        </div>
    }
}

#[component]
fn AuthDivider() -> impl IntoView {
    view! {
        <div class="vk-auth-divider" role="separator">
            <span>"hoặc"</span>
        </div>
    }
}

#[component]
fn GoogleMark() -> impl IntoView {
    // Official four-color Google "G" on a solid white backing per Google Identity branding
    // guidelines (neutral/dark button themes require white backing directly behind the G mark).
    view! {
        <span class="vk-google-mark">
            <svg viewBox="0 0 24 24" width="18" height="18" focusable="false">
                <path fill="#4285F4" d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92c-.26 1.37-1.04 2.53-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z" />
                <path fill="#34A853" d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z" />
                <path fill="#FBBC05" d="M5.84 14.09c-.22-.66-.35-1.36-.35-2.09s.13-1.43.35-2.09V7.07H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.93l2.85-2.22.81-.62z" />
                <path fill="#EA4335" d="M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.84c.87-2.6 3.3-4.53 6.16-4.53z" />
            </svg>
        </span>
    }
}

#[component]
fn GoogleSignInButton(
    epoch: u64,
    now: ReadSignal<Millis>,
    note: RwSignal<Option<AuthNote>>,
) -> impl IntoView {
    let session = Session::current();
    let navigating = RwSignal::new(false);
    let action = session.action(Operation::GoogleStart, now);
    let state = Signal::derive(move || {
        if navigating.get() {
            ActionState::pending(Operation::GoogleStart.status())
        } else {
            action.get()
        }
    });
    let on_press = move |()| {
        note.set(None);
        #[cfg(feature = "browser")]
        {
            super::browser::strip_google_query();
            let next = super::browser::read_safe_next();
            session.dispatch(epoch, Command::GoogleStart(next), move |outcome| {
                if navigating.try_get_untracked().is_none() {
                    return;
                }
                match outcome {
                    Ok(Reply::GoogleStarted(url)) => {
                        // Refuses anything but Google's own endpoint.
                        if super::browser::navigate_google(&url) {
                            navigating.set(true);
                            // The page normally unloads first. It survives when the person stops
                            // the navigation or comes Back from the page cache; the button must
                            // then work again.
                            set_timeout(
                                move || {
                                    let _ = navigating.try_set(false);
                                },
                                NAVIGATION_PATIENCE,
                            );
                            return;
                        }
                        note.set(AuthNote::hint(GoogleHint::Unavailable));
                    }
                    Ok(_) => note.set(AuthNote::hint(GoogleHint::Unavailable)),
                    Err(error) => note.set(AuthNote::refusal(Operation::GoogleStart, &error)),
                }
            });
        }
        #[cfg(not(feature = "browser"))]
        let _ = (epoch, now);
    };
    view! {
        <Button id="google-sign-in" variant=ButtonVariant::Tonal leading_mark=GoogleMark state on_press>"Tiếp tục với Google"</Button>
    }
}

/// Visual header only. It does not own a session or an input.
/// Optional progress `(current, total)` renders three indicator bars (`Bước N trên 3`) only during
/// registration; Onboarding (`PenName`) and `#google-confirm` never pass `step`.
#[component]
pub(super) fn AuthHeading(
    title: &'static str,
    #[prop(optional)] step: Option<(u8, u8)>,
) -> impl IntoView {
    let title_id = use_context::<ReaderPresentation>().map(|_| "reader-auth-title");
    view! {
        <header class="vk-auth-heading grid justify-items-center">
            {step.map(|(current, total)| view! {
                <div class="vk-auth-stepper" role="progressbar"
                    aria-label=format!("Bước {current} trên {total}")
                    aria-valuemin="1"
                    aria-valuemax=total.to_string()
                    aria-valuenow=current.to_string()>
                    {(1..=total).map(|index| view! {
                        <span class="vk-auth-stepper__bar" data-active=(index <= current).then_some("true") aria-hidden="true"></span>
                    }).collect_view()}
                </div>
            })}
            <div class="vk-auth-title-row">
                <span class="vk-brand__lockup vk-auth-brand" role="img" aria-label="Vink"></span>
                <h2 id=title_id class="vk-auth-title">{title}</h2>
            </div>
        </header>
    }
}

#[component]
pub(super) fn GuestAuth(epoch: u64) -> impl IntoView {
    let is_reader = use_context::<ReaderPresentation>().is_some();
    // The server never renders this form (its standing is `Unknown`), so there is no
    // hydration mismatch to keep here.
    #[cfg(feature = "browser")]
    let initial_hint = (!is_reader).then(super::browser::google_hint).flatten();
    #[cfg(not(feature = "browser"))]
    let initial_hint = {
        let _ = is_reader;
        None::<GoogleHint>
    };
    let (initial_mode, initial_note) = match initial_hint {
        Some(GoogleHint::Confirm) => ((Mode::GoogleConfirm, true), None),
        Some(hint) => ((Mode::Login, false), AuthNote::hint(hint)),
        None => ((Mode::Login, false), None),
    };
    let mode = RwSignal::new(initial_mode);
    let note = RwSignal::new(initial_note);
    let remembered_email = RwSignal::new(String::new());
    let now = use_clock();
    let switch = Callback::new(move |next| {
        note.set(None);
        if matches!(
            next,
            Mode::Register(None) | Mode::Recovery | Mode::GoogleConfirm
        ) {
            remembered_email.set(String::new());
        }
        #[cfg(feature = "browser")]
        if !is_reader {
            super::browser::strip_google_query();
        }
        mode.set((next, true));
    });
    let fail_to_login = Callback::new(move |next_note: AuthNote| {
        note.set(Some(next_note));
        #[cfg(feature = "browser")]
        if !is_reader {
            super::browser::strip_google_query();
        }
        mode.set((Mode::Login, false));
    });
    move || match mode.get() {
        (Mode::Login, focus) => {
            view! { <GuestLogin epoch now focus switch note remembered_email /> }.into_any()
        }
        (Mode::Register(seed), focus) => {
            view! { <email::RegistrationForm epoch now focus switch initial_stage3=seed note /> }
                .into_any()
        }
        (Mode::Recovery, _) => view! { <recovery::RecoveryForm epoch now switch /> }.into_any(),
        (Mode::Email, focus) => {
            view! { <EmailSignIn epoch now focus switch remembered_email /> }.into_any()
        }
        (Mode::GoogleConfirm, focus) => {
            view! { <GoogleConfirm epoch now focus switch fail_to_login /> }.into_any()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GuestResult {
    Ready,
    CheckSession,
    Uncertain,
}

#[component]
fn GuestLogin(
    epoch: u64,
    now: ReadSignal<Millis>,
    focus: bool,
    switch: Callback<Mode>,
    note: RwSignal<Option<AuthNote>>,
    remembered_email: RwSignal<String>,
) -> impl IntoView {
    let session = Session::current();
    let operation = Operation::PasswordLogin;
    let reader = use_context::<ReaderPresentation>();
    let is_reader = reader.is_some();
    let heading = reader.map_or("Đăng nhập", |reader| reader.title);
    let lead = reader.and_then(|reader| reader.lead);
    let email = InputValue::new();
    let password = InputValue::new();
    email.focus_on_mount(focus);
    let initial_email = Signal::stored(remembered_email.get_untracked());
    let identifier_error = RwSignal::new(None::<LoginIdentifierError>);
    let error = RwSignal::new(None::<AuthError>);
    let edited = RwSignal::new(false);
    let result = RwSignal::new(GuestResult::Ready);
    let state = session.action(operation, now);
    let waiting = session.retry_wait(operation, now);
    let cooldown = Memo::new(move |_| waiting.get().is_some());
    let can_submit = move || result.get() == GuestResult::Ready;
    let password_error = field_error(password, error, secret_error);
    let email_error = Signal::derive(move || {
        if email.blocked.get() {
            return Some("Bộ gõ chưa xác nhận nội dung. Hãy gõ lại ký tự cuối rồi gửi lại.".into());
        }
        if let Some(problem) = identifier_error.get() {
            return Some(problem.message().to_owned());
        }
        error.with(|err| {
            matches!(err, Some(AuthError::InvalidEmail))
                .then(|| LoginIdentifierError::InvalidEmail.message().to_owned())
        })
    });
    let remember_valid_email = move || {
        if let Some(raw) = email.node.get_untracked().map(|node| node.value()) {
            let trimmed = raw.trim();
            if valid_email(trimmed) {
                remembered_email.set(trimmed.to_owned());
            } else {
                remembered_email.set(String::new());
            }
        }
    };
    view! {
        <AuthHeading title=heading />
        {(!is_reader).then(|| view! { <AuthNoteView note now /> })}
        {lead.map(|lead| view! { <p id="reader-auth-lead" class="vk-reader-auth-lead m-0 wrap-anywhere">{lead}</p> })}
        <form id="password-login" class="vk-account-form" method="post" novalidate
            on:input=move |_| edited.set(false)
            on:submit=move |event| {
                event.prevent_default();
                if result.get_untracked() != GuestResult::Ready { return; }
                note.set(None);
                #[cfg(feature = "browser")]
                super::browser::strip_google_query();
                edited.set(false);
                error.set(None);
                identifier_error.set(None);
                let Some(raw_identifier) = email.read() else { return; };
                let Some(secret) = password.read() else { return; };
                let parsed = parse_login_identifier(&raw_identifier);
                let no_secret = secret.is_empty();
                password.missing.set(no_secret);
                let identifier = match parsed {
                    Ok(id) => id,
                    Err(problem) => {
                        identifier_error.set(Some(problem));
                        email.focus();
                        return;
                    }
                };
                if no_secret {
                    password.focus();
                    return;
                }
                let input = identifier.into_credentials(secret);
                let email_revision = email.revision.get_value();
                let password_revision = password.revision.get_value();
                session.dispatch(epoch, Command::Login(input), move |outcome| {
                    if result.try_get_untracked().is_none() { return; }
                    let next = match outcome {
                        Ok(_) | Err(AuthError::AlreadySignedIn) => {
                            email.clear();
                            password.clear();
                            remembered_email.set(String::new());
                            GuestResult::CheckSession
                        }
                        Err(error_value) if error_value.uncertain() => GuestResult::Uncertain,
                        Err(error_value) => {
                            let current = if error_value == AuthError::InvalidEmail {
                                email.show_error(email_revision)
                            } else if secret_error(&error_value) {
                                password.show_error(password_revision)
                            } else if error_value == AuthError::InvalidCredentials {
                                email.revision.get_value() == email_revision
                                    && password.revision.get_value() == password_revision
                            } else {
                                true
                            };
                            if current {
                                if error_value == AuthError::InvalidCredentials {
                                    password.clear();
                                    password.focus();
                                }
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
            <TextField
                id="password-login-email"
                name="email"
                label="Email"
                leading=IconName::Mail
                kind=TextKind::Text
                inputmode="email"
                autocomplete="username"
                autocapitalize="none"
                autocorrect="off"
                spellcheck="false"
                variant=FieldVariant::Underline
                required=true
                input_ref=email.node
                value=initial_email
                on_input=Callback::new(move |input: TextInput| {
                    let committed = !input.composing;
                    email.record_edit(input);
                    if committed {
                        identifier_error.set(None);
                        if error.with_untracked(|err| {
                            matches!(
                                err,
                                Some(AuthError::InvalidEmail | AuthError::InvalidCredentials)
                            )
                        }) {
                            error.set(None);
                        }
                    }
                })
                error=email_error
            />
            <TextField
                id="password-login-password"
                name="password"
                label="Mật khẩu"
                kind=TextKind::Password
                autocomplete="current-password"
                variant=FieldVariant::Underline
                reveal_password=true
                leading=IconName::LockOutline
                required=true
                input_ref=password.node
                value=empty_value()
                on_input=password.edit_error(error, |error| {
                    secret_error(error) || *error == AuthError::InvalidCredentials
                })
                error=Signal::derive(move || {
                    if password.missing.get() {
                        Some("Hãy nhập mật khẩu.".to_owned())
                    } else {
                        password_error.get()
                    }
                })
            />
            {crate::api::password_recovery_open().then(|| view! {
                <div class="vk-auth-forgot">
                    <Button id="forgot-password" variant=ButtonVariant::Text attr:class="[&>button]:min-h-[48px] [&>button]:px-vk-2"
                        on_press=move |_| switch.run(Mode::Recovery)>"Quên mật khẩu?"</Button>
                </div>
            })}
            <FormError error operation password_fields=true email_field=true waiting />
            {move || waiting.get().map(|seconds| view! {
                <p id="password-login-cooldown" class="vk-account-error" aria-live="off">
                    {format!(
                        "Có quá nhiều yêu cầu. Hãy thử lại sau {}.",
                        crate::session::wait_text(seconds)
                    )}
                </p>
            })}
            {move || match result.get() {
                GuestResult::Ready => ().into_any(),
                GuestResult::CheckSession => view! {
                    <p role="status">"Hãy kiểm tra phiên đăng nhập để tiếp tục."</p>
                }.into_any(),
                GuestResult::Uncertain => view! {
                    <p class="vk-account-error" role="alert">"Chưa xác nhận được việc đăng nhập. Hãy kiểm tra phiên trước khi thử lại."</p>
                }.into_any(),
            }}
            <div class="vk-account-actions gap-vk-2">
                <Button id="password-login-submit" variant=ButtonVariant::Filled kind=ButtonKind::Submit
                    described_by="password-login-cooldown"
                    describe_when=Signal::derive(move || cooldown.get())
                    state=Signal::derive(move || if cooldown.get() {
                        // The linked countdown already explains why the button is disabled.
                        ActionState::Disabled { reason: None }
                    } else if can_submit() {
                        state.get()
                    } else {
                        ActionState::disabled("Hãy kiểm tra phiên đăng nhập để tiếp tục.")
                    })>"Đăng nhập"</Button>
                {move || (result.get() != GuestResult::Ready).then(|| view! {
                    <Button id="password-check-session" variant=ButtonVariant::Tonal
                        state=Signal::derive(move || session.check_action())
                        on_press=move |_| session.refresh()>"Kiểm tra phiên"</Button>
                })}
                {move || (result.get() != GuestResult::Ready).then(|| view! {
                    <Button id="password-login-retry" variant=ButtonVariant::Text
                        state=Signal::derive(move || if session.checking.get() || session.auth.with(|g| g.needs_check()) {
                            ActionState::Disabled { reason: None }
                        } else { ActionState::Enabled })
                        on_press=move |_| result.set(GuestResult::Ready)>"Thử đăng nhập lại"</Button>
                })}
            </div>
            <AuthDivider />
            <div id="auth-alternatives" class="vk-auth-alternatives" role="group" aria-label="Cách đăng nhập khác">
                <Show when=move || !is_reader && session.google_available()>
                    <GoogleSignInButton epoch now note />
                </Show>
                <Button id="use-email-code" variant=ButtonVariant::Tonal leading=IconName::Mail
                    on_press=move |_| {
                        remember_valid_email();
                        switch.run(Mode::Email);
                    }>"Dùng mã email"</Button>
            </div>
            <EditedNotice edited />
            <AuthAccountSwitch to_login=false switch />
        </form>
    }
}

#[component]
fn AuthAccountSwitch(to_login: bool, switch: Callback<Mode>) -> impl IntoView {
    let (prompt, id, label) = if to_login {
        ("Đã có tài khoản?", "use-password", "Đăng nhập")
    } else {
        ("Chưa có tài khoản?", "use-registration", "Tạo tài khoản")
    };
    view! {
        <div class="vk-auth-account-switch mt-vk-3 flex min-w-0 flex-wrap items-center justify-center gap-x-vk-1 gap-y-0 text-center text-vk-label text-vk-on-surface-variant">
            <span>{prompt}</span>
            <Button id variant=ButtonVariant::Text
                attr:class="[&>button]:min-h-[48px] [&>button]:px-vk-2"
                on_press=move |_| switch.run(if to_login { Mode::Login } else { Mode::Register(None) })>{label}</Button>
        </div>
    }
}

#[component]
fn GoogleConfirm(
    epoch: u64,
    now: ReadSignal<Millis>,
    focus: bool,
    switch: Callback<Mode>,
    fail_to_login: Callback<AuthNote>,
) -> impl IntoView {
    let session = Session::current();
    let code = InputValue::new();
    code.focus_on_mount(focus);
    let error = RwSignal::new(None::<AuthError>);
    let cancel_failed = RwSignal::new(false);
    #[cfg(feature = "browser")]
    let return_after_auth = use_context::<super::ReturnAfterAuth>();
    let edited = RwSignal::new(false);
    let waiting = session.retry_wait(Operation::GoogleLinkComplete, now);
    let submit_state = session.action(Operation::GoogleLinkComplete, now);
    let cancel_state = session.action(Operation::GoogleCancel, now);
    let cancel_google = move |_| {
        cancel_failed.set(false);
        session.dispatch(epoch, Command::GoogleCancel, move |outcome| {
            if cancel_failed.try_get_untracked().is_none() {
                return;
            }
            match outcome {
                Ok(Reply::Done) => {
                    code.clear();
                    error.set(None);
                    switch.run(Mode::Login);
                }
                Err(_) => {
                    cancel_failed.set(true);
                }
                _ => {}
            }
        });
    };
    view! {
        <AuthHeading title="Xác minh email" />
        <section id="google-confirm" class="vk-google-confirm" aria-labelledby="google-confirm-lead">
            <p id="google-confirm-lead" class="vk-auth-lead">
                "Vink đã gửi mã 6 số tới email của tài khoản Google bạn vừa chọn. Nhập mã để tiếp tục."
            </p>
            <form id="google-confirm-form" class="vk-account-form" method="post" novalidate
                on:input=move |_| edited.set(false)
                on:submit=move |event| {
                    event.prevent_default();
                    edited.set(false);
                    cancel_failed.set(false);
                    let Some(value) = code_value(code, error) else {
                        if !code.composing.get_untracked() {
                            code.focus();
                        }
                        return;
                    };
                    let revision = code.revision.get_value();
                    session.dispatch(epoch, Command::GoogleLinkComplete(value), move |outcome| {
                        if error.try_get_untracked().is_none() {
                            return;
                        }
                        match outcome {
                            Ok(Reply::Done) => {
                                code.clear();
                                error.set(None);
                                #[cfg(feature = "browser")]
                                {
                                    if let Some(intent) = return_after_auth {
                                        intent.0.set_value(true);
                                    }
                                    super::browser::strip_google_query();
                                }
                            }
                            Err(AuthError::CodeRejected) => {
                                // Keep all six digits so the person can fix a typo in place.
                                if code.show_error(revision) {
                                    error.set(Some(AuthError::CodeRejected));
                                } else {
                                    error.set(None);
                                    edited.set(true);
                                }
                            }
                            Err(limited @ AuthError::RateLimited { .. }) => {
                                error.set(Some(limited));
                            }
                            Ok(_) => {
                                code.clear();
                                error.set(None);
                            }
                            // Anything else ends this attempt; the other ways stay open.
                            Err(refused) => {
                                code.clear();
                                error.set(None);
                                if let Some(next) =
                                    AuthNote::refusal(Operation::GoogleLinkComplete, &refused)
                                {
                                    fail_to_login.run(next);
                                }
                            }
                        }
                    });
                }>
                <OtpField id="google-confirm-code" label="Mã 6 chữ số"
                    input_ref=code.node on_input=code.otp(error)
                    error=field_error(code, error, code_error) />
                {move || match error.get() {
                    Some(AuthError::RateLimited { retry_after_seconds: Some(_) }) => {
                        view! { <RetryNote id="google-confirm-wait" waiting /> }.into_any()
                    }
                    Some(limited @ AuthError::RateLimited { .. }) => view! {
                        <p id="google-confirm-wait" class="vk-auth-note" role="status">{limited.message()}</p>
                    }
                    .into_any(),
                    _ => ().into_any(),
                }}
                <EditedNotice edited />
                {move || cancel_failed.get().then(|| view! {
                    <p id="google-cancel-error" class="vk-account-error" role="alert">
                        "Chưa xác nhận được việc hủy lượt Google. Hãy thử lại."
                    </p>
                })}
                <div class="vk-account-actions">
                    <Button id="google-confirm-submit" variant=ButtonVariant::Filled
                        kind=ButtonKind::Submit state=submit_state>"Xác minh"</Button>
                </div>
                <div class="vk-google-confirm__exit">
                    <Button id="google-confirm-other" variant=ButtonVariant::Text
                        state=cancel_state on_press=cancel_google>"Dùng cách khác"</Button>
                </div>
            </form>
        </section>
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

fn validate_new_password_length(password: &str) -> Result<(), AuthError> {
    if password.len() > 4096 || !(10..=128).contains(&password.nfkc().count()) {
        return Err(AuthError::InvalidPasswordLength);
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
    remembered_email: RwSignal<String>,
) -> impl IntoView {
    let session = Session::current();
    session
        .auth
        .update(|gate| gate.forget_hint(Operation::EmailChallenge));
    let challenge = RwSignal::new(None::<Challenge>);
    let focus_code = StoredValue::new(false);
    let address = RwSignal::new(remembered_email.get_untracked());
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
                        email.reset();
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
                            email.reset();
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
    let resend_wait = session.retry_wait(Operation::EmailChallenge, now);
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
                                Ok(Reply::RegistrationRequired {
                                    expires,
                                    masked_email,
                                }) => {
                                    code.clear();
                                    error.set(None);
                                    switch.run(Mode::Register(Some(VerifiedRegistrationSeed {
                                        email: address.get_untracked(),
                                        masked_email,
                                        session_expires: expires,
                                    })));
                                }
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
                                        email.reset();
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
                    <div class="vk-code-context">
                        <span id="sign-in-sent" role="status" class="wrap-anywhere"><strong>{address}</strong></span>
                        <Button id="sign-in-change" variant=ButtonVariant::Tonal leading=IconName::EditOutline
                            accessible_label="Đổi email".to_owned()
                            state=Signal::derive(move || if session.auth.with(|g| g.active().is_some()) {
                                ActionState::Disabled { reason: None }
                            } else { ActionState::Enabled })
                            on_press=move |_| {
                                email.reset();
                                code.clear();
                                address.set(String::new());
                                remembered_email.set(String::new());
                                session.auth.update(|gate| gate.forget_hint(Operation::EmailChallenge));
                                challenge.set(None);
                                edited.set(false);
                                error.set(None);
                                result.set(GuestResult::Ready);
                            }>"Đổi"</Button>
                    </div>
                    <OtpField id="sign-in-digits" label="Mã 6 chữ số"
                        input_ref=code.node on_input=code.otp(error)
                        error=field_error(code, error, code_error) />
                    <div class="vk-code-context" data-countdown=move || resend_wait.get().map(|_| "true")>
                        <span class="vk-code-expiry">{move || challenge.with(|c| c.map(|value| instant(value.expires)))}</span>
                        <Button id="sign-in-resend" variant=ButtonVariant::Tonal
                            leading=IconName::Mail state=send_state
                            on_press=move |_| request(address.get_untracked())>
                            {move || resend_wait.get().map_or_else(|| "Gửi lại mã".to_owned(), |seconds| format!("Gửi lại ({seconds}s)"))}
                        </Button>
                    </div>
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
                            state=Signal::derive(move || if result.get() == GuestResult::Ready {
                                complete_state.get()
                            } else {
                                ActionState::disabled("Hãy kiểm tra phiên đăng nhập để tiếp tục.")
                            })>"Đăng nhập"</Button>
                        {move || (result.get() != GuestResult::Ready).then(|| view! {
                            <Button id="email-check-session" variant=ButtonVariant::Tonal
                                state=Signal::derive(move || session.check_action())
                                on_press=move |_| session.refresh()>"Kiểm tra phiên"</Button>
                        })}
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
                            state=send_state>"Gửi mã đăng nhập"</Button>
                    </div>
                </form>
            }.into_any()
        }
    };
    view! {
        <AuthHeading title="Đăng nhập bằng email" />
        <div class="grid min-w-0 gap-vk-2">
            {email_form}
            <div class="vk-account-actions mt-0">
                {move || if entered_code.get() {
                    view! {
                        <Button id="use-password" variant=ButtonVariant::Tonal
                            on_press=move |_| {
                                let current = address.get_untracked();
                                let trimmed = current.trim();
                                remembered_email.set(if valid_email(trimmed) {
                                    trimmed.to_owned()
                                } else {
                                    String::new()
                                });
                                switch.run(Mode::Login);
                            }>"Dùng mật khẩu"</Button>
                    }
                } else {
                    view! {
                        <Button id="use-password" variant=ButtonVariant::Tonal leading=IconName::Key
                            on_press=move |_| {
                                if let Some(raw) = email.node.get_untracked().map(|node| node.value()) {
                                    let trimmed = raw.trim();
                                    remembered_email.set(if valid_email(trimmed) {
                                        trimmed.to_owned()
                                    } else {
                                        String::new()
                                    });
                                }
                                switch.run(Mode::Login);
                            }>"Dùng mật khẩu"</Button>
                    }
                }}
            </div>
        </div>
    }
}

#[component]
pub(super) fn SignedInSettings(epoch: u64, fixture: bool) -> impl IntoView {
    let session = Session::current();
    view! {
        <section class="vk-account-settings vk-account-settings--groups grid w-full min-w-0" aria-labelledby="account-settings-title">
            <div class="vk-account-settings__list">
            <Show when=move || session.profile_scope.with(Option::is_some)>
                <Link attr:id="profile-privacy-link" attr:data-profile-return="true" attr:class="vk-account-setting-row vk-account-setting-link"
                    variant=LinkVariant::Standalone leading=IconName::VerifiedUserOutline href=crate::pages::profile::PRIVACY_PATH>
                    <span class="vk-account-setting-label">"Quyền riêng tư"</span>
                    <span class="vk-account-setting-chevron"><Icon name=IconName::ExpandMore /></span>
                </Link>
            </Show>
            {if fixture {
                view! { <p class="vk-muted">"Định danh thử trên thiết bị này · Không phải tài khoản thật."</p> }.into_any()
            } else {
                view! {
                    <Link attr:id="account-management-link" attr:data-profile-return="true"
                        attr:class="vk-account-setting-row vk-account-setting-link"
                        variant=LinkVariant::Standalone leading=IconName::PersonOutline href=super::ACCOUNT_MANAGEMENT_HREF>
                        <span class="vk-account-setting-label">"Quản lý tài khoản"</span>
                        <span class="vk-account-setting-chevron"><Icon name=IconName::ExpandMore /></span>
                    </Link>
                }.into_any()
            }}
            </div>
            <Show when=move || session.appearance_principal.with(Option::is_some)>
                <super::AccountAppearance />
            </Show>
            <crate::notifications::NotificationSettings />
            <crate::pages::legal::AboutSettings />
            {(!fixture).then(|| view! {
                <SignOut epoch in_settings=true />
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
        <AuthHeading title="Bạn muốn mọi người gọi mình là gì?" />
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
            <TextField id="pen-name" label="Họ tên hoặc bút danh" name="pen_name" autocomplete="nickname"
                required=true max_length=80 variant=FieldVariant::Underline
                help="Tên hiển thị cùng bài viết và nhận xét của bạn. Bút danh không dùng để đăng nhập."
                input_ref=pen_name.node value=empty_value() on_input=pen_name.edit()
                error=field_error(pen_name, error, |e| *e == AuthError::InvalidPenName) />
            {move || error.get().filter(|e| *e != AuthError::InvalidPenName).map(|e| view! {
                <p class="vk-account-error" role="alert">{action_error(Operation::PenName, &e)}</p>
            })}
            <div class="vk-account-actions">
                <Button id="pen-name-save" variant=ButtonVariant::Filled kind=ButtonKind::Submit state=state>"Tiếp tục"</Button>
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
        <div class=if in_settings { "vk-account-settings__list" } else { "vk-account-actions" }>
            <Button id="sign-out"
                variant=if in_settings { ButtonVariant::Text } else { ButtonVariant::Tonal }
                attr:class=in_settings.then_some("vk-account-setting-action")
                leading=IconName::Logout state=state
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
    fn login_identifier_routes_email_and_legacy_and_rejects_empty_or_handle() {
        assert_eq!(parse_login_identifier(""), Err(LoginIdentifierError::Empty));
        assert_eq!(
            parse_login_identifier("   "),
            Err(LoginIdentifierError::Empty)
        );
        assert_eq!(LoginIdentifierError::Empty.message(), "Hãy nhập email.");

        assert_eq!(
            parse_login_identifier("  Bạn+test@example.test "),
            Ok(LoginIdentifierInput::Email("Bạn+test@example.test".into()))
        );
        assert_eq!(
            parse_login_identifier("a@b.vn"),
            Ok(LoginIdentifierInput::Email("a@b.vn".into()))
        );

        for invalid in [
            "@handle", "@a.vn", "a@", "a@b", "a@@b.vn", "a@b..vn", "a@-b.vn", "a b@c.vn",
        ] {
            assert_eq!(
                parse_login_identifier(invalid),
                Err(LoginIdentifierError::InvalidEmail),
                "{invalid}"
            );
        }
        assert_eq!(
            LoginIdentifierError::InvalidEmail.message(),
            "Email chưa đúng. Hãy kiểm tra lại."
        );

        assert_eq!(
            parse_login_identifier("  trieu_nguyen  "),
            Ok(LoginIdentifierInput::LegacyUsername("trieu_nguyen".into()))
        );
        assert_eq!(
            parse_login_identifier("old.user"),
            Ok(LoginIdentifierInput::LegacyUsername("old.user".into()))
        );
    }

    #[test]
    fn registration_password_counts_normalized_characters_and_keeps_spaces() {
        assert_eq!(validate_new_password_length("  Mùa hạ bên hiên  "), Ok(()));
        assert_eq!(
            validate_new_password_length(&"e\u{301}".repeat(9)),
            Err(AuthError::InvalidPasswordLength)
        );
        assert_eq!(validate_new_password_length(&"e\u{301}".repeat(10)), Ok(()));
        assert_eq!(validate_new_password_length(&"ế".repeat(128)), Ok(()));
        assert_eq!(
            validate_new_password_length(&"ế".repeat(129)),
            Err(AuthError::InvalidPasswordLength)
        );
    }
}
