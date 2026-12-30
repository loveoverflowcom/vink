//! Product's side of the tab's session: the account projection, Product policy and copy.
//!
//! The mechanics (one owner, generations, stale-check fencing, the auth write lane, refusal
//! classification, the auth client and tab signal) live in [`vink_web_auth`]. Product keeps
//! what only it decides: which account fields ride in the session answer, when profile,
//! appearance and notification reads are fenced, whether typed text survives a session change,
//! and every word the person reads.
//!
//! Nothing here is stored: no credential, address or code reaches browser storage or SSR.

use vink_web_auth::{AppScope, AuthConfig, ChannelNamespace, Projection, Settlement};
pub use vink_web_auth::{AuthError, CheckTicket, Millis};

use crate::contract::CurrentAccount;

/// Product's explicit surface scope and the tab channel already used by open Product tabs.
pub const AUTH: AuthConfig = AuthConfig {
    app_scope: AppScope::new("vink-product"),
    channel: ChannelNamespace::new("vink-session"),
};

/// The account rides in the same `GET /auth/session` answer as the auth facts (#492). A new
/// notification scope for the same principal is a new private generation.
impl Projection for CurrentAccount {
    fn principal_id(&self) -> &str {
        &self.principal_id
    }

    fn private_fence(&self) -> Option<&str> {
        self.notification_scope.as_deref()
    }
}

/// What the page may assume about the session.
pub type Standing = vink_web_auth::Standing<CurrentAccount>;
/// One answer of the server about the presented session.
pub type Observation = vink_web_auth::Observation<CurrentAccount>;

/// The tab's owner: the shared mechanics plus Product's appearance re-check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOwner {
    core: vink_web_auth::SessionOwner<CurrentAccount>,
    appearance_needs_check: bool,
}

impl Default for SessionOwner {
    fn default() -> Self {
        Self {
            core: vink_web_auth::SessionOwner::new(AUTH.app_scope),
            appearance_needs_check: false,
        }
    }
}

impl SessionOwner {
    #[cfg(test)]
    fn core(&self) -> &vink_web_auth::SessionOwner<CurrentAccount> {
        &self.core
    }

    #[cfg(feature = "browser")]
    pub(crate) fn is_latest(&self, ticket: CheckTicket) -> bool {
        self.core.is_latest(ticket)
    }

    pub fn standing(&self) -> &Standing {
        self.core.standing()
    }

    pub fn generation(&self) -> u64 {
        self.core.generation()
    }

    pub fn principal(&self) -> Option<&str> {
        self.core.principal()
    }

    /// Scope of viewer-private state (own comments, endorsements): principal and generation.
    pub fn scope(&self) -> Option<String> {
        self.core.scope()
    }

    pub(crate) fn private_scope_fenced(&self) -> bool {
        self.core.private_scope_fenced()
    }

    /// Profile forms stop applying private answers as soon as a cookie change is signalled.
    pub(crate) fn profile_scope(&self) -> Option<String> {
        if self.core.private_scope_fenced() {
            return None;
        }
        self.core.scope()
    }

    /// Appearance requires a verified active account, even when other UI retains standing.
    pub(crate) fn appearance_principal(&self) -> Option<&str> {
        if self.core.private_scope_fenced() || self.appearance_needs_check {
            return None;
        }
        self.core.principal()
    }

    #[cfg(feature = "browser")]
    pub(crate) fn recheck_appearance(&mut self) {
        self.appearance_needs_check = true;
    }

    pub(crate) fn notification_scope(&self) -> Option<String> {
        if self.core.private_scope_fenced() {
            return None;
        }
        self.core
            .projection()
            .and_then(|account| account.notification_scope.clone())
    }

    #[cfg(any(test, feature = "browser"))]
    pub(crate) fn expect_session_change(&mut self) {
        self.core.expect_session_change();
    }

    pub fn begin_check(&mut self) -> CheckTicket {
        self.core.begin_check()
    }

    /// Applies the newest check's answer. Returns whether the confirmed private scope changed.
    pub fn settle(&mut self, ticket: CheckTicket, observation: Observation) -> bool {
        match self.core.settle(ticket, observation) {
            Settlement::Stale => false,
            Settlement::Kept => {
                self.appearance_needs_check = true;
                false
            }
            Settlement::Confirmed { changed } => {
                self.appearance_needs_check = false;
                changed
            }
        }
    }
}

