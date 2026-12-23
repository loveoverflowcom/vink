//! Product's auth operations on the tab's one auth write lane ([`vink_web_auth::AuthLane`]).
//! The lane keeps a cookie-changing request until it completes, even when a form goes away;
//! Product adds only its operation copy, which operations touch the session, and the local
//! resend hint of code requests.

use crate::session::{AuthError, Millis, RESEND_COOLDOWN_MS};
use vink_web_auth::{AuthLane, LaneFinish, LaneTicket};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    PasswordLogin,
    PasswordRegister,
    GoogleStart,
    GoogleLinkComplete,
    GoogleCancel,
    EmailChallenge,
    EmailCode,
    RegistrationChallenge,
    RegistrationVerify,
    RegistrationRevoke,
    PenName,
    DeletionChallenge,
    RecoveryChallenge,
    CompleteRecovery,
    RecoveryStatus,
    ConfirmDeletion,
    DeletionStatus,
    SignOut,
}

#[cfg_attr(not(feature = "browser"), allow(dead_code))]
impl Operation {
    pub(super) fn status(self) -> &'static str {
        match self {
            Self::PasswordLogin => "Đang đăng nhập…",
            Self::PasswordRegister => "Đang tạo tài khoản…",
            Self::GoogleStart => "Đang mở Google…",
            Self::GoogleLinkComplete => "Đang xác minh mã…",
            Self::GoogleCancel => "Đang hủy lượt đăng nhập…",
            Self::EmailChallenge | Self::RegistrationChallenge => "Đang xin mã…",
            Self::EmailCode | Self::RegistrationVerify => "Đang xác minh mã…",
            Self::RegistrationRevoke => "Đang hủy phiên xác minh…",
            Self::PenName => "Đang lưu bút danh…",
            Self::RecoveryChallenge => "Đang xin mã…",
            Self::CompleteRecovery => "Đang đặt lại mật khẩu…",
            Self::RecoveryStatus => "Đang kiểm tra kết quả…",
            Self::DeletionChallenge => "Đang xin mã…",
            Self::ConfirmDeletion => "Đang xác minh yêu cầu xóa…",
            Self::DeletionStatus => "Đang kiểm tra kết quả…",
            Self::SignOut => "Đang đăng xuất…",
        }
    }

    pub(super) fn unavailable(self) -> &'static str {
        match self {
            Self::PasswordLogin | Self::PasswordRegister => {
                "Vink chưa mở đăng nhập và đăng ký bằng mật khẩu trên hệ thống này."
            }
            Self::GoogleStart | Self::GoogleLinkComplete => {
                "Google chưa phản hồi. Hãy thử lại hoặc đăng nhập bằng cách khác."
            }
            Self::GoogleCancel => "Chưa thể hủy lượt Google. Hãy thử lại.",
            Self::EmailChallenge | Self::EmailCode => {
                "Vink chưa mở đăng nhập bằng mã email trên hệ thống này."
            }
            Self::RegistrationChallenge | Self::RegistrationVerify | Self::RegistrationRevoke => {
                "Vink chưa mở đăng ký bằng email trên hệ thống này."
            }
            Self::DeletionChallenge | Self::ConfirmDeletion | Self::DeletionStatus => {
                "Tính năng xóa tài khoản hiện chưa khả dụng."
            }
            Self::RecoveryChallenge | Self::CompleteRecovery | Self::RecoveryStatus => {
                "Vink chưa mở đặt lại mật khẩu."
            }
            Self::PenName | Self::SignOut => "Thao tác này hiện chưa khả dụng.",
        }
    }

    /// A success or uncertain answer may already have changed the session (or its binding).
    pub(super) fn changes_session(self) -> bool {
        matches!(
            self,
            Self::PasswordLogin
                | Self::PasswordRegister
                | Self::GoogleLinkComplete
                | Self::EmailCode
                | Self::PenName
                | Self::CompleteRecovery
                | Self::ConfirmDeletion
                | Self::DeletionStatus
                | Self::SignOut
        )
    }

    pub(super) fn reread_session(self, error: Option<&AuthError>) -> bool {
        vink_web_auth::session_may_have_changed(self.changes_session(), error)
            || matches!(
                error,
                Some(AuthError::AlreadySignedIn | AuthError::Unauthenticated)
            )
            || (!matches!(
                self,
                Self::PasswordLogin
                    | Self::PasswordRegister
                    | Self::GoogleLinkComplete
                    | Self::EmailCode
                    | Self::EmailChallenge
            ) && matches!(
                error,
                Some(AuthError::Suspended | AuthError::AccountDisabled)
            ))
    }
}

