//! Saving and leaving of one mounted editor (WR-01–WR-03, WR-08): the only place that sends the
//! draft's words and tags, holds the tickets and timers of those sends and settles their answers.
//!
//! [`DraftSession`] and [`LeaveGuard`] decide, this module performs. One owner holds both: a held
//! navigation waits for the same answers and, once released, ends the same sends. It draws nothing
//! and knows no layout. The page reads its state, calls its intents and lends it [`Host`].

use std::time::Duration;

use leptos::prelude::*;

#[cfg(any(feature = "browser", test))]
use crate::contract::{ApiError, DocumentDto, SaveDraftTagsRequest, SavedDraftTags};
use crate::contract::{Draft, SaveDraftRequest};
#[cfg(feature = "browser")]
use crate::desk_state::Failure;
use crate::desk_state::{
    DraftSession, DraftTicket, LeaveGuard, LeaveNotice, LeaveStage, SaveStatus, SaveTicket,
};
use crate::editor::BodySource;
#[cfg(feature = "browser")]
use crate::editor::BodyState;
#[cfg(feature = "browser")]
use crate::pages::save_status::failure;
#[cfg(any(feature = "browser", test))]
use crate::pages::save_status::tag_failure;
#[cfg(any(feature = "browser", test))]
use crate::tag_state::{Selection, TagFailure, TagRejection, TagSession};
use crate::tag_state::{TagStatus, TagTicket};
use crate::ui::adapters::TagLabels;

/// How long after the last edit the draft saves itself.
#[cfg(feature = "browser")]
const AUTOSAVE: Duration = Duration::from_secs(3);
/// How long after the last edit the autosave timer owns an unsaved change silently.
#[cfg(feature = "browser")]
const QUIET_GRACE: Duration = Duration::from_millis(5000);
/// An autosave send slower than this shows “Đang lưu”; quicker ones finish without a flash.
#[cfg(feature = "browser")]
const QUIET_SLOW: Duration = Duration::from_millis(1200);
/// How long “Đã lưu” answers a press that had nothing to send.
const SAVED_HINT: Duration = Duration::from_millis(2000);

/// What the page lends to [`DraftSaving`].
pub(super) struct Host {
    pub body: BodySource,
    /// The tag panel and the picture uploads edit their own part of it; only this module sends.
    pub session: RwSignal<DraftSession>,
    /// Names of tags, also learned when a read-back shows what the server holds.
    pub labels: RwSignal<TagLabels>,
    /// The focus is on the save button: the author is acting on it, so a send stays visible.
    pub save_focused: Callback<(), bool>,
    /// An answer settled the session. `true`: the save button had the focus when it came.
    pub on_settled: Callback<bool>,
    /// Nothing holds this destination any more.
    pub on_go: Callback<String>,
}

#[derive(Clone, Copy)]
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
pub(super) struct DraftSaving {
    body: BodySource,
    work_id: StoredValue<String>,
    tab: crate::account::Session,
    labels: RwSignal<TagLabels>,
    session: RwSignal<DraftSession>,
    /// The text the server confirmed last.
    pub confirmed: StoredValue<String>,
    /// A document that was dispatched and whose answer never came.
    unconfirmed: StoredValue<Option<crate::contract::DocumentDto>>,
    leave: RwSignal<LeaveGuard<DraftTicket>>,
    /// The author is asked what to do with unsaved work before leaving.
    pub asking: RwSignal<bool>,
    composing: RwSignal<bool>,
    /// The account of the last edit, and whether the session was still unknown then.
    edit_scope: StoredValue<(Option<String>, bool)>,
    /// A press on “Lưu” found nothing written yet.
    pub empty_hint: RwSignal<bool>,
    saved_hint: Brief,
    /// Normal autosave stays quiet (#593 AC-12). An edit the timer will send hides the readout for
    /// a grace period; a send the timer started shows progress only once slow.
    quiet_wait: RwSignal<bool>,
    quiet_send: Brief,
    save_focused: Callback<(), bool>,
    on_settled: Callback<bool>,
    on_created: Callback<String>,
    on_go: Callback<String>,
}

impl DraftSaving {
    pub(super) fn new(draft: &Draft, host: Host) -> Self {
        let Host {
            body,
            session,
            labels,
            save_focused,
            on_settled,
            on_go,
        } = host;
        // The first confirmed version gives a local draft its address.
        #[cfg(feature = "browser")]
        let on_created = {
            let navigate = leptos_router::hooks::use_navigate();
            Callback::new(move |id: String| {
                navigate(
                    &crate::routes::desk_draft_href(&id),
                    leptos_router::NavigateOptions {
                        replace: true,
                        scroll: false,
                        ..Default::default()
                    },
                )
            })
        };
        #[cfg(not(feature = "browser"))]
        let on_created = Callback::new(|_| ());
        let saving = Self {
            body,
            work_id: StoredValue::new(draft.work_id.clone()),
            tab: crate::account::Session::current(),
            labels,
            session,
            confirmed: StoredValue::new(draft.document.source.clone()),
            unconfirmed: StoredValue::new(None),
            leave: RwSignal::new(LeaveGuard::default()),
            asking: RwSignal::new(false),
            composing: RwSignal::new(false),
            edit_scope: StoredValue::new((None, false)),
            empty_hint: RwSignal::new(false),
            saved_hint: Brief::new(),
            quiet_wait: RwSignal::new(false),
            quiet_send: Brief::new(),
            save_focused,
            on_settled,
            on_created,
            on_go,
        };
        #[cfg(feature = "browser")]
        {
            saving.start_autosave(draft.version == 0);
            saving.guard_unload();
        }
        saving.resume_leaving();
        saving
    }

