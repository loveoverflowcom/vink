//! The reactive session owner of the tab and the account region of “Tôi”.
//! The shell provides one owner; the views and forms render its server-confirmed facts.

#[cfg(feature = "browser")]
mod browser;
mod flow;
mod forms;

use leptos::prelude::*;
use vink_ui::{
    ActionState, BackLink, Button, ButtonVariant, Heading, HeadingLevel, Icon, IconName, IconSize,
    Link, LinkVariant, TextTone, TypeRole,
};

use crate::contract::{
    DeletionProof, PasswordCredentials, RecoveryProof, Registration, VerifiedEmail,
};
use crate::session::{AuthError, Millis, SessionOwner, Standing};

#[cfg(feature = "browser")]
pub(crate) use browser::strip_google_query;
use flow::{AuthGate, Operation};
#[cfg(feature = "browser")]
pub(crate) use forms::DeletionStage;
use forms::{AuthHeading, EmailSettings, GuestAuth, PenName, SignOut, SignedInSettings};

/// The mounted /me page owns the one-shot navigation intent, never session authority.
#[cfg(feature = "browser")]
#[derive(Clone, Copy)]
pub(crate) struct ReturnAfterAuth(pub StoredValue<bool>);

// Auth inputs exist only in the mounted form and the request that consumes them.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
enum Command {
    Login(PasswordCredentials),
    Register(Registration),
    GoogleStart(Option<String>),
    GoogleLinkComplete(String),
    GoogleCancel,
    RequestEmailCode(String),
    EmailCode(String),
    RequestRegistrationCode(String),
    VerifyRegistrationCode(String),
    RevokeRegistrationSession,
    PenName(String),
    RequestRecovery(String, Option<String>),
    CompleteRecovery(RecoveryProof),
    RecoveryStatus(String, String),
    StartDeletion(String),
    ConfirmDeletion(DeletionProof),
    DeletionStatus(String),
    SignOut,
}

impl Command {
    fn operation(&self) -> Operation {
        match self {
            Self::Login(_) => Operation::PasswordLogin,
            Self::Register(_) => Operation::PasswordRegister,
            Self::GoogleStart(_) => Operation::GoogleStart,
            Self::GoogleLinkComplete(_) => Operation::GoogleLinkComplete,
            Self::GoogleCancel => Operation::GoogleCancel,
            Self::RequestEmailCode(_) => Operation::EmailChallenge,
            Self::EmailCode(_) => Operation::EmailCode,
            Self::RequestRegistrationCode(_) => Operation::RegistrationChallenge,
            Self::VerifyRegistrationCode(_) => Operation::RegistrationVerify,
            Self::RevokeRegistrationSession => Operation::RegistrationRevoke,
            Self::PenName(_) => Operation::PenName,
            Self::RequestRecovery(..) => Operation::RecoveryChallenge,
            Self::CompleteRecovery(_) => Operation::CompleteRecovery,
            Self::RecoveryStatus(..) => Operation::RecoveryStatus,
            Self::StartDeletion(_) => Operation::DeletionChallenge,
            Self::ConfirmDeletion(_) => Operation::ConfirmDeletion,
            Self::DeletionStatus(_) => Operation::DeletionStatus,
            Self::SignOut => Operation::SignOut,
        }
    }
}

#[cfg_attr(not(feature = "browser"), allow(dead_code))]
enum Reply {
    Done,
    GoogleStarted(String),
    Challenge(Millis),
    RegistrationVerified {
        expires: Millis,
        masked_email: String,
    },
    RegistrationRequired {
        expires: Millis,
        masked_email: String,
    },
    RecoveryChallenge(String, Millis),
    RecoveryReceipt(bool),
    DeletionChallenge(String),
    Deletion(forms::DeletionStage),
}

