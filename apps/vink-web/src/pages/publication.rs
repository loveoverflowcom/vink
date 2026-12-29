//! Publication in Bàn viết (PUB-AUTHOR-WEB-01): the adapter between the editor, the author's
//! publication API and [`crate::publication_state`]. Layout:
//! [LayoutSpec](../../../../docs/domains/publication/author-publication-design.md).
//!
//! - [`Publication`] lives as long as the editor, also before the first save. It says what the
//!   one button at the top of the page does ([`Action`]) and runs it; [`PublicationPanel`] only
//!   shows the audience, the state of the work and its recovery (#1435).
//! - It owns no save logic. “Lưu và gửi duyệt” calls the editor's own save and only *watches* the
//!   editor's [`DraftSession`]; the snapshot is taken for exactly what the server acknowledged.
//! - It owns no authority. What it says about the work comes from `GET …/publication/state`; the
//!   audience selection is the author's intent, never the work's state, and sends nothing.
//! - Private data is read in the browser only (never in the server-rendered HTML), is bound to the
//!   tab's session scope and the route, and is never stored: not the manuscript, not a token.

use leptos::prelude::*;
use vink_ui::{
    ActionState, Announce, Button, ButtonVariant, ChoiceOption, InlineNotice, RadioGroup,
    RadioVariant, Tone,
};

use crate::contract::publication::{Audience, AuthorPublicationState, Decision, SubmittedRevision};
use crate::desk_state::DraftSession;
use crate::publication_state::{
    Blocked, Conflict, Controller, Done, EditorFacts, Phase, ReadFailure, Refusal, Scope, Sent,
    Step, Summary, TagFacts, TextFacts, UncertainStage, never_requested,
};
use crate::tag_state::Selection;

use vink_markdown_text::submission::SubmissionIssues;

pub(crate) const MISSING_BODY: &str = "Viết ít nhất một chữ hoặc số ngoài tiêu đề và đường dẫn.";
pub(crate) const MISSING_H1: &str = "Thêm chữ vào tiêu đề cấp 1 đầu tiên của bài Markdown.";

const PUBLIC: &str = "public";
const PRIVATE: &str = "private";
const PUBLICATION_NOTE_CLASS: &str =
    "vk-publication__muted text-vk-on-surface-variant text-[length:var(--vk-type-label-size)]";

/// The one wording of a revision's decision, shared with the Desk review details. A value this
/// build does not know is named as such, never read as pending or approved.
pub(crate) fn decision_label(decision: Decision) -> &'static str {
    match decision {
        Decision::Unsubmitted => "Đã chụp, chưa gửi duyệt",
        Decision::Pending => "Đang chờ kiểm duyệt",
        Decision::NeedsAdmin => "Đã chuyển cho người duyệt",
        Decision::Approved => "Đã được duyệt",
        Decision::Rejected => "Bị từ chối",
        Decision::Unknown => "Trạng thái chưa nhận diện được",
    }
}

/// Hide the redundant default private status line when there is no review/publication context.
fn show_visible_status(summary: &Summary) -> bool {
    !(summary.public.is_none()
        && summary.requested.is_none()
        && summary.audience == Audience::Private
        && summary.unsent == 0)
}

/// What the one button at the top of the page does with the audience the author chose (#1435).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// The draft only. Also while nothing can be sent yet: the panel then says why.
    Draft,
    Submit,
    Withdraw,
    /// The review queue holds exactly the words and tags on the page.
    Waiting,
    /// Readers read exactly the words and tags on the page.
    Live,
}

impl Action {
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Draft => "Lưu",
            Self::Submit => "Lưu và gửi duyệt",
            Self::Withdraw => "Lưu và chuyển riêng tư",
            Self::Waiting => "Đang chờ duyệt",
            Self::Live => "Đang công khai",
        }
    }

    /// Stable token for `data-action` (styles and browser checks).
    pub(super) const fn token(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Submit => "submit",
            Self::Withdraw => "withdraw",
            Self::Waiting => "waiting",
            Self::Live => "live",
        }
    }

    /// A press asks the server to change who can read the work.
    pub(super) const fn sends(self) -> bool {
        matches!(self, Self::Submit | Self::Withdraw)
    }

    /// There is nothing to send until the author edits.
    pub(super) const fn settled(self) -> bool {
        matches!(self, Self::Waiting | Self::Live)
    }
}

/// `edited`: the page no longer holds exactly the revision `sent` stands on.
fn action_for(
    choice: &str,
    audience: Option<Audience>,
    sent: Option<&Sent>,
    edited: bool,
) -> Action {
    match (choice, audience) {
        (PRIVATE, Some(Audience::Public)) => Action::Withdraw,
        (PUBLIC, _) => match sent {
            Some(Sent::Waiting(_)) if !edited => Action::Waiting,
            Some(Sent::Live(_)) if !edited => Action::Live,
            _ => Action::Submit,
        },
        _ => Action::Draft,
    }
}

/// A blocked submission keeps its label when the editor itself shows the way out (the save slot
/// or the waiting picture). Any other block leaves the button to the draft.
fn effective_action(wanted: Action, blocked: Option<Blocked>) -> Action {
    match blocked {
        None
        | Some(
            Blocked::PicturesWaiting
            | Blocked::TextConflict
            | Blocked::TagsBlocked
            | Blocked::SaveFailing,
        ) => wanted,
        Some(_) => Action::Draft,
    }
}

/// The words and tags of a revision the author sent, to compare with the page.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SentContent {
    source: String,
    tags: Selection,
}

impl SentContent {
    #[cfg_attr(not(any(feature = "browser", test)), allow(dead_code))]
    fn of(revision: SubmittedRevision) -> Self {
        let of = |facet: &str| {
            revision
                .tags
                .iter()
                .filter(|tag| tag.facet == facet)
                .map(|tag| tag.tag_id.clone())
                .collect::<Vec<_>>()
        };
        Self {
            tags: Selection::new(of("form").pop(), of("theme")),
            source: revision.document.source,
        }
    }

    /// The order of themes is presentation; the same set is the same request.
    fn same(&self, source: &str, tags: Option<&Selection>) -> bool {
        self.source == source
            && tags.is_none_or(|tags| {
                tags.form == self.tags.form
                    && tags.themes.len() == self.tags.themes.len()
                    && tags.themes.iter().all(|theme| self.tags.contains(theme))
            })
    }
}

/// Something on the page has not reached the server, or cannot.
fn unsaved_on_page(editor: &EditorFacts) -> bool {
    !matches!(
        (editor.text, editor.tags),
        (
            TextFacts::Confirmed { .. },
            TagFacts::Confirmed { .. } | TagFacts::NotLoaded
        )
    ) || editor.waiting_pictures > 0
        || editor.unlinked_pictures > 0
}

/// The server holds the words on the page, as a real draft.
fn saved_on_server(editor: &EditorFacts) -> bool {
    matches!(editor.text, TextFacts::Confirmed { version } if version > 0)
}

/// Who can read the work, or what the next press changes about it. `None`: the status says it all.
fn audience_note(choice: &str, summary: Option<&Summary>, action: Action) -> Option<&'static str> {
    let live = summary.is_some_and(|s| s.audience == Audience::Public && s.public.is_some());
    let waiting = summary.is_some_and(|s| matches!(s.sent(), Some(Sent::Waiting(_))));
    match choice {
        PRIVATE if live => Some("Khi lưu, người khác sẽ không đọc được bài nữa."),
        PRIVATE if waiting => Some("Khi lưu, bài sẽ rời hàng chờ duyệt."),
        PRIVATE => Some("Chỉ mình bạn đọc được."),
        PUBLIC if live && (waiting || action == Action::Submit) => {
            Some("Người đọc vẫn thấy bản đang đăng cho đến khi bản sửa được duyệt.")
        }
        PUBLIC if live => None,
        PUBLIC => Some("Người khác đọc được sau khi bài được duyệt."),
        _ => None,
    }
}

/// What a press could not send, and only once the server confirmed it: that the draft is safe.
pub(super) fn missing_text(issues: SubmissionIssues, saved: bool) -> Option<String> {
    let needed = match issues {
        SubmissionIssues {
            title_missing: true,
            body_missing: true,
        } => "Thêm tên bài và nội dung để gửi duyệt.",
        SubmissionIssues {
            title_missing: true,
            ..
        } => "Thêm tên bài để gửi duyệt.",
        SubmissionIssues {
            body_missing: true, ..
        } => "Viết thêm nội dung để gửi duyệt.",
        _ => return None,
    };
    Some(if saved {
        format!("Đã lưu nháp. {needed}")
    } else {
        needed.to_owned()
    })
}