    // What the page shows.

    /// An input method holds a syllable that is not text yet.
    pub fn is_composing(self) -> bool {
        self.composing.get_untracked() || self.body.is_composing()
    }

    /// The last press had nothing to send and is still answered with “Đã lưu”.
    pub fn answers_saved(self) -> bool {
        self.saved_hint.on.get()
    }

    /// The autosave timer owns the current change and has nothing to report yet.
    pub fn is_quiet(self, session: &DraftSession) -> bool {
        if session.in_flight().is_empty() {
            self.quiet_wait.get()
        } else {
            self.quiet_send.on.get()
        }
    }

    /// Where a held navigation stands.
    pub fn leaving(self) -> Option<LeaveStage<DraftTicket>> {
        self.leave.with(|g| g.pending().map(|intent| intent.stage))
    }

    // What the author writes.

    /// An edit of any part. An author who resumes editing while a silent departure is waiting
    /// keeps the editor. The outstanding acknowledgement still settles.
    pub fn touched(self) {
        if !self.asking.get_untracked() && self.leave.with_untracked(|g| g.pending().is_some()) {
            self.leave.update(LeaveGuard::stay);
        }
        self.empty_hint.set(false);
        self.saved_hint.end();
        self.edit_scope.set_value((
            self.tab.profile_scope.get_untracked(),
            self.tab
                .standing
                .with_untracked(|s| *s == crate::session::Standing::Unknown),
        ));
    }

    pub fn text_edited(self) {
        self.touched();
        self.session.update(|s| {
            s.text.edited();
            if !self.composing.get_untracked() {
                self.observe(s);
            }
        });
    }

    pub fn composition_started(self) {
        self.composing.set(true);
    }

    pub fn composition_ended(self) {
        self.composing.set(false);
        self.session.update(|s| self.observe(s));
    }

    fn observe(self, s: &mut DraftSession) {
        let source = self.body.snapshot();
        s.observe_pictures(&source);
        self.confirmed
            .with_value(|saved| s.text.observe_source(&source, saved));
    }

    // What the author asks for.

    /// Every part with unsaved changes, and the text again when nothing is: recovery and the
    /// publication command, which needs a confirmed version.
    pub fn save(self) {
        self.quiet_send.end();
        let reconcile = self.reconcile_after_failure();
        if let Some(ticket) = self.session.try_update(DraftSession::begin_save) {
            self.send(ticket, reconcile, false);
        }
    }

    /// “Lưu”, Ctrl/⌘ + S and Enter: only the parts that need it.
    pub fn save_manual(self) {
        if self.is_composing() {
            return;
        }
        if self.session.with_untracked(|s| {
            s.text.acknowledged_version() == 0 && s.text.is_empty() && !s.text.has_unsaved_text()
        }) {
            self.empty_hint.set(true);
            return;
        }
        self.quiet_send.end();
        let reconcile = self.reconcile_after_failure();
        if let Some(ticket) = self
            .session
            .try_update(DraftSession::begin_manual_save)
            .flatten()
        {
            self.send(ticket, reconcile, false);
        } else if self.session.with_untracked(|s| {
            matches!(s.text.status(), SaveStatus::Saved { version } if version > 0)
                && matches!(s.tag_status(), Some(TagStatus::Saved { .. }))
        }) {
            self.saved_hint.raise(SAVED_HINT);
        }
    }

    /// The author chose the words on the page over a newer version on the server.
    pub fn overwrite(self) {
        self.session.update(|s| s.text.keep_local_text());
        self.save();
    }

    // Leaving.

    /// A navigation asks to go. `true`: unsaved work holds it and the author is asked.
    pub fn hold(self, destination: &str) -> bool {
        let held = self.request_leave(destination);
        if held {
            self.asking.set(true);
        }
        held
    }

    /// “Bàn viết” saves what it can without asking. `false`: nothing holds the navigation.
    pub fn flush_and_leave(self, destination: &str) -> bool {
        if !self.request_leave(destination) {
            return false;
        }
        if self.can_flush() {
            self.quiet_send.end();
            self.save_and_leave();
        } else {
            self.asking.set(true);
        }
        true
    }

    pub fn stay(self) {
        self.leave.update(LeaveGuard::stay);
        self.asking.set(false);
    }