#[cfg_attr(not(feature = "browser"), allow(dead_code))]
#[derive(Clone, Copy)]
pub(crate) struct Session {
    owner: RwSignal<SessionOwner>,
    auth: RwSignal<AuthGate>,
    checking: RwSignal<bool>,
    background: RwSignal<bool>,
    google_available: RwSignal<bool>,
    #[cfg(feature = "browser")]
    cookie_epoch: RwSignal<u64>,
    epoch: Memo<u64>,
    pub(crate) standing: Memo<Standing>,
    pub(crate) principal: Memo<Option<String>>,
    /// Scope of viewer-private state. Its format remains principal/generation.
    pub(crate) scope: Memo<Option<String>>,
    pub(crate) profile_scope: Memo<Option<String>>,
    pub(crate) appearance_principal: Memo<Option<String>>,
    pub(crate) notification_scope: Memo<Option<String>>,
}

impl Session {
    pub(crate) fn provide() -> Self {
        let owner = RwSignal::new(SessionOwner::default());
        let auth = RwSignal::new(AuthGate::default());
        let this = Self {
            owner,
            auth,
            checking: RwSignal::new(false),
            background: RwSignal::new(false),
            google_available: RwSignal::new(false),
            #[cfg(feature = "browser")]
            cookie_epoch: RwSignal::new(0),
            epoch: Memo::new(move |_| auth.with(AuthGate::epoch)),
            standing: Memo::new(move |_| owner.with(|o| o.standing().clone())),
            principal: Memo::new(move |_| owner.with(|o| o.principal().map(str::to_owned))),
            scope: Memo::new(move |_| owner.with(SessionOwner::scope)),
            profile_scope: Memo::new(move |_| owner.with(SessionOwner::profile_scope)),
            appearance_principal: Memo::new(move |_| {
                owner.with(|owner| owner.appearance_principal().map(str::to_owned))
            }),
            notification_scope: Memo::new(move |_| owner.with(SessionOwner::notification_scope)),
        };
        provide_context(this);
        #[cfg(feature = "browser")]
        browser::watch(this);
        this
    }

    pub(crate) fn current() -> Self {
        expect_context()
    }

    pub(crate) fn refresh(self) {
        #[cfg(feature = "browser")]
        browser::refresh(self);
    }

    #[cfg(feature = "browser")]
    pub(crate) fn fence_profile(self) {
        self.suspend_private_scope();
        self.refresh();
    }

    #[cfg(feature = "browser")]
    pub(crate) fn suspend_private_scope(self) {
        self.owner.update(SessionOwner::expect_session_change);
    }

    pub(crate) fn private_scope_fenced(self) -> bool {
        self.owner.with(SessionOwner::private_scope_fenced)
    }

    pub(crate) fn checking(self) -> bool {
        self.checking.get()
    }

    pub(crate) fn google_available(self) -> bool {
        self.google_available.get() && matches!(self.standing.get(), Standing::Anonymous)
    }

    /// A real auth action or a cross-tab session signal invalidates visits immediately,
    /// even while the follow-up session read is pending.
    #[cfg(feature = "browser")]
    fn note_cookie_change(self) {
        self.cookie_epoch.update(|epoch| *epoch += 1);
        self.suspend_private_scope();
    }

    #[cfg(feature = "browser")]
    pub(crate) fn cookie_epoch(self) -> RwSignal<u64> {
        self.cookie_epoch
    }

    #[cfg(feature = "browser")]
    pub(crate) fn settled_authority(self) -> crate::work_view::AuthoritySnapshot {
        use crate::session::Standing;
        use crate::work_view::{AuthorityKind, AuthoritySnapshot};

        self.owner.with(|owner| match owner.standing() {
            Standing::Unknown | Standing::Unavailable => AuthoritySnapshot::Unsettled,
            Standing::Anonymous => AuthoritySnapshot::Settled {
                generation: owner.generation(),
                principal_id: None,
                kind: AuthorityKind::Anonymous,
            },
            Standing::NeedsPrincipal => AuthoritySnapshot::Settled {
                generation: owner.generation(),
                principal_id: None,
                kind: AuthorityKind::NeedsPrincipal,
            },
            Standing::Suspended => AuthoritySnapshot::Settled {
                generation: owner.generation(),
                principal_id: None,
                kind: AuthorityKind::Suspended,
            },
            Standing::Active(account) => AuthoritySnapshot::Settled {
                generation: owner.generation(),
                principal_id: Some(account.principal_id.clone()),
                kind: AuthorityKind::Active,
            },
        })
    }

