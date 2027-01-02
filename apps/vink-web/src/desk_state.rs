//! Save-state machine of the desk editor, kept free of DOM and transport code.
//!
//! "Saved" is shown only after the server confirmed the exact local edit that was sent. One save
//! is in flight at a time; a response for an older ticket is ignored, and edits made while a
//! save is in flight keep the text marked unsaved after the acknowledgement.
//!
//! Text and draft tags (TAG-PR-05) are two resources with their own versions and requests.
//! [`DraftSession`] holds both; the leave guard protects whatever either part has not had
//! confirmed and leaves only once every part it waited for is confirmed.
//!
//! Pictures (WR-08) upload on their own. The session only keeps [`Pictures`], the sum of what
//! leaving would lose: no save can confirm a picture that has no id yet.

use crate::tag_state::{TagFailure, TagSession, TagStatus, TagTicket};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Offline,
    Network,
    Unavailable,
    Unauthenticated,
    Forbidden,
    NotFound,
    Invalid,
    InvalidTitle,
    /// The draft names a picture the App cannot link. Nothing was written.
    ImageUnusable,
    Unexpected,
}

impl Failure {
    fn shared(self) -> Option<TagFailure> {
        match self {
            Self::Offline => Some(TagFailure::Offline),
            Self::Network => Some(TagFailure::Network),
            Self::Unavailable => Some(TagFailure::Unavailable),
            Self::Unauthenticated => Some(TagFailure::Unauthenticated),
            Self::Forbidden => Some(TagFailure::Forbidden),
            Self::NotFound => Some(TagFailure::NotFound),
            Self::Invalid => Some(TagFailure::Invalid),
            Self::Unexpected => Some(TagFailure::Unexpected),
            Self::InvalidTitle | Self::ImageUnusable => None,
        }
    }

    pub fn retryable(self) -> bool {
        self.shared().is_some_and(TagFailure::retryable)
    }

    /// A missing or ambiguous answer: the save may have committed.
    pub fn uncertain(self) -> bool {
        self.shared().is_some_and(TagFailure::uncertain)
    }
}