    pub fn save_and_leave(self) {
        if self.is_composing() {
            return;
        }
        let reconcile = self.reconcile_after_failure();
        let ticket = self
            .leave
            .try_update(|g| self.session.try_update(|s| g.save_and_leave(s)))
            .flatten()
            .flatten();
        if let Some(ticket) = ticket {
            self.send(ticket, reconcile, false);
        }
        self.settle_leave();
    }

    pub fn discard_and_leave(self) {
        if let Some(destination) = self.leave.try_update(LeaveGuard::discard).flatten() {
            self.go(destination);
        }
    }

    fn request_leave(self, destination: &str) -> bool {
        self.leave
            .try_update(|g| {
                self.session
                    .try_with_untracked(|s| g.request(s, destination))
                    .unwrap_or(false)
            })
            .unwrap_or(false)
    }

    fn can_flush(self) -> bool {
        self.session.with_untracked(DraftSession::can_flush) && !self.is_composing()
    }

    fn go(self, destination: String) {
        self.asking.set(false);
        self.on_go.run(destination);
    }

    /// Leaves once every save the pending intent waits for has settled with nothing unconfirmed.
    fn settle_leave(self) {
        let destination = self
            .leave
            .try_update(|g| self.session.with_untracked(|s| g.save_settled(s)))
            .flatten();
        if let Some(destination) = destination {
            self.go(destination);
        }
    }

    /// If an older request was already in flight, its ACK may have unblocked the last edit. Drain
    /// it through the same leave guard.
    fn resume_leaving(self) {
        Effect::new(move |_| {
            if self.asking.get() {
                return;
            }
            let Some(LeaveStage::Choosing {
                notice: Some(notice),
            }) = self.leaving()
            else {
                return;
            };
            if notice == LeaveNotice::NewerEdits && self.can_flush() {
                self.save_and_leave();
            } else {
                self.asking.set(true);
            }
        });
    }

    // Sending.

    /// After a failed attempt the server may hold the write: the next send reads back first.
    fn reconcile_after_failure(self) -> bool {
        self.session
            .with_untracked(|s| matches!(s.text.status(), SaveStatus::Failed(_)))
    }

    /// After a manual create, flush the dependent selection immediately. For autosave (`auto`) the
    /// shared idle deadline also governs edits made during POST.
    fn send(self, ticket: DraftTicket, reconcile: bool, auto: bool) {
        if let Some(text) = ticket.text {
            self.send_text(text, reconcile, auto);
        }
        if let Some(tags) = ticket.tags {
            self.send_tags(tags);
        }
    }

    /// Sends the text as it is now. The ticket was taken in the same turn, so it covers exactly
    /// this text. The outcome settles the session first; only then may the leave intent go.
    fn send_text(self, ticket: SaveTicket, reconcile: bool, auto: bool) {
        let request = save_request(ticket.expected_version, &self.body.snapshot());
        if !vink_markdown_text::name::has_draft_text(&request.document.source) {
            self.session.update(|s| {
                s.text.skip_empty(ticket);
                self.observe(s);
            });
            self.quiet_send.end();
            self.settle_leave();
            return;
        }
        #[cfg(feature = "browser")]
        leptos::task::spawn_local(self.deliver_text(
            TextSend {
                ticket,
                reconcile,
                auto,
                request,
            },
            Sender::of(self),
        ));
        #[cfg(not(feature = "browser"))]
        let _ = (reconcile, auto);
    }

    fn send_tags(self, ticket: TagTicket) {
        #[cfg(feature = "browser")]
        if let Some((request, readback)) = self.session.with_untracked(|s| {
            let tags = s.tags.as_ref()?;
            let selection = tags.submitted(ticket)?;
            Some((
                SaveDraftTagsRequest {
                    expected_version: ticket.expected_version,
                    form: selection.form.clone(),
                    themes: selection.themes.clone(),
                },
                tags.needs_readback(),
            ))
        }) {
            leptos::task::spawn_local(self.deliver_tags(
                ticket,
                request,
                readback,
                Sender::of(self),
            ));
        }
        #[cfg(not(feature = "browser"))]
        let _ = ticket;
    }
}

/// The draft and the account a send was started for. An answer counts only while the tab still
/// acts for that account.
#[cfg(feature = "browser")]
struct Sender {
    work_id: String,
    tab: crate::account::Session,
    scope: Option<String>,
}

#[cfg(feature = "browser")]
impl Sender {
    fn of(saving: DraftSaving) -> Self {
        Self {
            work_id: saving.work_id.get_value(),
            tab: saving.tab,
            scope: saving.tab.profile_scope.get_untracked(),
        }
    }

    fn still_acts(&self) -> bool {
        self.scope.is_some()
            && self.tab.profile_scope.try_get_untracked().as_ref() == Some(&self.scope)
    }

    /// `answer`, unless the account changed while it was on its way.
    fn accept<T>(&self, answer: Result<T, ApiError>) -> Result<T, ApiError> {
        if self.still_acts() {
            answer
        } else {
            Err(ApiError::Unauthenticated)
        }
    }
}

#[cfg(feature = "browser")]
struct TextSend {
    ticket: SaveTicket,
    reconcile: bool,
    auto: bool,
    request: SaveDraftRequest,
}

