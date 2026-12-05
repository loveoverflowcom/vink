//! The fixture "App": a pure, synchronous stand-in for the Staff HTTP surface that the Admin
//! draft talks to. It follows the real rules in `services/vink-app/src/http/staff_members.rs`
//! and `persistence/moderation/staff.rs` (order of checks, error codes) so that a UX that works
//! here is a UX the real API can answer. It holds no authority: nothing outside the Preview
//! reads it, and it never reaches the network.

use super::fb_backend::FbBackend;
use super::fb_model::{FbOp, FbReply};
use super::fixture::{self, CODE, NOW, PAGE_SIZE, RECENT_WINDOW, VIEWER_ID};
use super::mod_backend::ModBackend;
use super::mod_model::{ModOp, ModReply};

pub type Id = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Active,
    Suspended,
    Deleted,
}

/// One directory row (`staff.members.page.json`). `appointment_expires_at` is unix seconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub principal_id: Id,
    pub display_name: String,
    pub handle: Option<String>,
    pub standing: Standing,
    pub admin_seat: bool,
    pub is_moderator: bool,
    pub appointment_id: Option<Id>,
    pub appointment_expires_at: Option<i64>,
    pub grant_ids: Vec<Id>,
    pub group_ids: Vec<Id>,
}

/// Where a person's Moderator badge comes from: a direct appointment (ADM-01) can be changed
/// here; a grant through a moderation group cannot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moderation {
    None,
    Appointed { expires_at: Option<i64> },
    ViaGroup,
}