    fn dispatch(
        self,
        epoch: u64,
        command: Command,
        complete: impl FnOnce(Result<Reply, AuthError>) + 'static,
    ) {
        self.dispatch_on_start(epoch, command, || {}, complete);
    }

    fn dispatch_on_start(
        self,
        epoch: u64,
        command: Command,
        started: impl FnOnce(),
        complete: impl FnOnce(Result<Reply, AuthError>) + 'static,
    ) {
        #[cfg(feature = "browser")]
        browser::dispatch(self, epoch, command, started, complete);
        #[cfg(not(feature = "browser"))]
        let _ = (epoch, command.operation(), started, complete);
    }

    fn verified_email(
        self,
        scope: String,
        epoch: u64,
        live: impl Fn() -> bool + 'static,
        complete: impl FnOnce(Result<VerifiedEmail, AuthError>) + 'static,
    ) {
        #[cfg(feature = "browser")]
        browser::verified_email(self, scope, epoch, live, complete);
        #[cfg(not(feature = "browser"))]
        let _ = (scope, epoch, live, complete);
    }

    fn check_action(self) -> ActionState {
        if !self.checking.get() {
            ActionState::Enabled
        } else if self.background.get() {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::pending("Đang kiểm tra phiên…")
        }
    }

    fn retry_wait(self, operation: Operation, now: ReadSignal<Millis>) -> Signal<Option<u32>> {
        Signal::derive(move || self.auth.with(|gate| gate.wait(operation, now.get())))
    }

    fn action(self, operation: Operation, now: ReadSignal<Millis>) -> Signal<ActionState> {
        Signal::derive(move || {
            self.auth.with(|gate| {
                if gate.active() == Some(operation) {
                    ActionState::pending(operation.status())
                } else if gate.active().is_some() {
                    ActionState::disabled("Vui lòng đợi thao tác trước hoàn tất.")
                } else if self.checking.get() {
                    ActionState::Disabled { reason: None }
                } else if gate.needs_check() {
                    ActionState::disabled("Hãy kiểm tra phiên đăng nhập để tiếp tục.")
                } else if let Some(seconds) = gate.wait(operation, now.get()) {
                    let verb = if matches!(
                        operation,
                        Operation::EmailChallenge | Operation::RegistrationChallenge
                    ) {
                        "gửi lại"
                    } else {
                        "thử lại"
                    };
                    ActionState::disabled(format!(
                        "Có thể {verb} sau {}.",
                        crate::session::wait_text(seconds)
                    ))
                } else {
                    ActionState::Enabled
                }
            })
        })
    }
}

fn summary(standing: &Standing) -> String {
    match standing {
        Standing::Unknown => "Đang kiểm tra phiên đăng nhập…".into(),
        Standing::Anonymous => "Bạn chưa đăng nhập.".into(),
        Standing::NeedsPrincipal => "Hãy đặt bút danh để bắt đầu.".into(),
        Standing::Suspended => "Tài khoản đang bị tạm khóa trên Vink.".into(),
        Standing::Active(account) => account.display_name.clone(),
        Standing::Unavailable => "Chưa kiểm tra được phiên đăng nhập.".into(),
    }
}

pub(crate) fn standing_id(standing: &Standing) -> &'static str {
    match standing {
        Standing::Unknown => "unknown",
        Standing::Anonymous => "anonymous",
        Standing::NeedsPrincipal => "needs_principal",
        Standing::Suspended => "suspended",
        Standing::Active(_) => "active",
        Standing::Unavailable => "unavailable",
    }
}

#[component]
pub(crate) fn UnavailableSession(id: &'static str) -> impl IntoView {
    let session = Session::current();
    view! {
        <p role="status">"Chưa kiểm tra được phiên đăng nhập."</p>
        <Button id variant=ButtonVariant::Tonal leading=IconName::Refresh
            state=Signal::derive(move || session.check_action())
            on_press=move |_| session.refresh()>"Kiểm tra lại"</Button>
    }
}