#[cfg(feature = "browser")]
impl DraftSaving {
    /// The mounted editor still waits for `sent`: the author has not left and no other answer
    /// settled it.
    fn awaits(self, sent: DraftTicket) -> bool {
        self.leave.try_with_untracked(LeaveGuard::released) == Some(false)
            && self.session.try_with_untracked(|s| {
                let now = s.in_flight();
                (sent.text.is_none() || now.text == sent.text)
                    && (sent.tags.is_none() || now.tags == sent.tags)
            }) == Some(true)
    }

    /// An answer has settled the session: the page hands the focus on from a vanished Save, and
    /// only then a pending leave goes. Success itself is silent (#593 AC-12).
    fn settled(self, save_was_focused: bool) {
        self.on_settled.run(save_was_focused);
        self.settle_leave();
    }

    async fn deliver_tags(
        self,
        ticket: TagTicket,
        request: SaveDraftTagsRequest,
        readback: bool,
        sender: Sender,
    ) {
        let sent = DraftTicket {
            text: None,
            tags: Some(ticket),
        };
        if !self.awaits(sent) {
            return;
        }
        if readback && sender.still_acts() {
            let stored = crate::api::load_draft_tags(&sender.work_id).await;
            if !self.awaits(sent) {
                return;
            }
            let save_was_focused = self.save_focused.run(());
            let write = self.session.try_update(|s| {
                let Some(tags) = s.tags.as_mut() else {
                    return false;
                };
                let reason = match sender.accept(stored) {
                    Ok(stored) if stored.work_id == sender.work_id => {
                        self.labels
                            .update(|l| l.learn(stored.form.iter().chain(stored.themes.iter())));
                        return tags.reconcile(
                            ticket,
                            stored.version,
                            crate::ui::adapters::tag_selection(&stored),
                        );
                    }
                    Ok(_) => TagFailure::Unexpected,
                    Err(error) => tag_failure(&error),
                };
                tags.read_failed(ticket, reason);
                false
            });
            if write != Some(true) {
                self.settled(save_was_focused);
                return;
            }
        }
        let answer = if sender.still_acts() {
            crate::api::save_draft_tags(&sender.work_id, &request).await
        } else {
            Err(ApiError::Unauthenticated)
        };
        if !self.awaits(sent) {
            return;
        }
        let answer = sender.accept(answer);
        let save_was_focused = self.save_focused.run(());
        let applied = self.session.try_update(|s| {
            if let Some(tags) = s.tags.as_mut() {
                settle_tags(tags, ticket, &sender.work_id, &request, answer);
            }
        });
        if applied.is_some() {
            self.settled(save_was_focused);
        }
    }

    async fn deliver_text(self, send: TextSend, sender: Sender) {
        use crate::desk_state::SaveRejection;
        let TextSend {
            ticket,
            reconcile,
            auto,
            request,
        } = send;
        let sent = DraftTicket {
            text: Some(ticket),
            tags: None,
        };
        if !self.awaits(sent) {
            return;
        }
        let document = request.document.clone();
        // A failed GET must never turn the newer unsent buffer into evidence
        // of a prior write. Remember only documents actually dispatched.
        let mut put_started = false;
        let answer = self
            .write_text(ticket, reconcile, request, &sender, &mut put_started)
            .await;
        if !self.awaits(sent) {
            return;
        }
        let answer = sender.accept(answer);
        if !matches!(&answer, Err(error) if failure(error).uncertain()) {
            self.unconfirmed.set_value(None);
        }
        let save_was_focused = self.save_focused.run(());
        let refused = match &answer {
            Err(ApiError::ImagesUnusable { asset_ids }) if asset_ids.is_empty() => self
                .confirmed
                .with_value(|saved| malformed_additions(&document.source, saved)),
            Err(ApiError::ImagesUnusable { asset_ids }) => asset_ids.clone(),
            _ => Vec::new(),
        };
        let created = ticket.expected_version == 0 && answer.is_ok();
        let applied = self.session.try_update(|s| match answer {
            Ok(saved) if s.text.in_flight() == Some(ticket) => {
                let newer = s.text.has_pending_newer_edits();
                s.text.save_succeeded(ticket, saved.version);
                s.pictures.acknowledged(&saved.image_ids);
                self.confirmed.set_value(document.source);
                if newer && !self.composing.get_untracked() {
                    self.observe(s);
                }
            }
            Ok(_) => (),
            Err(ApiError::VersionConflict { current_version }) => s
                .text
                .save_rejected(ticket, SaveRejection::Conflict { current_version }),
            Err(ApiError::Invalid { field }) if field.as_deref() == Some("title") => s
                .text
                .save_rejected(ticket, SaveRejection::Failed(Failure::InvalidTitle)),
            Err(ApiError::ImagesUnusable { .. }) if refused.is_empty() => s
                .text
                .save_rejected(ticket, SaveRejection::Failed(Failure::Invalid)),
            Err(error) => {
                let reason = failure(&error);
                if put_started && reason.uncertain() {
                    self.unconfirmed.set_value(Some(document));
                }
                s.pictures.refused(&refused);
                s.text.save_rejected(ticket, SaveRejection::Failed(reason));
                // It may have left the text while the request was in flight.
                if !refused.is_empty() && !self.composing.get_untracked() {
                    self.observe(s);
                }
            }
        });
        if applied.is_some() {
            if created
                && (!auto || self.leave.with_untracked(|g| g.pending().is_some()))
                && sender.still_acts()
                && self.leave.try_with_untracked(LeaveGuard::released) == Some(false)
                && let Some(tags) = self.session.try_update(DraftSession::start_tags).flatten()
            {
                self.send_tags(tags);
            }
            if !refused.is_empty() {
                self.body.refuse_images(&refused);
            }
            self.settled(save_was_focused);
        }
    }