/// Whether text typed on a page may stay there when the session changes. `typed_as` is the last
/// principal confirmed while the page was open (`None`: only ever a guest).
///
/// Text stays for the same person: a guest who signs in, a session that ends, the same account
/// signing back in. It never crosses to another account, also not through a signed-out moment.
pub fn text_survives(typed_as: Option<&str>, now: Option<&str>) -> bool {
    typed_as.is_none() || now.is_none() || typed_as == now
}

/// Product copy for an auth refusal.
pub trait AuthCopy {
    /// What the person can do next, in their language. Never echoes server text.
    fn message(&self) -> String;
}

impl AuthCopy for AuthError {
    /// What the person can do next, in their language. Never echoes server text.
    fn message(&self) -> String {
        match self {
            Self::InvalidCredentials => "Email hoặc mật khẩu không đúng.".into(),
            Self::InvalidUsername => {
                "Thông tin xác thực chưa hợp lệ. Hãy kiểm tra rồi thử lại.".into()
            }
            Self::InvalidPasswordLength => "Mật khẩu cần 10–128 ký tự.".into(),
            Self::InvalidPassword => {
                "Mật khẩu này quá phổ biến hoặc dễ đoán. Hãy chọn một cụm từ khác.".into()
            }
            Self::UsernameTaken => "Không thể hoàn tất yêu cầu. Hãy thử lại.".into(),
            Self::AlreadySignedIn => "Bạn đang có một phiên đăng nhập. Hãy kiểm tra tài khoản hiện tại.".into(),
            Self::Forbidden => "Vink chưa thể thực hiện thao tác này.".into(),
            Self::InvalidEmail => "Địa chỉ email chưa đúng. Hãy kiểm tra rồi thử lại.".into(),
            Self::InvalidCode => "Mã gồm đúng 6 chữ số trong thư.".into(),
            Self::CodeRejected => "Mã chưa đúng. Hãy kiểm tra thư và nhập lại.".into(),
            Self::RecoveryContextChanged => "Yêu cầu đã thay đổi trên trình duyệt này. Hãy bắt đầu lại.".into(),
            Self::ChallengeClosed => {
                "Mã đã hết hạn hoặc không còn dùng được. Hãy xin mã mới.".into()
            }
            Self::RegistrationSessionExpired => {
                "Phiên xác minh không còn hiệu lực. Thông tin vừa nhập vẫn được giữ."
                    .into()
            }
            Self::EmailAlreadyRegistered => {
                "Email này đã có tài khoản trên Vink. Hãy đăng nhập bằng mật khẩu hoặc mã email."
                    .into()
            }
            Self::GoogleAlreadyLinked => {
                "Tài khoản Vink này đã liên kết với một tài khoản Google khác. Hãy đăng nhập bằng mật khẩu hoặc mã email."
                    .into()
            }
            Self::AccountDisabled => {
                "Tài khoản đang bị khóa đăng nhập. Hãy liên hệ Vink để được hỗ trợ."
                    .into()
            }
            Self::Suspended => {
                "Tài khoản đang bị tạm khóa trên Vink nên chưa thể đăng nhập.".into()
            }
            Self::RateLimited {
                retry_after_seconds: Some(seconds),
            } => format!(
                "Có quá nhiều yêu cầu. Hãy thử lại sau {}.",
                wait_text(*seconds)
            ),
            Self::RateLimited {
                retry_after_seconds: None,
            } => "Có quá nhiều yêu cầu. Hãy chờ ít phút rồi thử lại.".into(),
            Self::NotOpen => "Vink chưa mở đăng nhập.".into(),
            Self::Unavailable => {
                "Dịch vụ đăng nhập tạm thời chưa phản hồi. Chữ bạn đã nhập được giữ; hãy thử lại sau ít phút."
                    .into()
            }
            Self::Unauthenticated => "Phiên đăng nhập đã kết thúc. Hãy đăng nhập lại.".into(),
            Self::InvalidPenName => {
                "Bút danh cần từ 1 đến 80 ký tự và không chỉ gồm khoảng trắng.".into()
            }
            Self::Network => "Chưa nhận được phản hồi từ máy chủ. Hãy kiểm tra kết nối rồi thử lại.".into(),
            Self::Unexpected { .. } => "Có lỗi chưa xác định. Hãy thử lại.".into(),
        }
    }
}