/// One concise status line from server facts only.
fn status_line(summary: &Summary) -> String {
    match (&summary.public, &summary.requested) {
        (Some(_), Some(requested)) => match requested
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
        {
            Some(reason) => format!(
                "Đang công khai · Bản mới: {} ({reason})",
                decision_label(requested.decision)
            ),
            None => format!(
                "Đang công khai · Bản mới: {}",
                decision_label(requested.decision)
            ),
        },
        (Some(_), None) => "Đang công khai".to_string(),
        (None, Some(requested)) => {
            if requested.decision == Decision::Approved {
                "Đã được duyệt · Chưa công khai".to_string()
            } else if let Some(reason) = requested
                .reason
                .as_deref()
                .map(str::trim)
                .filter(|r| !r.is_empty())
            {
                format!("{} ({reason})", decision_label(requested.decision))
            } else {
                decision_label(requested.decision).to_string()
            }
        }
        (None, None) => match summary.audience {
            Audience::Public => "Chưa có bản công khai".to_string(),
            _ if summary.unsent > 0 => format!("Chỉ mình tôi · {} bản chưa gửi", summary.unsent),
            _ => "Chỉ mình tôi".to_string(),
        },
    }
}

/// The review details link is shown only when the work has moderation context to inspect.
fn show_review_link(facts: Option<&AuthorPublicationState>, phase: Phase) -> bool {
    if matches!(phase, Phase::Failed(Refusal::RevisionRejected)) {
        return true;
    }
    let Some(facts) = facts else {
        return false;
    };
    facts.pointer.is_some()
        || facts.intent.is_some()
        || facts.open_ticket.is_some()
        || facts
            .revisions
            .iter()
            .any(|revision| revision.moderation != Decision::Unsubmitted || revision.can_appeal)
}

/// Why the primary action is disabled, in a short visible note. `None`: nothing to explain.
fn blocked_note(blocked: Blocked, phase: Phase) -> Option<&'static str> {
    match blocked {
        // While a lost answer waits to be checked, say why the action is greyed: the notice above
        // holds the one action that moves on.
        Blocked::Busy if matches!(phase, Phase::Uncertain(_)) => {
            Some("Kiểm tra lại lệnh trước rồi mới gửi tiếp.")
        }
        Blocked::Busy if matches!(phase, Phase::Acknowledged(_)) => {
            Some("Tải lại trạng thái trước khi gửi tiếp.")
        }
        Blocked::NotRead => Some("Đang đọc trạng thái công khai."),
        Blocked::Unreadable => Some("Chưa hiểu trạng thái máy chủ trả về."),
        Blocked::NotActive => Some("Bài viết không còn hoạt động."),
        Blocked::TagsNotLoaded => Some("Thông tin bài viết chưa tải xong."),
        Blocked::TextConflict => Some("Bản nháp đang xung đột. Xử lý ở thanh lưu phía trên."),
        Blocked::TagsBlocked => Some("Thẻ chưa lưu được. Xử lý ở phần Tùy chọn bài viết."),
        Blocked::SaveFailing => Some("Bản nháp chưa lưu được. Thử lại ở thanh lưu phía trên."),
        Blocked::PicturesWaiting => Some("Còn ảnh chưa lưu."),
        Blocked::Busy | Blocked::NotPublic | Blocked::NotFresh => None,
    }
}

/// The sentence of the single polite status region: progress and confirmed outcomes only.
fn live_text(phase: Phase) -> &'static str {
    match phase {
        Phase::Reading => "Đang đọc trạng thái công khai…",
        // One press, one sentence: the stages behind it are not the author's to follow.
        Phase::Saving | Phase::Capturing | Phase::RequestingPublic | Phase::MakingPrivate => {
            pending_label(phase)
        }
        Phase::Reconciled(Done::Requested) => "Đã ghi nhận yêu cầu công khai.",
        Phase::Reconciled(Done::MadePrivate) => "Đã chuyển riêng tư.",
        Phase::Local
        | Phase::Ready
        | Phase::Acknowledged(_)
        | Phase::Unavailable(_)
        | Phase::Unreadable
        | Phase::Uncertain(_)
        | Phase::Conflict(_)
        | Phase::Failed(_) => "",
    }
}

fn phase_token(phase: Phase) -> &'static str {
    match phase {
        Phase::Local => "local",
        Phase::Reading => "reading",
        Phase::Unavailable(_) => "unavailable",
        Phase::Unreadable => "unreadable",
        Phase::Ready => "ready",
        Phase::Saving => "saving",
        Phase::Capturing => "capturing",
        Phase::RequestingPublic => "requesting_public",
        Phase::MakingPrivate => "making_private",
        Phase::Uncertain(_) => "uncertain",
        Phase::Conflict(_) => "conflict",
        Phase::Failed(_) => "failed",
        Phase::Acknowledged(_) => "acknowledged",
        Phase::Reconciled(_) => "reconciled",
    }
}

/// A notice for a phase the author must act on: tone, title, message.
fn notice_text(phase: Phase, captured: bool) -> Option<(Tone, String, String)> {
    let warn =
        |title: &str, message: &str| Some((Tone::Warning, title.to_string(), message.to_string()));
    let error =
        |title: &str, message: &str| Some((Tone::Error, title.to_string(), message.to_string()));
    match phase {
        Phase::Uncertain(UncertainStage::Capturing) => warn(
            "Chưa xác nhận bản đã lưu được chụp để gửi.",
            "Máy chủ chưa phản hồi. Kiểm tra lại sẽ dùng đúng yêu cầu cũ, không tạo thêm bản chụp.",
        ),
        Phase::Uncertain(UncertainStage::Requesting) => warn(
            "Chưa xác nhận yêu cầu công khai.",
            "Bản đã chụp được giữ nguyên. Kiểm tra lại sẽ đọc trạng thái trước và chỉ gửi lại nếu chưa được ghi nhận.",
        ),
        Phase::Uncertain(UncertainStage::Making) => warn(
            "Chưa xác nhận việc chuyển riêng tư.",
            "Kiểm tra lại sẽ đọc trạng thái trước và chỉ gửi lại nếu chưa được ghi nhận. Chữ đang viết không bị ảnh hưởng.",
        ),
        Phase::Conflict(Conflict::Draft { current }) => Some((
            Tone::Warning,
            format!("Bản nháp trên máy chủ đã đổi ở nơi khác (phiên bản {current})."),
            "Chưa gửi gì. Lưu lại ở thanh phía trên để xử lý, rồi gửi lại.".to_string(),
        )),
        Phase::Conflict(Conflict::Metadata { current }) => Some((
            Tone::Warning,
            format!("Thông tin bài viết (thẻ) đã đổi ở nơi khác (phiên bản {current})."),
            "Chưa gửi gì. Xem lại phần Tùy chọn bài viết, lưu rồi gửi lại.".to_string(),
        )),
        Phase::Conflict(Conflict::Generation { .. }) => Some((
            Tone::Warning,
            "Trạng thái công khai đã đổi ở nơi khác.".to_string(),
            if captured {
                "Đã đọc lại trạng thái hiện tại ở trên. Chưa ghi đè gì; bản đã chụp vẫn giữ nguyên. Hãy kiểm tra rồi chọn lại."
            } else {
                "Đã đọc lại trạng thái hiện tại ở trên. Chưa ghi đè gì. Hãy kiểm tra rồi chọn lại."
            }
            .to_string(),
        )),
        Phase::Failed(Refusal::EditedWhileSaving) => warn(
            "Bạn đã gõ thêm khi đang lưu.",
            "Chưa gửi bản nào. Bấm “Lưu và gửi duyệt” lần nữa để gửi đúng bản bạn muốn.",
        ),
        Phase::Failed(Refusal::SaveNotConfirmed) => warn(
            "Chưa lưu được nên chưa gửi duyệt.",
            "Xử lý ở thanh lưu phía trên rồi gửi lại. Chữ vẫn còn trên trang.",
        ),
        Phase::Failed(Refusal::PicturesNotSaved) => warn(
            "Còn ảnh chưa lưu nên chưa gửi duyệt.",
            "Đợi ảnh tải xong hoặc bỏ ảnh lỗi rồi gửi lại. Chữ vẫn còn trên trang.",
        ),
        Phase::Failed(Refusal::SessionEnded) | Phase::Unavailable(ReadFailure::SessionEnded) => error(
            "Phiên đăng nhập đã hết.",
            "Đăng nhập lại ở mục Tôi trong một thẻ khác rồi thử lại. Chữ vẫn còn trên trang.",
        ),
        Phase::Failed(Refusal::Forbidden) | Phase::Unavailable(ReadFailure::Forbidden) => error(
            "Yêu cầu bị từ chối.",
            "Tài khoản có thể đang bị hạn chế. Chưa có gì được ghi.",
        ),
        Phase::Failed(Refusal::NotFound) | Phase::Unavailable(ReadFailure::NotFound) => error(
            "Không tìm thấy bản nháp này.",
            "Bản nháp không tồn tại hoặc không thuộc về bạn.",
        ),
        Phase::Failed(Refusal::WorkUnavailable) => error(
            "Bài viết không còn hoạt động.",
            "Chưa có gì được ghi.",
        ),
        Phase::Failed(Refusal::RevisionRejected) => error(
            "Bản này đã bị từ chối.",
            "Sửa bản thảo, lưu rồi gửi bản mới. Lý do nằm ở trang kết quả kiểm duyệt.",
        ),
        Phase::Failed(Refusal::UnknownRevision) => error(
            "Không tìm thấy bản đã chụp trên bài viết này.",
            "Đã đọc lại trạng thái. Hãy gửi lại từ đầu.",
        ),
        Phase::Failed(Refusal::KeyReused) => error(
            "Mã lệnh không khớp với lần gửi trước.",
            "Máy chủ không ghi gì. Đã đọc lại trạng thái; hãy bắt đầu lại.",
        ),
        Phase::Failed(Refusal::InvalidSubmission(_)) => None,
        Phase::Failed(Refusal::Invalid) => error(
            "Yêu cầu chưa hợp lệ.",
            "Tải lại trang rồi thử lại.",
        ),
        Phase::Failed(Refusal::UnexpectedAnswer) => error(
            "Phản hồi không khớp với yêu cầu.",
            "Không gửi tiếp. Đã đọc lại trạng thái; hãy kiểm tra rồi thử lại.",
        ),
        Phase::Acknowledged(Done::Requested) => warn(
            "Đã gửi yêu cầu, nhưng chưa đọc lại được kết quả.",
            "Máy chủ đã ghi nhận lệnh. Trang chưa đọc lại được trạng thái nên chưa nói bản nào đang công khai. Kiểm tra trạng thái trước khi gửi thêm.",
        ),
        Phase::Acknowledged(Done::MadePrivate) => warn(
            "Đã chuyển riêng tư, nhưng chưa đọc lại được kết quả.",
            "Máy chủ đã ghi nhận lệnh. Kiểm tra trạng thái hiện tại. chữ đang viết không bị ảnh hưởng.",
        ),
        Phase::Unreadable => error(
            "Chưa hiểu trạng thái máy chủ trả về.",
            "Chưa gửi gì. Kiểm tra trạng thái. Nếu lỗi vẫn còn, hãy báo cho người vận hành.",
        ),
        Phase::Unavailable(ReadFailure::Unreachable) => error(
            "Chưa đọc được trạng thái công khai.",
            "Chưa kết nối được máy chủ. Chữ đang viết vẫn được giữ.",
        ),
        Phase::Local
        | Phase::Reading
        | Phase::Ready
        | Phase::Saving
        | Phase::Capturing
        | Phase::RequestingPublic
        | Phase::MakingPrivate
        | Phase::Reconciled(_) => None,
    }
}