    /// Creates the draft or writes its next version, after asking the server what became of an
    /// earlier write that was never answered.
    async fn write_text(
        self,
        ticket: SaveTicket,
        reconcile: bool,
        mut request: SaveDraftRequest,
        sender: &Sender,
        put_started: &mut bool,
    ) -> Result<crate::contract::SavedDraft, ApiError> {
        let sent = DraftTicket {
            text: Some(ticket),
            tags: None,
        };
        if !sender.still_acts() {
            return Err(ApiError::Unauthenticated);
        }
        let id = &sender.work_id;
        let creating = ticket.expected_version == 0;
        let dispatched = self.unconfirmed.get_value();
        let mut landed = None;
        if (reconcile && !creating) || dispatched.is_some() {
            let stored = crate::api::load_draft(id.clone()).await;
            if !self.awaits(sent) || !sender.still_acts() {
                return Err(ApiError::Unauthenticated);
            }
            landed = read_back(id, ticket.expected_version, dispatched.as_ref(), stored)?;
        }
        if creating && landed.is_none() {
            let author = self
                .tab
                .principal
                .get_untracked()
                .ok_or(ApiError::Unauthenticated)?;
            let first = dispatched.unwrap_or_else(|| request.document.clone());
            self.unconfirmed.set_value(Some(first.clone()));
            let saved = crate::api::create_draft(id.clone(), author, first.clone()).await?;
            if !self.awaits(sent) || !sender.still_acts() {
                return Err(ApiError::Unauthenticated);
            }
            if saved.work_id != *id || saved.version != 1 || saved.document != first {
                return Err(ApiError::Unexpected { status: 201 });
            }
            landed = Some(saved);
        }
        if let Some(saved) = landed {
            if creating {
                self.on_created.run(id.clone());
            }
            if saved.document == request.document {
                return Ok(crate::contract::SavedDraft {
                    work_id: id.clone(),
                    version: saved.version,
                    updated_at: saved.updated_at,
                    image_ids: saved
                        .images
                        .into_iter()
                        .map(|image| image.asset_id)
                        .collect(),
                });
            }
            self.confirmed.set_value(saved.document.source);
            self.session
                .update(|s| s.text.confirmed_before_retry(ticket, saved.version));
            request.expected_version = saved.version;
        }
        let expected = request.expected_version;
        *put_started = true;
        let saved = crate::api::save_draft(id.clone(), request).await?;
        if saved.work_id != *id || expected.checked_add(1) != Some(saved.version) {
            return Err(ApiError::Unexpected { status: 200 });
        }
        Ok(saved)
    }

    /// `fresh`: the editor opened before the server had the draft, so its address names none yet.
    fn start_autosave(self, fresh: bool) {
        let params = leptos_router::hooks::use_params_map();
        let waiting_edit = Memo::new(move |_| self.session.with(DraftSession::autosave_key));
        let candidate = Memo::new(move |_| {
            let edit = waiting_edit.get()?;
            let scope = self.tab.profile_scope.get()?;
            let route = params.read().get("id");
            let same_draft = route.as_deref() == Some(&self.work_id.get_value())
                || (route.as_deref() == Some("new") && fresh);
            // An edit may precede the first session answer. Re-read under the
            // confirmed account, never under another scope or after disposal.
            let (typed_as, needs_readback) = self.edit_scope.get_value();
            (same_draft
                && (needs_readback || typed_as.as_ref() == Some(&scope))
                && !self.composing.get()
                && self.leave.with(|g| g.pending().is_none() && !g.released())
                && self.body.state.get() == BodyState::Ready)
                .then_some((edit, scope, needs_readback))
        });
        // Expiry remains valid while an earlier request finishes. A reply
        // unlocks its lane but cannot move the deadline or queue a duplicate.
        let due = RwSignal::new(None);
        Effect::new(move |_| {
            due.set(None);
            let Some(key) = candidate.get() else { return };
            after(AUTOSAVE, move || {
                due.try_set(Some(key));
            });
        });

        let retry = retry_permit(self.session);
        Effect::new(move |_| {
            let Some(key) = due.get() else { return };
            if candidate.get().as_ref() != Some(&key) || self.body.is_composing() {
                return;
            }
            let permit = retry.get();
            if self.session.with(|s| s.autosave_parts(permit)) == (false, false) {
                return;
            }
            let reconcile = key.2 || self.reconcile_after_failure();
            if let Some(ticket) = self.session.try_update(|s| s.begin_autosave(permit)) {
                if permit {
                    retry.set(false);
                }
                // A send the timer started stays quiet until slow. Focus on Save means the author
                // is acting on it, so its pending state stays visible.
                self.quiet_send.end();
                if !self.save_focused.run(()) {
                    self.quiet_send.raise(QUIET_SLOW);
                }
                self.send(ticket, reconcile, true);
            }
        });
        // Each edit the timer will send restarts the grace. If the timer cannot send (open
        // composition, leave dialog, unconfirmed account), “Chưa lưu” appears once it ends.
        Effect::new(move |_| {
            // The author may edit during a slow request. Its progress clock
            // must not end the grace period for that newer edit.
            let waiting = waiting_edit.get().is_some();
            self.quiet_wait.set(waiting);
            if waiting {
                after(QUIET_GRACE, move || {
                    self.quiet_wait.try_set(false);
                });
            }
        });
    }