pub(super) type Ticket = LaneTicket<Operation>;

#[cfg_attr(not(feature = "browser"), allow(dead_code))]
#[derive(Default)]
pub(super) struct AuthGate {
    lane: AuthLane<Operation>,
    // The local resend hint belongs to the current flow, so a different account doesn't
    // inherit it; the server's Retry-After (in the lane) does.
    resend_until: [Millis; 3],
}

#[cfg_attr(not(feature = "browser"), allow(dead_code))]
impl AuthGate {
    pub(super) fn epoch(&self) -> u64 {
        self.lane.epoch()
    }

    pub(super) fn active(&self) -> Option<Operation> {
        self.lane.active()
    }

    pub(super) fn needs_check(&self) -> bool {
        self.lane.needs_check()
    }

    pub(super) fn invalidate(&mut self, needs_check: bool) {
        self.lane.invalidate(needs_check);
        self.resend_until = [0; 3];
    }

    pub(super) fn require_check(&mut self) {
        self.lane.require_check();
    }

    pub(super) fn checked(&mut self) {
        self.lane.checked();
    }

    // End only the presentation hint. Retry-After lives in AuthLane.
    pub(super) fn forget_hint(&mut self, op: Operation) {
        match op {
            Operation::EmailChallenge => self.resend_until[0] = 0,
            Operation::RegistrationChallenge => self.resend_until[1] = 0,
            _ => {}
        }
    }

    fn hint(&self, op: Operation) -> Millis {
        match op {
            Operation::EmailChallenge => self.resend_until[0],
            Operation::RegistrationChallenge => self.resend_until[1],
            Operation::RecoveryChallenge => self.resend_until[2],
            _ => 0,
        }
    }

    pub(super) fn wait(&self, op: Operation, now: Millis) -> Option<u32> {
        self.lane.wait_with(op, now, self.hint(op))
    }

    pub(super) fn begin(&mut self, op: Operation, epoch: u64, now: Millis) -> Option<Ticket> {
        self.lane.begin(op, epoch, now, self.hint(op))
    }

    pub(super) fn owns(&self, ticket: Ticket) -> bool {
        self.lane.owns(ticket)
    }

    /// Ends the HTTP lane regardless of whether the initiating form still owns the result.
    pub(super) fn finish(
        &mut self,
        ticket: Ticket,
        error: Option<&AuthError>,
        now: Millis,
    ) -> bool {
        let LaneFinish::Ended { current } = self.lane.finish(ticket, error, now) else {
            return false;
        };
        if current {
            let slot = match ticket.operation() {
                Operation::EmailChallenge => Some(0),
                Operation::RegistrationChallenge => Some(1),
                Operation::RecoveryChallenge => Some(2),
                _ => None,
            };
            match (error, slot) {
                (None, Some(slot)) => self.resend_until[slot] = now + RESEND_COOLDOWN_MS,
                (Some(AuthError::ChallengeClosed), _) => match ticket.operation() {
                    Operation::EmailCode => self.resend_until[0] = 0,
                    Operation::PasswordRegister | Operation::RegistrationVerify => {
                        self.resend_until[1] = 0;
                    }
                    _ => {}
                },
                (Some(AuthError::RegistrationSessionExpired), _) => {
                    self.resend_until[1] = 0;
                }
                _ => {}
            }
        }
        current
    }
}

/// Everything before the query is fixed, so scheme, host, port, userinfo and path need no parsing.
const GOOGLE_AUTHORIZE: &str = "https://accounts.google.com/o/oauth2/v2/auth?";