#[component]
fn SessionRetry() -> impl IntoView {
    let session = Session::current();
    move || {
        (session.standing.get() != Standing::Unavailable
            && session.auth.with(AuthGate::needs_check)
            && !session.checking.get())
        .then(|| {
            view! {
                <p role="status">"Chưa kiểm tra được phiên đăng nhập."</p>
                <Button id="auth-session-retry" variant=ButtonVariant::Tonal
                    on_press=move |_| session.refresh()>"Kiểm tra lại phiên"</Button>
            }
        })
    }
}

/// Only presentation varies by host; AuthGate and all input owners are shared. The Reader
/// names why it asks (“Đăng nhập để nhận xét” / “Đăng nhập để lưu bài”) and may add a lead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReaderPresentation {
    pub(crate) title: &'static str,
    pub(crate) lead: Option<&'static str>,
}

pub(crate) const SIGN_IN_CLOSED_MESSAGE: &str =
    "Vink chưa mở đăng nhập. Bạn vẫn có thể đọc các tác phẩm công khai.";

/// Mount once in the current host. The host supplies layout and post-auth navigation, never
/// standing or credentials. The existing form owners are disposed on a mode/epoch change.
#[component]
pub(crate) fn AuthEntry(#[prop(optional)] reader: Option<ReaderPresentation>) -> impl IntoView {
    let is_reader = reader.is_some();
    if let Some(presentation) = reader {
        provide_context(presentation);
    }
    let session = Session::current();
    let open = crate::api::sign_in_open();
    let card_id = (!is_reader).then_some("auth-card");
    move || {
        let epoch = session.epoch.get();
        let body = match session.standing.get() {
            Standing::Anonymous if !open => view! {
                <AuthHeading title="Đăng nhập" />
                <p id="sign-in-closed" class="vk-muted">{SIGN_IN_CLOSED_MESSAGE}</p>
            }
            .into_any(),
            Standing::Anonymous => view! { <GuestAuth epoch /> }.into_any(),
            Standing::NeedsPrincipal => {
                let focus = forms::focus_within(
                    "#password-login, #password-register, #sign-in-code, #google-confirm-form",
                );
                view! { <PenName epoch focus /> }.into_any()
            }
            _ => return None,
        };
        Some(
            view! { <div id=card_id class="vk-auth-entry grid [min-inline-size:0] wrap-anywhere">{body}<SessionRetry /></div> },
        )
    }
}

pub(crate) const ACCOUNT_DELETION_HREF: &str = crate::routes::SETTINGS_ACCOUNT_DELETE_PATH;
pub(crate) const SETTINGS_HREF: &str = crate::routes::SETTINGS_PATH;
pub(crate) const SAVED_HREF: &str = crate::routes::ME_SAVED_PATH;
pub(crate) const ACCOUNT_MANAGEMENT_HREF: &str = crate::routes::SETTINGS_ACCOUNT_PATH;

/// Deletion and management modes are real-account surfaces; the local identity fixture has neither.
pub(crate) fn account_deletion_available() -> bool {
    crate::api::local_discussion_fixture_scope().is_none()
}

/// One explicit mode of Tài khoản, independent of AuthEntry and of the session standing.
#[component]
pub(crate) fn AccountDeletionPage() -> impl IntoView {
    let session = Session::current();
    // An active member came from Quản lý tài khoản; a guest or suspended account from Tài khoản.
    let managed = Memo::new(move |_| matches!(session.standing.get(), Standing::Active(_)));
    view! {
        <div id="page-account-deletion" class="vk-account grid min-w-0 gap-vk-4">
            <div>{move || if managed.get() {
                view! { <BackLink href="/settings/account#account-deletion-link" label="Quản lý tài khoản"
                    attr:id="account-deletion-back" attr:data-profile-return="true" /> }.into_any()
            } else {
                view! { <BackLink href=crate::routes::ME_PATH label="Tài khoản" /> }.into_any()
            }}</div>
            <h1 id="account-deletion-title" class="vk-ui-type-title" tabindex="-1">"Quản lý xóa tài khoản"</h1>
            <p>"Bạn có thể yêu cầu xóa tài khoản bằng mật khẩu hoặc mã gửi đến email đã xác minh."</p>
            <div id="account-session" class="vk-account-session" data-standing=move || session.standing.with(standing_id)>
                <forms::AccountDeletion />
                <Show when=move || session.standing.get() == Standing::Unavailable>
                    <Button variant=ButtonVariant::Tonal on_press=move |_| session.refresh()>"Kiểm tra lại"</Button>
                </Show>
            </div>
            <noscript><p class="vk-muted">"Xóa tài khoản cần JavaScript."</p></noscript>
        </div>
    }
}