impl Member {
    pub fn moderation(&self) -> Moderation {
        match (&self.appointment_id, self.is_moderator) {
            (Some(_), _) => Moderation::Appointed {
                expires_at: self.appointment_expires_at,
            },
            (None, true) => Moderation::ViaGroup,
            (None, false) => Moderation::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub items: Vec<Member>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    pub principal_id: Id,
    pub display_name: String,
}

/// The last-seat proof the DELETE carries: the confirmation flag and the email code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastSeatProof {
    pub confirm: bool,
    pub code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Audit {
        filters: super::audit_fixture::AuditFilters,
        cursor: Option<super::audit_fixture::Cursor>,
    },
    /// `GET /staff/members?q&cursor`
    Search { q: String, cursor: Option<String> },
    /// A re-read of one row (assumption A-03: there is no detail endpoint; it reads by handle).
    Lookup { principal_id: Id },
    /// `GET /staff/admin-seats`
    Seats,
    /// `POST /staff/members/{id}/moderator`
    Appoint {
        principal_id: Id,
        reason: String,
        expires_at: Option<i64>,
    },
    /// `PATCH /staff/members/{id}/moderator`
    Renew {
        principal_id: Id,
        reason: String,
        expires_at: Option<i64>,
    },
    /// `DELETE /staff/members/{id}/moderator`
    RevokeModerator { principal_id: Id, reason: String },
    /// `POST /staff/admin-seats`
    AddSeat { principal_id: Id, reason: String },
    /// `DELETE /staff/admin-seats/{id}`
    RemoveSeat {
        principal_id: Id,
        reason: String,
        last: Option<LastSeatProof>,
    },
    /// `POST /staff/admin-seats/{id}/reauth`: password step of the last-seat challenge.
    StartLastSeat { principal_id: Id, password: String },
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
            Self::Audit { .. } | Self::Search { .. } | Self::Lookup { .. } | Self::Seats => true,
            Self::Mod(op) => op.is_read(),
            Self::Fb(op) => op.is_read(),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Audit(super::audit_fixture::AuditPage),
    Page(Page),
    Member(Member),
    Seats(Vec<Seat>),
    /// A member-targeted write succeeded; the row and the seat count are read back (A-05).
    Changed {
        member: Member,
        seats: usize,
        viewer_lost: bool,
    },
    Challenge {
        expires_at: i64,
    },
    Reauthed {
        recent_until: i64,
    },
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
    /// 409 with a case code (`duplicate_grant`, `already_seated`, …).
    Conflict(&'static str),
    NotFound,
    /// 422 for one field.
    Validation(&'static str),
    CodeRejected,
    InvalidCredentials,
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

#[derive(Clone, Debug)]
struct Intent {
    target: Id,
    session_epoch: u64,
    expires_at: i64,
}

pub struct Backend {
    members: Vec<Member>,
    now: i64,
    signed_in: bool,
    eligible: bool,
    epoch: u64,
    recent_until: i64,
    intent: Option<Intent>,
    reauth: Option<i64>,
    next_grant: u32,
    moderation: ModBackend,
    feedback: FbBackend,
}

fn simple(id: &str) -> String {
    id.chars().filter(|c| *c != '-').collect()
}

impl Backend {
    /// `sole_seat`: the viewer is the only Admin seat holder. `recent`: the Staff session signed
    /// in within the last five minutes.
    #[cfg(test)]
    pub fn new(sole_seat: bool, recent: bool) -> Self {
        Self::new_with_moderation(sole_seat, recent, false)
    }

    pub fn new_with_moderation(sole_seat: bool, recent: bool, mod_paused: bool) -> Self {
        Self {
            members: fixture::members(sole_seat),
            now: NOW,
            signed_in: true,
            eligible: true,
            epoch: 1,
            recent_until: if recent {
                NOW + RECENT_WINDOW - 120
            } else {
                NOW - 120
            },
            intent: None,
            reauth: None,
            next_grant: 100,
            moderation: ModBackend::new(mod_paused),
            feedback: FbBackend::new(false),
        }
    }

    /// Fixture preset: the Feedback inbox starts with no reports at all.
    pub fn with_empty_feedback(mut self) -> Self {
        self.feedback = FbBackend::new(true);
        self
    }

    pub fn now(&self) -> i64 {
        self.now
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

    /// Fixture control: another operator/admin grants an Admin seat to a second active member.
    pub fn add_competing_seat(&mut self) -> bool {
        if let Some(m) = self
            .members
            .iter_mut()
            .find(|m| !m.admin_seat && m.standing == Standing::Active)
        {
            m.admin_seat = true;
            true
        } else {
            false
        }
    }

    /// The fixture's "sign in again" after the session expired: a new session, nothing else.
    pub fn sign_in(&mut self) {
        self.signed_in = true;
        self.new_session();
    }

    fn new_session(&mut self) {
        self.epoch += 1;
        self.recent_until = self.now + RECENT_WINDOW;
        self.intent = None;
        self.reauth = None;
    }

    pub fn seats(&self) -> Vec<Seat> {
        self.members
            .iter()
            .filter(|m| m.admin_seat && m.standing != Standing::Deleted)
            .map(|m| Seat {
                principal_id: m.principal_id.clone(),
                display_name: m.display_name.clone(),
            })
            .collect()
    }

    pub fn seat_ids(&self) -> Vec<Id> {
        self.seats().into_iter().map(|s| s.principal_id).collect()
    }

    pub fn member(&self, id: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.principal_id == id)
    }

    fn live_mut(&mut self, id: &str) -> Result<&mut Member, Failure> {
        self.members
            .iter_mut()
            .find(|m| m.principal_id == id && m.standing != Standing::Deleted)
            .ok_or(Failure::NotFound)
    }

    fn recent(&self) -> Result<(), Failure> {
        if self.now <= self.recent_until {
            Ok(())
        } else {
            Err(Failure::Reauth)
        }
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
        let grant = self.fresh_grant();
        match request {
            Op::Mod(mod_op) => {
                let now = self.now;
                self.moderation.compete(mod_op, now);
            }
            Op::Fb(fb_op) => {
                let now = self.now;
                self.feedback.compete(fb_op, now);
            }
            Op::Appoint { principal_id, .. } => {
                if let Ok(m) = self.live_mut(principal_id) {
                    appoint(m, grant, None);
                }
            }
            Op::Renew { principal_id, .. } | Op::RevokeModerator { principal_id, .. } => {
                if let Ok(m) = self.live_mut(principal_id) {
                    revoke(m);
                }
            }
            Op::AddSeat { principal_id, .. } => {
                if let Ok(m) = self.live_mut(principal_id) {
                    m.admin_seat = true;
                }
            }
            Op::RemoveSeat {
                principal_id, last, ..
            } => {
                if last.is_some() {
                    // A second Admin is seated while the last-seat flow was open.
                    if let Some(m) = self
                        .members
                        .iter_mut()
                        .find(|m| !m.admin_seat && m.standing == Standing::Active)
                    {
                        m.admin_seat = true;
                    }
                } else if let Ok(m) = self.live_mut(principal_id) {
                    m.admin_seat = false;
                }
            }
            Op::StartLastSeat { .. } => {
                self.add_competing_seat();
            }
            Op::Seats if self.intent.is_some() => {
                self.add_competing_seat();
            }
            _ => {}
        }
    }

    fn fresh_grant(&mut self) -> Id {
        self.next_grant += 1;
        format!(
            "{:08x}-0000-4000-8000-{:012x}",
            self.next_grant, self.next_grant
        )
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
            Op::Search { q, cursor } => self.search(q, cursor.as_deref()),
            Op::Lookup { principal_id } => self
                .member(principal_id)
                .cloned()
                .map(Reply::Member)
                .ok_or(Failure::NotFound),
            Op::Seats => Ok(Reply::Seats(self.seats())),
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
            Op::StartLastSeat {
                principal_id,
                password,
            } => {
                if principal_id != VIEWER_ID {
                    return Err(Failure::Conflict("not_last_seat"));
                }
                self.recent()?;
                if self.seats().len() != 1 {
                    return Err(Failure::Conflict("not_last_seat"));
                }
                if password.trim().is_empty() {
                    return Err(Failure::InvalidCredentials);
                }
                let expires_at = self.now + RECENT_WINDOW;
                // One intent per (actor, target): a new start replaces the older challenge.
                self.intent = Some(Intent {
                    target: principal_id.clone(),
                    session_epoch: self.epoch,
                    expires_at,
                });
                Ok(Reply::Challenge { expires_at })
            }
            write => self.write(write),
        }
    }

    fn search(&self, q: &str, cursor: Option<&str>) -> Result<Reply, Failure> {
        let q = q.trim();
        if q.len() > 254 || q.chars().any(char::is_control) {
            return Err(Failure::Validation("q"));
        }
        let prefix = format!("{}.", scope(q));
        let after = cursor
            .map(|raw| {
                raw.strip_prefix(&prefix)
                    .ok_or(Failure::Validation("cursor"))
            })
            .transpose()?;
        let needle = q.strip_prefix('@').filter(|s| !s.is_empty()).unwrap_or(q);
        let key = crate::fold(needle);
        let handle_key = needle.to_lowercase();
        let mut items: Vec<Member> = self
            .members
            .iter()
            .filter(|m| after.is_none_or(|after| simple(&m.principal_id).as_str() > after))
            .filter(|m| {
                key.is_empty()
                    || crate::fold(&m.display_name).contains(&key)
                    || m.handle.as_deref().is_some_and(|h| h.contains(&handle_key))
            })
            .take(PAGE_SIZE + 1)
            .cloned()
            .collect();
        let more = items.len() > PAGE_SIZE;
        items.truncate(PAGE_SIZE);
        let next_cursor = items
            .last()
            .filter(|_| more)
            .map(|m| format!("{prefix}{}", simple(&m.principal_id)));
        Ok(Reply::Page(Page { items, next_cursor }))
    }

    /// Writes: recent sign-in first, then the reason, then the target (as the handlers do).
    fn write(&mut self, request: &Op) -> Result<Reply, Failure> {
        self.recent()?;
        match request {
            Op::Appoint {
                principal_id,
                reason,
                expires_at,
            } => {
                note(reason)?;
                let (now, grant) = (self.now, self.fresh_grant());
                let m = self.live_mut(principal_id)?;
                term(*expires_at, now)?;
                if m.appointment_id.is_some() {
                    return Err(Failure::Conflict("duplicate_grant"));
                }
                appoint(m, grant, *expires_at);
                Ok(self.changed(principal_id))
            }
            Op::Renew {
                principal_id,
                reason,
                expires_at,
            } => {
                note(reason)?;
                let now = self.now;
                let m = self.live_mut(principal_id)?;
                term(*expires_at, now)?;
                if m.appointment_id.is_none() {
                    return Err(Failure::Conflict("appointment_not_renewable"));
                }
                m.appointment_expires_at = *expires_at;
                Ok(self.changed(principal_id))
            }
            Op::RevokeModerator {
                principal_id,
                reason,
            } => {
                note(reason)?;
                let m = self.live_mut(principal_id)?;
                if m.appointment_id.is_none() {
                    return Err(Failure::NotFound);
                }
                revoke(m);
                Ok(self.changed(principal_id))
            }
            Op::AddSeat {
                principal_id,
                reason,
            } => {
                note(reason)?;
                let m = self.live_mut(principal_id)?;
                if m.admin_seat {
                    return Err(Failure::Conflict("already_seated"));
                }
                m.admin_seat = true;
                Ok(self.changed(principal_id))
            }
            Op::RemoveSeat {
                principal_id,
                reason,
                last,
            } => self.remove_seat(principal_id, reason, last.as_ref()),
            _ => Err(Failure::NotFound),
        }
    }

    fn remove_seat(
        &mut self,
        target: &str,
        reason: &str,
        last: Option<&LastSeatProof>,
    ) -> Result<Reply, Failure> {
        note(reason)?;
        let mut proof = false;
        if let Some(LastSeatProof {
            confirm,
            code: Some(code),
        }) = last
        {
            if !confirm {
                return Err(Failure::Conflict("last_seat_confirmation_required"));
            }
            if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Failure::Validation("code"));
            }
            // The proof is redeemed against the intent of this very session and target.
            let valid = self.intent.as_ref().is_some_and(|i| {
                i.target == target && i.session_epoch == self.epoch && i.expires_at >= self.now
            });
            if !valid {
                return Err(Failure::Reauth);
            }
            if !code_matches(code) {
                return Err(Failure::CodeRejected);
            }
            self.intent = None;
            proof = true;
        }
        if !self.live_mut(target)?.admin_seat {
            return Err(Failure::NotFound);
        }
        let seats = self.seats().len();
        if seats == 1 {
            if !last.is_some_and(|l| l.confirm) {
                return Err(Failure::Conflict("last_seat_confirmation_required"));
            }
            if !proof {
                return Err(Failure::Reauth);
            }
        }
        self.live_mut(target)?.admin_seat = false;
        let viewer_lost = target == VIEWER_ID;
        if viewer_lost {
            self.eligible = false;
        }
        Ok(Reply::Changed {
            member: self.member(target).cloned().ok_or(Failure::NotFound)?,
            seats: seats - 1,
            viewer_lost,
        })
    }

    fn changed(&self, id: &str) -> Reply {
        Reply::Changed {
            member: self.member(id).cloned().expect("changed member exists"),
            seats: self.seats().len(),
            viewer_lost: false,
        }
    }
}

fn appoint(m: &mut Member, grant: Id, expires_at: Option<i64>) {
    m.appointment_id = Some(grant.clone());
    m.appointment_expires_at = expires_at;
    m.grant_ids.push(grant);
    m.is_moderator = true;
}

fn revoke(m: &mut Member) {
    if let Some(grant) = m.appointment_id.take() {
        m.grant_ids.retain(|g| *g != grant);
    }
    m.appointment_expires_at = None;
    m.is_moderator = !m.grant_ids.is_empty();
}

/// `GrantNote`: one line, 1–200 characters after trimming, no control characters.
pub const MAX_REASON: usize = 200;

pub fn reason_error(raw: &str) -> Option<&'static str> {
    let text = raw.trim();
    if text.is_empty() {
        Some("Nhập lý do; lý do được ghi vào nhật ký quản trị.")
    } else if text.chars().count() > MAX_REASON {
        Some("Lý do tối đa 200 ký tự.")
    } else if text.chars().any(char::is_control) {
        Some("Lý do chỉ gồm một dòng.")
    } else {
        None
    }
}