/// "45 giây", "2 phút": rounded up, so the person never retries a moment too early.
pub fn wait_text(seconds: u32) -> String {
    if seconds < 60 {
        format!("{} giây", seconds.max(1))
    } else {
        format!("{} phút", seconds.div_ceil(60))
    }
}

/// The client's own minimum gap between two code requests; the server's limits still apply.
pub const RESEND_COOLDOWN_MS: Millis = 60_000;

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: &str) -> CurrentAccount {
        CurrentAccount {
            moderation: None,
            notification_scope: None,
            web_push_available: false,
            account_kind: None,
            avatar: None,
            principal_id: id.into(),
            display_name: format!("Bút danh {id}"),
        }
    }

    fn settle(owner: &mut SessionOwner, observation: Observation) -> bool {
        let ticket = owner.begin_check();
        owner.settle(ticket, observation)
    }

    #[test]
    fn same_principal_with_a_new_notification_scope_advances_the_private_generation() {
        let mut owner = SessionOwner::default();
        let mut first = account("author");
        first.notification_scope = Some("credential-a".into());
        settle(&mut owner, Observation::Active(first));
        let generation = owner.generation();
        let mut new = account("author");
        new.notification_scope = Some("credential-b".into());
        assert!(settle(&mut owner, Observation::Active(new)));
        assert_eq!(owner.generation(), generation + 1);
        assert_eq!(owner.notification_scope().as_deref(), Some("credential-b"));
        assert_eq!(owner.core().app_scope(), AUTH.app_scope);
    }

    #[test]
    fn profile_scope_is_fenced_during_unavailable_session_readback() {
        let mut owner = SessionOwner::default();
        settle(&mut owner, Observation::Active(account("a")));
        assert_eq!(owner.profile_scope().as_deref(), Some("a/0"));
        owner.expect_session_change();
        assert_eq!(owner.profile_scope(), None);
        assert_eq!(owner.notification_scope(), None);
        settle(&mut owner, Observation::Unavailable);
        assert_eq!(owner.profile_scope(), None);
        settle(&mut owner, Observation::Active(account("a")));
        assert_eq!(owner.profile_scope().as_deref(), Some("a/1"));
    }

    #[test]
    fn appearance_requires_the_latest_confirmed_active_account() {
        let mut owner = SessionOwner::default();
        assert_eq!(owner.appearance_principal(), None);
        settle(&mut owner, Observation::NeedsPrincipal);
        assert_eq!(owner.appearance_principal(), None);
        settle(&mut owner, Observation::Active(account("a")));
        assert_eq!(owner.appearance_principal(), Some("a"));

        let stale = owner.begin_check();
        assert!(!settle(&mut owner, Observation::Unavailable));
        assert_eq!(owner.principal(), Some("a"));
        assert_eq!(owner.appearance_principal(), None);
        owner.settle(stale, Observation::Active(account("a")));
        assert_eq!(owner.appearance_principal(), None);

        settle(&mut owner, Observation::Active(account("a")));
        assert_eq!(owner.appearance_principal(), Some("a"));
        owner.expect_session_change();
        assert_eq!(owner.appearance_principal(), None);
        settle(&mut owner, Observation::Unavailable);
        assert_eq!(owner.appearance_principal(), None);
        settle(&mut owner, Observation::Active(account("b")));
        assert_eq!(owner.appearance_principal(), Some("b"));
        settle(&mut owner, Observation::Suspended);
        assert_eq!(owner.appearance_principal(), None);
        settle(&mut owner, Observation::Anonymous);
        assert_eq!(owner.appearance_principal(), None);
        settle(&mut owner, Observation::Active(account("a")));
        assert_eq!(owner.appearance_principal(), Some("a"));
    }

    #[test]
    fn auth_web_typed_text_stays_with_its_person_and_never_reaches_another_account() {
        assert!(text_survives(None, Some("a")), "a guest signs in");
        assert!(text_survives(Some("a"), None), "the session ends");
        assert!(
            text_survives(Some("a"), Some("a")),
            "the same account returns"
        );
        assert!(
            !text_survives(Some("a"), Some("b")),
            "A → B, also after a signed-out moment"
        );
        assert!(text_survives(None, None));
    }

    #[test]
    fn every_auth_refusal_has_product_copy_and_waits_round_up() {
        for error in [
            AuthError::InvalidCredentials,
            AuthError::Forbidden,
            AuthError::Suspended,
            AuthError::AccountDisabled,
            AuthError::RateLimited {
                retry_after_seconds: Some(61),
            },
            AuthError::RateLimited {
                retry_after_seconds: None,
            },
            AuthError::Unavailable,
            AuthError::Network,
            AuthError::Unexpected { status: 500 },
        ] {
            assert!(!error.message().is_empty(), "{error:?}");
        }
        assert!(
            AuthError::RateLimited {
                retry_after_seconds: Some(61)
            }
            .message()
            .contains("2 phút")
        );
        assert_eq!(wait_text(0), "1 giây");
        assert_eq!(wait_text(59), "59 giây");
        assert_eq!(wait_text(61), "2 phút");
    }

    const FORBIDDEN_LEGACY_USERNAME: &str = concat!("tên ", "đăng nhập");

    fn find_forbidden_legacy_username(relative_path: &str, contents: &str) -> Vec<usize> {
        if relative_path == "src/pages/legal.rs" {
            return Vec::new();
        }
        contents
            .lines()
            .enumerate()
            .filter_map(|(index, line)| {
                line.to_lowercase()
                    .contains(FORBIDDEN_LEGACY_USERNAME)
                    .then_some(index + 1)
            })
            .collect()
    }

    fn collect_rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect_rs_files(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }

    #[test]
    fn vink_web_ui_mentions_legacy_username_only_in_privacy_page() {
        // Negative control: adding the phrase anywhere outside legal.rs must be caught.
        assert_eq!(
            find_forbidden_legacy_username(
                "src/account/forms.rs",
                &format!("let label = \"{}\";", FORBIDDEN_LEGACY_USERNAME),
            ),
            vec![1]
        );
        assert!(
            find_forbidden_legacy_username(
                "src/pages/legal.rs",
                FORBIDDEN_LEGACY_USERNAME,
            )
            .is_empty()
        );

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let legal = std::fs::read_to_string(root.join("src/pages/legal.rs")).unwrap();
        assert!(
            legal.to_lowercase().contains(FORBIDDEN_LEGACY_USERNAME),
            "Privacy page must keep the legacy phrase until #1360"
        );

        let mut files = Vec::new();
        collect_rs_files(&root.join("src"), &mut files);
        let mut violations = Vec::new();
        for file in files {
            let relative = file
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let contents = std::fs::read_to_string(&file).unwrap();
            for line in find_forbidden_legacy_username(&relative, &contents) {
                violations.push(format!("{relative}:{line}"));
            }
        }
        assert!(
            violations.is_empty(),
            "Found forbidden legacy phrase outside src/pages/legal.rs: {violations:?}"
        );

        for error in [
            AuthError::InvalidCredentials,
            AuthError::InvalidUsername,
            AuthError::InvalidPassword,
            AuthError::InvalidPasswordLength,
            AuthError::UsernameTaken,
            AuthError::AlreadySignedIn,
            AuthError::Forbidden,
            AuthError::InvalidEmail,
            AuthError::InvalidCode,
            AuthError::CodeRejected,
            AuthError::ChallengeClosed,
            AuthError::RegistrationSessionExpired,
            AuthError::EmailAlreadyRegistered,
            AuthError::GoogleAlreadyLinked,
            AuthError::RecoveryContextChanged,
            AuthError::AccountDisabled,
            AuthError::Suspended,
            AuthError::RateLimited {
                retry_after_seconds: Some(42),
            },
            AuthError::RateLimited {
                retry_after_seconds: None,
            },
            AuthError::NotOpen,
            AuthError::Unavailable,
            AuthError::Unauthenticated,
            AuthError::InvalidPenName,
            AuthError::Network,
            AuthError::Unexpected { status: 500 },
        ] {
            assert!(
                !error
                    .message()
                    .to_lowercase()
                    .contains(FORBIDDEN_LEGACY_USERNAME),
                "{error:?}: {}",
                error.message()
            );
        }
    }
}