/// A future capability shown honestly: no control, no request and no invented state.
/// The row recedes behind the real settings so the group still reads as finished.
#[component]
fn UnsupportedSetting(id: &'static str, icon: IconName, label: &'static str) -> impl IntoView {
    view! {
        <div id=id class="vk-account-setting-row vk-account-setting-row--unsupported" data-supported="false">
            <Icon name=icon size=IconSize::Small />
            <span class="vk-account-setting-label">{label}</span>
            <span class="vk-account-setting-badge flex-none">"Sắp ra mắt"</span>
        </div>
    }
}

/// “Quản lý tài khoản”: sign-in facts and the account's data. Only deletion acts for real here.
#[component]
pub(crate) fn AccountManagementPage() -> impl IntoView {
    let session = Session::current();
    let standing = session.standing;
    view! {
        <div id="page-account-management" class="vk-account grid min-w-0 gap-vk-4">
            <div><BackLink href="/settings#account-management-link" label="Cài đặt"
                attr:id="account-management-back" attr:data-profile-return="true" /></div>
            <div class="vk-account-management-head grid min-w-0 gap-vk-1">
                <h1 id="account-management-title" class="vk-ui-type-headline m-0 wrap-anywhere" tabindex="-1">"Quản lý tài khoản"</h1>
                <p class="vk-account-management-lead m-0">"Quản lý thông tin đăng nhập và dữ liệu cá nhân"</p>
            </div>
            <div id="account-session" class="vk-account-session vk-account-settings-enter" data-standing=move || standing.with(standing_id)>
                {move || {
                    match standing.get() {
                        Standing::Unknown => view! { <crate::ui::PendingRead label="Đang kiểm tra phiên…" /> }.into_any(),
                        Standing::Unavailable => view! {
                            <p role="status">"Chưa kiểm tra được phiên."</p>
                            <Button variant=ButtonVariant::Tonal on_press=move |_| session.refresh()>"Kiểm tra lại"</Button>
                        }.into_any(),
                        Standing::Active(_) => view! {
                            <section class="vk-account-settings grid w-full min-w-0 gap-vk-2" aria-labelledby="account-security-title">
                                <Heading id="account-security-title" level=HeadingLevel::H2 role=TypeRole::Label tone=TextTone::Muted>"Đăng nhập và bảo mật"</Heading>
                                <div class="vk-account-settings__list">
                                    <EmailSettings />
                                    <UnsupportedSetting id="account-sign-in-methods" icon=IconName::Key label="Phương thức đăng nhập" />
                                    <UnsupportedSetting id="account-devices" icon=IconName::Devices label="Thiết bị và phiên đăng nhập" />
                                    <UnsupportedSetting id="account-two-step" icon=IconName::VerifiedUser label="Xác thực hai bước" />
                                </div>
                            </section>
                            <section class="vk-account-settings grid w-full min-w-0 gap-vk-2" aria-labelledby="account-data-title">
                                <Heading id="account-data-title" level=HeadingLevel::H2 role=TypeRole::Label tone=TextTone::Muted>"Dữ liệu tài khoản"</Heading>
                                <div class="vk-account-settings__list">
                                    <UnsupportedSetting id="account-export" icon=IconName::Download label="Tải dữ liệu của bạn" />
                                </div>
                                // The only irreversible action gets its own block and states its consequence.
                                <div class="vk-account-settings__list vk-account-settings__list--danger">
                                    <Link attr:id="account-deletion-link" attr:data-profile-return="true"
                                        attr:class="vk-account-setting-row vk-account-setting-link vk-account-setting-link--danger"
                                        variant=LinkVariant::Standalone leading=IconName::DeleteOutline href=ACCOUNT_DELETION_HREF>
                                        <span class="vk-account-setting-label">"Xóa tài khoản"
                                            <span class="vk-account-setting-detail block">"Xóa vĩnh viễn tài khoản và dữ liệu liên quan"</span>
                                        </span>
                                        <span class="vk-account-setting-chevron"><Icon name=IconName::ExpandMore size=IconSize::Small /></span>
                                    </Link>
                                </div>
                            </section>
                        }.into_any(),
                        Standing::Anonymous | Standing::Suspended => view! {
                            <p class="vk-muted">"Hãy đăng nhập để quản lý tài khoản."</p>
                            <Link attr:id="account-management-help" variant=LinkVariant::Standalone href=ACCOUNT_DELETION_HREF attr:data-profile-return="true">
                                "Hỗ trợ quản lý tài khoản"
                            </Link>
                        }.into_any(),
                        Standing::NeedsPrincipal => view! {
                            <p class="vk-muted">"Hãy đặt bút danh trong Tài khoản để tiếp tục."</p>
                        }.into_any(),
                    }
                }}
                <SessionRetry />
            </div>
            <noscript><p class="vk-muted">"Quản lý tài khoản cần JavaScript."</p></noscript>
        </div>
    }
}