fn pending_label(phase: Phase) -> &'static str {
    match phase {
        Phase::MakingPrivate | Phase::Uncertain(UncertainStage::Making) => "Đang chuyển riêng tư…",
        _ => "Đang gửi duyệt…",
    }
}

/// 16 random bytes for command keys; `None` when the browser offers none.
pub(super) fn entropy() -> Option<[u8; 16]> {
    #[cfg(feature = "browser")]
    {
        let mut bytes = [0_u8; 16];
        web_sys::window()?
            .crypto()
            .ok()?
            .get_random_values_with_u8_array(&mut bytes)
            .ok()?;
        Some(bytes)
    }
    #[cfg(not(feature = "browser"))]
    {
        Some([0; 16])
    }
}

/// Performs a [`Step`]: the only place this page touches the transport. Every answer goes back
/// through the controller with its ticket, so an answer for anything but the live attempt of the
/// live scope changes nothing.
#[derive(Clone, Copy)]
struct Runner {
    controller: RwSignal<Controller>,
    session: RwSignal<DraftSession>,
    work_id: StoredValue<String>,
    #[cfg(feature = "browser")]
    last_read: StoredValue<f64>,
    on_save: Callback<()>,
    /// The server acknowledged this tab's submission (#1153): the page may return to Bàn viết.
    /// Answers whether the page left; when it stays, the confirming read runs as before.
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    on_submitted: Callback<(), bool>,
}

impl Runner {
    fn run(self, step: Step) {
        match step {
            Step::None => {}
            Step::Save => self.on_save.run(()),
            Step::Read(ticket) => self.read(ticket),
            Step::ResumeSubmission => {
                let facts = self.session.with_untracked(EditorFacts::of);
                if let Some(step) = self.controller.try_update(|c| c.editor_changed(&facts)) {
                    self.run(step);
                }
            }
            Step::WithdrawalCommitted(ticket) => {
                // Shared copies of this work are stale the moment the server confirmed it: cached
                // publication, and its card in cached lists. A late older read cannot put them back.
                crate::public_reads::invalidate_withdrawn(&self.work_id.get_value());
                if let Some(ticket) = ticket {
                    self.read(ticket);
                }
            }
            #[cfg_attr(not(feature = "browser"), allow(unused_variables))]
            Step::Capture(ticket, command) => {
                #[cfg(feature = "browser")]
                {
                    use crate::contract::publication::CaptureSnapshotRequest;
                    let id = self.work_id.get_value();
                    leptos::task::spawn_local(async move {
                        let request = CaptureSnapshotRequest {
                            command_key: command.command_key,
                            expected_draft_version: command.expected_draft_version,
                            expected_metadata_version: command.expected_metadata_version,
                        };
                        let result = crate::api::capture_snapshot(&id, &request).await;
                        self.finish(|c| c.capture_finished(ticket, result));
                    });
                }
            }
            #[cfg_attr(not(feature = "browser"), allow(unused_variables))]
            Step::RequestPublic(ticket, command) => {
                #[cfg(feature = "browser")]
                {
                    use crate::contract::publication::RequestPublicRequest;
                    let id = self.work_id.get_value();
                    leptos::task::spawn_local(async move {
                        let request = RequestPublicRequest {
                            command_key: command.command_key,
                            revision_id: command.revision_id,
                            expected_generation: command.expected_generation,
                        };
                        let result = crate::api::request_public(&id, &request).await;
                        // `None`: the editor closed while the request was out; nothing to do.
                        let Some((step, submitted)) = self.controller.try_update(|c| {
                            let step = c.request_finished(ticket, result);
                            (step, c.take_submitted())
                        }) else {
                            return;
                        };
                        // Leaving for Bàn viết, which reads the list itself: the confirming read
                        // is only needed when the author stays (text typed after the press).
                        if !(submitted && self.on_submitted.run(())) {
                            self.run(step);
                        }
                    });
                }
            }
            #[cfg_attr(not(feature = "browser"), allow(unused_variables))]
            Step::SetPrivate(ticket, command) => {
                #[cfg(feature = "browser")]
                {
                    use crate::contract::publication::SetPrivateRequest;
                    let id = self.work_id.get_value();
                    leptos::task::spawn_local(async move {
                        let request = SetPrivateRequest {
                            draft_version: None,
                            command_key: command.command_key,
                            expected_generation: command.expected_generation,
                        };
                        let result = crate::api::set_private(&id, &request).await;
                        self.finish(|c| c.private_finished(ticket, result));
                    });
                }
            }
        }
    }

    #[cfg(feature = "browser")]
    fn finish(self, apply: impl FnOnce(&mut Controller) -> Step) {
        // `None`: the editor was closed (the owner disposed the signal); nothing more to do.
        if let Some(step) = self.controller.try_update(apply) {
            self.run(step);
        }
    }

    fn read(self, ticket: crate::publication_state::ReadTicket) {
        #[cfg(feature = "browser")]
        {
            self.last_read.set_value(crate::read_events::now());
            let id = self.work_id.get_value();
            leptos::task::spawn_local(async move {
                let result = crate::api::load_publication_state(&id).await;
                self.finish(|c| c.read_finished(ticket, result));
            });
        }
        #[cfg(not(feature = "browser"))]
        let _ = ticket;
    }