    fn guard_unload(self) {
        let guard = window_event_listener(leptos::ev::beforeunload, move |event| {
            let unsaved = self
                .session
                .with_untracked(<DraftSession as crate::desk_state::Guarded>::has_unsaved);
            if unsaved && !self.leave.with_untracked(LeaveGuard::released) {
                event.prevent_default();
            }
        });
        on_cleanup(move || guard.remove());
    }
}

/// Runs `then` once after `delay`, unless the current owner ends or runs again first.
#[cfg(feature = "browser")]
fn after(delay: Duration, then: impl FnOnce() + 'static) {
    if let Ok(timer) = set_timeout_with_handle(then, delay) {
        on_cleanup(move || timer.clear());
    }
}

/// A flag that clears itself. Its one timer starts over with every [`Brief::raise`] and ends with
/// its owner.
#[derive(Clone, Copy)]
struct Brief {
    on: RwSignal<bool>,
    #[cfg(feature = "browser")]
    timer: StoredValue<Option<TimeoutHandle>, LocalStorage>,
}

impl Brief {
    fn new() -> Self {
        let brief = Self {
            on: RwSignal::new(false),
            #[cfg(feature = "browser")]
            timer: StoredValue::new_local(None),
        };
        #[cfg(feature = "browser")]
        on_cleanup(move || brief.end());
        brief
    }

    fn raise(self, length: Duration) {
        self.end();
        self.on.set(true);
        #[cfg(feature = "browser")]
        self.timer.set_value(
            set_timeout_with_handle(
                move || {
                    self.on.try_set(false);
                },
                length,
            )
            .ok(),
        );
        #[cfg(not(feature = "browser"))]
        let _ = length;
    }

    fn end(self) {
        self.on.try_set(false);
        #[cfg(feature = "browser")]
        if let Some(Some(timer)) = self.timer.try_update_value(Option::take) {
            timer.clear();
        }
    }
}

/// Two delayed retries per outage. An online event wakes the same scheduler
/// (including its idle, composition, scope and leave guards). Typing does not
/// buy another retry. A confirmed recovery clears the budget.
#[cfg(feature = "browser")]
fn retry_permit(session: RwSignal<DraftSession>) -> RwSignal<bool> {
    let permit = RwSignal::new(false);
    let attempts = StoredValue::new(0_usize);
    let failed = Memo::new(move |_| session.with(DraftSession::needs_retry));
    let idle = Memo::new(move |_| session.with(|s| s.in_flight().is_empty()));
    let online = window_event_listener(leptos::ev::online, move |_| {
        if failed.get_untracked() {
            permit.set(true);
        }
    });
    on_cleanup(move || online.remove());
    Effect::new(move |_| {
        if !failed.get() {
            permit.set(false);
            if idle.get() {
                attempts.set_value(0);
            }
            return;
        }
        if permit.get() || !window().navigator().on_line() {
            return;
        }
        if let Some(seconds) = [4, 12].get(attempts.get_value()) {
            after(Duration::from_secs(*seconds), move || {
                if window().navigator().on_line() && failed.try_get_untracked() == Some(true) {
                    attempts.update_value(|n| *n += 1);
                    permit.try_set(true);
                }
            });
        }
    });
    permit
}

fn save_request(expected_version: i64, source: &str) -> SaveDraftRequest {
    SaveDraftRequest {
        expected_version,
        title: None,
        document: crate::document::markdown_document(source),
    }
}