/// The identity, session entry and settings on “Tôi”.
#[component]
pub(crate) fn AccountHub(children: Children) -> impl IntoView {
    let session = Session::current();
    let standing = session.standing;
    let active = move || matches!(standing.get(), Standing::Active(_));
    let handle = || {
        #[cfg(feature = "browser")]
        return view! { <crate::pages::profile::OwnProfileLink /> };
    };
    let lifetime = session.epoch;
    let fixture = crate::api::local_discussion_fixture_scope().is_some();
    view! {
        <div id="page-account" class="vk-account grid gap-vk-4 min-w-0">
            <Show when=active fallback=|| view! {
                <h1 id="me-title" class="vk-ui-visually-hidden" tabindex="-1">"Tài khoản"</h1>
            }>
                <div class="vk-account-hero min-w-0 gap-vk-4 rounded-vk-xl bg-vk-surface-container-low p-vk-4">
                    <div class="vk-account-status grid min-w-0 items-center gap-vk-3">
                        <crate::appearance::AccountAvatar />
                        <div class="vk-account-identity min-w-0 wrap-anywhere">
                            <vink_ui::Heading id="me-title" level=vink_ui::HeadingLevel::H1
                                role=vink_ui::TypeRole::Title attr:tabindex="-1" class:vk-ui-identity-name=true>
                                {move || standing.with(summary)}
                            </vink_ui::Heading>
                            {handle()}
                        </div>
                    </div>
                    <Show when=move || session.profile_scope.with(Option::is_some)>
                        <crate::pages::profile::ProfileActions />
                    </Show>
                </div>
            </Show>
            // #1298: the mobile way in. Wider screens have it in the rail (CSS hides this row).
            <Show when=move || standing.with(crate::pages::moderation::can_review)>
                <a id="me-moderation-link" class="vk-mod-entry" href=crate::routes::MODERATION_PATH>
                    <Icon name=IconName::VerifiedUserOutline />
                    <span>"Kiểm duyệt"</span>
                    <Icon name=IconName::ArrowForward size=IconSize::Small />
                </a>
            </Show>
            {children()}
            <div id="account-session" class="vk-account-session w-full min-w-0" data-standing=move || standing.with(standing_id)>
                {crate::shell::language_trigger("language-mobile")}
                <AuthEntry />
                {move || {
                    // Rebuild sensitive forms on every auth change, even if two sessions have
                    // the same standing or principal. Quiet focus checks leave the DOM alone.
                    let epoch = lifetime.get();
                    match standing.get() {
                    Standing::Unknown => view! {
                        <div class="grid w-full justify-items-center">
                            <crate::ui::PendingRead label="Đang kiểm tra phiên…" />
                        </div>
                    }.into_any(),
                    Standing::Unavailable => view! { <UnavailableSession id="session-retry" /> }.into_any(),
                    Standing::Anonymous => ().into_any(),
                    // Signing out abandons onboarding; it is a page utility, not a form action.
                    Standing::NeedsPrincipal => view! {
                        <details class="vk-auth-exit">
                            <summary>"Tài khoản"</summary>
                            <SignOut epoch />
                        </details>
                    }.into_any(),
                    Standing::Suspended => view! {
                        <p role="status">"Tài khoản đang bị tạm khóa trên Vink."</p>
                        <p class="vk-muted">"Bạn vẫn có thể đọc các tác phẩm công khai. Hãy liên hệ Vink nếu cần được xem xét lại."</p>
                        <SignOut epoch />
                    }.into_any(),
                    Standing::Active(_) => view! {
                        <crate::pages::saved_profile::Library full=false />
                    }.into_any(),
                    }
                }}
                <Show when=move || !fixture && standing.get() == Standing::Suspended>
                    <Link attr:id="account-management-help" variant=LinkVariant::Standalone href=ACCOUNT_DELETION_HREF attr:data-profile-return="true">
                        "Hỗ trợ quản lý tài khoản"
                    </Link>
                </Show>
                <Show when=move || matches!(standing.get(), Standing::Suspended | Standing::Active(_))><SessionRetry /></Show>
                // Reader omits it: a reader writing a comment stays on the work.
                <Show when=move || matches!(standing.get(), Standing::Anonymous | Standing::NeedsPrincipal)>
                    <crate::pages::legal::AuthLegal />
                </Show>
            </div>
            <noscript><p class="vk-muted">"Đăng nhập cần JavaScript. Bạn vẫn có thể đọc các tác phẩm công khai."</p></noscript>
        </div>
    }
}

