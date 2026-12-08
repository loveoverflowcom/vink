//! The fixture "App": a pure, synchronous stand-in for the Staff HTTP surface that the remaining
//! Admin drafts (Moderation, Feedback, System, Audit) talk to. Members & Admin seats (#879) were
//! moved to `apps/vink-admin`. Nothing outside Preview reads this module.

use vink_ui::ProblemKind;

use super::fb_backend::FbBackend;
use super::fb_model::{FbOp, FbReply};
use super::fixture::{CODE, NOW, RECENT_WINDOW};
use super::mod_backend::ModBackend;
use super::mod_model::{ModOp, ModReply};

pub type Id = String;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Audit {
        filters: super::audit_fixture::AuditFilters,
        cursor: Option<super::audit_fixture::Cursor>,
    },
    /// Password step of a re-authentication (the Staff sign-in's first factor).
    ReauthStart { password: String },
    /// Email-code step of a re-authentication.
    ReauthComplete { code: String },
    /// Moderation & AI draft operations (#834).
    Mod(ModOp),
    /// Feedback group draft operations (#835).
    Fb(FbOp),
}

impl Op {
    fn is_read(&self) -> bool {
        match self {
            Self::Audit { .. } => true,
            Self::Mod(op) => op.is_read(),
            Self::Fb(op) => op.is_read(),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Audit(super::audit_fixture::AuditPage),
    Challenge { expires_at: i64 },
    Reauthed { recent_until: i64 },
    Mod(Box<ModReply>),
    Fb(Box<FbReply>),
}

/// What the App answers instead of success. Names follow the API's codes where one exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A read that did not complete; nothing changed.
    Network,
    /// A write whose reply was lost: the change may or may not have been applied.
    Uncertain,
    /// 401: no valid Staff session.
    SessionExpired,
    /// 403 `staff_ineligible`: signed in, but no admin seat or standing any more.
    StaffIneligible,
    /// 403 `reauthentication_required`.
    Reauth,
    /// 409 with a case code (`case_version_stale`, `automation_version_stale`, …).
    Conflict(&'static str),
    NotFound,
    /// 422 for one field.
    Validation(&'static str),
    CodeRejected,
    InvalidCredentials,
}

/// How a read failure is shown. Session and permission failures are the gate's business.
pub fn problem_kind(failure: &Failure) -> ProblemKind {
    match failure {
        Failure::Network => ProblemKind::Network,
        Failure::SessionExpired => ProblemKind::SessionExpired,
        Failure::StaffIneligible => ProblemKind::Forbidden,
        Failure::Reauth => ProblemKind::AuthRequired,
        Failure::NotFound => ProblemKind::NotFound,
        _ => ProblemKind::Unknown,
    }
}

/// The fixture control "next response": what happens to the next request only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plan {
    #[default]
    Normal,
    /// The connection drops: a read fails, a write is applied but its reply is lost.
    Disconnect,
    SessionExpired,
    PermissionLost,
    /// Someone else makes a conflicting change just before this request is processed.
    Concurrent,
}

pub struct Backend {
    now: i64,
    signed_in: bool,
    eligible: bool,
    epoch: u64,
    recent_until: i64,
    reauth: Option<i64>,
    moderation: ModBackend,
    feedback: FbBackend,
}

impl Backend {
    #[cfg(test)]
    pub fn new(recent: bool) -> Self {
        Self::new_with_moderation(recent, false)
    }

    pub fn new_with_moderation(recent: bool, mod_paused: bool) -> Self {
        Self {
            now: NOW,
            signed_in: true,
            eligible: true,
            epoch: 1,
            recent_until: if recent {
                NOW + RECENT_WINDOW - 120
            } else {
                NOW - 120
            },
            reauth: None,
            moderation: ModBackend::new(mod_paused),
            feedback: FbBackend::new(false),
        }
    }

    /// Fixture preset: the Feedback inbox starts with no reports at all.
    pub fn with_empty_feedback(mut self) -> Self {
        self.feedback = FbBackend::new(true);
        self
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn recent_until(&self) -> i64 {
        self.recent_until
    }

    pub fn is_recent(&self) -> bool {
        self.now <= self.recent_until
    }

    /// Time passes (fixture control "5 phút trôi qua"): sign-in recency and codes expire.
    pub fn advance(&mut self, secs: i64) {
        self.now += secs;
    }

    /// The fixture's "sign in again" after the session expired: a new session, nothing else.
    pub fn sign_in(&mut self) {
        self.signed_in = true;
        self.new_session();
    }

    fn new_session(&mut self) {
        self.epoch += 1;
        self.recent_until = self.now + RECENT_WINDOW;
        self.reauth = None;
    }

    /// Handle one request. State changes land at this call, exactly as on a server; delivering
    /// the reply later (or never) is the caller's concern.
    pub fn handle(&mut self, request: &Op, plan: Plan) -> Result<Reply, Failure> {
        if !self.signed_in {
            return Err(Failure::SessionExpired);
        }
        if !self.eligible {
            return Err(Failure::StaffIneligible);
        }
        match plan {
            Plan::SessionExpired => {
                self.signed_in = false;
                return Err(Failure::SessionExpired);
            }
            Plan::PermissionLost => {
                self.eligible = false;
                return Err(Failure::StaffIneligible);
            }
            Plan::Disconnect if request.is_read() => return Err(Failure::Network),
            Plan::Concurrent => self.compete(request),
            _ => {}
        }
        let result = self.apply(request, plan);
        if plan == Plan::Disconnect {
            return Err(Failure::Uncertain);
        }
        result
    }

    /// The conflicting change another Admin makes first (fixture plan `Concurrent`).
    fn compete(&mut self, request: &Op) {
        match request {
            Op::Mod(mod_op) => {
                let now = self.now;
                self.moderation.compete(mod_op, now);
            }
            Op::Fb(fb_op) => {
                let now = self.now;
                self.feedback.compete(fb_op, now);
            }
            _ => {}
        }
    }

    fn apply(&mut self, request: &Op, plan: Plan) -> Result<Reply, Failure> {
        match request {
            Op::Mod(mod_op) => {
                let now = self.now;
                let recent = self.is_recent();
                self.moderation
                    .apply(mod_op, now, recent, plan)
                    .map(|r| Reply::Mod(Box::new(r)))
            }
            Op::Fb(fb_op) => {
                let now = self.now;
                self.feedback
                    .apply(fb_op, now, plan)
                    .map(|r| Reply::Fb(Box::new(r)))
            }
            Op::Audit { filters, cursor } => {
                super::audit_fixture::page(filters, *cursor).map(Reply::Audit)
            }
            Op::ReauthStart { password } => {
                if password.trim().is_empty() {
                    return Err(Failure::InvalidCredentials);
                }
                let expires_at = self.now + RECENT_WINDOW;
                self.reauth = Some(expires_at);
                Ok(Reply::Challenge { expires_at })
            }
            Op::ReauthComplete { code } => match self.reauth {
                Some(expires) if expires >= self.now && code_matches(code) => {
                    self.new_session();
                    Ok(Reply::Reauthed {
                        recent_until: self.recent_until,
                    })
                }
                _ => Err(Failure::CodeRejected),
            },
        }
    }
}

pub fn code_digits(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

pub fn code_matches(raw: &str) -> bool {
    code_digits(raw).as_deref() == Some(CODE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::mod_model::ModOp;

    #[test]
    fn reauth_extends_recent_window_and_rejects_expired_codes() {
        let mut b = Backend::new(false);
        assert!(!b.is_recent());
        assert_eq!(
            b.handle(
                &Op::ReauthStart {
                    password: " ".into()
                },
                Plan::Normal,
            ),
            Err(Failure::InvalidCredentials)
        );
        let challenge = b
            .handle(
                &Op::ReauthStart {
                    password: "mat-khau-admin".into(),
                },
                Plan::Normal,
            )
            .expect("reauth challenge");
        assert!(matches!(challenge, Reply::Challenge { .. }));
        assert_eq!(
            b.handle(
                &Op::ReauthComplete {
                    code: "000000".into()
                },
                Plan::Normal,
            ),
            Err(Failure::CodeRejected)
        );
        assert!(matches!(
            b.handle(
                &Op::ReauthComplete {
                    code: "042 917".into()
                },
                Plan::Normal,
            ),
            Ok(Reply::Reauthed { .. })
        ));
        assert!(b.is_recent());
        b.advance(RECENT_WINDOW + 1);
        assert!(!b.is_recent());
    }

    #[test]
    fn plans_shape_session_and_disconnect_outcomes() {
        let mut b = Backend::new(true);
        assert_eq!(
            b.handle(
                &Op::Audit {
                    filters: Default::default(),
                    cursor: None,
                },
                Plan::Disconnect,
            ),
            Err(Failure::Network)
        );
        assert_eq!(
            b.handle(
                &Op::ReauthStart {
                    password: "mat-khau-admin".into(),
                },
                Plan::Disconnect,
            ),
            Err(Failure::Uncertain)
        );
        assert_eq!(
            b.handle(&Op::Mod(ModOp::GetAutomation), Plan::SessionExpired),
            Err(Failure::SessionExpired)
        );
        assert_eq!(
            b.handle(&Op::Mod(ModOp::GetAutomation), Plan::Normal),
            Err(Failure::SessionExpired)
        );
        b.sign_in();
        assert!(
            b.handle(&Op::Mod(ModOp::GetAutomation), Plan::Normal)
                .is_ok()
        );
        assert_eq!(
            b.handle(&Op::Mod(ModOp::GetAutomation), Plan::PermissionLost),
            Err(Failure::StaffIneligible)
        );
        assert_eq!(
            b.handle(&Op::Mod(ModOp::GetAutomation), Plan::Normal),
            Err(Failure::StaffIneligible)
        );
    }
}