fn note(raw: &str) -> Result<(), Failure> {
    reason_error(raw).map_or(Ok(()), |_| Err(Failure::Validation("reason")))
}

fn term(expires_at: Option<i64>, now: i64) -> Result<(), Failure> {
    match expires_at {
        Some(at) if at <= now => Err(Failure::Validation("expires_at")),
        _ => Ok(()),
    }
}

pub fn code_digits(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

pub fn code_matches(raw: &str) -> bool {
    code_digits(raw).as_deref() == Some(CODE)
}

/// A stable stand-in for the App's scope hash: one prefix per (viewer, limit, query).
fn scope(q: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in format!("staff-members-v1|{VIEWER_ID}|{PAGE_SIZE}|{q}").bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "00000003-0000-4000-8000-000000000003";
    const B: &str = "00000005-0000-4000-8000-000000000005";
    const REASON: &str = "Theo đề nghị của nhóm kiểm duyệt";

    fn ok(b: &mut Backend, r: Op) -> Reply {
        b.handle(&r, Plan::Normal).expect("accepted")
    }

    fn err(b: &mut Backend, r: Op) -> Failure {
        b.handle(&r, Plan::Normal).expect_err("refused")
    }

    fn page(b: &mut Backend, q: &str, cursor: Option<String>) -> Page {
        match ok(
            b,
            Op::Search {
                q: q.into(),
                cursor,
            },
        ) {
            Reply::Page(page) => page,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn search_pages_through_next_cursor_in_principal_order() {
        let mut b = Backend::new(false, true);
        let first = page(&mut b, "", None);
        assert_eq!(first.items.len(), PAGE_SIZE);
        let second = page(&mut b, "", first.next_cursor.clone());
        let third = page(&mut b, "", second.next_cursor.clone());
        assert_eq!(
            [first.items.len(), second.items.len(), third.items.len()],
            [5, 5, 4]
        );
        assert_eq!(third.next_cursor, None);
        let ids: Vec<_> = [first, second, third]
            .into_iter()
            .flat_map(|p| p.items)
            .map(|m| m.principal_id)
            .collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(ids, sorted);
        assert_eq!(ids.len(), 14);
    }

    #[test]
    fn a_cursor_belongs_to_its_query() {
        let mut b = Backend::new(false, true);
        let cursor = page(&mut b, "", None).next_cursor;
        assert_eq!(
            err(
                &mut b,
                Op::Search {
                    q: "binh".into(),
                    cursor
                }
            ),
            Failure::Validation("cursor")
        );
    }

    #[test]
    fn search_ignores_case_and_vietnamese_marks_and_reads_handles() {
        let mut b = Backend::new(false, true);
        for q in ["TUYET", "ánh tuyết", "anh-tuyet", "@anh-tuyet"] {
            let found = page(&mut b, q, None);
            assert_eq!(found.items.len(), 1, "{q}");
            assert_eq!(found.items[0].principal_id, A, "{q}");
        }
        assert!(page(&mut b, "không có ai", None).items.is_empty());
        assert_eq!(
            err(
                &mut b,
                Op::Search {
                    q: "a\nb".into(),
                    cursor: None
                }
            ),
            Failure::Validation("q")
        );
    }

    #[test]
    fn moderator_appointment_follows_the_api_rules() {
        let mut b = Backend::new(false, true);
        let appoint = |expires_at| Op::Appoint {
            principal_id: B.into(),
            reason: REASON.into(),
            expires_at,
        };
        assert_eq!(
            err(&mut b, appoint(Some(NOW - 1))),
            Failure::Validation("expires_at")
        );
        let Reply::Changed { member, .. } = ok(&mut b, appoint(Some(NOW + fixture::days(30))))
        else {
            panic!()
        };
        assert_eq!(
            member.moderation(),
            Moderation::Appointed {
                expires_at: Some(NOW + fixture::days(30))
            }
        );
        assert_eq!(
            err(&mut b, appoint(None)),
            Failure::Conflict("duplicate_grant")
        );
        let Reply::Changed { member, .. } = ok(
            &mut b,
            Op::Renew {
                principal_id: B.into(),
                reason: REASON.into(),
                expires_at: None,
            },
        ) else {
            panic!()
        };
        assert_eq!(
            member.moderation(),
            Moderation::Appointed { expires_at: None }
        );
        let Reply::Changed { member, .. } = ok(
            &mut b,
            Op::RevokeModerator {
                principal_id: B.into(),
                reason: REASON.into(),
            },
        ) else {
            panic!()
        };
        assert_eq!(member.moderation(), Moderation::None);
        assert_eq!(
            err(
                &mut b,
                Op::RevokeModerator {
                    principal_id: B.into(),
                    reason: REASON.into()
                }
            ),
            Failure::NotFound
        );
        assert_eq!(
            err(
                &mut b,
                Op::Renew {
                    principal_id: B.into(),
                    reason: REASON.into(),
                    expires_at: None
                }
            ),
            Failure::Conflict("appointment_not_renewable")
        );
    }

    #[test]
    fn a_group_grant_is_not_an_appointment_and_survives_revocation() {
        let mut b = Backend::new(false, true);
        let via_group = "00000007-0000-4000-8000-000000000007";
        assert_eq!(
            b.member(via_group).unwrap().moderation(),
            Moderation::ViaGroup
        );
        assert_eq!(
            err(
                &mut b,
                Op::RevokeModerator {
                    principal_id: via_group.into(),
                    reason: REASON.into()
                }
            ),
            Failure::NotFound
        );
    }

    #[test]
    fn the_reason_is_one_trimmed_line_of_at_most_200_characters() {
        assert!(reason_error("  ").is_some());
        assert!(reason_error("hai\ndòng").is_some());
        assert!(reason_error(&"đ".repeat(MAX_REASON + 1)).is_some());
        assert!(reason_error(&"đ".repeat(MAX_REASON)).is_none());
        let mut b = Backend::new(false, true);
        assert_eq!(
            err(
                &mut b,
                Op::AddSeat {
                    principal_id: B.into(),
                    reason: String::new()
                }
            ),
            Failure::Validation("reason")
        );
    }

    #[test]
    fn a_sensitive_write_needs_a_sign_in_from_the_last_five_minutes() {
        let mut b = Backend::new(false, true);
        b.advance(RECENT_WINDOW + 1);
        let add = Op::AddSeat {
            principal_id: B.into(),
            reason: REASON.into(),
        };
        assert_eq!(err(&mut b, add.clone()), Failure::Reauth);
        assert_eq!(
            err(&mut b, Op::ReauthComplete { code: CODE.into() }),
            Failure::CodeRejected,
            "a code needs a challenge first"
        );
        ok(
            &mut b,
            Op::ReauthStart {
                password: "x".into(),
            },
        );
        assert_eq!(
            err(
                &mut b,
                Op::ReauthComplete {
                    code: "000000".into()
                }
            ),
            Failure::CodeRejected
        );
        let epoch = b.epoch();
        ok(
            &mut b,
            Op::ReauthComplete {
                code: "042 917".into(),
            },
        );
        assert_eq!(
            b.epoch(),
            epoch + 1,
            "re-authentication issues a new session"
        );
        ok(&mut b, add);
        assert!(b.member(B).unwrap().admin_seat);
    }

    #[test]
    fn seats_are_independent_of_moderator_appointments() {
        let mut b = Backend::new(false, true);
        ok(
            &mut b,
            Op::AddSeat {
                principal_id: B.into(),
                reason: REASON.into(),
            },
        );
        let m = b.member(B).unwrap();
        assert!(m.admin_seat);
        assert_eq!(m.moderation(), Moderation::None);
        assert_eq!(
            err(
                &mut b,
                Op::AddSeat {
                    principal_id: B.into(),
                    reason: REASON.into()
                }
            ),
            Failure::Conflict("already_seated")
        );
    }

    fn last(confirm: bool, code: Option<&str>) -> Option<LastSeatProof> {
        Some(LastSeatProof {
            confirm,
            code: code.map(Into::into),
        })
    }

    fn remove_viewer(last: Option<LastSeatProof>) -> Op {
        Op::RemoveSeat {
            principal_id: VIEWER_ID.into(),
            reason: REASON.into(),
            last,
        }
    }

    fn start(b: &mut Backend) -> Reply {
        ok(
            b,
            Op::StartLastSeat {
                principal_id: VIEWER_ID.into(),
                password: "mật khẩu giả".into(),
            },
        )
    }

    #[test]
    fn the_last_seat_needs_confirmation_and_the_code_of_its_own_challenge() {
        let mut b = Backend::new(true, true);
        assert_eq!(b.seats().len(), 1);
        assert_eq!(
            err(&mut b, remove_viewer(None)),
            Failure::Conflict("last_seat_confirmation_required")
        );
        assert_eq!(
            err(&mut b, remove_viewer(last(true, None))),
            Failure::Reauth,
            "confirmed but without a verified code"
        );
        assert_eq!(
            err(&mut b, remove_viewer(last(false, Some(CODE)))),
            Failure::Conflict("last_seat_confirmation_required")
        );
        assert_eq!(
            err(&mut b, remove_viewer(last(true, Some(CODE)))),
            Failure::Reauth,
            "no challenge was started"
        );
        start(&mut b);
        assert_eq!(
            err(&mut b, remove_viewer(last(true, Some("12ab56")))),
            Failure::Validation("code")
        );
        assert_eq!(
            err(&mut b, remove_viewer(last(true, Some("042 917")))),
            Failure::Validation("code"),
            "the API requires 6 digits without spaces; the UI strips spaces first"
        );
        assert_eq!(
            err(&mut b, remove_viewer(last(true, Some("000000")))),
            Failure::CodeRejected
        );
        let digits = code_digits("042 917").expect("six digits");
        let Reply::Changed {
            seats, viewer_lost, ..
        } = ok(&mut b, remove_viewer(last(true, Some(&digits))))
        else {
            panic!()
        };
        assert_eq!((seats, viewer_lost), (0, true));
        assert_eq!(err(&mut b, Op::Seats), Failure::StaffIneligible);
    }

    #[test]
    fn a_challenge_dies_with_its_session_its_age_and_a_restart() {
        // A new session (re-authentication) makes the old challenge unusable.
        let mut b = Backend::new(true, true);
        start(&mut b);
        b.advance(1);
        ok(
            &mut b,
            Op::ReauthStart {
                password: "x".into(),
            },
        );
        ok(&mut b, Op::ReauthComplete { code: CODE.into() });
        assert_eq!(
            err(&mut b, remove_viewer(last(true, Some(CODE)))),
            Failure::Reauth
        );
        // Five minutes later the challenge has expired, and so has the recent sign-in.
        let mut b = Backend::new(true, true);
        start(&mut b);
        b.advance(RECENT_WINDOW + 1);
        assert_eq!(
            err(&mut b, remove_viewer(last(true, Some(CODE)))),
            Failure::Reauth
        );
        assert_eq!(b.seats().len(), 1, "nothing was revoked");
    }

    #[test]
    fn only_the_sole_holder_can_start_the_last_seat_challenge() {
        let mut b = Backend::new(false, true);
        assert_eq!(
            err(
                &mut b,
                Op::StartLastSeat {
                    principal_id: VIEWER_ID.into(),
                    password: "x".into()
                }
            ),
            Failure::Conflict("not_last_seat")
        );
        let mut b = Backend::new(true, true);
        assert_eq!(
            err(
                &mut b,
                Op::StartLastSeat {
                    principal_id: A.into(),
                    password: "x".into()
                }
            ),
            Failure::Conflict("not_last_seat")
        );
        assert_eq!(
            err(
                &mut b,
                Op::StartLastSeat {
                    principal_id: VIEWER_ID.into(),
                    password: "  ".into()
                }
            ),
            Failure::InvalidCredentials
        );
    }

    #[test]
    fn removing_a_seat_with_others_left_needs_no_second_factor() {
        let mut b = Backend::new(false, true);
        let Reply::Changed {
            seats, viewer_lost, ..
        } = ok(
            &mut b,
            Op::RemoveSeat {
                principal_id: A.into(),
                reason: REASON.into(),
                last: None,
            },
        )
        else {
            panic!()
        };
        assert_eq!((seats, viewer_lost), (1, false));
        // The viewer is now the last one.
        assert_eq!(
            err(&mut b, remove_viewer(None)),
            Failure::Conflict("last_seat_confirmation_required")
        );
    }

    #[test]
    fn a_self_revocation_with_other_seats_costs_the_viewer_their_access() {
        let mut b = Backend::new(false, true);
        let Reply::Changed {
            viewer_lost, seats, ..
        } = ok(&mut b, remove_viewer(None))
        else {
            panic!()
        };
        assert_eq!((viewer_lost, seats), (true, 1));
        assert_eq!(err(&mut b, Op::Seats), Failure::StaffIneligible);
    }

    #[test]
    fn plans_shape_only_the_next_request() {
        let mut b = Backend::new(false, true);
        let add = Op::AddSeat {
            principal_id: B.into(),
            reason: REASON.into(),
        };
        // The reply is lost, the write is not: the outcome is unknown, not "failed".
        assert_eq!(b.handle(&add, Plan::Disconnect), Err(Failure::Uncertain));
        assert!(b.member(B).unwrap().admin_seat);
        assert_eq!(
            b.handle(&Op::Seats, Plan::Disconnect),
            Err(Failure::Network)
        );
        // A competing admin acts first.
        let appoint = Op::Appoint {
            principal_id: B.into(),
            reason: REASON.into(),
            expires_at: None,
        };
        assert_eq!(
            b.handle(&appoint, Plan::Concurrent),
            Err(Failure::Conflict("duplicate_grant"))
        );
        // Expiry and lost permission persist until the fixture resets them.
        assert_eq!(
            b.handle(&Op::Seats, Plan::SessionExpired),
            Err(Failure::SessionExpired)
        );
        assert_eq!(
            b.handle(&Op::Seats, Plan::Normal),
            Err(Failure::SessionExpired)
        );
        b.sign_in();
        assert!(b.handle(&Op::Seats, Plan::Normal).is_ok());
        assert_eq!(
            b.handle(&Op::Seats, Plan::PermissionLost),
            Err(Failure::StaffIneligible)
        );
        b.sign_in();
        assert_eq!(
            b.handle(&Op::Seats, Plan::Normal),
            Err(Failure::StaffIneligible)
        );
    }

    #[test]
    fn a_competing_admin_seat_makes_the_confirmed_last_seat_stale() {
        let mut b = Backend::new(true, true);
        start(&mut b);
        let result = b.handle(&remove_viewer(last(true, Some(CODE))), Plan::Concurrent);
        // The competing seat arrived first; the removal still proceeds as an ordinary one, so the
        // reply must carry the true seat count for the UI to report, never "0 seats".
        let Ok(Reply::Changed { seats, .. }) = result else {
            panic!("{result:?}")
        };
        assert_eq!(seats, 1);
    }
}