/// What a read of the draft proves about an earlier write that was never answered. `None`: it did
/// not land, so writing `expected` again is safe. `Some`: the server holds exactly the `dispatched`
/// document as the next version. Anything else belongs to another writer.
#[cfg(any(feature = "browser", test))]
fn read_back(
    work_id: &str,
    expected: i64,
    dispatched: Option<&DocumentDto>,
    stored: Result<Draft, ApiError>,
) -> Result<Option<Draft>, ApiError> {
    let creating = expected == 0;
    match stored {
        Ok(stored) if stored.work_id != work_id => Err(ApiError::Unexpected { status: 200 }),
        Ok(stored) if !creating && stored.version == expected => Ok(None),
        Ok(stored)
            if expected.checked_add(1) == Some(stored.version)
                && dispatched == Some(&stored.document) =>
        {
            Ok(Some(stored))
        }
        Ok(stored) => Err(ApiError::VersionConflict {
            current_version: stored.version,
        }),
        Err(ApiError::NotFound) if creating => Ok(None),
        Err(error) => Err(error),
    }
}

/// Only the next version of this draft, with exactly the tags that were sent, confirms them.
#[cfg(any(feature = "browser", test))]
fn settle_tags(
    tags: &mut TagSession,
    ticket: TagTicket,
    work_id: &str,
    request: &SaveDraftTagsRequest,
    answer: Result<SavedDraftTags, ApiError>,
) {
    let rejection = match answer {
        Ok(saved)
            if saved.work_id == work_id
                && ticket.expected_version.checked_add(1) == Some(saved.version)
                && saved.form == request.form
                && saved.themes == request.themes =>
        {
            return tags.save_succeeded(
                ticket,
                saved.version,
                Selection::new(saved.form, saved.themes),
            );
        }
        Ok(_) => TagRejection::Failed(TagFailure::Unexpected),
        Err(ApiError::TagConflict {
            current_version,
            stored,
        }) => TagRejection::Conflict {
            current_version,
            stored: Selection::new(stored.form, stored.themes),
        },
        Err(ApiError::TagRefused(refusal)) => TagRejection::Refused(refusal),
        Err(error) => TagRejection::Failed(tag_failure(&error)),
    };
    tags.save_rejected(ticket, rejection);
}

