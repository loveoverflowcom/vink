//! One CAS at a time, rebuilt from the current profile and one explicit field intent.
use crate::contract::profile::{OwnProfile, Policies, SaveProfile, Visibility};
use std::collections::BTreeMap;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Field {
    Name,
    Bio,
    Policy(Policy),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Policy {
    Bio,
    FollowersList,
    FollowersCount,
    Following,
}

impl Policy {
    pub(super) const ALL: [Self; 4] = [
        Self::Bio,
        Self::FollowersList,
        Self::FollowersCount,
        Self::Following,
    ];
    /// What the policy guards.
    #[cfg(any(test, feature = "browser"))]
    pub(super) fn subject(self) -> &'static str {
        match self {
            Self::Bio => "Giới thiệu",
            Self::FollowersList => "Danh sách người theo dõi",
            Self::FollowersCount => "Số người theo dõi",
            Self::Following => "Đang theo dõi",
        }
    }
    pub fn visibility(self, policies: Policies) -> Visibility {
        match self {
            Self::Bio => policies.bio,
            Self::FollowersList => policies.followers_list,
            Self::FollowersCount => policies.followers_count,
            Self::Following => policies.following_visibility(),
        }
    }

    fn apply(self, command: &mut SaveProfile, visibility: Visibility) {
        let policies = &mut command.policies;
        let (target, key) = match self {
            Self::Bio => (&mut policies.bio, "bio"),
            Self::FollowersList => (&mut policies.followers_list, "followers_list"),
            Self::FollowersCount => (&mut policies.followers_count, "followers_count"),
            Self::Following => {
                policies.following_list = visibility;
                policies.following_count = visibility;
                command.following_visibility = Some(visibility);
                return;
            }
        };
        *target = visibility;
        if visibility == Visibility::Everyone {
            command.confirmed_public_field = Some(key.into());
        }
    }
}
impl Field {
    #[cfg(feature = "browser")]
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Name => "profile-pen-name",
            Self::Bio => "profile-bio",
            Self::Policy(p) => match p {
                Policy::Bio => "profile-bio-policy",
                Policy::FollowersList => "profile-followers-list",
                Policy::FollowersCount => "profile-followers-count",
                Policy::Following => "profile-following-visibility",
            },
        }
    }
    #[cfg(any(test, feature = "browser"))]
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Name => "Bút danh",
            Self::Bio => "Giới thiệu",
            // The text and its policy save apart, so a status or a retry must tell them apart.
            Self::Policy(Policy::Bio) => "Quyền xem Giới thiệu",
            Self::Policy(p) => p.subject(),
        }
    }
    fn stored(self, profile: &OwnProfile) -> Value {
        match self {
            Self::Name => Value::Name(profile.pen_name.clone()),
            Self::Bio => Value::Bio(profile.bio.clone()),
            Self::Policy(p) => Value::Policy(p, p.visibility(profile.policies)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Name(String),
    Bio(Option<String>),
    Policy(Policy, Visibility),
}
impl Value {
    fn apply(&self, command: &mut SaveProfile) {
        match self {
            Self::Name(s) => command.pen_name.clone_from(s),
            Self::Bio(s) => command.bio.clone_from(s),
            Self::Policy(policy, visibility) => policy.apply(command, *visibility),
        }
    }
    fn display(&self) -> String {
        match self {
            Self::Name(s) => s.clone(),
            Self::Bio(s) => s.clone().unwrap_or_default(),
            Self::Policy(_, Visibility::Owner) => "Chỉ mình tôi".into(),
            Self::Policy(_, Visibility::Everyone) => "Công khai".into(),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    #[default]
    Idle,
    Queued,
    Saving,
    CheckFailed,
    RefreshFailed,
    Retry,
    Unconfirmed,
    Invalid,
    ReviewPrivacy,
    Saved,
}
/// What the ✓ / ✕ pair beside a text field can do now. Leaving the field decides nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Confirm {
    /// The field shows the stored text.
    Hidden,
    /// The text on screen is the one being written.
    Saving,
    /// `cancel` is false while the outcome of exactly this text is unknown: nothing to return to.
    Ready { retry: bool, cancel: bool },
}

#[derive(Debug, Default)]
struct Edit {
    policy_version: Option<i64>,
    raw: Option<String>,
    generation: u64,
    intent: Option<(u64, Value)>,
    status: Status,
    rebased: bool,
    invalid: bool,
    notice_version: i64,
}
#[derive(Debug, Clone)]
pub(super) struct Flight {
    pub field: Field,
    generation: u64,
    pub command: SaveProfile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadBack {
    Stale(i64),
    Unknown,
}

#[derive(Debug)]
pub(super) struct Editor {
    pub acked: OwnProfile,
    edits: BTreeMap<Field, Edit>,
    pub flight: Option<Flight>,
    pub reading: bool,
    pub recovery: Option<ReadBack>,
    pub refreshing: bool,
    pub avatar_writing: bool,
    pub refresh_due: bool,
}
impl Editor {
    pub fn new(acked: OwnProfile) -> Self {
        Self {
            acked,
            edits: BTreeMap::new(),
            flight: None,
            reading: false,
            recovery: None,
            refreshing: false,
            avatar_writing: false,
            refresh_due: false,
        }
    }
    pub fn text(&self, field: Field) -> String {
        self.edits
            .get(&field)
            .and_then(|e| e.raw.clone())
            .unwrap_or_else(|| field.stored(&self.acked).display())
    }
    pub fn begin_refresh(&mut self) -> bool {
        if !self.refresh_due || self.refreshing || self.flight.is_some() || self.avatar_writing {
            return false;
        }
        self.refresh_due = false;
        self.refreshing = true;
        true
    }
    pub fn input(&mut self, field: Field, raw: String) {
        let stored = field.stored(&self.acked).display();
        let active = self.flight.as_ref().is_some_and(|f| f.field == field);
        let edit = self.edits.entry(field).or_default();
        if *edit.raw.as_ref().unwrap_or(&stored) == raw {
            return;
        }
        // A finished attempt belongs to its original text. New typing must not inherit
        // the retry action or keep a leave guard after restoring the current profile.
        if !active && matches!(edit.status, Status::Retry | Status::Unconfirmed) {
            *edit = Edit::default();
        }
        if !active && edit.intent.is_none() && raw == stored {
            // Typing back to the stored text leaves nothing to save, cancel or guard.
            *edit = Edit::default();
            return;
        }
        edit.raw = Some(raw);
        edit.invalid = false;
        edit.generation += 1;
        if edit.status == Status::Saved {
            edit.status = Status::Idle
        }
    }
    pub fn commit(&mut self, field: Field) {
        let Some(raw) = self.edits.get(&field).and_then(|e| e.raw.as_deref()) else {
            return;
        };
        let value = match field {
            Field::Name => {
                let text: String = raw.trim().nfc().collect();
                (!text.is_empty()
                    && text.chars().count() <= 80
                    && !text.chars().any(char::is_control))
                .then_some(Value::Name(text))
            }
            Field::Bio => {
                let text = raw.trim().replace("\r\n", "\n");
                (text.chars().count() <= 500 && !text.chars().any(|c| c.is_control() && c != '\n'))
                    .then(|| Value::Bio((!text.is_empty()).then_some(text)))
            }
            Field::Policy(_) => return,
        };
        if let Some(value) = value {
            self.enqueue(field, value)
        } else {
            self.edits.entry(field).or_default().invalid = true;
        }
    }
    pub fn set_policy(&mut self, policy: Policy, visibility: Visibility, version: i64) {
        let field = Field::Policy(policy);
        if version != self.acked.profile_version {
            self.discard_policy(field);
            return;
        }
        self.enqueue(field, Value::Policy(policy, visibility));
        self.edits.entry(field).or_default().policy_version = Some(version);
    }

    fn enqueue(&mut self, field: Field, value: Value) {
        let active = self.flight.as_ref().is_some_and(|f| f.field == field);
        let edit = self.edits.entry(field).or_default();
        if edit
            .intent
            .as_ref()
            .is_some_and(|(generation, saved)| *generation == edit.generation && *saved == value)
        {
            return;
        }
        if !active && value == field.stored(&self.acked) {
            *edit = Edit::default();
            return;
        }
        edit.intent = Some((edit.generation, value));
        edit.status = Status::Queued;
        edit.rebased = false;
    }

    fn discard_policy(&mut self, field: Field) {
        self.edits.insert(
            field,
            Edit {
                status: Status::ReviewPrivacy,
                ..Edit::default()
            },
        );
    }

    pub fn escape(&mut self, field: Field) {
        let Some(e) = self.edits.get_mut(&field) else {
            return;
        };
        if let Some((generation, value)) = &e.intent
            && !matches!(e.status, Status::Retry | Status::Unconfirmed)
        {
            e.raw = Some(value.display());
            e.generation = *generation;
            e.invalid = false;
        } else {
            e.raw = None;
            e.intent = None;
            e.status = Status::Idle;
            e.invalid = false;
        }
    }
    pub fn invalid(&self, field: Field) -> bool {
        self.edits.get(&field).is_some_and(|e| e.invalid)
    }
    pub fn status(&self, field: Field) -> Status {
        let active = self.flight.as_ref().is_some_and(|f| f.field == field);
        if active
            && !self.reading
            && let Some(reason) = self.recovery
        {
            return match reason {
                ReadBack::Stale(_) => Status::RefreshFailed,
                ReadBack::Unknown => Status::CheckFailed,
            };
        }
        self.edits.get(&field).map_or(Status::Idle, |e| {
            if e.invalid {
                Status::Invalid
            } else if e.raw.is_some() && e.intent.as_ref().is_some_and(|(g, _)| *g != e.generation)
            {
                // The queue still owns an older confirmation, not the text on screen.
                Status::Idle
            } else if active {
                Status::Saving
            } else {
                e.status
            }
        })
    }
    pub fn confirm(&self, field: Field) -> Confirm {
        let Some(edit) = self.edits.get(&field) else {
            return Confirm::Hidden;
        };
        let decided = edit
            .intent
            .as_ref()
            .is_some_and(|(generation, _)| *generation == edit.generation);
        match self.status(field) {
            Status::Queued | Status::Saving if decided => Confirm::Saving,
            Status::CheckFailed | Status::RefreshFailed => Confirm::Ready {
                retry: true,
                cancel: !decided,
            },
            Status::Retry | Status::Unconfirmed => Confirm::Ready {
                retry: true,
                cancel: true,
            },
            _ if edit.raw.is_some() => Confirm::Ready {
                retry: false,
                cancel: true,
            },
            _ => Confirm::Hidden,
        }
    }
    pub fn unsaved(&self) -> bool {
        self.flight.is_some()
            || self.avatar_writing
            || self
                .edits
                .values()
                .any(|e| e.raw.is_some() || e.intent.is_some())
    }
    #[cfg(feature = "browser")]
    pub fn privacy_unsaved(&self) -> bool {
        self.flight
            .as_ref()
            .is_some_and(|f| matches!(f.field, Field::Policy(_)))
            || self
                .edits
                .iter()
                .any(|(field, edit)| matches!(field, Field::Policy(_)) && edit.intent.is_some())
    }
    pub fn start(&mut self) -> Option<Flight> {
        if self.flight.is_some() || self.avatar_writing {
            return None;
        }
        let (&field, e) = self
            .edits
            .iter()
            .find(|(_, e)| e.status == Status::Queued && e.intent.is_some())?;
        let (generation, value) = e.intent.as_ref()?;
        let p = &self.acked;
        let mut command = SaveProfile {
            principal_id: p.principal_id.clone(),
            expected_version: p.profile_version,
            pen_name: p.pen_name.clone(),
            bio: p.bio.clone(),
            following_visibility: None,
            confirmed_public_field: None,
            policies: p.policies,
        };
        value.apply(&mut command);
        let f = Flight {
            field,
            generation: *generation,
            command,
        };
        self.flight = Some(f.clone());
        Some(f)
    }
    // A read from route re-entry cannot settle a write whose response is outstanding.
    pub fn observe(&mut self, stored: OwnProfile) {
        if stored.principal_id != self.acked.principal_id
            || stored.profile_version <= self.acked.profile_version
        {
            return;
        }
        if self.flight.is_some() || self.avatar_writing {
            self.refresh_due = true;
        } else {
            self.apply_snapshot(stored);
        }
    }

    fn apply_snapshot(&mut self, stored: OwnProfile) {
        for (&field, edit) in &mut self.edits {
            if edit.intent.is_none()
                && let Some(raw) = &edit.raw
                && *raw == field.stored(&stored).display()
            {
                // The ACK or a peer update caught up with an uncommitted draft.
                *edit = Edit::default();
            } else if edit.intent.is_some()
                && edit
                    .policy_version
                    .is_some_and(|version| version != stored.profile_version)
            {
                *edit = Edit {
                    status: Status::ReviewPrivacy,
                    ..Edit::default()
                };
            } else if edit.status == Status::Saved
                && edit.notice_version < stored.profile_version
                && field.stored(&self.acked) != field.stored(&stored)
            {
                edit.status = Status::Idle;
            }
        }
        self.acked = stored;
    }

    fn end_flight(&mut self) -> Option<Flight> {
        self.reading = false;
        self.recovery = None;
        self.flight.take()
    }

    pub fn acknowledge(&mut self, stored: OwnProfile) {
        let Some(flight) = self.end_flight() else {
            return;
        };
        let edit = self.edits.entry(flight.field).or_default();
        let Some((generation, wanted)) = &edit.intent else {
            self.apply_snapshot(stored);
            return;
        };
        if flight.generation == *generation && edit.generation == *generation {
            *edit = Edit {
                status: Status::Saved,
                notice_version: stored.profile_version,
                ..Edit::default()
            };
        } else if flight.generation == *generation || *wanted == flight.field.stored(&stored) {
            // An old ACK can settle its write but cannot clear newer typing or show a receipt for it.
            edit.intent = None;
            edit.status = Status::Idle;
        }
        self.apply_snapshot(stored);
    }

    pub fn reconcile(&mut self, stored: OwnProfile, reason: ReadBack) {
        if let Some(flight) = self.end_flight() {
            self.recover_intent(&flight, Some(reason));
            self.apply_snapshot(stored);
        }
    }

    pub fn refused(&mut self) {
        if let Some(flight) = self.end_flight() {
            self.recover_intent(&flight, None);
        }
    }

    fn recover_intent(&mut self, flight: &Flight, reason: Option<ReadBack>) {
        if matches!(flight.field, Field::Policy(_)) {
            self.discard_policy(flight.field);
            return;
        }
        let edit = self.edits.entry(flight.field).or_default();
        let Some((generation, _)) = &edit.intent else {
            return;
        };
        edit.status = if *generation != flight.generation {
            // This confirmation has never been sent. A later draft belongs to the
            // input only and must neither replace nor cancel the queued value.
            Status::Queued
        } else if edit.generation != *generation {
            edit.intent = None;
            Status::Idle
        } else if matches!(reason, Some(ReadBack::Stale(_))) && !edit.rebased {
            edit.rebased = true;
            Status::Queued
        } else if reason == Some(ReadBack::Unknown) {
            // A GET confirms current data, never who wrote it. Keep text for explicit retry.
            Status::Unconfirmed
        } else {
            Status::Retry
        };
    }

    pub fn retry(&mut self, field: Field) {
        // A fresh edit must be validated before it can replace the failed intent.
        self.commit(field);
        if let Some(edit) = self.edits.get_mut(&field)
            && matches!(edit.status, Status::Retry | Status::Unconfirmed)
            && !edit.invalid
            && edit
                .intent
                .as_ref()
                .is_some_and(|(generation, _)| *generation == edit.generation)
        {
            edit.rebased = false;
            edit.status = Status::Queued;
        }
    }

    pub fn clear_notices(&mut self, version: i64) {
        for e in self.edits.values_mut() {
            if e.notice_version == version && e.status == Status::Saved {
                e.status = Status::Idle;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Field::{Bio, Name};
    fn initial() -> OwnProfile {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../services/vink-app/contracts/http/v1/fixtures/author.profile.own.json"
        )))
        .unwrap()
    }
    /// Every field saves on its own, so two of them can offer a retry at the same time.
    #[test]
    fn every_field_has_its_own_name() {
        let fields = [Name, Bio]
            .into_iter()
            .chain(Policy::ALL.map(Field::Policy));
        let names: std::collections::BTreeSet<_> = fields.map(Field::label).collect();
        assert_eq!(names.len(), 2 + Policy::ALL.len());
    }

    fn commit(e: &mut Editor, field: Field, text: &str) {
        e.input(field, text.into());
        e.commit(field);
    }
    #[test]
    fn an_acknowledged_field_keeps_its_saved_notice_until_cleared() {
        let mut editor = Editor::new(initial());
        commit(&mut editor, Name, "Bút danh mới");
        let name = editor.start().unwrap().command;
        let mut stored = initial();
        stored.pen_name = name.pen_name;
        stored.profile_version += 1;
        editor.acknowledge(stored.clone());
        assert_eq!(editor.status(Name), Status::Saved);
        assert!(!editor.unsaved());

        let policy = Policy::Following;
        let field = Field::Policy(policy);
        editor.set_policy(policy, Visibility::Everyone, stored.profile_version);
        let choice = editor.start().unwrap().command;
        stored.policies = choice.policies;
        stored.profile_version += 1;
        editor.acknowledge(stored.clone());
        assert_eq!(editor.status(field), Status::Saved);
        assert_eq!(
            policy.visibility(editor.acked.policies),
            Visibility::Everyone
        );
        editor.clear_notices(stored.profile_version);
        assert_eq!(editor.status(field), Status::Idle);
    }

    #[test]
    fn typing_alone_offers_save_and_cancel_without_queueing_a_write() {
        let ready = Confirm::Ready {
            retry: false,
            cancel: true,
        };
        let mut e = Editor::new(initial());
        assert_eq!(e.confirm(Name), Confirm::Hidden);
        e.input(Name, "Tên mới".into());
        assert_eq!(e.confirm(Name), ready);
        assert!(e.start().is_none());
        e.input(Name, initial().pen_name);
        assert_eq!(e.confirm(Name), Confirm::Hidden);
        assert!(!e.unsaved());

        e.input(Name, "Tên mới".into());
        e.escape(Name);
        assert_eq!(e.text(Name), initial().pen_name);
        assert_eq!(e.confirm(Name), Confirm::Hidden);
        assert!(!e.unsaved());

        commit(&mut e, Name, " ");
        assert_eq!(e.status(Name), Status::Invalid);
        assert_eq!(e.confirm(Name), ready);
        assert!(e.start().is_none());
    }

    #[test]
    fn confirm_follows_one_write_through_success_newer_typing_and_failure() {
        let mut e = Editor::new(initial());
        commit(&mut e, Name, "Tên");
        assert_eq!(e.confirm(Name), Confirm::Saving);
        e.start().unwrap();
        assert_eq!(e.confirm(Name), Confirm::Saving);
        // Typing back to the old stored text still differs from the write in progress.
        e.input(Name, initial().pen_name);
        assert!(matches!(
            e.confirm(Name),
            Confirm::Ready { retry: false, .. }
        ));
        e.escape(Name);
        assert_eq!(e.text(Name), "Tên");
        assert_eq!(e.confirm(Name), Confirm::Saving);

        e.recovery = Some(ReadBack::Unknown);
        assert_eq!(e.status(Name), Status::CheckFailed);
        assert_eq!(
            e.confirm(Name),
            Confirm::Ready {
                retry: true,
                cancel: false
            }
        );
        let mut stored = initial();
        stored.pen_name = "Tên".into();
        stored.profile_version += 1;
        e.reconcile(stored.clone(), ReadBack::Unknown);
        assert_eq!(
            e.confirm(Name),
            Confirm::Ready {
                retry: true,
                cancel: true
            }
        );
        e.escape(Name);
        assert_eq!(e.confirm(Name), Confirm::Hidden);

        commit(&mut e, Name, "Tên khác");
        e.start().unwrap();
        stored.pen_name = "Tên khác".into();
        stored.profile_version += 1;
        e.acknowledge(stored);
        assert_eq!(e.status(Name), Status::Saved);
        assert_eq!(e.confirm(Name), Confirm::Hidden);
    }

    #[test]
    fn settled_failure_does_not_follow_a_different_draft() {
        for lost in [false, true] {
            let mut e = Editor::new(initial());
            commit(&mut e, Name, "Tên bị lỗi");
            e.start().unwrap();
            if lost {
                e.reconcile(initial(), ReadBack::Unknown);
            } else {
                e.refused();
            }
            e.input(Name, "Nháp khác".into());
            assert_eq!(e.status(Name), Status::Idle);
            assert_eq!(
                e.confirm(Name),
                Confirm::Ready {
                    retry: false,
                    cancel: true
                }
            );
            e.input(Name, initial().pen_name);
            assert_eq!(e.confirm(Name), Confirm::Hidden);
            assert!(!e.unsaved());
            assert!(e.start().is_none());
        }
    }

    #[test]
    fn retyping_the_exact_in_flight_value_leaves_no_draft_after_ack() {
        let mut e = Editor::new(initial());
        commit(&mut e, Name, "Tên");
        let mut stored = initial();
        stored.pen_name = e.start().unwrap().command.pen_name;
        stored.profile_version += 1;
        e.input(Name, "Tên khác".into());
        assert_eq!(e.status(Name), Status::Idle);
        e.input(Name, stored.pen_name.clone());
        assert!(e.unsaved());
        e.acknowledge(stored);
        assert_eq!(e.confirm(Name), Confirm::Hidden);
        assert_eq!(e.status(Name), Status::Idle);
        assert!(!e.unsaved());
        assert!(e.start().is_none());
    }

    #[test]
    fn privacy_write_and_repeated_confirmation_never_pick_up_another_draft() {
        let mut e = Editor::new(initial());
        e.input(Name, "Tên mới".into());
        e.input(Bio, "Chưa công khai".into());
        e.set_policy(Policy::Bio, Visibility::Everyone, e.acked.profile_version);
        let privacy = e.start().unwrap().command;
        assert_eq!(privacy.pen_name, initial().pen_name);
        assert_eq!(privacy.bio, initial().bio);
        assert_eq!(privacy.confirmed_public_field.as_deref(), Some("bio"));
        e.commit(Name);
        e.commit(Name);
        assert!(e.start().is_none());
        let mut stored = initial();
        stored.profile_version += 1;
        stored.policies = privacy.policies;
        e.acknowledge(stored.clone());
        let write = e.start().unwrap().command;
        assert_eq!(write.expected_version, stored.profile_version);
        assert_eq!(write.pen_name, "Tên mới");
        assert_eq!(write.bio, initial().bio);
        assert_eq!(write.confirmed_public_field, None);
        e.commit(Name);
        stored.pen_name = write.pen_name;
        stored.profile_version += 1;
        e.acknowledge(stored);
        assert!(e.start().is_none());
        assert_eq!(e.text(Bio), "Chưa công khai");
        assert!(e.unsaved());
    }

    #[test]
    fn exact_ack_keeps_newer_generation_even_when_normalized_text_matches() {
        let mut e = Editor::new(initial());
        commit(&mut e, Name, "Tên");
        let f = e.start().unwrap();
        commit(&mut e, Name, "  Tên  ");
        assert!(e.start().is_none());
        let mut stored = initial();
        stored.pen_name = "Tên".into();
        stored.profile_version += 1;
        assert!(f.command.matches_successor(&stored));
        e.acknowledge(stored);
        assert_eq!(e.text(Name), "  Tên  ");
        assert_eq!(e.status(Name), Status::Idle);
        assert!(e.start().is_none());
        e.escape(Name);
        assert_eq!(e.text(Name), "Tên");
    }
    #[test]
    fn same_field_retries_once_against_the_latest_projection() {
        let mut editor = Editor::new(initial());
        editor.input(Bio, "Giới thiệu đang gõ".into());
        commit(&mut editor, Name, "Tên ở tab này");
        let first = editor.start().unwrap();
        let mut other = initial();
        other.profile_version += 1;
        other.pen_name = "Tên ở tab kia".into();
        other.policies.bio = Visibility::Owner;
        editor.reconcile(other.clone(), ReadBack::Stale(other.profile_version));

        let retry = editor.start().unwrap();
        assert_eq!(
            retry.command.expected_version,
            first.command.expected_version + 1
        );
        assert_eq!(retry.command.pen_name, "Tên ở tab này");
        assert_eq!(retry.command.bio, other.bio);
        assert_eq!(retry.command.policies, other.policies);
        assert_eq!(retry.command.following_visibility, None);

        other.profile_version += 1;
        other.bio = Some("Đã lưu ở tab kia".into());
        editor.reconcile(other.clone(), ReadBack::Stale(other.profile_version));
        assert_eq!(editor.status(Name), Status::Retry);
        assert!(editor.start().is_none());
        editor.retry(Name);
        let retry = editor.start().unwrap();
        assert_eq!(retry.command.expected_version, other.profile_version);
        assert_eq!(retry.command.bio, other.bio);
        assert_eq!(editor.text(Bio), "Giới thiệu đang gõ");
    }

    #[test]
    fn unknown_readback_preserves_text_and_does_not_replay_or_claim_a_receipt() {
        for advanced in [false, true] {
            let mut editor = Editor::new(initial());
            commit(&mut editor, Name, "Tên");
            editor.start().unwrap();
            let mut stored = initial();
            if advanced {
                stored.pen_name = "Tên".into();
                stored.profile_version += 1;
            }
            editor.reconcile(stored.clone(), ReadBack::Unknown);
            assert_eq!(editor.status(Name), Status::Unconfirmed);
            assert_eq!(editor.text(Name), "Tên");
            assert!(editor.unsaved());
            assert!(editor.start().is_none());
            editor.retry(Name);
            let retry = editor.start().unwrap();
            assert_eq!(retry.command.expected_version, stored.profile_version);
            assert_eq!(retry.command.pen_name, "Tên");
        }
    }

    #[test]
    fn recovering_a_write_keeps_the_queued_confirmation_and_the_later_draft_separate() {
        let mut latest = initial();
        latest.pen_name = "Tên từ tab khác".into();
        latest.profile_version += 1;
        for reason in [ReadBack::Unknown, ReadBack::Stale(latest.profile_version)] {
            let mut e = Editor::new(initial());
            commit(&mut e, Bio, "A");
            e.start().unwrap();
            commit(&mut e, Bio, "B");
            e.input(Bio, "C".into());
            e.reconcile(latest.clone(), reason);

            let next = e.start().expect("B was confirmed but never sent");
            assert_eq!(next.command.expected_version, latest.profile_version);
            assert_eq!(next.command.pen_name, latest.pen_name);
            assert_eq!(next.command.bio.as_deref(), Some("B"));
            let mut saved = latest.clone();
            saved.bio = next.command.bio;
            saved.profile_version += 1;
            e.acknowledge(saved);
            assert_eq!(e.text(Bio), "C");
            assert_eq!(e.status(Bio), Status::Idle);
            assert!(e.start().is_none());
            e.escape(Bio);
            assert_eq!(e.text(Bio), "B");
            assert!(!e.unsaved());
        }
    }

    #[test]
    fn newer_uncommitted_text_prevents_replay_of_the_old_stale_intent() {
        let mut editor = Editor::new(initial());
        commit(&mut editor, Name, "Tên cũ");
        editor.start().unwrap();
        editor.input(Name, "Tên đang gõ".into());
        let mut latest = initial();
        latest.profile_version += 1;
        editor.reconcile(latest.clone(), ReadBack::Stale(latest.profile_version));
        assert_eq!(editor.text(Name), "Tên đang gõ");
        assert!(editor.start().is_none());
        editor.escape(Name);
        assert_eq!(editor.text(Name), latest.pen_name);
    }

    #[test]
    fn each_disclosure_sends_only_its_own_confirmation() {
        for (policy, field) in [
            (Policy::Bio, "bio"),
            (Policy::FollowersList, "followers_list"),
            (Policy::FollowersCount, "followers_count"),
        ] {
            let mut profile = initial();
            profile.policies.bio = Visibility::Owner;
            profile.policies.followers_list = Visibility::Owner;
            profile.policies.followers_count = Visibility::Owner;
            let mut editor = Editor::new(profile.clone());
            editor.set_policy(policy, Visibility::Everyone, profile.profile_version);
            let command = editor.start().unwrap().command;
            assert_eq!(command.confirmed_public_field.as_deref(), Some(field));
            assert_eq!(command.following_visibility, None);
            assert_eq!(policy.visibility(command.policies), Visibility::Everyone);
            assert_eq!(editor.acked.policies, profile.policies);
        }
    }

    #[test]
    fn stale_privacy_needs_a_new_choice_even_when_the_policy_itself_did_not_change() {
        let mut editor = Editor::new(initial());
        let policy = Policy::Following;
        let field = Field::Policy(policy);
        let version = editor.acked.profile_version;
        editor.set_policy(policy, Visibility::Everyone, version);
        assert_eq!(
            editor.start().unwrap().command.following_visibility,
            Some(Visibility::Everyone)
        );
        let mut latest = initial();
        latest.profile_version += 1;
        latest.pen_name = "Tên mới".into();
        editor.reconcile(latest.clone(), ReadBack::Stale(latest.profile_version));
        assert_eq!(editor.status(field), Status::ReviewPrivacy);
        editor.set_policy(policy, Visibility::Everyone, version);
        assert!(editor.start().is_none());
        assert!(!editor.unsaved());
        editor.set_policy(policy, Visibility::Everyone, latest.profile_version);
        assert_eq!(editor.start().unwrap().command.pen_name, latest.pen_name);
    }
    #[test]
    fn lost_ack_then_another_field_advanced_preserves_the_newer_commit() {
        let mut e = Editor::new(initial());
        commit(&mut e, Name, "Đầu");
        e.start().unwrap();
        commit(&mut e, Name, "Cuối");
        let mut latest = initial();
        latest.pen_name = "Đầu".into();
        latest.bio = None;
        latest.profile_version += 2;
        e.reconcile(latest, ReadBack::Unknown);
        let next = e.start().unwrap();
        assert_eq!(next.command.expected_version, 5);
        assert_eq!(next.command.pen_name, "Cuối");
        assert_eq!(next.command.bio, None);
    }
    #[test]
    fn reentry_during_a_write_defers_a_newer_projection_until_after_settlement() {
        let mut e = Editor::new(initial());
        commit(&mut e, Name, "Đã chốt");
        let command = e.start().unwrap().command;
        let mut receipt = initial();
        receipt.profile_version += 1;
        receipt.pen_name = command.pen_name.clone();
        let mut latest = receipt.clone();
        latest.profile_version += 1;
        latest.bio = None;
        e.observe(latest.clone());
        assert!(e.refresh_due);
        assert!(!e.begin_refresh());
        assert!(e.flight.is_some());
        assert_eq!(e.acked.profile_version, command.expected_version);
        e.acknowledge(receipt);
        assert!(e.begin_refresh());
        assert!(!e.begin_refresh());
        e.observe(latest);
        assert_eq!(e.acked.bio, None);
        assert!(e.start().is_none());
    }
    #[test]
    fn refused_visibility_change_requires_fresh_confirmation_and_keeps_other_policies() {
        let mut profile = initial();
        profile.policies = Policies {
            avatar: Visibility::Everyone,
            bio: Visibility::Everyone,
            followers_list: Visibility::Everyone,
            followers_count: Visibility::Everyone,
            following_list: Visibility::Everyone,
            following_count: Visibility::Everyone,
            ..profile.policies
        };
        for policy in Policy::ALL {
            let mut editor = Editor::new(profile.clone());
            let field = Field::Policy(policy);
            editor.set_policy(policy, Visibility::Owner, profile.profile_version);
            let request = editor.start().unwrap();
            assert_eq!(
                request.command.following_visibility,
                (policy == Policy::Following).then_some(Visibility::Owner)
            );
            assert_eq!(request.field, field);
            editor.refused();
            assert_eq!(editor.status(field), Status::ReviewPrivacy);
            assert!(editor.start().is_none());
            assert_eq!(editor.acked.policies, profile.policies);
            editor.set_policy(policy, Visibility::Owner, profile.profile_version);
            let retry = editor.start().unwrap();
            assert_eq!(retry.command, request.command);
            for other in Policy::ALL {
                let expected = if other == policy {
                    Visibility::Owner
                } else {
                    Visibility::Everyone
                };
                assert_eq!(other.visibility(retry.command.policies), expected);
            }
        }
    }
    #[test]
    fn bounds_normalization_empty_bio_and_validation_are_field_specific() {
        let mut e = Editor::new(initial());
        commit(&mut e, Name, &"ế".repeat(81));
        assert_eq!(e.status(Name), Status::Invalid);
        assert!(e.invalid(Name));
        assert!(e.unsaved());
        commit(&mut e, Bio, &"ồ".repeat(501));
        assert_eq!(e.status(Bio), Status::Invalid);
        assert!(e.start().is_none());
        commit(&mut e, Bio, "  ");
        let f = e.start().unwrap();
        assert_eq!(f.command.bio, None);
        assert_eq!(f.command.pen_name, initial().pen_name);
        let mut stored = initial();
        stored.bio = None;
        stored.profile_version += 1;
        e.acknowledge(stored);
        commit(&mut e, Bio, "  a\r\nb  ");
        assert_eq!(e.start().unwrap().command.bio.as_deref(), Some("a\nb"));
    }
}