/// The Back label for a page that pushed Đã lưu; `None` keeps Tài khoản's own return.
fn origin_label(href: &str) -> Option<&'static str> {
    let path = href.split(['?', '#']).next().unwrap_or_default();
    let under = |root: &str| path == root || path.starts_with(&format!("{root}/"));
    if under(crate::routes::ME_PATH) || under(crate::routes::SETTINGS_PATH) {
        return None;
    }
    Some(if path.starts_with(crate::routes::WORK_PREFIX) {
        "Tác phẩm"
    } else if path == crate::routes::HOME_PATH {
        "Khám phá"
    } else if path.starts_with("/@") {
        "Hồ sơ"
    } else if under(crate::routes::DESK_PATH) {
        "Bàn viết"
    } else if under(crate::routes::NOTIFICATIONS_PATH) {
        "Thông báo"
    } else {
        "Trang trước"
    })
}

#[component]
pub(crate) fn LibraryPage(saved: bool) -> impl IntoView {
    let session = Session::current();
    let fixture = crate::api::local_discussion_fixture_scope().is_some();
    #[cfg(feature = "browser")]
    {
        let navigate = leptos_router::hooks::use_navigate();
        Effect::new(move |_| {
            if !session.checking()
                && matches!(
                    session.standing.get(),
                    Standing::Anonymous | Standing::NeedsPrincipal | Standing::Suspended
                )
            {
                navigate(
                    crate::routes::ME_PATH,
                    leptos_router::NavigateOptions {
                        replace: true,
                        ..Default::default()
                    },
                );
            }
        });
    }
    let (back, heading, title) = if saved {
        ("/me#saved-profile-link", "saved-heading", "Đã lưu")
    } else {
        ("/me#settings-link", "account-settings-title", "Cài đặt")
    };
    // Đã lưu opened from another page (Reader's “Mở Đã lưu”) pops back to that page instead
    // of pushing Tài khoản on top of it. Account entries keep their own return and focus.
    let origin = RwSignal::new(None::<String>);
    #[cfg(feature = "browser")]
    if saved {
        Effect::new(move |_| {
            // Leptos mounts the destination before committing its history entry.
            request_animation_frame(move || {
                if !origin.is_disposed()
                    && window().location().pathname().as_deref() == Ok(SAVED_HREF)
                {
                    origin.set(crate::profile_return::push_origin(|href| {
                        origin_label(href).is_some()
                    }));
                }
            });
        });
    }
    let back_link = move || {
        match origin.get() {
            Some(href) => {
                let label = origin_label(&href).unwrap_or("Trang trước");
                view! {
                    <BackLink attr:id="library-back" attr:data-pop-origin="true" href label />
                }
                .into_any()
            }
            None => view! { <BackLink attr:id="library-back" attr:data-profile-return="true" href=back label="Tài khoản" /> }.into_any(),
        }
    };
    view! {
        <div id="account-session" data-standing=move || session.standing.with(standing_id) class="grid min-w-0 gap-vk-6">
            <div>{back_link}</div>
            <Heading id=heading level=HeadingLevel::H1 role=TypeRole::Title attr:tabindex="-1">{title}</Heading>
            {move || {
                let epoch=session.epoch.get();
                match session.standing.get() {
                    Standing::Active(_) if saved => view! { <crate::pages::saved_profile::Library full=true /> }.into_any(),
                    Standing::Active(_) => view! { <SignedInSettings epoch fixture /> }.into_any(),
                    Standing::Unknown => view! { <crate::ui::PendingRead label="Đang kiểm tra phiên…" /> }.into_any(),
                    Standing::Unavailable => view! { <UnavailableSession id="session-retry" /> }.into_any(),
                    _ => view! { <Link variant=LinkVariant::Standalone href=crate::routes::ME_PATH>"Mở Tài khoản để tiếp tục"</Link> }.into_any(),
                }
            }}
        </div>
    }
}