    /// A read of the state unless one is running; the answer to a running one asks again.
    fn refresh(self) {
        if let Some(ticket) = self.controller.try_update(Controller::begin_read).flatten() {
            self.read(ticket);
        }
    }
}

/// A recovery action that held focus is gone once it was used: “Kiểm tra lại” settled, “Đã hiểu”
/// was dismissed. Focus then falls to the document body, which a keyboard user cannot tell from
/// the page's start. Return it to the audience choice, else to the region itself (the choice is
/// disabled while a command runs), and to the button at the top only when the folded panel hides
/// the region. Focus that is anywhere else is never taken, and the page does not scroll.
fn restore_lost_focus() {
    #[cfg(feature = "browser")]
    request_animation_frame(move || {
        let lost = document()
            .active_element()
            .is_none_or(|element| element.tag_name() == "BODY");
        if !lost {
            return;
        }
        let target = [
            "audience-visibility-public",
            "audience-visibility-private",
            "publication",
            "save",
        ]
        .into_iter()
        .filter_map(|id| document().get_element_by_id(id))
        .find(|element| {
            !element.has_attribute("disabled") && element.get_bounding_client_rect().height() > 0.0
        });
        crate::shell::focus_without_scroll(target);
    });
}

/// What the editor owner lends to [`Publication`].
pub(super) struct Host {
    pub work_id: String,
    pub session: RwSignal<DraftSession>,
    /// The text the server confirmed last.
    pub confirmed: StoredValue<String>,
    /// The server has this draft. Until then there is no publication state to read.
    pub persisted: Memo<bool>,
    /// What the last press could not send; the editor marks the fields.
    pub issues: RwSignal<SubmissionIssues>,
    pub on_save: Callback<()>,
    /// Whether an input method is composing in the body: half a syllable never leaves the page.
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    pub is_composing: Callback<(), bool>,
}

/// The publication owner of one open editor. Copy: the toolbar and the panel share its signals.
#[derive(Clone, Copy)]
pub(crate) struct Publication {
    controller: RwSignal<Controller>,
    runner: Runner,
    work: StoredValue<String>,
    issues: RwSignal<SubmissionIssues>,
    /// The server confirmed the words of the press `issues` describes.
    issues_saved: RwSignal<bool>,
    keys: bool,
    tab: crate::account::Session,
    editor: Memo<EditorFacts>,
    choice: RwSignal<String>,
    /// The author chose before the server had a state to show.
    chosen_first: StoredValue<bool>,
    audience: Memo<Option<Audience>>,
    summary: Memo<Option<Summary>>,
    blocked: Memo<Option<Blocked>>,
    pub action: Memo<Action>,
    pub phase: Memo<Phase>,
    /// A command is waiting for its answer, or for the read that confirms it.
    pub working: Memo<bool>,
    /// A command of this tab ran and its outcome has not been brought to the author yet.
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    pressed: StoredValue<bool>,
}

impl Publication {
    pub(super) fn new(host: Host) -> Self {
        let Host {
            work_id,
            session,
            confirmed,
            persisted,
            issues,
            on_save,
            is_composing,
        } = host;
        let tab = crate::account::Session::current();
        let keys = entropy();
        let work = StoredValue::new(work_id.clone());
        let fresh = !persisted.get_untracked();
        let scope = Scope {
            work_id,
            session: tab.profile_scope.get_untracked(),
        };
        let bytes = keys.unwrap_or([0; 16]);
        let controller = RwSignal::new(if fresh {
            Controller::fresh(scope, bytes)
        } else {
            Controller::new(scope, bytes)
        });
        // #1153 AC-01: a submission the server acknowledged returns the author to Bàn viết, once.
        // Text typed after the press is never left behind: the region then keeps its success note
        // and the author leaves (or keeps writing) through the editor's own guard.
        #[cfg(feature = "browser")]
        let navigate = leptos_router::hooks::use_navigate();
        #[cfg(feature = "browser")]
        let desk_return = crate::pages::DeskReturn::current();
        let on_submitted = Callback::new(move |()| {
            #[cfg(feature = "browser")]
            {
                let here = crate::routes::desk_draft_href(&work.get_value());
                let on_this_editor = window().location().pathname().ok().as_deref() == Some(&here);
                let unchanged = session.try_with_untracked(|s| {
                    controller.with_untracked(|c| {
                        c.scope().session == tab.profile_scope.get_untracked()
                            && c.submission_unchanged(&EditorFacts::of(s))
                    })
                });
                if on_this_editor && unchanged == Some(true) && !is_composing.run(()) {
                    navigate(&desk_return.href(), Default::default());
                    return true;
                }
            }
            #[cfg(not(feature = "browser"))]
            let _ = is_composing;
            false
        });
        let runner = Runner {
            controller,
            session,
            work_id: work,
            #[cfg(feature = "browser")]
            last_read: StoredValue::new(0.0),
            on_save,
            on_submitted,
        };
        // A draft nobody ever sent starts on “Công khai”, also before its first save (#1435).
        let choice = RwSignal::new(if fresh { PUBLIC } else { "" }.to_owned());
        let chosen_first = StoredValue::new(false);
        let sent_content = RwSignal::new(None::<(String, Option<SentContent>)>);

        // What the editor owner says, read only. The memo notifies on each edit (the counters
        // move); what the page shows depends on the coarser memos below.
        let editor = Memo::new(move |_| session.with(EditorFacts::of));

        // A submission waiting for the editor moves on only through this effect. The controller is
        // touched only while one waits, so typing does not re-render the region.
        Effect::new(move |_| {
            let facts = editor.get();
            if !controller.with_untracked(Controller::waiting_for_editor) {
                return;
            }
            if let Some(step) = controller.try_update(|c| c.editor_changed(&facts)) {
                runner.run(step);
            }
        });

        // The first read waits until the server has the draft and the tab knows who is acting. A
        // read made while the session check is still out would show as ready and then be dropped by
        // the first confirmation (a new scope): the region would fall back to reading under the
        // author's press. After that, a new read for every other session of the tab: nothing
        // private carries over (`change_scope`).
        let started = StoredValue::new(false);
        Effect::new(move |_| {
            let scope = tab.profile_scope.get();
            let saved = persisted.get();
            let known = tab.standing.get() != crate::session::Standing::Unknown
                && !tab.private_scope_fenced();
            let first = !started.get_value();
            if first && !known {
                return;
            }
            started.set_value(known && saved);
            if controller.with_untracked(|c| c.scope().session == scope) {
                if first && saved {
                    runner.refresh();
                }
                return;
            }
            controller.update(|c| {
                let work_id = c.scope().work_id.clone();
                c.change_scope(
                    Scope {
                        work_id,
                        session: scope.clone(),
                    },
                    !saved,
                );
            });
            issues.set(SubmissionIssues::default());
            sent_content.set(None);
            if saved {
                // A choice about a draft the server never had belongs to this page, not to the
                // earlier session: only a saved work's choice starts again.
                chosen_first.set_value(false);
                choice.set(String::new());
            }
            if known && saved {
                runner.refresh();
            }
        });

        // Share the startup and post-command read with the same burst of hints.
        // A new visit or persisted restore supersedes a pre-hide GET, never a command.
        #[cfg(feature = "browser")]
        crate::read_events::observe_projection(move |force| {
            if !started.get_value() || tab.private_scope_fenced() {
                return;
            }
            if !force && crate::read_events::now() - runner.last_read.get_value() < 2_000.0 {
                return;
            }
            if let Some(Some(ticket)) = controller.try_update(|c| c.wake(force)) {
                runner.read(ticket);
            }
        });

        let phase = Memo::new(move |_| controller.with(Controller::phase));
        let audience = Memo::new(move |_| controller.with(|c| c.facts().map(|f| f.audience)));
        let summary = Memo::new(move |_| controller.with(|c| c.facts().map(Summary::of)));
        let working = Memo::new(move |_| controller.with(Controller::working));
        let pointer = Memo::new(move |_| {
            controller.with(|c| {
                c.facts()
                    .map(|f| f.pointer.as_ref().map(|p| p.revision_id.clone()))
            })
        });

        // The switch follows the server when the server's audience changes (another tab, a
        // command), and starts at it; the author's own pending selection is never reset by a plain
        // refresh, nor by the first state of a draft they chose for before saving it.
        Effect::new(move |previous: Option<Option<Audience>>| {
            let now = audience.get();
            if previous.is_none_or(|before| before != now) {
                let first_choice = now.is_some()
                    && chosen_first
                        .try_update_value(std::mem::take)
                        .unwrap_or_default();
                let new = controller.with_untracked(|c| c.facts().is_some_and(never_requested));
                match now {
                    Some(Audience::Public) => choice.set(PUBLIC.into()),
                    Some(Audience::Private) if first_choice && new => {}
                    Some(Audience::Private) => {
                        choice.set(if new { PUBLIC } else { PRIVATE }.into())
                    }
                    _ => {}
                }
            }
            now
        });

        // A public revision appearing or changing (an approval seen on a read) makes cached lists
        // and the cached publication of this work stale in this tab.
        Effect::new(move |previous: Option<Option<Option<String>>>| {
            let now = pointer.get();
            if let (Some(Some(before)), Some(after)) = (previous.as_ref(), now.as_ref())
                && before != after
            {
                crate::public_reads::invalidate_publication(&work.get_value());
            }
            now
        });

        // “Đang chờ duyệt” and “Đang công khai” hold only for the exact words and tags that were
        // sent. Read that revision once; the author's own confirmed draft is compared with it.
        let sent = Memo::new(move |_| summary.with(|s| s.as_ref().and_then(Summary::sent)));
        #[cfg(feature = "browser")]
        Effect::new(move |_| {
            let Some(revision) = sent.with(|s| s.as_ref().map(|s| s.revision_id().to_owned()))
            else {
                return;
            };
            if sent_content.with_untracked(|known| {
                known
                    .as_ref()
                    .is_some_and(|(id, read)| *id == revision && read.is_some())
            }) {
                return;
            }
            let scope = tab.profile_scope.get_untracked();
            let id = work.get_value();
            leptos::task::spawn_local(async move {
                let read = crate::api::load_submitted_revision(&id, &revision)
                    .await
                    .ok()
                    .filter(|read| read.revision_id == revision && read.work_id == id)
                    .map(SentContent::of);
                let current = tab.profile_scope.try_get_untracked() == Some(scope)
                    && sent.try_with_untracked(|s| {
                        s.as_ref().is_some_and(|s| s.revision_id() == revision)
                    }) == Some(true);
                if current {
                    sent_content.try_set(Some((revision, read)));
                }
            });
        });
        let edited = Memo::new(move |_| {
            let differs = sent_content.with(|known| {
                sent.with(|sent| match (sent, known) {
                    (Some(sent), Some((id, read))) if id == sent.revision_id() => {
                        editor.with(|facts| {
                            read.as_ref().is_none_or(|read| {
                                confirmed.with_value(|source| {
                                    !read.same(source, facts.selection.as_ref())
                                })
                            })
                        })
                    }
                    // Not read yet. Offering to send again what may already wait would be wrong.
                    _ => false,
                })
            });
            editor.with(unsaved_on_page) || differs
        });

        let issues_saved = RwSignal::new(false);
        let draft_saved = Memo::new(move |_| editor.with(saved_on_server));
        Effect::new(move |_| {
            if draft_saved.get() && !issues.get().is_empty() {
                issues_saved.set(true);
            }
        });

        let wanted = Memo::new(move |_| {
            sent.with(|sent| {
                choice
                    .with(|choice| action_for(choice, audience.get(), sent.as_ref(), edited.get()))
            })
        });
        let blocked = Memo::new(move |_| match wanted.get() {
            Action::Submit => editor.with(|facts| controller.with(|c| c.can_submit(facts)).err()),
            Action::Withdraw => controller.with(Controller::can_withdraw).err(),
            _ => None,
        });
        let action = Memo::new(move |_| {
            let wanted = wanted.get();
            if wanted.sends() && keys.is_none() {
                Action::Draft
            } else if working.get() {
                wanted
            } else {
                effective_action(wanted, blocked.get())
            }
        });

        Self {
            controller,
            runner,
            work,
            issues,
            issues_saved,
            keys: keys.is_some(),
            tab,
            editor,
            choice,
            chosen_first,
            audience,
            summary,
            blocked,
            action,
            phase,
            working,
            pressed: StoredValue::new(false),
        }
    }

