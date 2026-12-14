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
}