#[component]
fn AccountAppearance() -> impl IntoView {
    view! {
        <section id="page-appearance" class="min-w-0" aria-labelledby="page-appearance-title">
            <h2 id="page-appearance-title" class="vk-ui-visually-hidden">"Giao diện"</h2>
            <div class="vk-account-settings__list">
                <crate::appearance::AppearanceChoices prefix="page" />
                {crate::shell::language_trigger("language-settings")}
            </div>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::CurrentAccount;

    #[test]
    fn saved_back_pops_only_to_pages_outside_the_account() {
        for href in [
            "/me",
            "/me#saved-profile-link",
            "/me/saved",
            "/settings",
            "/settings/account",
        ] {
            assert_eq!(origin_label(href), None, "{href}");
        }
        for (href, label) in [
            (
                "/w/0190a7c2-0000-7000-8000-000000000001/tieu-de",
                "Tác phẩm",
            ),
            ("/?mode=ranking", "Khám phá"),
            ("/@an", "Hồ sơ"),
            ("/desk/collections", "Bàn viết"),
            ("/notifications", "Thông báo"),
            ("/tags/tho", "Trang trước"),
            ("/messages", "Trang trước"),
        ] {
            assert_eq!(origin_label(href), Some(label), "{href}");
        }
    }

    #[test]
    fn account_summary_names_every_standing_without_inventing_an_identity() {
        let active = Standing::Active(CurrentAccount {
            moderation: None,
            notification_scope: None,
            web_push_available: false,
            account_kind: None,
            avatar: None,
            principal_id: "p".into(),
            display_name: "An Nhiên".into(),
        });
        assert_eq!(summary(&active), "An Nhiên");
        for (standing, id) in [
            (Standing::Unknown, "unknown"),
            (Standing::Anonymous, "anonymous"),
            (Standing::NeedsPrincipal, "needs_principal"),
            (Standing::Suspended, "suspended"),
            (Standing::Unavailable, "unavailable"),
            (active, "active"),
        ] {
            assert_eq!(standing_id(&standing), id);
            assert!(!summary(&standing).is_empty());
        }
    }
}
