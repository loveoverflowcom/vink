//! Pure state machines for `/thanh-vien`, `/thanh-vien/:principal_id`, and
//! `/thanh-vien/:principal_id/ghe-cuoi`: the list read (fenced by the `ReadOwner` shared with
//! Product Web, #933), in-flight write gate, reauth replay validity, and the multi-step
//! last-seat challenge lifecycle.

use vink_read_lifecycle::{Intent, ReadOwner};
use vink_ui::{Content, EmptyKind, Phase, ProblemKind, RegionState};

use crate::api::{self, Failure};

/// Maximum `GrantNote` length accepted by the App (`services/vink-app`).
pub const MAX_REASON: usize = 200;

/// Read ticket of the member list: the shared owner's ticket, scoped by the trimmed query.
pub type ReadTicket = vink_read_lifecycle::ReadTicket<String>;

/// Profile and last-seat reads answer for one principal under one Staff session. The shared
/// `ReadOwner` (#933) lets only the newest read for that pair commit: a reload after a write,
/// another principal or a new session generation fences every earlier answer.
pub type SubjectReads = ReadOwner<(String, String)>;
pub type SubjectTicket = vink_read_lifecycle::ReadTicket<(String, String)>;

/// Start a head read for `principal_id` in `session_scope`, superseding any earlier one.
/// `None` only once the owner is disposed.
pub fn begin_subject_read(
    reads: &mut SubjectReads,
    session_scope: &str,
    principal_id: &str,
) -> Option<SubjectTicket> {
    reads.change_scope((session_scope.to_owned(), principal_id.to_owned()));
    reads.begin(Intent::Refresh, None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadOutcome {
    Applied,
    /// Superseded or no active read; response must be ignored.
    Stale,
}

pub fn problem_kind(failure: &Failure) -> ProblemKind {
    match failure {
        Failure::Network => ProblemKind::Network,
        Failure::Unauthenticated => ProblemKind::SessionExpired,
        Failure::Ineligible | Failure::Forbidden | Failure::AccountDisabled => {
            ProblemKind::Forbidden
        }
        Failure::Reauthenticate => ProblemKind::AuthRequired,
        Failure::NotFound => ProblemKind::NotFound,
        _ => ProblemKind::Unknown,
    }
}

/// `/thanh-vien` list. The shared owner decides which answer may commit: one read at a time, a
/// search always supersedes the previous one (same query included). Staff keeps its own append
/// (rows already shown are skipped), error projection and refusal: lost authority drops rows.
#[derive(Clone, Debug)]
pub struct ListState {
    pub input: String,
    reads: ReadOwner<String>,
    items: Vec<api::Member>,
    next_cursor: Option<String>,
    loaded: bool,
    failed: Option<ProblemKind>,
    pub scroll_y: f64,
    pub focus: Option<String>,
}

impl Default for ListState {
    fn default() -> Self {
        Self {
            input: String::new(),
            reads: ReadOwner::new(String::new()),
            items: Vec::new(),
            next_cursor: None,
            loaded: false,
            failed: None,
            scroll_y: 0.0,
            focus: None,
        }
    }
}

impl ListState {
    pub fn q(&self) -> &str {
        self.reads.scope()
    }

    pub fn items(&self) -> &[api::Member] {
        &self.items
    }

    pub fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    pub fn reading(&self) -> bool {
        self.reads.in_flight_intent().is_some()
    }

    pub fn failed(&self) -> Option<ProblemKind> {
        self.failed
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn begin_search(&mut self, q: &str) -> Option<ReadTicket> {
        self.reads.change_scope(q.trim().into());
        self.input = q.into();
        self.items.clear();
        self.next_cursor = None;
        self.loaded = false;
        self.failed = None;
        self.scroll_y = 0.0;
        self.focus = None;
        self.reads.begin(Intent::Initial, None)
    }

    pub fn begin_more(&mut self) -> Option<ReadTicket> {
        if !self.loaded {
            return None;
        }
        let ticket = self
            .reads
            .begin(Intent::Append, Some(self.next_cursor.clone()?))?;
        self.failed = None;
        Some(ticket)
    }

    pub fn retry(&mut self) -> Option<ReadTicket> {
        if self.reading() {
            return None;
        }
        if self.loaded {
            self.begin_more()
        } else {
            let q = self.q().to_owned();
            self.begin_search(&q)
        }
    }

    pub fn complete(
        &mut self,
        ticket: &ReadTicket,
        result: Result<api::MemberPage, Failure>,
    ) -> ReadOutcome {
        if !self.reads.finish(ticket) {
            return ReadOutcome::Stale;
        }
        match result {
            Ok(page) => {
                self.failed = None;
                self.loaded = true;
                for item in page.items {
                    if !self
                        .items
                        .iter()
                        .any(|existing| existing.principal_id == item.principal_id)
                    {
                        self.items.push(item);
                    }
                }
                self.next_cursor = page.next_cursor;
            }
            Err(failure) => {
                let kind = problem_kind(&failure);
                // Lost authority keeps none of the rows it loaded. No older answer can bring
                // them back: finishing this flight already superseded every earlier ticket.
                if matches!(kind, ProblemKind::Forbidden | ProblemKind::SessionExpired) {
                    self.items.clear();
                    self.next_cursor = None;
                    self.loaded = false;
                }
                self.failed = Some(kind);
            }
        }
        ReadOutcome::Applied
    }

    pub fn patch(&mut self, member: &api::Member) {
        if let Some(row) = self
            .items
            .iter_mut()
            .find(|existing| existing.principal_id == member.principal_id)
        {
            *row = member.clone();
        }
    }

    pub fn region(&self) -> RegionState {
        let content = if !self.loaded && self.items.is_empty() {
            Content::Absent
        } else if self.items.is_empty() {
            Content::Empty(if self.q().is_empty() {
                EmptyKind::FirstUse
            } else {
                EmptyKind::NoResults
            })
        } else {
            Content::PRESENT
        };
        let phase = if self.reading() {
            Phase::LOADING
        } else if let Some(kind) = self.failed {
            Phase::Failed(kind)
        } else if content == Content::Absent {
            Phase::LOADING
        } else {
            Phase::Idle
        };
        RegionState::new(content, phase)
    }

    pub fn summary(&self) -> String {
        match (self.reading(), self.loaded, self.items.len()) {
            (true, false, _) => "Đang tải thành viên…".into(),
            (true, true, n) => format!("Đang tải thêm · đã tải {n} thành viên"),
            (false, true, 0) if self.q().is_empty() => "Chưa có thành viên nào".into(),
            (false, true, 0) => "Không có thành viên khớp".into(),
            (false, true, n) if self.has_more() => format!("Đã tải {n} thành viên · còn nữa"),
            (false, true, n) => format!("Đã tải {n} thành viên · hết danh sách"),
            (false, false, _) if self.failed.is_some() => "Chưa tải được thành viên".into(),
            _ => "Đang tải thành viên…".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModerationStatus {
    None,
    Appointed { expires_at: Option<String> },
    ViaGroup,
}

pub fn moderation_status(member: &api::Member) -> ModerationStatus {
    match (&member.appointment_id, member.is_moderator) {
        (Some(_), _) => ModerationStatus::Appointed {
            expires_at: member.appointment_expires_at.clone(),
        },
        (None, true) => ModerationStatus::ViaGroup,
        (None, false) => ModerationStatus::None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Appoint,
    Renew,
    RevokeModerator,
    AddSeat,
    RemoveSeat,
}

impl Action {
    pub const fn is_moderator(self) -> bool {
        matches!(self, Self::Appoint | Self::Renew | Self::RevokeModerator)
    }

    pub const fn is_danger(self) -> bool {
        matches!(self, Self::RevokeModerator | Self::RemoveSeat)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteTicket {
    seq: u64,
    pub subject: String,
    pub action: Action,
}

#[derive(Clone, Debug, Default)]
pub struct InFlight {
    next: u64,
    open: Option<WriteTicket>,
}

impl InFlight {
    pub fn begin(&mut self, subject: &str, action: Action) -> Option<WriteTicket> {
        if self.open.is_some() {
            return None;
        }
        self.next += 1;
        let ticket = WriteTicket {
            seq: self.next,
            subject: subject.into(),
            action,
        };
        self.open = Some(ticket.clone());
        Some(ticket)
    }

    pub fn busy(&self) -> bool {
        self.open.is_some()
    }

    pub fn current(&self) -> Option<&WriteTicket> {
        self.open.as_ref()
    }

    pub fn finish(&mut self, ticket: &WriteTicket) -> bool {
        if self.open.as_ref() == Some(ticket) {
            self.open = None;
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.open = None;
    }
}

/// Checks whether a previously confirmed write intent is still valid to replay once after MFA.
pub fn intent_still_valid(
    action: Action,
    original_appointment_id: Option<&str>,
    latest: &api::Member,
    seats: &[api::AdminSeat],
) -> bool {
    match action {
        Action::Appoint => latest.appointment_id.is_none() && latest.standing != "deleted",
        Action::Renew | Action::RevokeModerator => {
            latest.appointment_id.is_some()
                && (original_appointment_id.is_none()
                    || latest.appointment_id.as_deref() == original_appointment_id)
        }
        Action::AddSeat => !latest.admin_seat && latest.standing != "deleted",
        // Never replay a regular seat removal if it became the last Admin seat.
        Action::RemoveSeat => latest.admin_seat && seats.len() > 1,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Consequence,
    Credentials,
    Code,
}

impl Step {
    pub const fn number(self) -> usize {
        match self {
            Self::Consequence => 1,
            Self::Credentials => 2,
            Self::Code => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowTicket {
    flow: u64,
    step: Step,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastSeatFlow {
    id: u64,
    pub target: String,
    pub session_scope: String,
    pub basis: Vec<String>,
    pub step: Step,
    pub reason: String,
    pub understood: bool,
    pub challenge_expires_at: Option<String>,
    busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    Reason(&'static str),
    NotUnderstood,
}

impl LastSeatFlow {
    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn proceed(&mut self) -> Result<(), Blocked> {
        if let Some(message) = reason_error(&self.reason) {
            return Err(Blocked::Reason(message));
        }
        if !self.understood {
            return Err(Blocked::NotUnderstood);
        }
        self.step = Step::Credentials;
        Ok(())
    }

    pub fn begin(&mut self) -> Option<FlowTicket> {
        if self.busy || !matches!(self.step, Step::Credentials | Step::Code) {
            return None;
        }
        self.busy = true;
        Some(FlowTicket {
            flow: self.id,
            step: self.step,
        })
    }

    fn accepts(&self, ticket: FlowTicket) -> bool {
        self.busy && ticket.flow == self.id && ticket.step == self.step
    }

    pub fn challenge_sent(&mut self, ticket: FlowTicket, expires_at: String) -> bool {
        if !self.accepts(ticket) || self.step != Step::Credentials {
            return false;
        }
        self.busy = false;
        self.challenge_expires_at = Some(expires_at);
        self.step = Step::Code;
        true
    }

    pub fn finish(&mut self, ticket: FlowTicket) -> bool {
        if !self.accepts(ticket) || self.step != Step::Code {
            return false;
        }
        self.busy = false;
        true
    }

    pub fn refused(&mut self, ticket: FlowTicket) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.busy = false;
        true
    }

    pub fn restart_challenge(&mut self, session_scope: String) {
        self.busy = false;
        self.challenge_expires_at = None;
        self.session_scope = session_scope;
        self.step = Step::Credentials;
    }

    pub fn basis_holds(&self, seats: &[api::AdminSeat]) -> bool {
        let mut a = self.basis.clone();
        let mut b: Vec<String> = seats.iter().map(|s| s.principal_id.clone()).collect();
        a.sort();
        b.sort();
        a == b && b.len() == 1
    }

    pub fn session_matches(&self, current_scope: Option<&str>) -> bool {
        current_scope.is_some_and(|scope| scope == self.session_scope)
    }
}

#[derive(Clone, Debug, Default)]
pub struct FlowOwner {
    next: u64,
    flow: Option<LastSeatFlow>,
}

impl FlowOwner {
    pub fn open(
        &mut self,
        target: &str,
        session_scope: String,
        seats: &[api::AdminSeat],
    ) -> &mut LastSeatFlow {
        self.next += 1;
        let basis = seats.iter().map(|s| s.principal_id.clone()).collect();
        self.flow.insert(LastSeatFlow {
            id: self.next,
            target: target.into(),
            session_scope,
            basis,
            step: Step::Consequence,
            reason: String::new(),
            understood: false,
            challenge_expires_at: None,
            busy: false,
        })
    }

    pub fn close(&mut self) {
        self.flow = None;
    }

    pub fn get(&self) -> Option<&LastSeatFlow> {
        self.flow.as_ref()
    }

    pub fn for_target(&mut self, target: &str) -> Option<&mut LastSeatFlow> {
        self.flow.as_mut().filter(|flow| flow.target == target)
    }
}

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

pub fn code_digits(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

pub fn rfc3339_after_days(now_secs: i64, days: i64) -> String {
    let secs = now_secs.saturating_add(days.saturating_mul(86_400));
    let days_epoch = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days_epoch);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub fn now_unix_seconds() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0).floor() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_member(id: &str) -> api::Member {
        api::Member {
            principal_id: id.into(),
            display_name: format!("Thành viên {id}"),
            handle: Some(format!("user-{id}")),
            standing: "active".into(),
            admin_seat: false,
            is_moderator: false,
            appointment_id: None,
            appointment_expires_at: None,
            grant_ids: Vec::new(),
            group_ids: Vec::new(),
        }
    }

    fn sample_seat(id: &str) -> api::AdminSeat {
        api::AdminSeat {
            principal_id: id.into(),
            display_name: format!("Admin {id}"),
            created_at: "2026-12-04T04:00:00Z".into(),
        }
    }

    #[test]
    fn list_state_drops_stale_replies_and_preserves_rows_on_load_more_error() {
        let mut list = ListState::default();
        let t1 = list.begin_search("").unwrap();
        let page1 = api::MemberPage {
            items: vec![sample_member("1"), sample_member("2")],
            next_cursor: Some("c1".into()),
        };
        assert_eq!(list.complete(&t1, Ok(page1)), ReadOutcome::Applied);
        assert_eq!(list.items().len(), 2);
        assert!(list.has_more());

        let t_more = list.begin_more().expect("next page ticket");
        assert!(list.begin_more().is_none(), "one read at a time");
        assert_eq!(
            list.complete(&t_more, Err(Failure::Network)),
            ReadOutcome::Applied
        );
        assert_eq!(list.items().len(), 2, "existing rows preserved");
        assert_eq!(list.failed(), Some(ProblemKind::Network));

        let t_retry = list.retry().expect("retry keeps cursor");
        assert_eq!(t_retry.cursor.as_deref(), Some("c1"));
        let late_from_t1 = api::MemberPage {
            items: vec![sample_member("99")],
            next_cursor: None,
        };
        assert_eq!(list.complete(&t1, Ok(late_from_t1)), ReadOutcome::Stale);

        let t2 = list.begin_search("tuyết").unwrap();
        assert!(!list.has_more() && list.items().is_empty());
        assert_eq!(
            list.complete(
                &t_retry,
                Ok(api::MemberPage {
                    items: vec![sample_member("3")],
                    next_cursor: None
                })
            ),
            ReadOutcome::Stale
        );
        assert_eq!(
            list.complete(
                &t2,
                Ok(api::MemberPage {
                    items: vec![sample_member("4")],
                    next_cursor: None
                })
            ),
            ReadOutcome::Applied
        );
        assert_eq!(list.items().len(), 1);
        assert_eq!(list.items()[0].principal_id, "4");
    }

    fn page(ids: &[&str], next: Option<&str>) -> Result<api::MemberPage, Failure> {
        Ok(api::MemberPage {
            items: ids.iter().map(|id| sample_member(id)).collect(),
            next_cursor: next.map(Into::into),
        })
    }

    #[test]
    fn list_state_fences_query_aba_and_same_query_resubmit() {
        let mut list = ListState::default();
        let a = list.begin_search(" an ").unwrap();
        assert_eq!(a.scope, "an");
        let b = list.begin_search("bình").unwrap();
        let a_again = list.begin_search("an").unwrap();
        assert_eq!(list.complete(&a, page(&["a1"], None)), ReadOutcome::Stale);
        assert_eq!(list.complete(&b, page(&["b1"], None)), ReadOutcome::Stale);
        assert!(list.reading(), "the current search is still in flight");
        // Submitting the same query while it loads starts over; the earlier answer is dropped.
        let resubmit = list.begin_search("an").unwrap();
        assert_eq!(
            list.complete(&a_again, page(&["a2"], None)),
            ReadOutcome::Stale
        );
        assert_eq!(
            list.complete(&resubmit, page(&["a3"], Some("c1"))),
            ReadOutcome::Applied
        );
        assert_eq!(list.items()[0].principal_id, "a3");
        assert_eq!(list.q(), "an");
        assert!(
            list.retry()
                .is_some_and(|t| t.cursor.as_deref() == Some("c1"))
        );
    }

    #[test]
    fn lost_authority_drops_rows_and_late_answers_cannot_restore_them() {
        let mut list = ListState::default();
        let head = list.begin_search("").unwrap();
        list.complete(&head, page(&["1", "2"], Some("c1")));
        let more = list.begin_more().unwrap();
        // A reply to the earlier search, delayed past the refusal of the current read.
        let late = head.clone();
        assert_eq!(
            list.complete(&more, Err(Failure::Forbidden)),
            ReadOutcome::Applied
        );
        assert!(list.items().is_empty() && !list.has_more() && !list.loaded());
        assert_eq!(list.failed(), Some(ProblemKind::Forbidden));
        assert_eq!(
            list.complete(&late, page(&["1"], Some("c1"))),
            ReadOutcome::Stale
        );
        assert_eq!(list.complete(&more, page(&["3"], None)), ReadOutcome::Stale);
        assert!(list.items().is_empty());
        assert_eq!(list.region().content, Content::Absent);

        let mut expired = ListState::default();
        let head = expired.begin_search("").unwrap();
        expired.complete(&head, page(&["1"], None));
        let again = expired.begin_search("").unwrap();
        expired.complete(&again, Err(Failure::Unauthenticated));
        assert!(expired.items().is_empty());
        // A transient failure is not a refusal: loaded rows stay.
        let mut offline = ListState::default();
        let head = offline.begin_search("").unwrap();
        offline.complete(&head, page(&["1"], Some("c1")));
        let more = offline.begin_more().unwrap();
        offline.complete(&more, Err(Failure::Network));
        assert_eq!(offline.items().len(), 1);
    }

    #[test]
    fn in_flight_gate_prevents_double_submit() {
        let mut gate = InFlight::default();
        let first = gate.begin("p1", Action::AddSeat).expect("first write");
        assert!(gate.busy());
        assert_eq!(gate.begin("p1", Action::AddSeat), None);
        assert!(gate.finish(&first));
        assert!(!gate.finish(&first));
        assert!(!gate.busy());
    }

    #[test]
    fn reauth_replay_rejects_stale_or_last_seat_transitions() {
        let mut m = sample_member("p1");
        let two_seats = vec![sample_seat("p1"), sample_seat("p2")];
        let one_seat = vec![sample_seat("p1")];

        assert!(intent_still_valid(Action::Appoint, None, &m, &two_seats));
        m.appointment_id = Some("g1".into());
        assert!(!intent_still_valid(Action::Appoint, None, &m, &two_seats));
        assert!(intent_still_valid(
            Action::Renew,
            Some("g1"),
            &m,
            &two_seats
        ));
        assert!(!intent_still_valid(
            Action::Renew,
            Some("g0"),
            &m,
            &two_seats
        ));

        m.admin_seat = true;
        assert!(intent_still_valid(Action::RemoveSeat, None, &m, &two_seats));
        assert!(
            !intent_still_valid(Action::RemoveSeat, None, &m, &one_seat),
            "must not replay regular RemoveSeat when it became the last seat"
        );
    }

    #[test]
    fn last_seat_flow_enforces_order_basis_and_session_scope() {
        let mut owner = FlowOwner::default();
        let f = owner.open("p1", "scope-1".into(), &[sample_seat("p1")]);
        assert!(matches!(f.proceed(), Err(Blocked::Reason(_))));
        f.reason = "Bàn giao ghế".into();
        assert_eq!(f.proceed(), Err(Blocked::NotUnderstood));
        f.understood = true;
        assert_eq!(f.proceed(), Ok(()));
        assert_eq!(f.step, Step::Credentials);

        let t_cred = f.begin().unwrap();
        assert!(f.challenge_sent(t_cred, "2026-12-08T12:00:00Z".into()));
        assert_eq!(f.step, Step::Code);
        assert!(f.session_matches(Some("scope-1")));
        assert!(!f.session_matches(Some("scope-2")));
        assert!(f.basis_holds(&[sample_seat("p1")]));
        assert!(!f.basis_holds(&[sample_seat("p1"), sample_seat("p2")]));

        f.restart_challenge("scope-2".into());
        assert_eq!(f.step, Step::Credentials);
        assert!(f.session_matches(Some("scope-2")));
    }

    #[test]
    fn reason_and_timestamp_helpers_match_backend_constraints() {
        assert!(reason_error("").is_some());
        assert!(reason_error("dòng 1\ndòng 2").is_some());
        assert!(reason_error(&"a".repeat(201)).is_some());
        assert_eq!(reason_error("  Hợp lệ  "), None);
        assert_eq!(code_digits(" 042 917 ").as_deref(), Some("042917"));
        assert_eq!(
            rfc3339_after_days(1_796_356_800, 30),
            "2027-01-03T04:00:00Z"
        );
    }

    #[test]
    fn list_summary_distinguishes_empty_directory_from_empty_search() {
        let mut list = ListState::default();
        let t1 = list.begin_search("").unwrap();
        assert_eq!(list.summary(), "Đang tải thành viên…");
        assert_eq!(
            list.complete(
                &t1,
                Ok(api::MemberPage {
                    items: Vec::new(),
                    next_cursor: None
                })
            ),
            ReadOutcome::Applied
        );
        assert_eq!(list.summary(), "Chưa có thành viên nào");

        let t2 = list.begin_search("khong-co").unwrap();
        assert_eq!(
            list.complete(
                &t2,
                Ok(api::MemberPage {
                    items: Vec::new(),
                    next_cursor: None
                })
            ),
            ReadOutcome::Applied
        );
        assert_eq!(list.summary(), "Không có thành viên khớp");
    }

    #[test]
    fn subject_reads_commit_only_the_newest_read_for_principal_and_session() {
        let mut reads = SubjectReads::new(Default::default());
        let a1 = begin_subject_read(&mut reads, "admin/1", "a").unwrap();
        let a2 = begin_subject_read(&mut reads, "admin/1", "a").unwrap();
        assert!(
            !reads.accepts(&a1),
            "a reload after a write supersedes the earlier read"
        );
        assert!(reads.accepts(&a2));
        let b = begin_subject_read(&mut reads, "admin/1", "b").unwrap();
        assert!(
            !reads.accepts(&a2),
            "another principal fences the old answer"
        );
        let a3 = begin_subject_read(&mut reads, "admin/2", "a").unwrap();
        assert!(
            !reads.accepts(&b) && !reads.accepts(&a1),
            "A -> B -> A after step-up stays fenced"
        );
        assert!(reads.finish(&a3));
        assert!(!reads.accepts(&a3), "a finished read cannot commit twice");
        reads.dispose();
        assert!(begin_subject_read(&mut reads, "admin/2", "a").is_none());
    }
}