    /// The session is being checked again, or is not this tab's to act with.
    pub(super) fn held(self) -> bool {
        self.tab.checking() || self.tab.private_scope_fenced()
    }

    /// The words the button and the status line share while a command runs.
    pub(super) fn progress(self) -> Option<&'static str> {
        self.working.get().then(|| pending_label(self.phase.get()))
    }

    /// Sends what is on the page to review: the save first, then exactly the saved version. After
    /// another tab moved the work first, the revision already captured is sent again when the page
    /// still holds the same words, so a second press never freezes a second copy.
    pub(super) fn submit(self) {
        if self.held() {
            return;
        }
        let facts = self.editor.get_untracked();
        let step = self.controller.try_update(|c| {
            if c.can_resume_captured() && c.submission_unchanged(&facts) {
                c.resume_captured()
            } else {
                c.start_submit(&facts)
            }
        });
        self.start(step);
    }

    /// Takes the work back from readers and from the review queue. It never waits for the draft.
    pub(super) fn withdraw(self) {
        if self.held() {
            return;
        }
        let step = self.controller.try_update(Controller::start_private);
        self.start(step);
    }

    /// A press the controller refuses (a double press, a blocked editor) starts nothing.
    fn start(self, step: Option<Result<Step, Blocked>>) {
        if let Some(Ok(step)) = step {
            self.pressed.set_value(true);
            self.runner.run(step);
        }
    }

    /// True once for each command that ended in something the author must act on. The editor then
    /// makes sure the recovery is on screen. An unconfirmed save is not one of them: its own action
    /// is already in the save slot, and takes the focus there.
    #[cfg(feature = "browser")]
    pub(super) fn take_recovery(self) -> bool {
        let phase = self.phase.get();
        if self.working.get() {
            return false;
        }
        self.pressed
            .try_update_value(std::mem::take)
            .unwrap_or_default()
            && phase != Phase::Failed(Refusal::SaveNotConfirmed)
            && notice_text(phase, false).is_some()
    }

    /// A press found something missing. The draft is saved all the same; whether that save has been
    /// confirmed belongs to this press, not to an earlier one.
    pub(super) fn missing_pressed(self) {
        self.issues_saved
            .set(self.editor.with_untracked(saved_on_server));
    }

    /// What the author still has to write before this work can be sent.
    pub(super) fn missing(self) -> Option<String> {
        missing_text(self.issues.get(), self.issues_saved.get())
    }

    /// What a stopped command left undone, for the readout beside the button while the panel, and
    /// the full explanation in it, is closed.
    pub(super) fn stopped_text(self) -> Option<&'static str> {
        let taking_back = self.controller.with(Controller::withdrawing);
        match self.phase.get() {
            Phase::Uncertain(_) if taking_back => Some("Chưa rõ đã chuyển riêng tư"),
            Phase::Uncertain(_) => Some("Chưa rõ đã gửi duyệt"),
            Phase::Failed(Refusal::InvalidSubmission(_)) => None,
            Phase::Conflict(_) | Phase::Failed(_) if taking_back => Some("Chưa chuyển riêng tư"),
            Phase::Conflict(_) | Phase::Failed(_) => Some("Chưa gửi duyệt"),
            _ => None,
        }
    }

    /// Issues the server found in the captured revision. The page may already have corrected them.
    pub(super) fn reported_issues(self) -> Option<SubmissionIssues> {
        match self.phase.get() {
            Phase::Failed(Refusal::InvalidSubmission(reported)) => Some(reported),
            _ => None,
        }
    }

    /// The single polite sentence about publication: progress, confirmed outcomes and what the
    /// last press still misses. It waits for a running save, so it is said once.
    pub(super) fn announcement(self) -> String {
        match self.missing() {
            Some(_) if self.editor.with(|e| e.text == TextFacts::Saving) => String::new(),
            Some(missing) => missing,
            None => live_text(self.phase.get()).to_owned(),
        }
    }
}

