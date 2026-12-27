//! The publication region of Bàn viết (PUB-AUTHOR-WEB-01): the adapter between the editor, the
//! author's publication API and [`crate::publication_state`]. Layout:
//! [LayoutSpec](../../../../docs/domains/publication/author-publication-design.md).
//!
//! - It owns no save logic. "Lưu và gửi duyệt" calls the editor's own save and only *watches* the
//!   editor's [`DraftSession`]; the snapshot is taken for exactly what the server acknowledged.
//! - It owns no authority. What it says about the work comes from `GET …/publication/state`; the
//!   switch selection is the author's intent, never the work's state.
//! - Private data is read in the browser only (never in the server-rendered HTML), is bound to the
//!   tab's session scope and the route, and is never stored: not the manuscript, not a token.

use leptos::prelude::*;
use vink_ui::{
    ActionState, Announce, Button, ButtonVariant, ChoiceOption, InlineNotice, RadioGroup,
    RadioVariant, Tone,
};

use crate::contract::publication::{Audience, AuthorPublicationState, Decision};
use crate::desk_state::DraftSession;
use crate::publication_state::{
    Blocked, Conflict, Controller, Done, EditorFacts, Phase, ReadFailure, Refusal, Scope, Step,
    Summary, UncertainStage,
};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevisionTarget {
    Confirm,
    ChoosePublic,
}

#[cfg(feature = "browser")]
impl RevisionTarget {
    pub(super) fn focus(self) {
        // Reveal the whole action, including any blocked reason below the button.
        let (id, region, align_top) = match self {
            Self::Confirm => ("publication-primary", "publication-actions", false),
            Self::ChoosePublic => ("audience-visibility-public", "audience-choice", true),
        };
        if let Some(target) = document().get_element_by_id(id)
            && target.get_bounding_client_rect().height() > 0.0
        {
            if let Some(section) = document().get_element_by_id(region) {
                section.scroll_into_view_with_bool(align_top);
            }
            crate::shell::focus_without_scroll(Some(target));
        }
    }
}

/// The toolbar only navigates. A pending first publication has no public pointer,
/// and a local private choice must never lead straight to the withdrawal button.
fn revision_target(summary: Option<&Summary>, choice: &str) -> Option<RevisionTarget> {
    let summary = summary?;
    if summary.public.is_none() || summary.audience != Audience::Public {
        return None;
    }
    Some(if choice == PUBLIC {
        RevisionTarget::Confirm
    } else {
        RevisionTarget::ChoosePublic
    })
}

/// The author has never asked to publish this work nor withdrawn it: each of those commands
/// raises the generation. Such a draft starts on “Công khai” (owner, 25/12/2026). It is only the
/// preselected intent: the work stays private until the author submits it.
fn never_requested(facts: &AuthorPublicationState) -> bool {
    facts.audience == Audience::Private && facts.generation <= 1
}

const STILL_PRIVATE: &str = "Chỉ mình bạn thấy cho đến khi bài được duyệt.";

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
        Phase::Ready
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
            "Chưa gửi bản nào. Lưu rồi bấm gửi lại để gửi đúng bản bạn muốn.",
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
        Phase::Reading
        | Phase::Ready
        | Phase::Saving
        | Phase::Capturing
        | Phase::RequestingPublic
        | Phase::MakingPrivate
        | Phase::Reconciled(_) => None,
    }
}

/// The primary action for what the author chose against what the server confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Primary {
    Submit {
        /// Text or tags the editor has not saved yet: the save comes first.
        saves_first: bool,
        replaces: bool,
    },
    Withdraw,
    Nothing,
}

fn primary_for(choice: &str, audience: Option<Audience>, saves_first: bool) -> Primary {
    match (choice, audience) {
        (PUBLIC, Some(audience)) => Primary::Submit {
            saves_first,
            replaces: audience == Audience::Public,
        },
        (PRIVATE, Some(Audience::Public)) => Primary::Withdraw,
        _ => Primary::Nothing,
    }
}

