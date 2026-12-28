//! Pure state machines for `/members`, `/members/:principal_id`, and
//! `/members/:principal_id/last-seat`: the list read (fenced by the `ReadOwner` shared with
//! Product Web, #933), in-flight write gate, reauth replay validity, and the multi-step
//! last-seat challenge lifecycle.

use vink_read_lifecycle::{Intent, ReadOwner};
use vink_ui::{Content, EmptyKind, Phase, ProblemKind, RegionState};

use crate::api::{self, Failure};
use crate::ask::Ask;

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

/// `/members` list. The shared owner decides which answer may commit: one read at a time, a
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

/// What a member's profile says about their Moderator appointment. Groups never grant it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModerationStatus {
    None,
    Until(String),
    Indefinite,
    /// The appointment ended by itself and can be renewed.
    Expired(String),
    /// The appointment stands but gives nothing while the account is suspended.
    Suspended,
    Deleted,
}

pub fn moderation_status(member: &api::Member, now_secs: i64) -> ModerationStatus {
    if member.standing == "deleted" {
        return ModerationStatus::Deleted;
    }
    if member.appointment_id.is_none() {
        return ModerationStatus::None;
    }
    let ended = member
        .appointment_expires_at
        .as_ref()
        .filter(|at| vink_intl::timestamp_millis(at).is_some_and(|ms| ms <= now_secs * 1000));
    match (ended, &member.appointment_expires_at) {
        (Some(at), _) => ModerationStatus::Expired(at.clone()),
        _ if member.standing == "suspended" => ModerationStatus::Suspended,
        (None, Some(at)) => ModerationStatus::Until(at.clone()),
        (None, None) => ModerationStatus::Indefinite,
    }
}

impl ModerationStatus {
    /// `day` formats an instant in the browser's time zone.
    pub fn line(&self, day: impl Fn(&str) -> Option<String>) -> String {
        let dated = |prefix: &str, at: &str, without: &str| {
            day(at).map_or_else(|| without.to_owned(), |day| format!("{prefix} {day}"))
        };
        match self {
            Self::None => "Chưa có".into(),
            Self::Until(at) => dated("Tới", at, "Có thời hạn"),
            Self::Indefinite => "Vô hạn".into(),
            Self::Expired(at) => dated("Hết hạn", at, "Hết hạn"),
            Self::Suspended => "Chưa dùng được: tài khoản đang bị đình chỉ.".into(),
            Self::Deleted => "Tài khoản đã xóa".into(),
        }
    }

    pub const fn key(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Until(_) => "until",
            Self::Indefinite => "indefinite",
            Self::Expired(_) => "expired",
            Self::Suspended => "suspended",
            Self::Deleted => "deleted",
        }
    }

    /// Tone and icon of the status chip.
    pub const fn chip(&self) -> (&'static str, Option<vink_ui::IconName>) {
        use vink_ui::IconName as I;
        match self {
            Self::Until(_) | Self::Indefinite => ("ok", Some(I::Check)),
            Self::Expired(_) => ("warn", Some(I::Schedule)),
            Self::Suspended => ("warn", Some(I::Warning)),
            Self::None | Self::Deleted => ("neutral", None),
        }
    }

    pub const fn offers(&self) -> &'static [ModeratorOffer] {
        match self {
            Self::None => &[ModeratorOffer::Appoint],
            Self::Until(_) => &[ModeratorOffer::Renew, ModeratorOffer::Revoke],
            Self::Indefinite => &[ModeratorOffer::SetTerm, ModeratorOffer::Revoke],
            Self::Expired(_) => &[ModeratorOffer::AppointAgain],
            Self::Suspended => &[ModeratorOffer::Revoke],
            Self::Deleted => &[],
        }
    }
}

/// The buttons of the Moderator card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeratorOffer {
    Appoint,
    /// The App keeps an ended appointment, so appointing again renews it.
    AppointAgain,
    Renew,
    /// The App only extends a term; an indefinite one has none to extend.
    SetTerm,
    Revoke,
}