impl From<TagFailure> for Failure {
    fn from(failure: TagFailure) -> Self {
        match failure {
            TagFailure::Offline => Self::Offline,
            TagFailure::Network => Self::Network,
            TagFailure::Unavailable => Self::Unavailable,
            TagFailure::Unauthenticated => Self::Unauthenticated,
            TagFailure::Forbidden => Self::Forbidden,
            TagFailure::NotFound => Self::NotFound,
            TagFailure::Invalid => Self::Invalid,
            TagFailure::Unexpected => Self::Unexpected,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveRejection {
    Conflict { current_version: i64 },
    Failed(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveStatus {
    Saved { version: i64 },
    Unsaved,
    Saving,
    Failed(Failure),
    Conflict { server_version: i64 },
}

impl SaveStatus {
    /// Stable token for the `data-status` attribute used by styles and browser checks.
    pub fn token(self) -> &'static str {
        match self {
            Self::Saved { .. } => "saved",
            Self::Unsaved => "unsaved",
            Self::Saving => "saving",
            Self::Failed(_) => "failed",
            Self::Conflict { .. } => "conflict",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveTicket {
    pub expected_version: i64,
    edit: u64,
    request: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSession {
    base_version: i64,
    edits: u64,
    saved_edits: u64,
    empty: bool,
    requests: u64,
    in_flight: Option<SaveTicket>,
    conflict: Option<i64>,
    failure: Option<Failure>,
}

impl EditorSession {
    pub fn loaded(version: i64) -> Self {
        Self {
            base_version: version,
            edits: 0,
            saved_edits: 0,
            empty: version == 0,
            requests: 0,
            in_flight: None,
            conflict: None,
            failure: None,
        }
    }

    pub fn edited(&mut self) {
        self.edits += 1;
        self.empty = false;
        if self.failure == Some(Failure::InvalidTitle) {
            self.failure = None;
        }
    }

    /// Compare committed input with the last confirmed source. Keep the edit sequence
    /// monotonic for publication and save tickets, including when the author undoes an edit.
    pub fn observe_source(&mut self, source: &str, confirmed: &str) {
        self.empty = !vink_markdown_text::name::has_draft_text(source);
        // A pending or uncertain write could still replace the old baseline.
        if self.in_flight.is_none()
            && self.failure.is_none()
            && self.conflict.is_none()
            && (source == confirmed || (self.base_version == 0 && self.empty))
        {
            self.saved_edits = self.edits;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.empty
    }

    /// Final validation at the write boundary, including non-toolbar callers.
    pub fn skip_empty(&mut self, ticket: SaveTicket) {
        if self.in_flight == Some(ticket) {
            self.in_flight = None;
        }
    }

    /// A read confirmed the previously sent document, not the newer edit
    /// being saved. A failed follow-up must retain this recovered fence.
    pub fn confirmed_before_retry(&mut self, ticket: SaveTicket, version: i64) {
        if self.in_flight == Some(ticket) && ticket.expected_version.checked_add(1) == Some(version)
        {
            self.base_version = version;
        }
    }

    pub fn autosave_edit(&self) -> Option<u64> {
        (!self.empty && self.status() == SaveStatus::Unsaved).then_some(self.edits)
    }

    /// Starts a save of the current edit if its version and title are eligible.
    pub fn begin_save(&mut self) -> Option<SaveTicket> {
        if !self.can_save() {
            return None;
        }
        self.requests += 1;
        let ticket = SaveTicket {
            expected_version: self.base_version,
            edit: self.edits,
            request: self.requests,
        };
        self.in_flight = Some(ticket);
        self.failure = None;
        Some(ticket)
    }

    pub fn save_succeeded(&mut self, ticket: SaveTicket, new_version: i64) {
        if self.in_flight != Some(ticket) {
            return;
        }
        self.in_flight = None;
        self.base_version = new_version;
        self.saved_edits = ticket.edit;
    }

    pub fn save_rejected(&mut self, ticket: SaveTicket, rejection: SaveRejection) {
        if self.in_flight != Some(ticket) {
            return;
        }
        self.in_flight = None;
        match rejection {
            SaveRejection::Conflict { current_version } => self.conflict = Some(current_version),
            SaveRejection::Failed(Failure::InvalidTitle) if ticket.edit != self.edits => (),
            SaveRejection::Failed(failure) => self.failure = Some(failure),
        }
    }

    /// The author chose to keep the local text: the next save targets the server's version.
    pub fn keep_local_text(&mut self) {
        if let Some(server_version) = self.conflict.take() {
            self.base_version = server_version;
        }
    }

    pub fn status(&self) -> SaveStatus {
        if self.in_flight.is_some() {
            SaveStatus::Saving
        } else if let Some(server_version) = self.conflict {
            SaveStatus::Conflict { server_version }
        } else if let Some(failure) = self.failure {
            SaveStatus::Failed(failure)
        } else if self.edits == self.saved_edits {
            SaveStatus::Saved {
                version: self.base_version,
            }
        } else {
            SaveStatus::Unsaved
        }
    }

    pub fn has_unsaved_text(&self) -> bool {
        self.edits != self.saved_edits || self.conflict.is_some()
    }

    /// How many edits the author made so far. A coordinator that must send "what the author
    /// pressed on" (publication) compares two readings: equal means nothing was typed between.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    pub fn acknowledged_version(&self) -> i64 {
        self.base_version
    }

    pub fn can_save(&self) -> bool {
        !self.empty
            && self.in_flight.is_none()
            && self.conflict.is_none()
            && !matches!(
                self.failure,
                Some(Failure::InvalidTitle | Failure::ImageUnusable)
            )
    }

    pub fn in_flight(&self) -> Option<SaveTicket> {
        self.in_flight
    }

    /// Whether edits occurred after the currently in-flight save ticket was captured.
    pub fn has_pending_newer_edits(&self) -> bool {
        self.in_flight
            .is_some_and(|ticket| self.edits != ticket.edit)
    }
}

/// What a leave guard protects: one resource (the text) or several (text and tags).
pub trait Guarded {
    /// Identifies the saves a leave intent waits for.
    type Ticket: Copy + Eq + std::fmt::Debug;
    /// Something the server has not confirmed.
    fn has_unsaved(&self) -> bool;
    /// Starts the saves leaving needs. Returns the newly started saves to send (if any) and every
    /// save to wait for, or `None` when an unsaved part cannot be saved now (a conflict).
    fn begin_leave_save(&mut self) -> Option<(Option<Self::Ticket>, Self::Ticket)>;
    /// Whether any save of `ticket` is still waiting for its outcome.
    fn awaiting(&self, ticket: Self::Ticket) -> bool;
    /// Saving cannot settle the unsaved state now: waiting, failed, refused or in conflict.
    fn settling_blocked(&self) -> bool;
    /// The last attempt did not save (failure, refusal or conflict).
    fn not_saved(&self) -> bool;
    /// Everything a save could confirm is confirmed, and something is still unsaved.
    fn held_by_pictures(&self) -> bool {
        false
    }
}

/// The pictures of one open draft that no confirmed version holds yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pictures {
    /// Inserted and not text yet: preparing, uploading, waiting or failed. Only this tab has them.
    waiting: usize,
    /// Uploads without an ACK. Undo can hide them and Redo can name them again.
    pending: std::collections::BTreeSet<String>,
    /// Only pending uploads that the current source still names can hold the leave guard.
    unlinked: std::collections::BTreeSet<String>,
    /// References the App would not save.
    refused: std::collections::BTreeSet<String>,
}

impl Pictures {
    pub fn set_waiting(&mut self, waiting: usize) {
        self.waiting = waiting;
    }

    /// The App stored this image and its reference entered the text.
    pub fn landed(&mut self, asset: &str) {
        self.pending.insert(asset.to_owned());
        self.unlinked.insert(asset.to_owned());
    }

    /// Even a late ACK confirms only the IDs it actually lists.
    pub fn acknowledged(&mut self, linked: &[String]) {
        for id in linked {
            self.pending.remove(id);
            self.unlinked.remove(id);
        }
    }

    pub fn refused(&mut self, assets: &[String]) {
        self.refused.extend(assets.iter().cloned());
    }

    /// Reconcile Undo/Redo even when no save will run. Ignore code and escaped Markdown.
    fn observe(&mut self, source: &str) -> bool {
        if self.pending.is_empty() && self.refused.is_empty() {
            return false;
        }
        let named = vink_markdown_text::media::media_references(source);
        self.unlinked.clear();
        let mut blocked = false;
        for id in named.ids.into_iter().chain(named.malformed) {
            blocked |= self.refused.contains(&id);
            if self.pending.contains(&id) {
                self.unlinked.insert(id);
            }
        }
        blocked
    }

    pub fn waiting(&self) -> usize {
        self.waiting
    }

    pub fn unlinked(&self) -> usize {
        self.unlinked.len()
    }

    pub fn has_unsaved(&self) -> bool {
        self.waiting > 0 || !self.unlinked.is_empty()
    }
}

impl Guarded for EditorSession {
    type Ticket = SaveTicket;

    fn has_unsaved(&self) -> bool {
        self.has_unsaved_text()
    }

    fn begin_leave_save(&mut self) -> Option<(Option<SaveTicket>, SaveTicket)> {
        if let Some(ticket) = self.in_flight() {
            return Some((None, ticket));
        }
        self.begin_save().map(|ticket| (Some(ticket), ticket))
    }

    fn awaiting(&self, ticket: SaveTicket) -> bool {
        self.in_flight == Some(ticket)
    }

    fn settling_blocked(&self) -> bool {
        matches!(
            self.status(),
            SaveStatus::Saving | SaveStatus::Failed(_) | SaveStatus::Conflict { .. }
        )
    }

    fn not_saved(&self) -> bool {
        matches!(
            self.status(),
            SaveStatus::Failed(_) | SaveStatus::Conflict { .. }
        )
    }
}

/// Local buffers own a selection immediately. Existing drafts wait for the metadata read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftSession {
    pub text: EditorSession,
    pub tags: Option<TagSession>,
    pub pictures: Pictures,
}

/// The saves of one "Lưu" or one leave intent; a part is `None` when it is not involved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DraftTicket {
    pub text: Option<SaveTicket>,
    pub tags: Option<TagTicket>,
}

impl DraftTicket {
    pub fn is_empty(self) -> bool {
        self.text.is_none() && self.tags.is_none()
    }
}

impl DraftSession {
    pub fn loaded(version: i64) -> Self {
        Self {
            text: EditorSession::loaded(version),
            // Absent work_draft_metadata is empty at version one.
            tags: (version == 0).then(|| TagSession::loaded(1, Default::default())),
            pictures: Pictures::default(),
        }
    }

    /// Looks at the text again after an edit: saving waits while a refused reference stays.
    pub fn observe_pictures(&mut self, source: &str) {
        let refused = self.pictures.observe(source);
        if matches!(self.text.failure, None | Some(Failure::ImageUnusable)) {
            self.text.failure = refused.then_some(Failure::ImageUnusable);
        }
    }

    fn tags_unsaved(&self) -> bool {
        self.tags.as_ref().is_some_and(TagSession::has_unsaved)
    }

    pub fn only_local_tags(&self) -> bool {
        self.text.acknowledged_version() == 0
            && self.text.is_empty()
            && !self.text.has_unsaved_text()
            && self.tags_unsaved()
            && !self.pictures.has_unsaved()
    }

    /// Only edits move the deadline. In particular, a slow reply must not add
    /// three more seconds to the wait for a newer selection or paragraph.
    pub fn autosave_key(&self) -> Option<(u64, u64)> {
        let dirty = (!self.text.is_empty() && self.text.has_unsaved_text())
            || (self.text.acknowledged_version() > 0 && self.tags_unsaved());
        dirty.then(|| {
            (
                self.text.edits(),
                self.tags.as_ref().map_or(0, TagSession::edits),
            )
        })
    }

    pub fn needs_retry(&self) -> bool {
        matches!(self.text.status(), SaveStatus::Failed(reason) if reason.retryable())
            || matches!(self.tag_status(), Some(TagStatus::Failed(reason)) if reason.retryable())
    }

    pub fn can_flush(&self) -> bool {
        !self.not_saved()
            && !self.only_local_tags()
            && !(self.text.has_unsaved_text() && self.text.is_empty())
            && self.pictures.waiting() == 0
            && !self.held_by_pictures()
    }

    pub fn autosave_parts(&self, retry: bool) -> (bool, bool) {
        let text = self.text.autosave_edit().is_some()
            || (retry && matches!(self.text.status(), SaveStatus::Failed(f) if f.retryable()));
        let tags = match self.tag_status() {
            Some(TagStatus::Unsaved) => true,
            Some(TagStatus::Failed(f)) => retry && f.retryable(),
            _ => false,
        };
        (
            text && self.text.can_save(),
            tags && self.text.acknowledged_version() > 0,
        )
    }

    pub fn begin_autosave(&mut self, retry: bool) -> DraftTicket {
        let (text, tags) = self.autosave_parts(retry);
        DraftTicket {
            text: text.then(|| self.text.begin_save()).flatten(),
            tags: tags.then(|| self.start_tags()).flatten(),
        }
    }

    /// Take the latest selection after the create ACK, even if the author changed it during POST.
    pub fn start_tags(&mut self) -> Option<TagTicket> {
        if self.text.acknowledged_version() == 0 {
            return None;
        }
        self.tags.as_mut().filter(|t| t.has_unsaved())?.begin_save()
    }

    /// "Lưu": starts a save of every part that has unsaved changes and can be saved. With no
    /// unsaved tags the text is saved as before, even when unchanged. Returns only the newly
    /// started saves (a part already in flight is not sent twice).
    pub fn begin_save(&mut self) -> DraftTicket {
        let tags = self.start_tags();
        let tags_pending =
            tags.is_some() || self.tags.as_ref().and_then(TagSession::in_flight).is_some();
        let text = if self.text.has_unsaved_text() || !(tags_pending || self.tags_unsaved()) {
            self.text.begin_save()
        } else {
            None
        };
        DraftTicket { text, tags }
    }

    fn manual_save_parts(&self) -> (bool, bool) {
        // The unified action is pending until both replies settle. Shortcuts and form submits
        // follow the same rule as the toolbar; explicit recovery/leave use their own entrypoints.
        if !self.in_flight().is_empty() {
            return (false, false);
        }
        // A successful text ACK can omit a newly inserted image ID. Retry its
        // Markdown reference on demand, never an upload that is still waiting.
        let text_needs = (self.text.has_unsaved_text()
            || self.pictures.unlinked() > 0
            || matches!(self.text.status(), SaveStatus::Failed(_)))
            && self.text.can_save();
        let tags_needs = self.text.acknowledged_version() > 0
            && self.tags.as_ref().is_some_and(|tags| {
                matches!(tags.status(), TagStatus::Unsaved | TagStatus::Failed(_))
            });
        (text_needs, tags_needs)
    }

    /// Whether an author-triggered manual save (`Lưu`, `Ctrl/Cmd+S`, form submit) should issue
    /// any write. Clean and pending activations are ignored, and a conflict or refusal only
    /// blocks the affected part. `begin_manual_save` asks the same question and starts them.
    pub fn needs_manual_save(&self) -> bool {
        let (text_needs, tags_needs) = self.manual_save_parts();
        text_needs || tags_needs
    }

    /// Starts writes only for parts that actually need manual saving or retrying, returning `None`
    /// when neither part can be saved or when any part is in flight. Leaves
    /// [`Self::begin_save`] intact for publication, recovery and leave callers.
    pub fn begin_manual_save(&mut self) -> Option<DraftTicket> {
        let (text_needs, tags_needs) = self.manual_save_parts();
        let text = if text_needs {
            self.text.begin_save()
        } else {
            None
        };
        let tags = if tags_needs {
            self.tags.as_mut().and_then(TagSession::begin_save)
        } else {
            None
        };
        if text.is_none() && tags.is_none() {
            None
        } else {
            Some(DraftTicket { text, tags })
        }
    }

    /// Whether "Lưu" can start anything now.
    pub fn can_save(&self) -> bool {
        let tags = self.text.acknowledged_version() > 0
            && self
                .tags
                .as_ref()
                .is_some_and(|tags| tags.has_unsaved() && tags.can_save());
        tags || self.text.can_save()
    }

    pub fn in_flight(&self) -> DraftTicket {
        DraftTicket {
            text: self.text.in_flight(),
            tags: self.tags.as_ref().and_then(TagSession::in_flight),
        }
    }

    pub fn tag_status(&self) -> Option<TagStatus> {
        self.tags.as_ref().map(TagSession::status)
    }
}

impl Guarded for DraftSession {
    type Ticket = DraftTicket;

    fn has_unsaved(&self) -> bool {
        self.text.has_unsaved_text() || self.tags_unsaved() || self.pictures.has_unsaved()
    }

    fn held_by_pictures(&self) -> bool {
        self.pictures.has_unsaved() && !self.text.has_unsaved_text() && !self.tags_unsaved()
    }

    fn begin_leave_save(&mut self) -> Option<(Option<DraftTicket>, DraftTicket)> {
        let text_blocked = self.text.has_unsaved_text()
            && !self.text.can_save()
            && self.text.in_flight().is_none();
        let tags_blocked = self.tags.as_ref().is_some_and(|tags| {
            tags.has_unsaved() && !tags.can_save() && tags.in_flight().is_none()
        });
        if text_blocked || tags_blocked || self.only_local_tags() {
            return None;
        }
        let mut started = DraftTicket::default();
        if self.text.has_unsaved_text() && self.text.in_flight().is_none() {
            started.text = self.text.begin_save();
        }
        if self.text.acknowledged_version() > 0
            && let Some(tags) = self.tags.as_mut()
            && tags.has_unsaved()
            && tags.in_flight().is_none()
        {
            started.tags = tags.begin_save();
        }
        let awaited = self.in_flight();
        // An autosave may have finished while the author was choosing. An empty
        // ticket settles immediately when they explicitly choose to leave.
        Some(((!started.is_empty()).then_some(started), awaited))
    }

    fn awaiting(&self, ticket: DraftTicket) -> bool {
        let now = self.in_flight();
        // A save-and-leave waiting for creation must also await its dependent PUT.
        (ticket.text.is_some_and(|t| t.expected_version == 0) && now.tags.is_some())
            || (ticket.text.is_some() && now.text == ticket.text)
            || (ticket.tags.is_some() && now.tags == ticket.tags)
    }

    fn settling_blocked(&self) -> bool {
        self.text.settling_blocked()
            || self.tag_status().is_some_and(|status| {
                !matches!(status, TagStatus::Saved { .. } | TagStatus::Unsaved)
            })
    }

    fn not_saved(&self) -> bool {
        self.text.not_saved()
            || self.tag_status().is_some_and(|status| {
                matches!(
                    status,
                    TagStatus::Conflict { .. } | TagStatus::Refused(_) | TagStatus::Failed(_)
                )
            })
    }
}

/// Leaving an editor that holds changes the server has not confirmed.
///
/// A navigation attempt becomes an intent with its own id and destination; the author saves and
/// leaves, discards the unsaved changes and leaves, or closes the dialog to keep writing. The
/// dialog itself is the confirmation, so discarding needs no second step. Leaving follows a save
/// only when every save that intent
/// waits for is acknowledged and no newer change exists. Staying, choosing another destination
/// or discarding replaces the intent, so a late acknowledgement can neither navigate nor reopen
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaveGuard<T = SaveTicket> {
    intents: u64,
    pending: Option<LeaveIntent<T>>,
    released: bool,
}

impl<T> Default for LeaveGuard<T> {
    fn default() -> Self {
        Self {
            intents: 0,
            pending: None,
            released: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaveIntent<T = SaveTicket> {
    pub id: u64,
    pub destination: String,
    pub stage: LeaveStage<T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaveStage<T = SaveTicket> {
    /// Save, discard or close; `notice` says why an earlier attempt did not leave.
    Choosing { notice: Option<LeaveNotice> },
    /// Leaving waits for the acknowledgement of these saves.
    Saving { ticket: T },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaveNotice {
    /// The save failed, was refused or conflicted; the session status says which.
    NotSaved,
    /// The save succeeded, but changes made after it started are still unsaved.
    NewerEdits,
    /// The words and tags are saved; pictures are not, and saving cannot help them.
    Pictures,
}

impl<T: Copy + Eq + std::fmt::Debug> LeaveGuard<T> {
    /// A navigation attempt. Returns `true` when it is held for the author's choice.
    pub fn request<S: Guarded<Ticket = T>>(&mut self, session: &S, destination: &str) -> bool {
        if self.released || !session.has_unsaved() {
            return false;
        }
        self.intents += 1;
        self.pending = Some(LeaveIntent {
            id: self.intents,
            destination: destination.to_string(),
            stage: LeaveStage::Choosing { notice: None },
        });
        true
    }

    /// The close button or Escape: the intent and any continuation of it end here.
    pub fn stay(&mut self) {
        self.pending = None;
    }

    /// "Lưu và rời đi". Waits for saves already in flight and starts the missing ones;
    /// returns the saves to send when new ones started. An unresolved conflict cannot be saved
    /// from here.
    pub fn save_and_leave<S: Guarded<Ticket = T>>(&mut self, session: &mut S) -> Option<T> {
        let intent = self.pending.as_mut()?;
        if !matches!(intent.stage, LeaveStage::Choosing { .. }) {
            return None;
        }
        match session.begin_leave_save() {
            Some((started, awaited)) => {
                intent.stage = LeaveStage::Saving { ticket: awaited };
                started
            }
            None => {
                intent.stage = LeaveStage::Choosing {
                    notice: Some(LeaveNotice::NotSaved),
                };
                None
            }
        }
    }

    /// Call after `session` applied the outcome of a save. Returns the destination when every
    /// save this intent waits for has settled and nothing unconfirmed remains.
    pub fn save_settled<S: Guarded<Ticket = T>>(&mut self, session: &S) -> Option<String> {
        let intent = self.pending.as_mut()?;
        let LeaveStage::Saving { ticket } = intent.stage else {
            return None;
        };
        if session.awaiting(ticket) {
            return None;
        }
        if !session.has_unsaved() {
            self.released = true;
            return self.pending.take().map(|intent| intent.destination);
        }
        let notice = if session.not_saved() {
            LeaveNotice::NotSaved
        } else if session.held_by_pictures() {
            LeaveNotice::Pictures
        } else {
            LeaveNotice::NewerEdits
        };
        intent.stage = LeaveStage::Choosing {
            notice: Some(notice),
        };
        None
    }

    /// "Bỏ thay đổi": leave without saving, from any stage of a held intent (a save this
    /// intent waited for stops counting, so a hanging save never traps the author). Returns
    /// where to go; nothing in this editor holds a navigation afterwards.
    pub fn discard(&mut self) -> Option<String> {
        let intent = self.pending.take()?;
        self.released = true;
        Some(intent.destination)
    }

    pub fn pending(&self) -> Option<&LeaveIntent<T>> {
        self.pending.as_ref()
    }

    /// True once the author chose to leave; the unload prompt and route guard stand down.
    pub fn released(&self) -> bool {
        self.released
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tag_state::{Selection, TagRejection};

    #[test]
    fn autosave_tracks_edits_independently_of_replies_and_waits_for_creation() {
        let mut s = DraftSession::loaded(0);
        s.tags.as_mut().unwrap().add_theme("one").unwrap();
        assert_eq!(s.autosave_key(), None);
        assert!(!s.can_flush());
        assert!(s.begin_autosave(false).is_empty());
        s.text.edited();
        let key = s.autosave_key();
        let create = s.begin_autosave(false);
        assert_eq!(s.autosave_key(), key);
        assert!(create.tags.is_none());
        s.tags.as_mut().unwrap().choose_form(Some("poem".into()));
        let newer = s.autosave_key();
        assert_ne!(key, newer);
        s.text.save_succeeded(create.text.unwrap(), 1);
        assert_eq!(s.autosave_key(), newer);
        let tags = s.begin_autosave(false);
        assert!(tags.text.is_none() && tags.tags.is_some());
        assert!(s.begin_autosave(false).is_empty());
        s.text.edited();
        let text = s.begin_autosave(false);
        assert!(text.text.is_some() && text.tags.is_none());
        assert!(s.can_flush());
    }

    #[test]
    fn autosave_retries_only_transient_failures_with_a_permit() {
        for reason in [
            TagFailure::Network,
            TagFailure::Offline,
            TagFailure::Unavailable,
            TagFailure::Forbidden,
            TagFailure::Invalid,
            TagFailure::Unauthenticated,
            TagFailure::NotFound,
            TagFailure::Unexpected,
        ] {
            let text_reason = Failure::from(reason);
            assert_eq!(text_reason.retryable(), reason.retryable(), "{reason:?}");
            assert_eq!(text_reason.uncertain(), reason.uncertain(), "{reason:?}");

            let mut s = draft(true, true);
            let both = s.begin_autosave(false);
            s.text
                .save_rejected(both.text.unwrap(), SaveRejection::Failed(text_reason));
            s.tags.as_mut().unwrap().save_rejected(
                both.tags.unwrap(),
                crate::tag_state::TagRejection::Failed(reason),
            );
            s.text.edited();
            assert!(!s.can_flush());
            assert!(s.begin_autosave(false).is_empty());
            let retry = s.begin_autosave(true);
            let allowed = matches!(
                reason,
                TagFailure::Network | TagFailure::Offline | TagFailure::Unavailable
            );
            assert_eq!(retry.text.is_some(), allowed);
            assert_eq!(retry.tags.is_some(), allowed);
            assert!(s.begin_autosave(true).is_empty());
        }
        // Text-only refusals are neither retryable nor uncertain and do not block tag retries.
        for text_only in [Failure::InvalidTitle, Failure::ImageUnusable] {
            assert!(!text_only.retryable(), "{text_only:?}");
            assert!(!text_only.uncertain(), "{text_only:?}");
            let mut s = draft(true, true);
            let both = s.begin_autosave(false);
            s.text
                .save_rejected(both.text.unwrap(), SaveRejection::Failed(text_only));
            s.tags.as_mut().unwrap().save_rejected(
                both.tags.unwrap(),
                crate::tag_state::TagRejection::Failed(TagFailure::Network),
            );
            assert!(s.needs_retry());
            let retry = s.begin_autosave(true);
            assert!(retry.text.is_none(), "{text_only:?}");
            assert!(retry.tags.is_some(), "{text_only:?}");
        }
    }

    #[test]
    fn clearing_a_local_draft_does_not_hold_navigation() {
        let mut s = EditorSession::loaded(0);
        for empty in ["", "  ", "# ", "<!-- -->", "***", "\u{200b}"] {
            s.edited();
            s.observe_source("ế", "");
            assert!(s.autosave_edit().is_some());
            s.edited();
            s.observe_source(empty, "");
            assert!(!LeaveGuard::default().request(&s, "/desk"));
            assert!(s.autosave_edit().is_none());
            assert!(s.begin_save().is_none());
        }
    }

    #[test]
    fn undo_never_releases_a_pending_write_or_discards_a_saved_draft() {
        let mut s = EditorSession::loaded(0);
        s.edited();
        s.observe_source("# Mưa", "");
        let first = s.begin_save().unwrap();
        s.edited();
        s.observe_source("", "");
        assert!(s.has_unsaved_text());
        s.save_succeeded(first, 1);
        s.observe_source("", "# Mưa");
        assert!(LeaveGuard::default().request(&s, "/desk"));
        assert!(s.autosave_edit().is_none());
        assert!(s.begin_save().is_none());
        s.edited();
        s.observe_source("# Mưa", "# Mưa");
        assert!(!s.has_unsaved_text());
        assert_eq!(s.edits(), 3);
        s.edited();
        s.observe_source("# Mưa\n", "# Mưa");
        assert!(s.has_unsaved_text());
        let save = s.begin_save().unwrap();
        s.edited();
        s.observe_source("# Mưa", "# Mưa");
        s.save_succeeded(save, 2);
        s.observe_source("# Mưa", "# Mưa\n");
        assert!(s.has_unsaved_text());
        s.edited();
        s.observe_source("# Mưa\n", "# Mưa\n");
        assert!(s.autosave_edit().is_none());
    }

    #[test]
    fn autosave_starts_locally_and_survives_creation_and_an_empty_edit() {
        let mut s = EditorSession::loaded(0);
        assert!(s.autosave_edit().is_none());
        s.edited();
        assert!(s.autosave_edit().is_some());
        let create = s.begin_save().unwrap();
        s.edited();
        assert!(s.begin_save().is_none());
        s.save_succeeded(create, 1);
        assert!(s.autosave_edit().is_some());
        let clear = s.begin_save().unwrap();
        s.skip_empty(clear);
        assert!(s.has_unsaved_text());
        assert_eq!(s.status(), SaveStatus::Unsaved);
        assert_eq!(s.acknowledged_version(), 1);
        s.edited();
        let rename = s.begin_save().unwrap();
        s.save_succeeded(rename, 2);
        assert!(!s.has_unsaved_text());
    }

    #[test]
    fn saved_only_after_server_confirms_the_sent_edit() {
        let mut s = EditorSession::loaded(3);
        assert_eq!(s.status(), SaveStatus::Saved { version: 3 });
        s.edited();
        assert_eq!(s.status(), SaveStatus::Unsaved);
        let ticket = s.begin_save().unwrap();
        assert_eq!(ticket.expected_version, 3);
        assert_eq!(s.status(), SaveStatus::Saving);
        s.save_succeeded(ticket, 4);
        assert_eq!(s.status(), SaveStatus::Saved { version: 4 });
        assert!(!s.has_unsaved_text());
    }

    #[test]
    fn late_acknowledgement_does_not_mark_newer_text_saved() {
        let mut s = EditorSession::loaded(7);
        s.edited();
        let ticket = s.begin_save().unwrap();
        s.edited(); // typed while version 7 → 8 was in flight
        s.save_succeeded(ticket, 8);
        assert_eq!(s.status(), SaveStatus::Unsaved);
        assert!(s.has_unsaved_text());
        let next = s.begin_save().unwrap();
        assert_eq!(next.expected_version, 8);
    }

    #[test]
    fn title_rejection_describes_only_the_submitted_edit() {
        let mut s = EditorSession::loaded(2);
        s.edited();
        let ticket = s.begin_save().unwrap();
        s.save_rejected(ticket, SaveRejection::Failed(Failure::InvalidTitle));
        assert_eq!(s.status(), SaveStatus::Failed(Failure::InvalidTitle));
        s.edited();
        assert_eq!(s.status(), SaveStatus::Unsaved);

        let ticket = s.begin_save().unwrap();
        s.edited();
        s.save_rejected(ticket, SaveRejection::Failed(Failure::InvalidTitle));
        assert_eq!(s.status(), SaveStatus::Unsaved);
        assert_eq!(s.begin_save().unwrap().expected_version, 2);
    }

    #[test]
    fn one_save_in_flight_and_stale_tickets_are_ignored() {
        let mut s = EditorSession::loaded(1);
        s.edited();
        let first = s.begin_save().unwrap();
        assert_eq!(s.begin_save(), None);
        s.save_rejected(first, SaveRejection::Failed(Failure::Network));
        assert_eq!(s.status(), SaveStatus::Failed(Failure::Network));
        let second = s.begin_save().unwrap();
        // A duplicate delivery of the first outcome cannot settle the second request.
        s.save_succeeded(first, 2);
        assert_eq!(s.status(), SaveStatus::Saving);
        s.save_succeeded(second, 2);
        assert_eq!(s.status(), SaveStatus::Saved { version: 2 });
    }

    #[test]
    fn conflict_keeps_text_until_author_chooses() {
        let mut s = EditorSession::loaded(2);
        s.edited();
        let ticket = s.begin_save().unwrap();
        s.save_rejected(ticket, SaveRejection::Conflict { current_version: 5 });
        assert_eq!(s.status(), SaveStatus::Conflict { server_version: 5 });
        assert!(s.has_unsaved_text());
        assert_eq!(s.begin_save(), None, "no silent overwrite");
        s.keep_local_text();
        let overwrite = s.begin_save().unwrap();
        assert_eq!(overwrite.expected_version, 5);
        s.save_succeeded(overwrite, 6);
        assert_eq!(s.status(), SaveStatus::Saved { version: 6 });
    }

    fn dirty(version: i64) -> EditorSession {
        let mut s = EditorSession::loaded(version);
        s.edited();
        s
    }

    fn stage(guard: &LeaveGuard) -> Option<LeaveStage> {
        guard.pending().map(|intent| intent.stage)
    }

    #[test]
    fn confirmed_text_leaves_without_asking() {
        let s = EditorSession::loaded(1);
        let mut guard = LeaveGuard::default();
        assert!(!guard.request(&s, "/"));
        assert_eq!(guard.pending(), None);
    }

    #[test]
    fn save_and_leave_goes_only_after_the_latest_text_is_acknowledged() {
        let mut s = dirty(1);
        let mut guard = LeaveGuard::default();
        assert!(guard.request(&s, "/desk"));
        let ticket = guard.save_and_leave(&mut s).unwrap();
        assert_eq!(stage(&guard), Some(LeaveStage::Saving { ticket }));
        s.save_succeeded(ticket, 2);
        assert_eq!(guard.save_settled(&s), Some("/desk".into()));
        assert!(guard.released());
        assert!(!guard.request(&s, "/"), "nothing left to protect");
    }

    #[test]
    fn staying_while_saving_cancels_the_navigation_but_not_the_save() {
        let mut s = dirty(1);
        let mut guard = LeaveGuard::default();
        guard.request(&s, "/");
        let ticket = guard.save_and_leave(&mut s).unwrap();
        guard.stay();
        s.save_succeeded(ticket, 2);
        assert_eq!(
            guard.save_settled(&s),
            None,
            "late success must not navigate"
        );
        assert_eq!(s.status(), SaveStatus::Saved { version: 2 });
        assert!(!guard.released());
    }

    #[test]
    fn a_new_destination_replaces_the_pending_continuation() {
        let mut s = dirty(1);
        let mut guard = LeaveGuard::default();
        guard.request(&s, "/");
        let ticket = guard.save_and_leave(&mut s).unwrap();
        assert!(guard.request(&s, "/desk"), "back button while saving");
        let intent = guard.pending().unwrap().clone();
        assert_eq!(intent.destination, "/desk");
        assert_eq!(intent.stage, LeaveStage::Choosing { notice: None });
        s.save_succeeded(ticket, 2);
        assert_eq!(guard.save_settled(&s), None);
        assert_eq!(guard.pending().map(|i| i.id), Some(intent.id));
    }

    #[test]
    fn newer_edits_keep_the_author_in_the_editor() {
        let mut s = dirty(1);
        let mut guard = LeaveGuard::default();
        guard.request(&s, "/");
        let ticket = guard.save_and_leave(&mut s).unwrap();
        s.edited(); // e.g. a composition committed after the save started
        s.save_succeeded(ticket, 2);
        assert_eq!(guard.save_settled(&s), None);
        assert_eq!(
            stage(&guard),
            Some(LeaveStage::Choosing {
                notice: Some(LeaveNotice::NewerEdits)
            })
        );
        let next = guard.save_and_leave(&mut s).unwrap();
        assert_eq!(next.expected_version, 2);
        s.save_succeeded(next, 3);
        assert_eq!(guard.save_settled(&s), Some("/".into()));
    }

    #[test]
    fn a_save_already_in_flight_is_awaited_not_duplicated() {
        let mut s = dirty(1);
        let first = s.begin_save().unwrap();
        let mut guard = LeaveGuard::default();
        assert!(guard.request(&s, "/"), "saving text is not confirmed yet");
        assert_eq!(guard.save_and_leave(&mut s), None);
        assert_eq!(stage(&guard), Some(LeaveStage::Saving { ticket: first }));
        s.save_succeeded(first, 2);
        assert_eq!(guard.save_settled(&s), Some("/".into()));
    }

    #[test]
    fn failure_and_conflict_stay_and_still_offer_discard() {
        for rejection in [
            SaveRejection::Failed(Failure::Unavailable),
            SaveRejection::Conflict { current_version: 4 },
        ] {
            let mut s = dirty(1);
            let mut guard = LeaveGuard::default();
            guard.request(&s, "/");
            let ticket = guard.save_and_leave(&mut s).unwrap();
            s.save_rejected(ticket, rejection);
            assert_eq!(guard.save_settled(&s), None);
            assert_eq!(
                stage(&guard),
                Some(LeaveStage::Choosing {
                    notice: Some(LeaveNotice::NotSaved)
                })
            );
            assert!(s.has_unsaved_text(), "the text stays in the editor");
            assert_eq!(guard.discard(), Some("/".into()));
            assert!(guard.released());
            assert_eq!(guard.discard(), None, "one intent leaves once");
        }
    }

    #[test]
    fn discard_is_one_step_and_closing_keeps_the_text() {
        let s = dirty(1);
        let mut guard = LeaveGuard::default();
        assert!(guard.request(&s, "/"));
        guard.stay();
        assert_eq!(guard.discard(), None, "a closed dialog cannot leave later");
        assert!(!guard.released());
        assert!(guard.request(&s, "/desk"));
        assert_eq!(guard.discard(), Some("/desk".into()));
        assert!(guard.released());
        assert!(
            !guard.request(&s, "/"),
            "nothing holds navigation after discarding"
        );
    }

    #[test]
    fn a_conflict_cannot_be_saved_from_the_leave_dialog() {
        let mut s = dirty(1);
        let ticket = s.begin_save().unwrap();
        s.save_rejected(ticket, SaveRejection::Conflict { current_version: 3 });
        let mut guard = LeaveGuard::default();
        assert!(guard.request(&s, "/"));
        assert_eq!(guard.save_and_leave(&mut s), None, "no silent overwrite");
        assert_eq!(
            stage(&guard),
            Some(LeaveStage::Choosing {
                notice: Some(LeaveNotice::NotSaved)
            })
        );
    }

    #[test]
    fn discarding_while_a_save_waits_ignores_its_late_acknowledgement() {
        let mut s = dirty(1);
        let mut guard = LeaveGuard::default();
        guard.request(&s, "/desk");
        let ticket = guard.save_and_leave(&mut s).unwrap();
        assert_eq!(
            guard.discard(),
            Some("/desk".into()),
            "a hanging save must not trap the author"
        );
        s.save_succeeded(ticket, 2);
        assert_eq!(guard.save_settled(&s), None, "no second navigation");
    }
    #[test]
    fn local_tags_wait_for_creation_and_leave_waits_for_their_ack() {
        let mut d = DraftSession::loaded(0);
        d.tags.as_mut().unwrap().choose_form(Some("tho".into()));
        assert!(d.only_local_tags());
        assert!(d.begin_manual_save().is_none());
        assert!(d.begin_save().is_empty());
        assert!(d.begin_leave_save().is_none());
        let mut guard = LeaveGuard::default();
        assert!(guard.request(&d, "/desk"));
        guard.stay();
        d.text.edited();
        d.text.observe_source("# Bến", "");
        assert!(guard.request(&d, "/desk"));
        let start = guard.save_and_leave(&mut d).unwrap();
        assert!(start.tags.is_none());
        d.tags.as_mut().unwrap().add_theme("mua").unwrap();
        d.text.save_succeeded(start.text.unwrap(), 1);
        let tags = d.start_tags().unwrap();
        assert_eq!(tags.expected_version, 1);
        assert_eq!(guard.save_settled(&d), None);
        let t = d.tags.as_mut().unwrap();
        let saved = t.submitted(tags).unwrap().clone();
        assert_eq!(saved.themes, ["mua"]);
        t.choose_form(None);
        t.save_succeeded(tags, 2, saved);
        assert_eq!(guard.save_settled(&d), None);
        assert_eq!(d.tag_status(), Some(TagStatus::Unsaved));
        let retry = d.begin_manual_save().unwrap();
        assert!(retry.text.is_none());
        tags_ok(&mut d, retry, 3);
        assert!(!d.has_unsaved());
    }

    fn draft(text_dirty: bool, tags_dirty: bool) -> DraftSession {
        let mut d = DraftSession::loaded(1);
        let mut tags = TagSession::loaded(1, Selection::default());
        if text_dirty {
            d.text.edited();
        }
        if tags_dirty {
            tags.add_theme("ky-uc").unwrap();
        }
        d.tags = Some(tags);
        d
    }

    fn tags_ok(d: &mut DraftSession, ticket: DraftTicket, version: i64) {
        let tags = d.tags.as_mut().unwrap();
        let sent = tags.submitted(ticket.tags.unwrap()).unwrap().clone();
        tags.save_succeeded(ticket.tags.unwrap(), version, sent);
    }

    #[test]
    fn autosave_finishing_before_the_leave_choice_needs_no_extra_write() {
        let mut draft = DraftSession::loaded(2);
        draft.text.edited();
        let writing = draft.text.begin_save().unwrap();
        let mut guard = LeaveGuard::default();
        assert!(guard.request(&draft, "/desk"));
        draft.text.save_succeeded(writing, 3);
        assert_eq!(guard.save_settled(&draft), None);
        assert_eq!(guard.save_and_leave(&mut draft), None);
        assert_eq!(guard.save_settled(&draft).as_deref(), Some("/desk"));
        assert!(draft.in_flight().is_empty());
    }

    #[test]
    fn a_tag_only_change_holds_the_navigation_and_saves_only_the_tags() {
        let mut d = draft(false, true);
        let mut guard = LeaveGuard::<DraftTicket>::default();
        assert!(guard.request(&d, "/desk"), "tags alone are unsaved work");
        let sent = guard.save_and_leave(&mut d).unwrap();
        assert!(sent.text.is_none() && sent.tags.is_some());
        tags_ok(&mut d, sent, 2);
        assert_eq!(guard.save_settled(&d), Some("/desk".into()));
    }

    #[test]
    fn undo_to_the_sent_source_waits_for_ack_and_keeps_unsaved_tags() {
        let mut d = draft(true, true);
        let ticket = d.text.begin_save().unwrap();
        d.text.edited();
        d.text.edited();
        d.text.observe_source("Mưa", "Nắng");
        assert!(d.text.has_unsaved_text());
        d.text.save_succeeded(ticket, 2);
        d.text.observe_source("Mưa", "Mưa");
        assert!(!d.text.has_unsaved_text());
        assert!(d.has_unsaved());
        assert!(d.begin_manual_save().unwrap().text.is_none());
    }

    #[test]
    fn leaving_waits_for_both_text_and_tags() {
        let mut d = draft(true, true);
        let mut guard = LeaveGuard::<DraftTicket>::default();
        guard.request(&d, "/");
        let sent = guard.save_and_leave(&mut d).unwrap();
        assert!(sent.text.is_some() && sent.tags.is_some());
        d.text.save_succeeded(sent.text.unwrap(), 2);
        assert_eq!(guard.save_settled(&d), None, "the tags are still waiting");
        assert!(matches!(
            guard.pending().map(|i| i.stage),
            Some(LeaveStage::Saving { .. })
        ));
        tags_ok(&mut d, sent, 2);
        assert_eq!(guard.save_settled(&d), Some("/".into()));
    }

    #[test]
    fn restoring_the_old_tags_while_saving_still_holds_navigation() {
        let mut d = draft(false, true);
        let first = d.begin_save();
        d.tags.as_mut().unwrap().remove_theme("ky-uc");
        let mut guard = LeaveGuard::<DraftTicket>::default();
        assert!(guard.request(&d, "/"));
        assert_eq!(
            guard.save_and_leave(&mut d),
            None,
            "waits for the existing save"
        );
        assert_eq!(guard.save_settled(&d), None);
        tags_ok(&mut d, first, 2);
        assert_eq!(
            guard.save_settled(&d),
            None,
            "the restored tags still need saving"
        );

        let restore = guard.save_and_leave(&mut d).unwrap();
        assert!(restore.text.is_none());
        assert_eq!(restore.tags.unwrap().expected_version, 2);
        tags_ok(&mut d, restore, 3);
        assert_eq!(guard.save_settled(&d), Some("/".into()));
    }

    #[test]
    fn retrying_a_lost_tag_ack_after_restoring_the_old_tags_sends_only_tags() {
        let mut d = draft(false, true);
        let first = d.begin_save().tags.unwrap();
        let tags = d.tags.as_mut().unwrap();
        tags.remove_theme("ky-uc");
        tags.save_rejected(first, TagRejection::Failed(TagFailure::Network));
        let mut guard = LeaveGuard::<DraftTicket>::default();
        assert!(guard.request(&d, "/"));
        let retry = d.begin_save();
        assert!(retry.text.is_none());
        assert_eq!(retry.tags.unwrap().expected_version, 1);
        assert_eq!(
            d.tags.as_ref().unwrap().submitted(retry.tags.unwrap()),
            Some(&Selection::default())
        );
    }

    #[test]
    fn a_partial_save_stays_truthful_and_does_not_leave() {
        let mut d = draft(true, true);
        let mut guard = LeaveGuard::<DraftTicket>::default();
        guard.request(&d, "/");
        let sent = guard.save_and_leave(&mut d).unwrap();
        d.tags.as_mut().unwrap().save_rejected(
            sent.tags.unwrap(),
            TagRejection::Failed(TagFailure::Unavailable),
        );
        assert_eq!(guard.save_settled(&d), None);
        d.text.save_succeeded(sent.text.unwrap(), 2);
        assert_eq!(guard.save_settled(&d), None);
        assert_eq!(d.text.status(), SaveStatus::Saved { version: 2 });
        assert!(matches!(d.tag_status(), Some(TagStatus::Failed(_))));
        assert_eq!(
            guard.pending().map(|i| i.stage),
            Some(LeaveStage::Choosing {
                notice: Some(LeaveNotice::NotSaved)
            })
        );
        assert_eq!(
            guard.discard(),
            Some("/".into()),
            "a failing tag save must not trap the author"
        );
    }

    #[test]
    fn save_sends_only_the_changed_parts_and_never_a_part_twice() {
        let mut d = draft(false, true);
        let first = d.begin_save();
        assert!(first.text.is_none() && first.tags.is_some());
        assert!(
            d.begin_save().is_empty(),
            "the tag save is already in flight"
        );
        tags_ok(&mut d, first, 2);
        // Nothing unsaved: "Lưu" saves the text, as before tags existed.
        let plain = d.begin_save();
        assert!(plain.text.is_some() && plain.tags.is_none());
        let mut text_only = DraftSession::loaded(3);
        let ticket = text_only.begin_save();
        assert!(ticket.text.is_some() && ticket.tags.is_none());
    }

    #[test]
    fn leaving_awaits_a_text_save_in_flight_and_starts_the_tag_save_it_needs() {
        let mut d = draft(true, false);
        let text = d.begin_save();
        d.tags.as_mut().unwrap().add_theme("mua").unwrap();
        let mut guard = LeaveGuard::<DraftTicket>::default();
        guard.request(&d, "/");
        let sent = guard.save_and_leave(&mut d).unwrap();
        assert!(sent.text.is_none(), "the text save is not duplicated");
        assert!(sent.tags.is_some());
        tags_ok(&mut d, sent, 2);
        assert_eq!(guard.save_settled(&d), None, "the text save is awaited");
        d.text.save_succeeded(text.text.unwrap(), 2);
        assert_eq!(guard.save_settled(&d), Some("/".into()));
    }

    #[test]
    fn a_tag_conflict_cannot_be_saved_from_the_leave_dialog() {
        let mut d = draft(true, true);
        let first = d.begin_save();
        d.tags.as_mut().unwrap().save_rejected(
            first.tags.unwrap(),
            TagRejection::Conflict {
                current_version: 3,
                stored: Selection::new(None, ["mua".to_string()]),
            },
        );
        d.text.save_succeeded(first.text.unwrap(), 2);
        let mut guard = LeaveGuard::<DraftTicket>::default();
        assert!(guard.request(&d, "/"));
        assert_eq!(guard.save_and_leave(&mut d), None, "no silent overwrite");
        assert_eq!(d.in_flight(), DraftTicket::default(), "nothing was started");
        assert_eq!(guard.discard(), Some("/".into()));
    }

    #[test]
    fn staying_ignores_a_late_tag_acknowledgement() {
        let mut d = draft(false, true);
        let mut guard = LeaveGuard::<DraftTicket>::default();
        guard.request(&d, "/");
        let sent = guard.save_and_leave(&mut d).unwrap();
        guard.stay();
        tags_ok(&mut d, sent, 2);
        assert_eq!(guard.save_settled(&d), None);
        assert!(!guard.released());
    }

    const ASSET: &str = "019b8000-0000-7000-8000-000000000001";

    #[test]
    fn a_waiting_picture_holds_navigation_until_it_is_gone() {
        let mut d = DraftSession::loaded(1);
        d.pictures.set_waiting(2);
        let mut guard = LeaveGuard::<DraftTicket>::default();
        assert!(guard.request(&d, "/desk"), "the bytes are only in this tab");
        assert!(d.held_by_pictures());
        assert_eq!(guard.save_and_leave(&mut d), None, "nothing can be saved");
        assert_eq!(guard.save_settled(&d), None);
        assert_eq!(
            guard.pending().map(|i| i.stage),
            Some(LeaveStage::Choosing {
                notice: Some(LeaveNotice::Pictures)
            })
        );
        assert_eq!(guard.discard(), Some("/desk".into()));
    }

    #[test]
    fn saving_the_words_does_not_leave_a_picture_behind_by_itself() {
        let mut d = draft(true, false);
        d.pictures.set_waiting(1);
        let mut guard = LeaveGuard::<DraftTicket>::default();
        guard.request(&d, "/");
        let sent = guard.save_and_leave(&mut d).unwrap();
        d.text.save_succeeded(sent.text.unwrap(), 2);
        d.pictures.acknowledged(&[]);
        assert_eq!(
            guard.save_settled(&d),
            None,
            "a text ACK is not a picture ACK"
        );
        assert_eq!(
            guard.pending().map(|i| i.stage),
            Some(LeaveStage::Choosing {
                notice: Some(LeaveNotice::Pictures)
            })
        );
    }

    #[test]
    fn a_landed_picture_is_saved_only_when_a_version_links_it() {
        let source = format!("Mưa\n\n![](vink-media:{ASSET})");
        let linked = [ASSET.to_string()];
        let mut pictures = Pictures::default();
        pictures.landed(ASSET);
        // An App that does not link pictures answers without the id.
        pictures.observe(&source);
        pictures.acknowledged(&[]);
        assert_eq!(pictures.unlinked(), 1);
        // A save sent before the landing says nothing about it, and newer edits are pending.
        pictures.acknowledged(&[]);
        assert_eq!(pictures.unlinked(), 1);
        pictures.acknowledged(&linked);
        assert!(!pictures.has_unsaved());
        // Removed again before the save: nothing waits for it.
        pictures.landed(ASSET);
        pictures.observe("Mưa");
        pictures.acknowledged(&[]);
        assert!(!pictures.has_unsaved());
    }

    #[test]
    fn undo_before_autosave_releases_only_the_removed_picture() {
        let mut d = DraftSession::loaded(2);
        d.pictures.landed(ASSET);
        d.text.edited();
        d.observe_pictures(&format!("Mưa\n\n![a](vink-media:{ASSET})"));
        assert!(d.pictures.has_unsaved());
        d.text.edited();
        d.observe_pictures("Mưa");
        d.text.observe_source("Mưa", "Mưa");
        assert_eq!(d.text.autosave_edit(), None);
        assert_eq!(d.pictures.unlinked(), 0);
        assert!(!LeaveGuard::<DraftTicket>::default().request(&d, "/desk"));
        d.text.edited();
        d.observe_pictures(&format!("Mưa\n\n![a](vink-media:{ASSET})"));
        assert_eq!(d.pictures.unlinked(), 1, "Redo still needs an ACK");
        d.pictures.set_waiting(1);
        d.observe_pictures(&format!("Mưa `![a](vink-media:{ASSET})`"));
        assert_eq!(d.pictures.unlinked(), 0);
        assert!(
            d.pictures.has_unsaved(),
            "the other upload is still waiting"
        );
    }

    #[test]
    fn undo_restoring_a_refused_picture_stops_autosave_again() {
        let mut d = DraftSession::loaded(2);
        d.text.edited();
        let sent = d.text.begin_save().unwrap();
        d.text.edited(); // Removed while the save was in flight.
        d.pictures.refused(&[ASSET.to_owned()]);
        d.text
            .save_rejected(sent, SaveRejection::Failed(Failure::ImageUnusable));
        d.observe_pictures("Mưa");
        assert_eq!(d.text.status(), SaveStatus::Unsaved);
        d.text.edited();
        d.observe_pictures(&format!("Mưa\n\n![a](vink-media:{ASSET})"));
        assert_eq!(d.text.status(), SaveStatus::Failed(Failure::ImageUnusable));
        assert_eq!(d.text.autosave_edit(), None);
        assert!(d.text.begin_save().is_none());
    }

    #[test]
    fn a_refused_picture_is_not_sent_again_until_its_reference_is_gone() {
        let mut d = DraftSession::loaded(2);
        d.text.edited();
        let ticket = d.text.begin_save().unwrap();
        d.pictures.refused(&[ASSET.to_owned()]);
        d.text
            .save_rejected(ticket, SaveRejection::Failed(Failure::ImageUnusable));
        // Typing beside the refused reference changes nothing: it would be refused again.
        d.text.edited();
        d.observe_pictures(&format!("Chữ mới\n\n![a](vink-media:{ASSET})"));
        assert_eq!(d.text.status(), SaveStatus::Failed(Failure::ImageUnusable));
        assert_eq!(d.text.autosave_edit(), None);
        assert!(d.has_unsaved());
        d.text.edited();
        d.observe_pictures("Chữ mới");
        assert_eq!(d.text.status(), SaveStatus::Unsaved);
        assert_eq!(d.text.begin_save().unwrap().expected_version, 2);
    }

    #[test]
    fn tags_that_never_loaded_protect_nothing() {
        let mut d = DraftSession::loaded(1);
        let mut guard = LeaveGuard::<DraftTicket>::default();
        assert!(!guard.request(&d, "/"));
        d.text.edited();
        assert!(guard.request(&d, "/"));
        let sent = guard.save_and_leave(&mut d).unwrap();
        assert!(sent.tags.is_none());
    }

    #[test]
    fn unchanged_rejected_title_is_not_resent_with_a_tag_save() {
        let mut draft = draft(true, false);
        let sent = draft.begin_manual_save().unwrap().text.unwrap();
        draft
            .text
            .save_rejected(sent, SaveRejection::Failed(Failure::InvalidTitle));
        assert!(draft.begin_manual_save().is_none());
        draft.tags.as_mut().unwrap().add_theme("mua").unwrap();
        let tags = draft.begin_manual_save().unwrap();
        assert!(tags.text.is_none());
        assert!(tags.tags.is_some());
        tags_ok(&mut draft, tags, 2);
        assert_eq!(
            draft.text.status(),
            SaveStatus::Failed(Failure::InvalidTitle)
        );
        assert!(draft.begin_leave_save().is_none());
        draft.text.edited();
        let corrected = draft.begin_manual_save().unwrap().text.unwrap();
        assert_eq!(corrected.expected_version, sent.expected_version);
    }

    #[test]
    fn manual_save_retries_only_references_missing_from_the_ack() {
        let mut d = draft(false, false);
        d.pictures.set_waiting(1);
        assert_eq!(d.begin_manual_save(), None, "an upload is not text");
        d.pictures.set_waiting(0);
        d.pictures.landed(ASSET);
        d.text.edited();
        let sent = d.begin_manual_save().unwrap().text.unwrap();
        d.text.save_succeeded(sent, 2);
        d.pictures.acknowledged(&[]);
        assert!(d.needs_manual_save());
        assert_eq!(d.autosave_key(), None, "no automatic retry loop");
        assert!(d.held_by_pictures());

        let retry = d.begin_manual_save().unwrap();
        let text = retry.text.unwrap();
        assert_eq!(text.expected_version, 2);
        assert!(retry.tags.is_none());
        assert_eq!(d.begin_manual_save(), None, "already writing");
        d.text.save_succeeded(text, 3);
        d.pictures.acknowledged(&[ASSET.to_owned()]);
        assert_eq!(d.begin_manual_save(), None, "already linked");
        assert!(!d.has_unsaved());
    }

    #[test]
    fn manual_picture_retry_respects_tag_tickets_and_image_refusal() {
        let mut d = draft(false, true);
        let tags = d.begin_manual_save().unwrap();
        d.pictures.landed(ASSET);
        assert_eq!(d.begin_manual_save(), None, "wait for the tag ACK");
        tags_ok(&mut d, tags, 2);

        d.tags.as_mut().unwrap().choose_form(Some("tho".into()));
        let both = d.begin_manual_save().unwrap();
        assert!(both.tags.is_some());
        d.pictures.refused(&[ASSET.to_owned()]);
        d.text.save_rejected(
            both.text.expect("the reference travels with the text"),
            SaveRejection::Failed(Failure::ImageUnusable),
        );
        tags_ok(&mut d, both, 3);
        assert!(!d.needs_manual_save());
        assert_eq!(d.begin_manual_save(), None, "do not resend a refused image");
    }

    #[test]
    fn manual_save_skips_clean_pending_conflict_and_unchanged_refusal() {
        use crate::contract::{TagRefusal, TagRefusalCode};
        use crate::tag_state::TagRejection;

        // Clean draft (with and without tags loaded): never starts a redundant write.
        let mut clean = draft(false, false);
        assert!(!clean.needs_manual_save());
        assert_eq!(clean.begin_manual_save(), None);
        assert!(
            clean.can_save(),
            "legacy can_save remains intact for publication/leave callers"
        );

        // Dirty tags only: starts only tags, never text.
        let mut dirty_tags = draft(false, true);
        assert!(dirty_tags.needs_manual_save());
        let tag_only = dirty_tags.begin_manual_save().unwrap();
        assert!(tag_only.text.is_none());
        assert!(tag_only.tags.is_some());
        // Duplicate manual trigger while pending issues nothing.
        assert!(!dirty_tags.needs_manual_save());
        assert_eq!(dirty_tags.begin_manual_save(), None);

        // Text in flight + edits while pending -> stays unsaved after ACK and tracks newer edits.
        let mut newer = draft(true, false);
        let t1 = newer.begin_manual_save().unwrap();
        assert!(!newer.text.has_pending_newer_edits());
        newer.text.edited();
        assert!(newer.text.has_pending_newer_edits());
        // Already pending text does not start twice.
        assert!(!newer.needs_manual_save());
        assert_eq!(newer.begin_manual_save(), None);
        // Settling old ticket with newer local edit leaves text Unsaved and allows saving the newer edit.
        newer.text.save_succeeded(t1.text.unwrap(), 2);
        assert_eq!(newer.text.status(), SaveStatus::Unsaved);
        assert!(newer.needs_manual_save());

        // The pending toolbar and the shortcut agree even when the other part
        // becomes dirty during a tag-only request.
        let mut mixed = draft(false, true);
        let tags_ticket = mixed.begin_manual_save().unwrap().tags.unwrap();
        mixed.text.edited();
        assert!(!mixed.needs_manual_save());
        assert_eq!(mixed.begin_manual_save(), None);
        let tags = mixed.tags.as_mut().unwrap();
        let confirmed = tags.submitted(tags_ticket).unwrap().clone();
        tags.save_succeeded(tags_ticket, 2, confirmed);
        let text_only = mixed.begin_manual_save().unwrap();
        assert!(text_only.text.is_some());
        assert!(text_only.tags.is_none());

        // Refused tags with clean text: never re-sends unchanged refused tags;
        // once text is also edited, saves only text without re-submitting refused tags.
        let mut refused = draft(false, true);
        let t_ref = refused.begin_manual_save().unwrap();
        refused.tags.as_mut().unwrap().save_rejected(
            t_ref.tags.unwrap(),
            TagRejection::Refused(TagRefusal {
                code: TagRefusalCode::Retired,
                field: Some("themes".into()),
                tag_id: Some("ky-uc".into()),
                successor_id: None,
            }),
        );
        assert!(!refused.needs_manual_save());
        assert_eq!(refused.begin_manual_save(), None);
        refused.text.edited();
        assert!(refused.needs_manual_save());
        let text_only = refused.begin_manual_save().unwrap();
        assert!(text_only.text.is_some());
        assert!(text_only.tags.is_none());

        // Text conflict: never blind-retries text via manual save.
        let mut conflict = draft(true, false);
        let t_conf = conflict.begin_manual_save().unwrap();
        conflict.text.save_rejected(
            t_conf.text.unwrap(),
            SaveRejection::Conflict { current_version: 9 },
        );
        assert!(!conflict.needs_manual_save());
        assert_eq!(conflict.begin_manual_save(), None);
    }
}