fn primary_label(primary: Primary) -> &'static str {
    match primary {
        Primary::Submit {
            saves_first: true, ..
        } => "Lưu và gửi duyệt",
        Primary::Submit { replaces: true, .. } => "Gửi bản mới",
        Primary::Submit { .. } => "Gửi duyệt",
        Primary::Withdraw => "Chuyển riêng tư",
        Primary::Nothing => "",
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

/// A control that held focus can be gone after the region re-rendered: the primary action once a
/// withdrawal left nothing to press, "Đã hiểu" once it was dismissed. Focus then falls to the
/// document body, which a keyboard user cannot tell from the page's start. Return it to the action
/// when there still is one, else to the audience switch, else to the region itself (the switch is
/// disabled while a command runs), and to the options disclosure only when the folded panel hides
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
            "publication-primary",
            "audience-visibility-public",
            "audience-visibility-private",
            "publication",
            "work-options-toggle",
            "editor-rail-expand",
        ]
        .into_iter()
        .filter_map(|id| document().get_element_by_id(id))
        .find(|element| {
            !element.has_attribute("disabled") && element.get_bounding_client_rect().height() > 0.0
        });
        crate::shell::focus_without_scroll(target);
    });
}

#[component]
pub fn PublicationPanel(
    work_id: String,
    session: RwSignal<DraftSession>,
    revision_focus: RwSignal<Option<RevisionTarget>>,
    /// Whether the editor's running save belongs to a submission reported here.
    submission_saving: RwSignal<bool>,
    issues: RwSignal<SubmissionIssues>,
    validate: Callback<(), SubmissionIssues>,
    show_issues: Callback<SubmissionIssues>,
    #[prop(into)] on_save: Callback<()>,
    /// Whether an input method is composing in the body. A press then waits for the commit, like
    /// the save shortcut: half a syllable is never the text that gets frozen and sent.
    #[prop(into)]
    is_composing: Callback<(), bool>,
    /// Moves to the first picture that keeps the work from being sent. Only on the author's press.
    #[prop(into)]
    on_show_pictures: Callback<()>,
) -> impl IntoView {
    let tab = crate::account::Session::current();
    let keys = entropy();
    let work = StoredValue::new(work_id.clone());
    let controller = RwSignal::new(Controller::new(
        Scope {
            work_id,
            session: tab.profile_scope.get_untracked(),
        },
        keys.unwrap_or([0; 16]),
    ));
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
        false
    });
    let runner = Runner {
        controller,
        work_id: work,
        #[cfg(feature = "browser")]
        last_read: StoredValue::new(0.0),
        on_save,
        on_submitted,
    };
    let choice = RwSignal::new(String::new());

    // What the editor owner says, read only. The memo notifies on each edit (the counters move);
    // the labels below depend on the coarser `unsaved` memo.
    let editor = Memo::new(move |_| session.with(EditorFacts::of));
    let unsaved = Memo::new(move |_| editor.with(EditorFacts::has_unsaved));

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

    // The first read waits until the tab knows who is acting. A read made while the session check
    // is still out would show as ready and then be dropped by the first confirmation (a new
    // scope): the region would fall back to reading under the author's press. After that, a new
    // read for every other session of the tab: nothing private carries over (`change_scope`).
    let started = StoredValue::new(false);
    Effect::new(move |_| {
        let scope = tab.profile_scope.get();
        let known =
            tab.standing.get() != crate::session::Standing::Unknown && !tab.private_scope_fenced();
        let first = !started.get_value();
        if first && !known {
            return;
        }
        started.set_value(known);
        if controller.with_untracked(|c| c.scope().session == scope) {
            if first {
                runner.refresh();
            }
            return;
        }
        controller.update(|c| {
            let work_id = c.scope().work_id.clone();
            c.change_scope(Scope {
                work_id,
                session: scope.clone(),
            });
        });
        issues.set(SubmissionIssues::default());
        choice.set(String::new());
        if known {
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
    let facts_audience = Memo::new(move |_| controller.with(|c| c.facts().map(|f| f.audience)));
    let summary = Memo::new(move |_| controller.with(|c| c.facts().map(Summary::of)));
    Effect::new(move |_| {
        revision_focus.set(summary.with(|s| choice.with(|c| revision_target(s.as_ref(), c))));
    });
    let pointer = Memo::new(move |_| {
        controller.with(|c| {
            c.facts()
                .map(|f| f.pointer.as_ref().map(|p| p.revision_id.clone()))
        })
    });

    // The switch follows the server when the server's audience changes (another tab, a command),
    // and starts at it; the author's own pending selection is never reset by a plain refresh.
    Effect::new(move |previous: Option<Option<Audience>>| {
        let now = facts_audience.get();
        if previous.is_none_or(|before| before != now) {
            match now {
                Some(Audience::Public) => choice.set(PUBLIC.into()),
                Some(Audience::Private) => {
                    let new = controller.with_untracked(|c| c.facts().is_some_and(never_requested));
                    choice.set(if new { PUBLIC } else { PRIVATE }.into());
                }
                _ => {}
            }
        }
        now
    });

    // A public revision appearing or changing (an approval seen on a read) makes cached lists and
    // the cached publication of this work stale in this tab.
    Effect::new(move |previous: Option<Option<Option<String>>>| {
        let now = pointer.get();
        if let (Some(Some(before)), Some(after)) = (previous.as_ref(), now.as_ref())
            && before != after
        {
            crate::public_reads::invalidate_publication(&work.get_value());
        }
        now
    });

    let primary =
        Memo::new(move |_| primary_for(&choice.get(), facts_audience.get(), unsaved.get()));
    let gate = Memo::new(move |_| match primary.get() {
        Primary::Submit { .. } => {
            let facts = editor.get();
            controller.with(|c| c.can_submit(&facts))
        }
        Primary::Withdraw => controller.with(Controller::can_withdraw),
        Primary::Nothing => Ok(()),
    });
    Effect::new(move |_| {
        submission_saving.set(phase.get() == Phase::Saving);
    });
    let has_issues = Memo::new(move |_| !issues.get().is_empty());
    let working = Memo::new(move |_| controller.with(Controller::working));
    let primary_state = Signal::derive(move || {
        if working.get() {
            // The button's own label carries the progress; a note would repeat it.
            return ActionState::pending("");
        }
        if tab.checking() || tab.private_scope_fenced() {
            return ActionState::Disabled { reason: None };
        }
        match gate.get() {
            Ok(()) if keys.is_some() => ActionState::Enabled,
            Ok(()) => ActionState::disabled("Trình duyệt chưa tạo được mã lệnh an toàn."),
            Err(blocked) => match blocked_note(blocked, phase.get()) {
                Some(note) => ActionState::disabled(note),
                None => ActionState::Disabled { reason: None },
            },
        }
    });
    // A response refers to the captured revision. New text in the editor may already
    // correct it; attach field errors only where they still apply.
    Effect::new(move |_| {
        if let Phase::Failed(Refusal::InvalidSubmission(reported)) = phase.get() {
            let current = validate.run(());
            show_issues.run(SubmissionIssues {
                title_missing: reported.title_missing && current.title_missing,
                body_missing: reported.body_missing && current.body_missing,
            });
        }
    });
    // Set by a press: the pressed control may be gone when the command settles (nothing left to
    // press after a withdrawal). Cleared once the settled region has been checked for lost focus.
    let refocus = StoredValue::new(false);
    Effect::new(move |_| {
        let (_, phase) = (primary.get(), phase.get());
        if !refocus.get_value() {
            return;
        }
        restore_lost_focus();
        if !matches!(
            phase,
            Phase::Saving | Phase::Capturing | Phase::RequestingPublic | Phase::MakingPrivate
        ) {
            refocus.set_value(false);
        }
    });
    let press_primary = Callback::new(move |()| {
        if tab.checking() || tab.private_scope_fenced() || is_composing.run(()) {
            return;
        }
        refocus.set_value(true);
        let step = match primary.get_untracked() {
            Primary::Submit { .. } => {
                if gate.get_untracked().is_err() {
                    return;
                }
                let missing = validate.run(());
                if !missing.is_empty() {
                    refocus.set_value(false);
                    show_issues.run(missing);
                    return;
                }
                let facts = editor.get_untracked();
                let step = controller.try_update(|c| c.start_submit(&facts));
                // Before the save starts, so the toolbar never flashes its own progress.
                submission_saving.set(controller.with_untracked(Controller::waiting_for_editor));
                step
            }
            Primary::Withdraw => controller.try_update(Controller::start_private),
            Primary::Nothing => return,
        };
        // A press the controller refuses (double press, a blocked editor) starts nothing.
        if let Some(Ok(step)) = step {
            runner.run(step);
        }
    });
    let retry = Callback::new(move |()| {
        if tab.checking() || tab.private_scope_fenced() {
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
    let resume = Callback::new(move |()| {
        if tab.checking() || tab.private_scope_fenced() {
            return;
        }
        refocus.set_value(true);
        if let Some(Ok(step)) = controller.try_update(Controller::resume_captured) {
            runner.run(step);
        }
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
        let conflict = matches!(phase, Phase::Conflict(_));
        let reads = matches!(
            phase,
            Phase::Unreadable
                | Phase::Unavailable(ReadFailure::Unreachable)
                | Phase::Acknowledged(_)
        );
        let checking = controller.with(Controller::checking);
        let can_resume = controller.with(Controller::can_resume_captured);
        let dismissible = !uncertain && !reads && !matches!(phase, Phase::Unavailable(_));
        Some(view! {
            <section class=super::work_info::RECOVERY_CLASS id="publication-recovery" data-testid="publication-recovery"
                data-tone=if tone == Tone::Error { "error" } else { "warning" } aria-label="Phục hồi công khai">
                <InlineNotice tone announce=Announce::Polite title message />
                <div class="vk-notice__actions empty:hidden">
                    {uncertain.then(|| view! {
                        <Button variant=ButtonVariant::Text id="publication-retry"
                            state=Signal::derive(move || if checking { ActionState::pending("Đang kiểm tra…") } else { ActionState::Enabled })
                            on_press=move |_| retry.run(())>"Kiểm tra lại"</Button>
                    })}
                    {(conflict && can_resume).then(|| view! {
                        <Button variant=ButtonVariant::Text id="publication-resume"
                            on_press=move |_| resume.run(())>"Gửi lại bản đã chụp"</Button>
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
            let summary = s.as_ref()?;
            if show_visible_status(summary) {
                Some(status_line(summary))
            } else {
                // “Công khai” is selected but nothing was submitted: say who can read it now.
                (choice.get() == PUBLIC).then(|| STILL_PRIVATE.to_string())
            }
        })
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
                    disabled=Signal::derive(move || working.get() || facts_audience.get().is_none())
                    on_change=Callback::new(move |picked: String| {
                        if picked == PRIVATE {
                            issues.set(SubmissionIssues::default());
                        }
                        choice.set(picked);
                    })
                />
            </div>
            // #975 XB-09: the durable status leads; the polite live sentence follows it as a
            // quieter caption and is still announced once.
            <Show when=move || status.with(Option::is_some)>
                <p class="vk-publication__status" id="publication-status" data-testid="publication-status">
                    {move || status.get().unwrap_or_default()}
                </p>
            </Show>
            <p
                class="vk-publication__live"
                // While a command runs the button shows the same words; only announce them here.
                class:vk-ui-visually-hidden=move || has_issues.get() || working.get() || matches!(phase.get(), Phase::Reconciled(_))
                id="publication-live"
                role="status"
                aria-atomic="true"
                data-testid="publication-live"
            >
                {move || if has_issues.get() { "Bài còn thiếu thông tin để gửi duyệt." } else { live_text(phase.get()) }}
            </p>
            <p id="submission-summary" class="vk-ui-field__error" hidden=move || !has_issues.get() && !matches!(phase.get(), Phase::Failed(Refusal::InvalidSubmission(_)))>
                {move || match issues.get() {
                    SubmissionIssues { title_missing: true, body_missing: true } => "Trước khi gửi duyệt, hãy bổ sung tiêu đề và nội dung.",
                    SubmissionIssues { title_missing: true, .. } => "Trước khi gửi duyệt, hãy bổ sung tiêu đề.",
                    SubmissionIssues { body_missing: true, .. } => "Trước khi gửi duyệt, hãy bổ sung nội dung.",
                    _ if matches!(phase.get(), Phase::Failed(Refusal::InvalidSubmission(_))) => "Bản đã chụp thiếu nội dung cần thiết. Hãy gửi lại từ bản đã sửa.",
                    _ => "",
                }}
            </p>
            <Show when=move || revision_focus.get().is_some()>
                <p class=PUBLICATION_NOTE_CLASS id="revision-context">
                    {move || if choice.get() == PUBLIC {
                        "Người đọc vẫn thấy bản đang đăng cho đến khi bản mới được duyệt và đăng."
                    } else {
                        "Chọn Công khai để gửi bản mới đi duyệt."
                    }}
                </p>
            </Show>
            {stale_note}
            {notice}
            <div class="vk-publication__actions flex flex-wrap items-center gap-vk-2 [min-inline-size:0] empty:hidden" id="publication-actions">
                <Show when=move || primary.get() != Primary::Nothing>
                    <Button variant=ButtonVariant::Filled id="publication-primary" state=primary_state
                        described_by="revision-context"
                        describe_when=Signal::derive(move || revision_focus.get().is_some())
                        on_press=move |_| press_primary.run(())>
                        {move || if working.get() { pending_label(phase.get()) } else { primary_label(primary.get()) }}
                    </Button>
                </Show>
                <Show when=move || matches!(primary.get(), Primary::Submit { .. })
                    && gate.get() == Err(Blocked::PicturesWaiting)>
                    <Button variant=ButtonVariant::Text id="publication-pictures"
                        on_press=move |_| on_show_pictures.run(())>
                        "Đến ảnh cần xử lý"
                    </Button>
                </Show>
            </div>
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
    fn revision_shortcut_requires_a_live_publication_and_never_targets_withdrawal() {
        assert_eq!(revision_target(None, PUBLIC), None);
        let mut facts = state(Audience::Public);
        let target = |facts: &AuthorPublicationState, choice| {
            revision_target(Some(&Summary::of(facts)), choice)
        };
        assert_eq!(target(&facts, PUBLIC), None);
        facts.pointer = Some(PublicPointer {
            revision_id: "r1".into(),
            intent_generation: 2,
        });
        assert_eq!(target(&facts, PUBLIC), Some(RevisionTarget::Confirm));
        assert_eq!(target(&facts, PRIVATE), Some(RevisionTarget::ChoosePublic));
        facts.audience = Audience::Private;
        assert_eq!(target(&facts, PUBLIC), None);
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
    fn the_primary_action_follows_the_choice_against_what_the_server_confirmed() {
        use Audience::{Private, Public};
        assert_eq!(
            primary_for(PUBLIC, Some(Private), false),
            Primary::Submit {
                saves_first: false,
                replaces: false
            }
        );
        assert_eq!(
            primary_label(primary_for(PUBLIC, Some(Private), false)),
            "Gửi duyệt"
        );
        assert_eq!(
            primary_label(primary_for(PUBLIC, Some(Private), true)),
            "Lưu và gửi duyệt"
        );
        assert_eq!(
            primary_label(primary_for(PUBLIC, Some(Public), false)),
            "Gửi bản mới"
        );
        assert_eq!(primary_for(PRIVATE, Some(Public), true), Primary::Withdraw);
        assert_eq!(primary_label(Primary::Withdraw), "Chuyển riêng tư");
        // Choosing what the server already applies, or nothing yet, offers no action.
        assert_eq!(primary_for(PRIVATE, Some(Private), false), Primary::Nothing);
        assert_eq!(primary_for(PUBLIC, None, false), Primary::Nothing);
        assert_eq!(primary_for("", Some(Public), false), Primary::Nothing);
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
        assert!(!STILL_PRIVATE.contains("Đang công khai"));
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