impl ModeratorOffer {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Appoint => "action-appoint",
            Self::AppointAgain => "action-appoint-again",
            Self::Renew => "action-renew",
            Self::SetTerm => "action-set-term",
            Self::Revoke => "action-revoke-mod",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Appoint => "Bổ nhiệm Moderator",
            Self::AppointAgain => "Bổ nhiệm lại",
            Self::Renew => "Gia hạn",
            Self::SetTerm => "Đổi thời hạn",
            Self::Revoke => "Thu hồi quyền",
        }
    }

    /// One filled button at most: the way in for someone without a working appointment.
    pub const fn variant(self, only: bool) -> vink_ui::ButtonVariant {
        use vink_ui::ButtonVariant as V;
        match self {
            Self::Appoint | Self::AppointAgain => V::Filled,
            Self::Renew | Self::SetTerm => V::Tonal,
            Self::Revoke if only => V::Tonal,
            Self::Revoke => V::Text,
        }
    }

    /// The command and its dialog; none where the App would always refuse.
    pub fn command(self, name: &str) -> Option<(Action, Ask)> {
        let name = name.to_owned();
        match self {
            Self::Appoint => Some((Action::Appoint, Ask::Appoint(name))),
            Self::AppointAgain => Some((Action::Renew, Ask::Appoint(name))),
            Self::Renew => Some((Action::Renew, Ask::Renew(name))),
            Self::SetTerm => None,
            Self::Revoke => Some((Action::RevokeModerator, Ask::RevokeModerator(name))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatStatus {
    None,
    /// Other Admins exist, or their number is not known yet; the App checks again.
    Held,
    Only,
}

pub fn seat_status(member: &api::Member, seats: Option<usize>) -> SeatStatus {
    match (member.admin_seat, seats) {
        (false, _) => SeatStatus::None,
        (true, Some(0 | 1)) => SeatStatus::Only,
        (true, _) => SeatStatus::Held,
    }
}

impl SeatStatus {
    pub const fn line(self) -> &'static str {
        match self {
            Self::None => "Chưa có",
            Self::Held => "Đang có ghế",
            Self::Only => "Ghế Admin duy nhất",
        }
    }

    /// Tone and icon of the status chip.
    pub const fn chip(self) -> (&'static str, Option<vink_ui::IconName>) {
        use vink_ui::IconName as I;
        match self {
            Self::None => ("neutral", None),
            Self::Held => ("ok", Some(I::Check)),
            Self::Only => ("warn", Some(I::Key)),
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Held => "held",
            Self::Only => "only",
        }
    }
}

/// The terms on offer: key, label and length in days (`None` is indefinite).
pub const TERMS: [(&str, &str, Option<i64>); 4] = [
    ("30d", "30 ngày", Some(30)),
    ("90d", "90 ngày", Some(90)),
    ("365d", "1 năm", Some(365)),
    ("indefinite", "Vô hạn", None),
];

/// The App refuses a term that does not end later than `current`, so it is not offered.
pub fn terms_after(
    current: Option<&str>,
    now_secs: i64,
) -> impl Iterator<Item = (&'static str, &'static str)> {
    let current = current.and_then(vink_intl::timestamp_millis);
    TERMS
        .into_iter()
        .filter(move |(_, _, days)| match (days, current) {
            (Some(days), Some(current)) => (now_secs + days * 86_400) * 1000 > current,
            _ => true,
        })
        .map(|(key, label, _)| (key, label))
}

pub fn term_label(key: &str) -> Option<&'static str> {
    TERMS
        .iter()
        .find(|(term, _, _)| *term == key)
        .map(|(_, label, _)| *label)
}

/// The expiry to send for a chosen term; `None` is indefinite.
pub fn term_expiry(key: &str, now_secs: i64) -> Option<String> {
    let days = TERMS.iter().find(|(term, _, _)| *term == key)?.2?;
    Some(rfc3339_after_days(now_secs, days))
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

    pub const fn has_term(self) -> bool {
        matches!(self, Self::Appoint | Self::Renew)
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

/// The authority the Admin saw when confirming.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    appointment_id: Option<String>,
    expires_at: Option<String>,
}

impl Seen {
    pub fn of(member: &api::Member) -> Self {
        Self {
            appointment_id: member.appointment_id.clone(),
            expires_at: member.appointment_expires_at.clone(),
        }
    }
}

/// Whether a confirmed write may be sent once after the person signed in again: only while the
/// authority it changes is still the one they confirmed against, and never for a bot.
pub fn intent_still_valid(
    action: Action,
    seen: &Seen,
    latest: &api::Member,
    seats: &[api::AdminSeat],
) -> bool {
    if latest.is_bot() {
        return false;
    }
    match action {
        Action::Appoint => latest.appointment_id.is_none() && latest.standing != "deleted",
        Action::Renew | Action::RevokeModerator => {
            latest.appointment_id.is_some() && *seen == Seen::of(latest)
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
            account_kind: Some(api::AccountKind::Member),
            display_name: format!("Thành viên {id}"),
            handle: Some(format!("user-{id}")),
            avatar: None,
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

    /// Table 2 of #1353: six Moderator states and three seat states, their words and buttons.
    #[test]
    fn a_profile_names_nine_authority_states_and_what_can_be_done() {
        const NOW: i64 = 1_797_811_200; // 2026-12-21T00:00:00Z
        let day = |at: &str| Some(format!("{}/{}/{}", &at[8..10], &at[5..7], &at[..4]));
        let member = |standing: &str, grant: bool, expires: Option<&str>| {
            let mut m = sample_member("p1");
            m.standing = standing.into();
            m.appointment_id = grant.then(|| "g1".into());
            m.appointment_expires_at = expires.map(Into::into);
            m
        };
        let table: [(api::Member, &str, &[&str]); 6] = [
            (
                member("active", false, None),
                "Chưa có",
                &["Bổ nhiệm Moderator"],
            ),
            (
                member("active", true, Some("2027-01-19T05:00:00Z")),
                "Tới 19/01/2027",
                &["Gia hạn", "Thu hồi quyền"],
            ),
            (
                member("active", true, None),
                "Vô hạn",
                &["Đổi thời hạn", "Thu hồi quyền"],
            ),
            (
                member("active", true, Some("2026-12-02T05:00:00Z")),
                "Hết hạn 02/12/2026",
                &["Bổ nhiệm lại"],
            ),
            (
                member("suspended", true, None),
                "Chưa dùng được: tài khoản đang bị đình chỉ.",
                &["Thu hồi quyền"],
            ),
            (member("deleted", true, None), "Tài khoản đã xóa", &[]),
        ];
        for (member, line, buttons) in table {
            let status = moderation_status(&member, NOW);
            assert_eq!(status.line(day), line);
            let labels: Vec<_> = status.offers().iter().map(|offer| offer.label()).collect();
            assert_eq!(labels, buttons, "{line}");
        }
        // A group membership or the public badge alone is no appointment.
        let mut grouped = sample_member("p1");
        grouped.is_moderator = true;
        grouped.group_ids = vec!["nhom".into()];
        assert_eq!(moderation_status(&grouped, NOW), ModerationStatus::None);

        let mut seated = sample_member("p1");
        assert_eq!(seat_status(&seated, Some(1)).line(), "Chưa có");
        seated.admin_seat = true;
        assert_eq!(seat_status(&seated, Some(2)).line(), "Đang có ghế");
        assert_eq!(seat_status(&seated, None), SeatStatus::Held);
        assert_eq!(seat_status(&seated, Some(1)).line(), "Ghế Admin duy nhất");
    }

    #[test]
    fn an_ended_appointment_is_renewed_and_only_later_terms_are_offered() {
        const NOW: i64 = 1_797_811_200;
        let (action, ask) = ModeratorOffer::AppointAgain.command("Khoa").unwrap();
        assert_eq!(action, Action::Renew);
        assert_eq!(ask.title(), "Bổ nhiệm Khoa làm Moderator?");
        let keys = |current| -> Vec<_> { terms_after(current, NOW).map(|(key, _)| key).collect() };
        assert_eq!(keys(None), ["30d", "90d", "365d", "indefinite"]);
        assert_eq!(
            keys(Some("2027-02-15T00:00:00Z")),
            ["90d", "365d", "indefinite"]
        );
        assert_eq!(keys(Some("2030-01-01T00:00:00Z")), ["indefinite"]);
        assert_eq!(term_expiry("indefinite", NOW), None);
        assert_eq!(
            term_expiry("30d", NOW).as_deref(),
            Some("2027-01-20T00:00:00Z")
        );
    }

    #[test]
    fn reauth_replay_rejects_stale_or_last_seat_transitions() {
        let mut m = sample_member("p1");
        let two_seats = vec![sample_seat("p1"), sample_seat("p2")];
        let one_seat = vec![sample_seat("p1")];

        let none = Seen::of(&m);
        assert!(intent_still_valid(Action::Appoint, &none, &m, &two_seats));
        m.appointment_id = Some("g1".into());
        assert!(!intent_still_valid(Action::Appoint, &none, &m, &two_seats));
        let seen = Seen::of(&m);
        for action in [Action::Renew, Action::RevokeModerator] {
            assert!(intent_still_valid(action, &seen, &m, &two_seats));
            // Another Admin appointed anew, or only moved the end of the same appointment.
            let mut replaced = m.clone();
            replaced.appointment_id = Some("g2".into());
            assert!(!intent_still_valid(action, &seen, &replaced, &two_seats));
            let mut moved = m.clone();
            moved.appointment_expires_at = Some("2027-01-19T00:00:00Z".into());
            assert!(!intent_still_valid(action, &seen, &moved, &two_seats));
            assert!(!intent_still_valid(
                action,
                &seen,
                &sample_member("p1"),
                &two_seats
            ));
        }

        m.admin_seat = true;
        assert!(intent_still_valid(
            Action::RemoveSeat,
            &seen,
            &m,
            &two_seats
        ));
        assert!(
            !intent_still_valid(Action::RemoveSeat, &seen, &m, &one_seat),
            "must not replay regular RemoveSeat when it became the last seat"
        );
    }

    /// #1293 AC-03: the replay follows the App's rule. Only a declared bot is held back; an App
    /// that names no kind, or one this page does not know, still decides for itself.
    #[test]
    fn reauth_replay_never_sends_a_role_change_for_a_bot() {
        let seats = [sample_seat("p2"), sample_seat("p3")];
        let with = |kind, appointed: bool, seated| {
            let mut m = sample_member("p1");
            m.account_kind = kind;
            m.appointment_id = appointed.then(|| "g1".into());
            m.admin_seat = seated;
            m
        };
        for (action, appointed, seated) in [
            (Action::Appoint, false, false),
            (Action::Renew, true, false),
            (Action::RevokeModerator, true, false),
            (Action::AddSeat, false, false),
            (Action::RemoveSeat, false, true),
        ] {
            let valid = |kind| {
                let latest = with(kind, appointed, seated);
                intent_still_valid(action, &Seen::of(&latest), &latest, &seats)
            };
            assert!(!valid(Some(api::AccountKind::Bot)), "{action:?}");
            for kind in [
                None,
                Some(api::AccountKind::Member),
                Some(api::AccountKind::Unknown),
            ] {
                assert!(valid(kind), "{action:?} {kind:?}");
            }
        }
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