/// Client-side allowlist for the Google authorize redirect (`google-sign-in.md` §6).
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
pub(super) fn valid_google_authorize_url(raw: &str) -> Option<&str> {
    let query = raw.strip_prefix(GOOGLE_AUTHORIZE)?;
    let plain = query.bytes().all(|b| b.is_ascii_graphic() && b != b'#');
    (plain && !query.is_empty()).then_some(raw)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AuthNoteTone {
    Info,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GoogleHint {
    Ok,
    Confirm,
    Cancelled,
    Closed,
    Unavailable,
    Unverified,
    Limited,
    Suspended,
    Disabled,
}

impl GoogleHint {
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    pub(super) fn parse(raw: &str) -> Option<Self> {
        match raw {
            "ok" => Some(Self::Ok),
            "confirm" => Some(Self::Confirm),
            "cancelled" => Some(Self::Cancelled),
            "closed" => Some(Self::Closed),
            "unavailable" => Some(Self::Unavailable),
            "unverified" => Some(Self::Unverified),
            "limited" => Some(Self::Limited),
            "suspended" => Some(Self::Suspended),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }

    pub(super) const fn notice(self) -> Option<(&'static str, AuthNoteTone)> {
        match self {
            Self::Ok | Self::Confirm => None,
            Self::Cancelled => Some(("Bạn đã hủy đăng nhập bằng Google.", AuthNoteTone::Info)),
            Self::Closed => Some((
                "Lượt đăng nhập này không còn hiệu lực. Hãy bấm Tiếp tục với Google lần nữa.",
                AuthNoteTone::Info,
            )),
            Self::Unavailable => Some((
                "Google chưa phản hồi. Hãy thử lại hoặc đăng nhập bằng cách khác.",
                AuthNoteTone::Error,
            )),
            Self::Unverified => Some((
                "Google chưa xác minh email này. Hãy đăng ký bằng email.",
                AuthNoteTone::Info,
            )),
            // Callback redirects carry no Retry-After seconds: never invent a countdown.
            Self::Limited => Some((
                "Có quá nhiều yêu cầu. Hãy chờ ít phút rồi thử lại.",
                AuthNoteTone::Info,
            )),
            Self::Suspended => Some((
                "Tài khoản đang bị tạm khóa trên Vink nên chưa thể đăng nhập.",
                AuthNoteTone::Error,
            )),
            Self::Disabled => Some((
                "Tài khoản đang bị khóa đăng nhập. Hãy liên hệ Vink để được hỗ trợ.",
                AuthNoteTone::Error,
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_change_fences_even_unbound_or_same_account_and_keeps_the_http_lane() {
        let mut gate = AuthGate::default();
        let first = gate
            .begin(Operation::PasswordRegister, gate.epoch(), 0)
            .unwrap();
        assert!(
            gate.begin(Operation::PasswordRegister, gate.epoch(), 0)
                .is_none()
        );
        assert!(gate.begin(Operation::EmailCode, gate.epoch(), 0).is_none());
        // No principal/scope is involved in this invalidation.
        gate.invalidate(true);
        assert!(!gate.owns(first));
        assert!(gate.begin(Operation::PenName, gate.epoch(), 0).is_none());
        assert!(!gate.finish(first, None, 0), "discard the old form result");
        assert!(
            gate.begin(Operation::PenName, gate.epoch(), 0).is_none(),
            "await fresh standing"
        );
        gate.checked();
        assert!(
            gate.begin(Operation::PenName, 0, 0).is_none(),
            "old view cannot send"
        );
        let next = gate.begin(Operation::PenName, gate.epoch(), 0).unwrap();
        assert!(!gate.finish(first, Some(&AuthError::Network), 0));
        assert!(gate.owns(next), "late release never clears a newer write");
    }

    #[test]
    fn retry_after_survives_form_switch_but_applies_to_its_own_operation() {
        let mut gate = AuthGate::default();
        let send = gate.begin(Operation::RegistrationChallenge, 0, 0).unwrap();
        assert!(gate.finish(
            send,
            Some(&AuthError::RateLimited {
                retry_after_seconds: Some(61)
            }),
            0
        ));
        gate.forget_hint(Operation::RegistrationChallenge);
        assert_eq!(gate.wait(Operation::RegistrationChallenge, 60_001), Some(1));
        assert!(
            gate.begin(Operation::RegistrationChallenge, 0, 60_001)
                .is_none()
        );
        let exit = gate.begin(Operation::SignOut, 0, 60_001).unwrap();
        gate.finish(exit, None, 60_001);
        assert!(
            gate.begin(Operation::RegistrationChallenge, 0, 61_000)
                .is_some()
        );
    }

    #[test]
    fn a_new_code_waits_after_success_and_a_closed_challenge_lifts_only_the_hint() {
        let mut gate = AuthGate::default();
        let send = gate.begin(Operation::EmailChallenge, 0, 0).unwrap();
        gate.finish(send, None, 0);
        assert_eq!(gate.wait(Operation::EmailChallenge, 59_001), Some(1));
        let complete = gate.begin(Operation::EmailCode, 0, 1).unwrap();
        gate.finish(complete, Some(&AuthError::ChallengeClosed), 2);
        assert!(gate.begin(Operation::EmailChallenge, 0, 2).is_some());
    }

    #[test]
    fn closed_registration_proof_lifts_the_hint_without_lifting_server_throttle() {
        let mut gate = AuthGate::default();
        let issued = gate.begin(Operation::RegistrationChallenge, 0, 0).unwrap();
        assert!(gate.finish(issued, None, 0));
        let complete = gate.begin(Operation::PasswordRegister, 0, 1).unwrap();
        assert!(gate.finish(complete, Some(&AuthError::ChallengeClosed), 2));

        let resend = gate.begin(Operation::RegistrationChallenge, 0, 2).unwrap();
        assert!(gate.finish(
            resend,
            Some(&AuthError::RateLimited {
                retry_after_seconds: Some(90)
            }),
            2,
        ));
        let complete = gate.begin(Operation::PasswordRegister, 0, 3).unwrap();
        assert!(gate.finish(complete, Some(&AuthError::ChallengeClosed), 4));
        assert_eq!(gate.wait(Operation::RegistrationChallenge, 4), Some(90));
    }

    #[test]
    fn stage2_verify_and_stage3_expiry_lift_only_local_challenge_hint() {
        let mut gate = AuthGate::default();
        let issued = gate.begin(Operation::RegistrationChallenge, 0, 0).unwrap();
        assert!(gate.finish(issued, None, 0));
        assert_eq!(gate.wait(Operation::RegistrationChallenge, 1_000), Some(59));
        let verify = gate.begin(Operation::RegistrationVerify, 0, 1_000).unwrap();
        assert!(gate.finish(verify, Some(&AuthError::ChallengeClosed), 2_000));
        assert_eq!(gate.wait(Operation::RegistrationChallenge, 2_000), None);
        let issued_again = gate
            .begin(Operation::RegistrationChallenge, 0, 2_000)
            .unwrap();
        assert!(gate.finish(issued_again, None, 2_000));
        let submit = gate.begin(Operation::PasswordRegister, 0, 3_000).unwrap();
        assert!(gate.finish(submit, Some(&AuthError::RegistrationSessionExpired), 4_000));
        assert_eq!(gate.wait(Operation::RegistrationChallenge, 4_000), None);
    }

    #[test]
    fn recovery_resend_has_its_own_clock_and_late_completions_are_fenced() {
        let mut gate = AuthGate::default();
        let issued = gate.begin(Operation::RecoveryChallenge, 0, 0).unwrap();
        assert!(gate.finish(issued, None, 0));
        assert_eq!(gate.wait(Operation::RecoveryChallenge, 59_001), Some(1));
        assert_eq!(gate.wait(Operation::RegistrationChallenge, 1), None);
        let commit = gate.begin(Operation::CompleteRecovery, 0, 1).unwrap();
        gate.invalidate(true);
        assert!(!gate.owns(commit));
        assert!(!gate.finish(commit, None, 2));
        assert!(
            gate.begin(Operation::RecoveryStatus, gate.epoch(), 2)
                .is_none()
        );
        gate.checked();
        assert!(gate.begin(Operation::RecoveryStatus, 0, 3).is_none());
        assert!(
            gate.begin(Operation::RecoveryStatus, gate.epoch(), 3)
                .is_some()
        );
    }

    #[test]
    fn uncertain_session_writes_require_readback_but_invalid_credentials_do_not() {
        for op in [
            Operation::PasswordLogin,
            Operation::PasswordRegister,
            Operation::EmailCode,
            Operation::CompleteRecovery,
            Operation::SignOut,
        ] {
            assert!(op.reread_session(Some(&AuthError::Network)));
            assert!(op.reread_session(Some(&AuthError::Unexpected { status: 200 })));
            assert!(op.reread_session(Some(&AuthError::Unavailable)));
        }
        assert!(!Operation::PasswordLogin.reread_session(Some(&AuthError::InvalidCredentials)));
        assert!(Operation::PasswordRegister.reread_session(Some(&AuthError::AlreadySignedIn)));
    }

    #[test]
    fn google_authorize_url_allows_only_the_exact_google_endpoint() {
        let ok = "https://accounts.google.com/o/oauth2/v2/auth?client_id=x&state=y&code_challenge=z&code_challenge_method=S256";
        assert_eq!(valid_google_authorize_url(ok), Some(ok));
        for rejected in [
            "",
            "http://accounts.google.com/o/oauth2/v2/auth?state=y",
            "https://accounts.google.com:8443/o/oauth2/v2/auth?state=y",
            "https://user:pass@accounts.google.com/o/oauth2/v2/auth?state=y",
            "https://accounts.google.com/o/oauth2/v2/auth",
            "https://accounts.google.com/o/oauth2/v2/auth?state=y#frag",
            "https://accounts.google.com/other?state=y",
            "https://accounts.google.com.evil.example/o/oauth2/v2/auth?state=y",
            "https://evil.example/o/oauth2/v2/auth?state=y",
            "javascript:alert(1)",
            "https://accounts.google.com\\@evil.example/o/oauth2/v2/auth?state=y",
            "https://accounts.google.com/o/oauth2/v2/auth?state=y\n",
        ] {
            assert_eq!(
                valid_google_authorize_url(rejected),
                None,
                "must reject {rejected:?}"
            );
        }
    }

    #[test]
    fn google_callback_hints_map_closed_states_and_never_invent_seconds() {
        assert_eq!(GoogleHint::parse("ok"), Some(GoogleHint::Ok));
        assert_eq!(GoogleHint::parse("confirm"), Some(GoogleHint::Confirm));
        assert_eq!(GoogleHint::parse("anything-else"), None);
        assert_eq!(GoogleHint::Ok.notice(), None);
        assert_eq!(GoogleHint::Confirm.notice(), None);
        let (limited, tone) = GoogleHint::Limited.notice().unwrap();
        assert_eq!(tone, AuthNoteTone::Info);
        assert!(!limited.chars().any(|c| c.is_ascii_digit()));
        assert!(!GoogleHint::Closed.notice().unwrap().0.is_empty());
        assert!(!GoogleHint::Unavailable.notice().unwrap().0.is_empty());
        assert_eq!(
            GoogleHint::Unavailable.notice().unwrap().1,
            AuthNoteTone::Error
        );
        assert_eq!(
            GoogleHint::Suspended.notice().unwrap().1,
            AuthNoteTone::Error
        );
        assert_eq!(
            GoogleHint::Disabled.notice().unwrap().1,
            AuthNoteTone::Error
        );
    }

    #[test]
    fn google_operations_share_the_auth_lane_and_preserve_epoch_rules() {
        let mut gate = AuthGate::default();
        let start = gate.begin(Operation::GoogleStart, gate.epoch(), 0).unwrap();
        assert!(
            gate.begin(Operation::PasswordLogin, gate.epoch(), 0)
                .is_none()
        );
        assert!(gate.finish(start, None, 0));
        assert!(!Operation::GoogleStart.changes_session());
        assert!(Operation::GoogleLinkComplete.changes_session());
        assert!(!Operation::GoogleCancel.changes_session());
        assert!(Operation::GoogleLinkComplete.reread_session(Some(&AuthError::Network)));
        assert!(Operation::GoogleLinkComplete.reread_session(Some(&AuthError::AlreadySignedIn)));
        assert!(!Operation::GoogleLinkComplete.reread_session(Some(&AuthError::CodeRejected)));
        assert!(!Operation::GoogleLinkComplete.reread_session(Some(&AuthError::Suspended)));
        assert!(!Operation::GoogleLinkComplete.reread_session(Some(&AuthError::AccountDisabled)));
        assert!(
            !Operation::GoogleLinkComplete.reread_session(Some(&AuthError::GoogleAlreadyLinked))
        );
        let link = gate
            .begin(Operation::GoogleLinkComplete, gate.epoch(), 0)
            .unwrap();
        gate.invalidate(true);
        assert!(!gate.owns(link));
        assert!(!gate.finish(link, None, 1));
    }
}