#[component]
pub(super) fn PublicationPanel(
    publication: Publication,
    /// Moves to the first picture that keeps the work from being sent. Only on the author's press.
    #[prop(into)]
    on_show_pictures: Callback<()>,
) -> impl IntoView {
    let Publication {
        controller,
        runner,
        work,
        issues,
        keys,
        choice,
        chosen_first,
        audience,
        summary,
        blocked,
        action,
        phase,
        working,
        ..
    } = publication;
    // Set by a recovery press: the pressed control is gone when the command settles. Cleared once
    // the settled region has been checked for lost focus.
    let refocus = StoredValue::new(false);
    Effect::new(move |_| {
        let _ = phase.get();
        let running = working.get();
        if !refocus.get_value() {
            return;
        }
        restore_lost_focus();
        if !running {
            refocus.set_value(false);
        }
    });
    let retry = Callback::new(move |()| {
        if publication.held() {
            return;
        }
        refocus.set_value(true);
        if let Some(step) = controller.try_update(Controller::retry) {
            runner.run(step);
        }
    });
    let dismiss = Callback::new(move |()| {
        controller.update(Controller::dismiss);
        restore_lost_focus();
    });
    let reload = Callback::new(move |()| {
        refocus.set_value(true);
        runner.refresh();
    });

    let notice = move || {
        let phase = phase.get();
        let captured = controller.with(|c| c.captured().is_some());
        let (tone, title, message) = notice_text(phase, captured)?;
        let uncertain = matches!(phase, Phase::Uncertain(_));
        let reads = matches!(
            phase,
            Phase::Unreadable
                | Phase::Unavailable(ReadFailure::Unreachable)
                | Phase::Acknowledged(_)
        );
        let checking = controller.with(Controller::checking);
        let dismissible = !uncertain && !reads && !matches!(phase, Phase::Unavailable(_));
        Some(view! {
            <section class=super::work_info::RECOVERY_CLASS id="publication-recovery" tabindex="-1" data-testid="publication-recovery"
                data-tone=if tone == Tone::Error { "error" } else { "warning" } aria-label="Phục hồi công khai">
                <InlineNotice tone announce=Announce::Polite title message />
                <div class="vk-notice__actions empty:hidden">
                    {uncertain.then(|| view! {
                        <Button variant=ButtonVariant::Text id="publication-retry"
                            state=Signal::derive(move || if checking { ActionState::pending("Đang kiểm tra…") } else { ActionState::Enabled })
                            on_press=move |_| retry.run(())>"Kiểm tra lại"</Button>
                    })}
                    {reads.then(|| view! {
                        <Button variant=ButtonVariant::Text id="publication-reload"
                            on_press=move |_| reload.run(())>"Kiểm tra trạng thái"</Button>
                    })}
                    {dismissible.then(|| view! {
                        <Button variant=ButtonVariant::Text id="publication-dismiss"
                            on_press=move |_| dismiss.run(())>"Đã hiểu"</Button>
                    })}
                </div>
            </section>
        })
    };

    // The last read failed but older facts are still shown: say so without hiding them.
    let stale_note = move || {
        let kept = matches!(phase.get(), Phase::Ready | Phase::Unreadable)
            && controller.with(|c| c.read_failure() == Some(ReadFailure::Unreachable));
        kept.then(|| {
            view! {
                <p class=PUBLICATION_NOTE_CLASS data-testid="publication-stale">
                    "Chưa làm mới được trạng thái; đang giữ lần đọc gần nhất."
                </p>
            }
        })
    };

    let status = Memo::new(move |_| {
        summary.with(|s| {
            s.as_ref()
                .filter(|s| show_visible_status(s))
                .map(status_line)
        })
    });
    let missing = Memo::new(move |_| publication.missing());
    let refused_snapshot = Memo::new(move |_| {
        missing.with(Option::is_none)
            && matches!(phase.get(), Phase::Failed(Refusal::InvalidSubmission(_)))
    });
    let note = Memo::new(move |_| {
        if missing.with(Option::is_some) {
            return None;
        }
        summary.with(|s| choice.with(|c| audience_note(c, s.as_ref(), action.get())))
    });
    // Why the button at the top only saves, or what has to be finished first.
    let blocked_text = Memo::new(move |_| {
        if working.get() {
            return None;
        }
        if !keys && choice.with(|c| c == PUBLIC) {
            return Some("Trình duyệt chưa tạo được mã lệnh an toàn.");
        }
        blocked.get().and_then(|b| blocked_note(b, phase.get()))
    });
    let review_link_visible = Memo::new(move |_| {
        let phase = phase.get();
        controller.with(|c| show_review_link(c.facts(), phase))
    });

    view! {
        <section
            id="publication"
            tabindex="-1"
            class="vk-publication grid gap-vk-2 min-w-0 bg-transparent border-0 focus-visible:[outline:var(--vk-size-focus-ring)_solid_var(--vk-focus-ring)]"
            aria-label="Công khai"
            data-testid="publication"
            data-phase=move || phase_token(phase.get())
        >
            <div class="vk-publication__choice min-w-0" id="audience-choice">
                <RadioGroup
                    id="audience-visibility"
                    legend="Quyền hiển thị"
                    variant=RadioVariant::Segmented
                    options=vec![
                        ChoiceOption::new(PRIVATE, "Chỉ mình tôi"),
                        ChoiceOption::new(PUBLIC, "Công khai"),
                    ]
                    value=Signal::derive(move || (!choice.get().is_empty()).then(|| choice.get()))
                    disabled=Signal::derive(move || working.get() || choice.with(String::is_empty))
                    on_change=Callback::new(move |picked: String| {
                        if picked == PRIVATE {
                            issues.set(SubmissionIssues::default());
                        }
                        if audience.get_untracked().is_none() {
                            chosen_first.set_value(true);
                        }
                        choice.set(picked);
                    })
                />
            </div>
            <Show when=move || missing.with(Option::is_none) && status.with(Option::is_some)>
                <p class="vk-publication__status" id="publication-status" data-testid="publication-status">
                    {move || status.get().unwrap_or_default()}
                </p>
            </Show>
            <p id="submission-summary" class="vk-publication__status vk-publication__status--error"
                hidden=move || missing.with(Option::is_none) && !refused_snapshot.get()>
                {move || missing.get().unwrap_or_else(|| if refused_snapshot.get() {
                    "Bản đã chụp thiếu nội dung cần thiết. Hãy gửi lại từ bản đã sửa.".to_owned()
                } else {
                    String::new()
                })}
            </p>
            <Show when=move || note.with(Option::is_some)>
                <p class="vk-publication__note" id="publication-note">{move || note.get()}</p>
            </Show>
            <Show when=move || blocked_text.with(Option::is_some)>
                <p class=PUBLICATION_NOTE_CLASS id="publication-blocked">{move || blocked_text.get()}</p>
            </Show>
            {stale_note}
            {notice}
            <Show when=move || blocked.get() == Some(Blocked::PicturesWaiting)>
                <Button variant=ButtonVariant::Text id="publication-pictures"
                    on_press=move |_| on_show_pictures.run(())>
                    "Đến ảnh cần xử lý"
                </Button>
            </Show>
            <Show when=move || review_link_visible.get()>
                <vink_ui::Link
                    variant=vink_ui::LinkVariant::Standalone
                    attr:id="editor-review-status"
                    href=super::desk_review::work_review_href(&work.get_value())
                >
                    "Xem kết quả kiểm duyệt"
                </vink_ui::Link>
            </Show>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::publication::{
        AuthorRevision, Lifecycle, OpenTicket, PublicPointer, PublishIntent,
    };

    fn revision(
        id: &str,
        title: &str,
        moderation: Decision,
        reason: Option<&str>,
    ) -> AuthorRevision {
        AuthorRevision {
            can_appeal: false,
            reason_message: None,
            reason_code: None,
            reason_kind: None,
            decision_reason: reason.map(str::to_string),
            revision_id: id.into(),
            title: title.into(),
            content_hash: "h".into(),
            moderation,
            decision_version: Some(1),
            metadata_snapshot_id: None,
            created_at: "2026-11-13T08:00:00Z".into(),
        }
    }

    fn state(audience: Audience) -> AuthorPublicationState {
        AuthorPublicationState {
            work_id: "w".into(),
            audience,
            lifecycle: Lifecycle::Active,
            generation: 3,
            intent: None,
            pointer: None,
            revisions: vec![],
            open_ticket: None,
        }
    }

    #[test]
    fn a_private_work_is_not_public_and_an_empty_audience_is_not_a_verdict() {
        let summary = Summary::of(&state(Audience::Private));
        assert_eq!(status_line(&summary), "Chỉ mình tôi");
        // Public audience with no public revision: waiting, not "Đang công khai".
        let waiting = Summary::of(&state(Audience::Public));
        assert_eq!(status_line(&waiting), "Chưa có bản công khai");
        assert!(!status_line(&waiting).contains("Đang công khai"));
        let mut with_unsent = state(Audience::Private);
        with_unsent
            .revisions
            .push(revision("r1", "Bản một", Decision::Unsubmitted, None));
        assert_eq!(
            status_line(&Summary::of(&with_unsent)),
            "Chỉ mình tôi · 1 bản chưa gửi"
        );
    }

    #[test]
    fn r1_stays_public_while_r2_waits_and_the_copy_names_both() {
        let mut s = state(Audience::Public);
        s.pointer = Some(PublicPointer {
            revision_id: "r1".into(),
            intent_generation: 2,
        });
        s.intent = Some(PublishIntent {
            revision_id: "r2".into(),
            generation: 3,
        });
        s.revisions = vec![
            revision("r2", "Bản hai", Decision::Pending, None),
            revision("r1", "Bản một", Decision::Approved, None),
        ];
        assert_eq!(
            status_line(&Summary::of(&s)),
            "Đang công khai · Bản mới: Đang chờ kiểm duyệt"
        );
        s.revisions[0] = revision("r2", "Bản hai", Decision::Rejected, Some("Chưa phù hợp."));
        assert_eq!(
            status_line(&Summary::of(&s)),
            "Đang công khai · Bản mới: Bị từ chối (Chưa phù hợp.)"
        );
    }

    #[test]
    fn approved_without_a_pointer_is_not_called_public() {
        let mut s = state(Audience::Public);
        s.intent = Some(PublishIntent {
            revision_id: "r1".into(),
            generation: 3,
        });
        s.revisions = vec![revision("r1", "Bản một", Decision::Approved, None)];
        let said = status_line(&Summary::of(&s));
        assert_eq!(said, "Đã được duyệt · Chưa công khai");
        assert!(!said.contains("Đang công khai"), "{said}");
    }

    #[test]
    fn review_link_appears_only_when_moderation_context_exists() {
        assert!(!show_review_link(None, Phase::Ready));
        assert!(show_review_link(
            None,
            Phase::Failed(Refusal::RevisionRejected)
        ));

        let private_draft = state(Audience::Private);
        assert!(!show_review_link(Some(&private_draft), Phase::Ready));

        let mut only_unsubmitted = state(Audience::Private);
        only_unsubmitted
            .revisions
            .push(revision("r1", "Bản một", Decision::Unsubmitted, None));
        assert!(!show_review_link(Some(&only_unsubmitted), Phase::Ready));

        let mut pending = state(Audience::Public);
        pending.intent = Some(PublishIntent {
            revision_id: "r1".into(),
            generation: 3,
        });
        assert!(show_review_link(Some(&pending), Phase::Ready));

        let mut with_ticket = state(Audience::Private);
        with_ticket.open_ticket = Some(OpenTicket {
            evaluation_id: "e1".into(),
            revision_id: "r1".into(),
            policy_version: 1,
        });
        assert!(show_review_link(Some(&with_ticket), Phase::Ready));

        let mut rejected_private = state(Audience::Private);
        rejected_private.revisions.push(revision(
            "r1",
            "Bản một",
            Decision::Rejected,
            Some("Lý do"),
        ));
        assert!(show_review_link(Some(&rejected_private), Phase::Ready));
    }

    #[test]
    fn every_decision_has_its_own_words_and_none_borrows_another() {
        let labels: Vec<_> = [
            Decision::Unsubmitted,
            Decision::Pending,
            Decision::NeedsAdmin,
            Decision::Approved,
            Decision::Rejected,
            Decision::Unknown,
        ]
        .into_iter()
        .map(decision_label)
        .collect();
        let mut unique = labels.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), labels.len(), "{labels:?}");
        // needs_admin is neither "AI is reviewing" nor a rejection.
        assert!(!decision_label(Decision::NeedsAdmin).contains("AI"));
        assert!(!decision_label(Decision::NeedsAdmin).contains("từ chối"));
    }

    #[test]
    fn the_button_follows_the_choice_against_what_the_server_confirmed() {
        // The table of #1435, row by row.
        use Audience::{Private, Public};
        let waiting = Sent::Waiting("r2".into());
        let live = Sent::Live("r1".into());
        for (choice, audience, sent, edited, action, label) in [
            (PRIVATE, Some(Private), None, true, Action::Draft, "Lưu"),
            (
                PUBLIC,
                Some(Private),
                None,
                true,
                Action::Submit,
                "Lưu và gửi duyệt",
            ),
            // A saved draft that was never sent still has something to send.
            (
                PUBLIC,
                Some(Private),
                None,
                false,
                Action::Submit,
                "Lưu và gửi duyệt",
            ),
            // Before the first save there is no server state at all.
            (PUBLIC, None, None, true, Action::Submit, "Lưu và gửi duyệt"),
            (PRIVATE, None, None, true, Action::Draft, "Lưu"),
            (
                PUBLIC,
                Some(Public),
                Some(&waiting),
                false,
                Action::Waiting,
                "Đang chờ duyệt",
            ),
            (
                PUBLIC,
                Some(Public),
                Some(&waiting),
                true,
                Action::Submit,
                "Lưu và gửi duyệt",
            ),
            (
                PUBLIC,
                Some(Public),
                Some(&live),
                true,
                Action::Submit,
                "Lưu và gửi duyệt",
            ),
            (
                PUBLIC,
                Some(Public),
                Some(&live),
                false,
                Action::Live,
                "Đang công khai",
            ),
            // The last request was rejected: the same words may be sent again.
            (
                PUBLIC,
                Some(Public),
                None,
                false,
                Action::Submit,
                "Lưu và gửi duyệt",
            ),
            (
                PRIVATE,
                Some(Public),
                Some(&live),
                false,
                Action::Withdraw,
                "Lưu và chuyển riêng tư",
            ),
            (
                PRIVATE,
                Some(Public),
                Some(&waiting),
                true,
                Action::Withdraw,
                "Lưu và chuyển riêng tư",
            ),
            // Nothing chosen yet: only the draft can be saved.
            ("", Some(Public), Some(&live), false, Action::Draft, "Lưu"),
        ] {
            let found = action_for(choice, audience, sent, edited);
            assert_eq!(found, action, "{choice} {audience:?} {sent:?} {edited}");
            assert_eq!(found.label(), label);
        }
    }

    #[test]
    fn a_blocked_submission_saves_the_draft_unless_the_editor_shows_the_way_out() {
        for blocked in [
            Blocked::PicturesWaiting,
            Blocked::TextConflict,
            Blocked::TagsBlocked,
            Blocked::SaveFailing,
        ] {
            assert_eq!(
                effective_action(Action::Submit, Some(blocked)),
                Action::Submit
            );
        }
        for blocked in [
            Blocked::NotRead,
            Blocked::Unreadable,
            Blocked::NotActive,
            Blocked::Busy,
            Blocked::TagsNotLoaded,
        ] {
            assert_eq!(
                effective_action(Action::Submit, Some(blocked)),
                Action::Draft
            );
            assert_eq!(
                effective_action(Action::Withdraw, Some(blocked)),
                Action::Draft
            );
        }
        assert_eq!(effective_action(Action::Waiting, None), Action::Waiting);
    }

    #[test]
    fn a_draft_is_compared_with_the_words_and_tags_that_were_sent() {
        let sent: SubmittedRevision = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/publication.submitted_revision.json"
        ))
        .unwrap();
        let source = sent.document.source.clone();
        let tags = sent.tags.clone();
        let content = SentContent::of(sent);
        let mut mine = Selection::new(
            tags.iter()
                .find(|t| t.facet == "form")
                .map(|t| t.tag_id.clone()),
            tags.iter()
                .rev()
                .filter(|t| t.facet == "theme")
                .map(|t| t.tag_id.clone()),
        );
        assert!(content.same(&source, Some(&mine)));
        // Tags that have not loaded say nothing about a difference.
        assert!(content.same(&source, None));
        assert!(!content.same(&format!("{source}."), Some(&mine)));
        mine.themes.push("another".into());
        assert!(!content.same(&source, Some(&mine)));
    }

    #[test]
    fn the_note_says_who_reads_the_work_and_what_the_press_changes() {
        let draft = Summary::of(&state(Audience::Private));
        let mut public = state(Audience::Public);
        public.pointer = Some(PublicPointer {
            revision_id: "r1".into(),
            intent_generation: 2,
        });
        public.revisions = vec![revision("r1", "Bản một", Decision::Approved, None)];
        let live = Summary::of(&public);
        public.intent = Some(PublishIntent {
            revision_id: "r2".into(),
            generation: 3,
        });
        public
            .revisions
            .insert(0, revision("r2", "Bản hai", Decision::Pending, None));
        let updating = Summary::of(&public);
        public.pointer = None;
        let pending = Summary::of(&public);
        let still = Some("Người đọc vẫn thấy bản đang đăng cho đến khi bản sửa được duyệt.");
        let later = Some("Người khác đọc được sau khi bài được duyệt.");
        for (choice, summary, action, note) in [
            (PUBLIC, None, Action::Submit, later),
            (PRIVATE, None, Action::Draft, Some("Chỉ mình bạn đọc được.")),
            (PUBLIC, Some(&draft), Action::Submit, later),
            (
                PRIVATE,
                Some(&draft),
                Action::Draft,
                Some("Chỉ mình bạn đọc được."),
            ),
            (PUBLIC, Some(&pending), Action::Waiting, later),
            (
                PRIVATE,
                Some(&pending),
                Action::Withdraw,
                Some("Khi lưu, bài sẽ rời hàng chờ duyệt."),
            ),
            (PUBLIC, Some(&live), Action::Live, None),
            (PUBLIC, Some(&live), Action::Submit, still),
            (PUBLIC, Some(&updating), Action::Waiting, still),
            (
                PRIVATE,
                Some(&live),
                Action::Withdraw,
                Some("Khi lưu, người khác sẽ không đọc được bài nữa."),
            ),
            ("", None, Action::Draft, None),
        ] {
            assert_eq!(
                audience_note(choice, summary, action),
                note,
                "{choice} {action:?}"
            );
        }
    }

    #[test]
    fn a_missing_name_is_reported_with_the_draft_only_once_the_server_has_it() {
        let title = SubmissionIssues {
            title_missing: true,
            body_missing: false,
        };
        assert_eq!(
            missing_text(title, true).as_deref(),
            Some("Đã lưu nháp. Thêm tên bài để gửi duyệt.")
        );
        assert_eq!(
            missing_text(title, false).as_deref(),
            Some("Thêm tên bài để gửi duyệt.")
        );
        let body = SubmissionIssues {
            title_missing: false,
            body_missing: true,
        };
        assert!(missing_text(body, true).unwrap().contains("nội dung"));
        assert_eq!(missing_text(SubmissionIssues::default(), true), None);
    }

    #[test]
    fn every_phase_the_author_must_act_on_has_a_notice_and_the_others_have_none() {
        for phase in [
            Phase::Uncertain(UncertainStage::Capturing),
            Phase::Uncertain(UncertainStage::Requesting),
            Phase::Uncertain(UncertainStage::Making),
            Phase::Conflict(Conflict::Draft { current: 8 }),
            Phase::Conflict(Conflict::Metadata { current: 6 }),
            Phase::Conflict(Conflict::Generation { current: 5 }),
            Phase::Failed(Refusal::EditedWhileSaving),
            Phase::Failed(Refusal::SaveNotConfirmed),
            Phase::Failed(Refusal::PicturesNotSaved),
            Phase::Failed(Refusal::SessionEnded),
            Phase::Failed(Refusal::Forbidden),
            Phase::Failed(Refusal::NotFound),
            Phase::Failed(Refusal::WorkUnavailable),
            Phase::Failed(Refusal::RevisionRejected),
            Phase::Failed(Refusal::UnknownRevision),
            Phase::Failed(Refusal::KeyReused),
            Phase::Failed(Refusal::Invalid),
            Phase::Failed(Refusal::UnexpectedAnswer),
            Phase::Acknowledged(Done::Requested),
            Phase::Acknowledged(Done::MadePrivate),
            Phase::Unreadable,
            Phase::Unavailable(ReadFailure::SessionEnded),
            Phase::Unavailable(ReadFailure::Forbidden),
            Phase::Unavailable(ReadFailure::NotFound),
            Phase::Unavailable(ReadFailure::Unreachable),
        ] {
            let (_, title, message) =
                notice_text(phase, false).unwrap_or_else(|| panic!("{phase:?}"));
            assert!(!title.is_empty() && !message.is_empty(), "{phase:?}");
        }
        for phase in [
            Phase::Local,
            Phase::Reading,
            Phase::Ready,
            Phase::Saving,
            Phase::Capturing,
            Phase::RequestingPublic,
            Phase::MakingPrivate,
            Phase::Reconciled(Done::Requested),
            Phase::Reconciled(Done::MadePrivate),
        ] {
            assert!(notice_text(phase, false).is_none(), "{phase:?}");
        }
    }

    /// A lost answer never reads as success, and a generation conflict never reads as a failure of
    /// the author's text: the copy names what was and was not written.
    #[test]
    fn uncertain_and_conflict_copy_never_claims_an_outcome() {
        for stage in [
            UncertainStage::Capturing,
            UncertainStage::Requesting,
            UncertainStage::Making,
        ] {
            let (_, title, _) = notice_text(Phase::Uncertain(stage), false).unwrap();
            assert!(title.starts_with("Chưa xác nhận"), "{title}");
            assert!(!title.contains("Đã "), "{title}");
        }
        let (_, _, with) =
            notice_text(Phase::Conflict(Conflict::Generation { current: 5 }), true).unwrap();
        let (_, _, without) =
            notice_text(Phase::Conflict(Conflict::Generation { current: 5 }), false).unwrap();
        assert!(with.contains("bản đã chụp vẫn giữ nguyên") && !without.contains("đã chụp"));
        let (_, title, message) =
            notice_text(Phase::Conflict(Conflict::Draft { current: 8 }), false).unwrap();
        assert!(
            title.contains("phiên bản 8") && message.starts_with("Chưa gửi gì."),
            "{title} {message}"
        );
    }

    #[test]
    fn the_live_region_speaks_only_of_progress_and_confirmed_outcomes() {
        assert!(live_text(Phase::Ready).is_empty());
        assert!(live_text(Phase::Uncertain(UncertainStage::Requesting)).is_empty());
        assert!(live_text(Phase::Failed(Refusal::Forbidden)).is_empty());
        assert!(
            live_text(Phase::Reconciled(Done::Requested)).contains("Đã ghi nhận yêu cầu công khai")
        );
        assert!(!live_text(Phase::RequestingPublic).contains("Đã "));
        // The stages of one press read as one sentence, the same the button shows.
        for phase in [Phase::Saving, Phase::Capturing, Phase::RequestingPublic] {
            assert_eq!(live_text(phase), "Đang gửi duyệt…");
            assert_eq!(pending_label(phase), "Đang gửi duyệt…");
        }
        assert_eq!(live_text(Phase::MakingPrivate), "Đang chuyển riêng tư…");
    }

    #[test]
    fn a_blocked_press_names_its_reason_unless_nothing_needs_explaining() {
        for blocked in [
            Blocked::NotRead,
            Blocked::Unreadable,
            Blocked::NotActive,
            Blocked::TagsNotLoaded,
            Blocked::TextConflict,
            Blocked::TagsBlocked,
            Blocked::SaveFailing,
        ] {
            assert!(blocked_note(blocked, Phase::Ready).is_some(), "{blocked:?}");
        }
        for blocked in [Blocked::Busy, Blocked::NotPublic, Blocked::NotFresh] {
            assert!(
                blocked_note(blocked, Phase::RequestingPublic).is_none(),
                "{blocked:?}"
            );
        }
        // A greyed action next to a lost answer says why.
        assert!(
            blocked_note(Blocked::Busy, Phase::Uncertain(UncertainStage::Requesting)).is_some()
        );
        assert!(blocked_note(Blocked::Busy, Phase::Acknowledged(Done::Requested)).is_some());
    }

    #[test]
    fn only_a_draft_never_sent_nor_withdrawn_starts_on_public() {
        let mut facts = state(Audience::Private);
        facts.generation = 1;
        assert!(never_requested(&facts));
        // Submitted then withdrawn: the author's own choice stands.
        facts.generation = 3;
        assert!(!never_requested(&facts));
        facts.generation = 1;
        facts.audience = Audience::Public;
        assert!(!never_requested(&facts));
    }

    #[test]
    fn visible_status_hides_default_private_state_without_context() {
        let plain_private = Summary::of(&state(Audience::Private));
        assert!(!show_visible_status(&plain_private));

        let mut with_unsent = state(Audience::Private);
        with_unsent
            .revisions
            .push(revision("r1", "Bản một", Decision::Unsubmitted, None));
        assert!(show_visible_status(&Summary::of(&with_unsent)));

        let public_waiting = Summary::of(&state(Audience::Public));
        assert!(show_visible_status(&public_waiting));
    }
}