/// A 422 without IDs rejects a newly malformed destination. A legacy reference
/// already present in the confirmed draft must not block edits around it.
#[cfg(any(feature = "browser", test))]
fn malformed_additions(sent: &str, confirmed: &str) -> Vec<String> {
    use vink_markdown_text::media::media_references;
    let old = media_references(confirmed).malformed;
    media_references(sent)
        .malformed
        .into_iter()
        .filter(|target| !old.contains(target))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_without_ids_only_marks_new_malformed_references() {
        let old = "Mưa ![cũ](vink-media:cu)";
        let sent = format!("{old} ![mới](vink-media:sai) `![mã](vink-media:ma)`");
        assert_eq!(malformed_additions(&sent, old), ["vink-media:sai"]);
    }

    fn stored(version: i64, source: &str) -> Draft {
        Draft {
            work_id: "w".into(),
            title: String::new(),
            label: None,
            version,
            updated_at: String::new(),
            document: crate::document::markdown_document(source),
            images: Vec::new(),
        }
    }

    /// The lost write is repeated only when the server still holds the version it was made for.
    #[test]
    fn a_read_back_repeats_adopts_or_refuses_a_write_that_was_never_answered() {
        let sent = crate::document::markdown_document("Mưa rơi.");
        let read = |expected, dispatched, answer| read_back("w", expected, dispatched, answer);
        assert_eq!(read(3, Some(&sent), Ok(stored(3, "Mưa."))), Ok(None));
        assert_eq!(
            read(3, Some(&sent), Ok(stored(4, "Mưa rơi."))),
            Ok(Some(stored(4, "Mưa rơi.")))
        );
        // Another tab wrote the next version, or this page cannot tell who did.
        for dispatched in [Some(&sent), None] {
            assert_eq!(
                read(3, dispatched, Ok(stored(4, "Nắng."))),
                Err(ApiError::VersionConflict { current_version: 4 })
            );
        }
        assert_eq!(
            read(3, Some(&sent), Ok(stored(5, "Mưa rơi."))),
            Err(ApiError::VersionConflict { current_version: 5 })
        );
        assert_eq!(
            read_back("other", 3, Some(&sent), Ok(stored(3, "Mưa."))),
            Err(ApiError::Unexpected { status: 200 })
        );
    }

    #[test]
    fn a_draft_is_created_again_only_while_the_server_has_none() {
        let sent = crate::document::markdown_document("Mưa.");
        let read = |expected, answer| read_back("w", expected, Some(&sent), answer);
        assert_eq!(read(0, Err(ApiError::NotFound)), Ok(None));
        assert_eq!(read(0, Ok(stored(1, "Mưa."))), Ok(Some(stored(1, "Mưa."))));
        assert_eq!(
            read(0, Ok(stored(1, "Nắng."))),
            Err(ApiError::VersionConflict { current_version: 1 })
        );
        // A saved draft that is gone is an error, never a reason to create it anew.
        assert_eq!(read(3, Err(ApiError::NotFound)), Err(ApiError::NotFound));
        assert_eq!(read(0, Err(ApiError::Network)), Err(ApiError::Network));
    }

    #[test]
    fn only_the_next_version_with_the_sent_tags_confirms_them() {
        let themes = vec!["rain".to_owned()];
        let request = SaveDraftTagsRequest {
            expected_version: 1,
            form: Some("poem".into()),
            themes: themes.clone(),
        };
        let saved = SavedDraftTags {
            work_id: "w".into(),
            version: 2,
            changed: true,
            form: Some("poem".into()),
            themes,
        };
        let settle = |answer| {
            let mut tags = TagSession::loaded(1, Selection::default());
            tags.choose_form(Some("poem".into()));
            tags.add_theme("rain").unwrap();
            let ticket = tags.begin_save().unwrap();
            settle_tags(&mut tags, ticket, "w", &request, answer);
            tags.status()
        };
        assert_eq!(settle(Ok(saved.clone())), TagStatus::Saved { version: 2 });
        let uncertain = TagStatus::Failed(TagFailure::Unexpected);
        for wrong in [
            SavedDraftTags {
                work_id: "other".into(),
                ..saved.clone()
            },
            SavedDraftTags {
                version: 3,
                ..saved.clone()
            },
            SavedDraftTags {
                form: None,
                ..saved.clone()
            },
            SavedDraftTags {
                themes: Vec::new(),
                ..saved
            },
        ] {
            assert_eq!(settle(Ok(wrong)), uncertain);
        }
        assert_eq!(
            settle(Err(ApiError::Network)),
            TagStatus::Failed(TagFailure::Network)
        );
        assert_eq!(
            settle(Err(ApiError::Unauthenticated)),
            TagStatus::Failed(TagFailure::Unauthenticated)
        );
        assert_eq!(
            settle(Err(ApiError::ImagesUnusable {
                asset_ids: vec!["a".into()],
            })),
            TagStatus::Failed(TagFailure::Unexpected)
        );
        assert_eq!(
            settle(Err(ApiError::TagConflict {
                current_version: 2,
                stored: crate::contract::StoredTags {
                    form: Some("tan-van".into()),
                    themes: vec![],
                },
            })),
            TagStatus::Conflict {
                server_version: 2,
                stored: Selection::new(Some("tan-van".into()), Vec::new()),
            }
        );
    }

    /// An editor showing `body` over a draft the server holds as `saved`.
    fn page(version: i64, saved: &str, body: &str) -> (DraftSaving, RwSignal<DraftSession>) {
        crate::account::Session::provide();
        let draft = stored(version, saved);
        let session = RwSignal::new(DraftSession::loaded(version));
        let saving = DraftSaving::new(
            &draft,
            Host {
                body: BodySource::new(body.into(), Vec::new()),
                session,
                labels: RwSignal::new(TagLabels::default()),
                save_focused: Callback::new(|()| false),
                on_settled: Callback::new(|_| ()),
                on_go: Callback::new(|_: String| ()),
            },
        );
        (saving, session)
    }

    #[test]
    fn the_button_answers_an_untouched_page_without_a_write() {
        Owner::new().with(|| {
            let (saving, session) = page(0, "", "");
            saving.save_manual();
            assert!(saving.empty_hint.get_untracked());
            assert!(session.with_untracked(|s| s.in_flight().is_empty()));
            let (saving, session) = page(2, "Mưa.", "Mưa.");
            session.update(|s| s.tags = Some(TagSession::loaded(1, Selection::default())));
            saving.save_manual();
            assert!(saving.saved_hint.on.get_untracked());
            assert!(session.with_untracked(|s| s.in_flight().is_empty()));
            saving.touched();
            assert!(
                !saving.saved_hint.on.get_untracked(),
                "an edit ends the answer"
            );
        });
    }

    #[test]
    fn nothing_is_sent_or_left_behind_while_a_syllable_is_open() {
        Owner::new().with(|| {
            let (saving, session) = page(2, "Mưa.", "Mưa rơi.");
            saving.composition_started();
            saving.text_edited();
            saving.save_manual();
            assert!(saving.flush_and_leave("/desk"), "unsaved text holds it");
            assert!(saving.asking.get_untracked(), "so the author is asked");
            saving.save_and_leave();
            assert!(session.with_untracked(|s| s.in_flight().is_empty()));
            saving.stay();
            assert!(!saving.asking.get_untracked() && saving.leaving().is_none());
            saving.composition_ended();
            saving.save_manual();
            assert!(session.with_untracked(|s| s.text.in_flight().is_some()));
        });
    }

    #[test]
    fn a_clean_page_goes_and_a_discarded_one_says_where_to_once() {
        Owner::new().with(|| {
            let gone = StoredValue::new(Vec::new());
            let (mut saving, _) = page(2, "Mưa.", "Mưa rơi.");
            saving.on_go = Callback::new(move |to: String| gone.update_value(|all| all.push(to)));
            assert!(!saving.hold("/me") && !saving.flush_and_leave("/desk"));
            saving.text_edited();
            assert!(saving.hold("/me") && saving.asking.get_untracked());
            saving.discard_and_leave();
            saving.discard_and_leave();
            assert_eq!(gone.get_value(), ["/me"]);
            assert!(!saving.asking.get_untracked());
            assert!(!saving.hold("/desk"), "nothing here holds a navigation now");
        });
    }
}
