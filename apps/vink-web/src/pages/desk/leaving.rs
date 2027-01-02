//! What the leave dialog says and offers. It reads where the draft and the held navigation stand
//! and answers with one of three choices; [`super::saving::DraftSaving`] carries them out.

use leptos::prelude::*;
use vink_ui::{ActionSurface, Button, ButtonVariant, Dialog, DismissPolicy, IconButton, IconName};

use super::controls::blocked;
use crate::desk_state::{
    DraftSession, DraftTicket, Failure, Guarded, LeaveNotice, LeaveStage, SaveStatus,
};
use crate::pages::save_status::{failure_reason, tag_failure_reason};
use crate::tag_state::{TagSession, TagStatus};

type Stage = LeaveStage<DraftTicket>;

/// The dialog for one state of the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LeaveView {
    title: &'static str,
    message: String,
    discard: &'static str,
    /// Leaving loses something the author made; otherwise it only keeps the saved version.
    loses_work: bool,
    save: LeaveSave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LeaveSave {
    /// Saving cannot help here, so the author is offered to stay instead.
    StayToFix,
    Ready,
    Running,
    /// A conflict is settled in the editor, never by leaving.
    Blocked,
}

impl LeaveView {
    pub(super) fn of(session: &DraftSession, stage: Option<Stage>) -> Self {
        let text = session.text.status();
        let tags = session.tag_status();
        let pictures = &session.pictures;
        let unsaved = (
            session.text.has_unsaved_text(),
            session.tags.as_ref().is_some_and(TagSession::has_unsaved),
        );
        let only_tags = session.only_local_tags();
        // Saving cannot help when only pictures are unsaved, so it is not offered.
        let only_pictures = session.held_by_pictures();
        let emptied = session.text.is_empty() && unsaved.0;
        let keeps_saved =
            emptied && text == SaveStatus::Unsaved && !pictures.has_unsaved() && !unsaved.1;
        let also_pictures = match pictures.waiting() {
            0 => String::new(),
            count => format!(" Còn {count} ảnh chưa lưu; lưu chữ không giữ được ảnh này."),
        };
        let message = if only_tags {
            "Bài chưa có chữ nên chưa tạo bản nháp. Rời đi sẽ mất lựa chọn trên trang này."
                .to_owned()
        } else if only_pictures {
            let count = pictures.waiting() + pictures.unlinked();
            let lost = format!("Rời đi sẽ mất {count} ảnh chưa lưu.");
            match stage {
                Some(LeaveStage::Choosing {
                    notice: Some(LeaveNotice::Pictures),
                }) => format!("Đã lưu chữ và thẻ. {lost}"),
                _ => lost,
            }
        } else if emptied {
            emptied_message(text, unsaved.1) + &also_pictures
        } else {
            leave_message(stage, text, tags.as_ref(), unsaved) + &also_pictures
        };
        let save = if only_tags
            || only_pictures
            || emptied
            || text == SaveStatus::Failed(Failure::ImageUnusable)
        {
            LeaveSave::StayToFix
        } else if matches!(stage, Some(LeaveStage::Saving { .. })) {
            LeaveSave::Running
        } else if matches!(text, SaveStatus::Conflict { .. })
            || matches!(tags, Some(TagStatus::Conflict { .. }))
        {
            LeaveSave::Blocked
        } else {
            LeaveSave::Ready
        };
        Self {
            title: if only_tags {
                "Bỏ lựa chọn chưa lưu?"
            } else if only_pictures {
                "Còn ảnh chưa lưu"
            } else if emptied {
                "Bản nháp đang trống"
            } else {
                "Lưu trước khi rời đi?"
            },
            message,
            discard: if only_tags {
                "Bỏ lựa chọn và rời đi"
            } else if only_pictures {
                "Bỏ ảnh và rời đi"
            } else if keeps_saved {
                "Giữ bản cũ và rời đi"
            } else {
                "Bỏ thay đổi"
            },
            loses_work: !keeps_saved,
            save,
        }
    }
}

/// The author removed every word of a draft the server holds. Vink never saves that.
fn emptied_message(text: SaveStatus, tags_unsaved: bool) -> String {
    let mut message = match text {
        SaveStatus::Saving => "Bản nháp đang trống. Lần lưu trước vẫn đang diễn ra.".to_owned(),
        SaveStatus::Failed(reason) => {
            format!("Vink không lưu bản nháp trống. {}", failure_reason(reason))
        }
        SaveStatus::Conflict { .. } => {
            "Bản nháp đang trống. Bản mới trên máy chủ sẽ được giữ nguyên.".to_owned()
        }
        _ => "Nếu rời đi, Vink sẽ giữ nguyên bản đã lưu.".to_owned(),
    };
    if tags_unsaved {
        message.push_str(" Bạn sẽ mất các thay đổi chưa lưu về thẻ.");
    }
    message
}

pub(super) fn leave_message(
    stage: Option<Stage>,
    status: SaveStatus,
    tags: Option<&TagStatus>,
    (text_unsaved, tags_unsaved): (bool, bool),
) -> String {
    let tags_not_saved = match tags {
        Some(TagStatus::Conflict { .. }) => Some(
            "Thẻ đã đổi ở nơi khác. Không thể lưu đè từ đây. Ở lại để chọn thẻ cần giữ."
                .to_string(),
        ),
        Some(TagStatus::Refused(_)) => Some(
            "Thẻ chưa lưu được: máy chủ từ chối một thẻ. Ở lại để bỏ hoặc thay thẻ đó.".to_string(),
        ),
        Some(TagStatus::Failed(failure)) => Some(format!(
            "Thẻ chưa lưu được. {} Lựa chọn vẫn còn trên trang này.",
            tag_failure_reason(*failure)
        )),
        _ => None,
    };
    let not_saved = match status {
        SaveStatus::Conflict { .. } => {
            "Có bản mới trên máy chủ. Ở lại để lưu đè hoặc xử lý xung đột.".into()
        }
        SaveStatus::Failed(failure) => format!(
            "Chưa lưu được. {} Chữ vẫn còn trên trang này.",
            failure_reason(failure)
        ),
        _ => tags_not_saved
            .clone()
            .unwrap_or_else(|| "Chữ vẫn còn trên trang này.".into()),
    };
    let blocked = matches!(status, SaveStatus::Failed(_) | SaveStatus::Conflict { .. })
        || tags_not_saved.is_some();
    match stage {
        Some(LeaveStage::Saving { .. }) => {
            "Đang lưu… Trang sẽ rời khi máy chủ xác nhận bản mới nhất.".into()
        }
        Some(LeaveStage::Choosing {
            notice: Some(LeaveNotice::NewerEdits),
        }) => "Đã lưu, nhưng còn thay đổi mới hơn chưa lưu. Lưu tiếp rồi rời, hoặc ở lại.".into(),
        Some(LeaveStage::Choosing {
            notice: Some(LeaveNotice::NotSaved),
        }) => not_saved,
        _ if blocked => not_saved,
        _ if tags_unsaved && !text_unsaved => "Thẻ đã chọn chưa lưu.".into(),
        _ if tags_unsaved => "Chữ và thẻ đã chọn chưa lưu.".into(),
        _ => "Bạn có thay đổi chưa lưu.".into(),
    }
}

/// Save or discard; the tonal close button (and Escape) keeps the author writing.
#[component]
pub(super) fn LeaveDialog(
    open: RwSignal<bool>,
    view: Memo<LeaveView>,
    on_stay: Callback<()>,
    on_save: Callback<()>,
    on_discard: Callback<()>,
) -> impl IntoView {
    let save = Memo::new(move |_| view.with(|v| v.save));
    view! {
        <Dialog id="leave-editor" open=open
            title=Signal::derive(move || view.with(|v| v.title.to_owned()))
            context=Signal::derive(move || view.with(|v| v.message.clone()))
            dismiss=DismissPolicy::EscapeOnly on_dismiss=move |_| on_stay.run(())
            header_action=move || view! {
                <IconButton
                    id="leave-close"
                    label="Đóng và tiếp tục viết"
                    icon=IconName::Close
                    surface=ActionSurface::Tonal
                    on_press=move |_| on_stay.run(())
                />
            }
            actions=move || view! {
                <Button
                    id="leave-discard"
                    variant=Signal::derive(move || if view.with(|v| v.loses_work) {
                        ButtonVariant::DangerText
                    } else {
                        ButtonVariant::Text
                    })
                    on_press=move |_| on_discard.run(())
                >
                    {move || view.with(|v| v.discard)}
                </Button>
                <Show when=move || save.get() == LeaveSave::StayToFix>
                    <Button id="leave-stay" variant=ButtonVariant::Filled on_press=move |_| on_stay.run(())>
                        "Ở lại viết"
                    </Button>
                </Show>
                <Show when=move || save.get() != LeaveSave::StayToFix>
                    <Button
                        variant=ButtonVariant::Filled
                        id="leave-save"
                        described_by="leave-editor-context"
                        state=Signal::derive(move || blocked(save.get() != LeaveSave::Ready))
                        on_press=move |_| on_save.run(())
                    >
                        {move || if save.get() == LeaveSave::Running { "Đang lưu…" } else { "Lưu và rời đi" }}
                    </Button>
                </Show>
            }
            attr:data-testid="leave-editor" />
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk_state::{LeaveGuard, SaveRejection};

    #[test]
    fn the_leave_dialog_says_which_part_is_unsaved_or_blocked() {
        let text = SaveStatus::Saved { version: 3 };
        let saved = TagStatus::Saved { version: 1 };
        assert!(
            leave_message(None, text, Some(&TagStatus::Unsaved), (false, true))
                .starts_with("Thẻ đã chọn")
        );
        assert!(
            leave_message(
                None,
                SaveStatus::Unsaved,
                Some(&TagStatus::Unsaved),
                (true, true)
            )
            .starts_with("Chữ và thẻ")
        );
        assert!(
            leave_message(None, SaveStatus::Unsaved, Some(&saved), (true, false))
                .starts_with("Bạn có thay đổi chưa lưu")
        );
        let notice = Some(LeaveStage::Choosing {
            notice: Some(LeaveNotice::NotSaved),
        });
        assert!(
            leave_message(
                notice,
                text,
                Some(&TagStatus::Failed(
                    crate::tag_state::TagFailure::Unavailable
                )),
                (false, true)
            )
            .starts_with("Thẻ chưa lưu được.")
        );
        let stored = crate::tag_state::Selection::default();
        assert!(
            leave_message(
                None,
                text,
                Some(&TagStatus::Conflict {
                    server_version: 4,
                    stored
                }),
                (false, true)
            )
            .contains("Không thể lưu đè từ đây.")
        );
    }

    /// A draft the server holds at version 3, and the dialog for it.
    fn written(edit: impl FnOnce(&mut DraftSession)) -> DraftSession {
        let mut session = DraftSession::loaded(3);
        session.tags = Some(TagSession::loaded(1, Default::default()));
        session.text.observe_source("Mưa.", "Mưa.");
        edit(&mut session);
        session
    }

    #[test]
    fn saving_is_offered_only_where_it_can_help() {
        let edited = |s: &mut DraftSession| s.text.edited();
        let view = LeaveView::of(&written(edited), None);
        assert_eq!(view.title, "Lưu trước khi rời đi?");
        assert_eq!((view.save, view.loses_work), (LeaveSave::Ready, true));
        assert_eq!(view.discard, "Bỏ thay đổi");

        let pictures = written(|s| s.pictures.set_waiting(2));
        let view = LeaveView::of(&pictures, None);
        assert_eq!(view.save, LeaveSave::StayToFix);
        assert_eq!(view.message, "Rời đi sẽ mất 2 ảnh chưa lưu.");
        assert_eq!(view.discard, "Bỏ ảnh và rời đi");
        let both = written(|s| {
            edited(s);
            s.pictures.set_waiting(1);
        });
        let view = LeaveView::of(&both, None);
        assert_eq!(view.save, LeaveSave::Ready);
        assert!(view.message.ends_with("lưu chữ không giữ được ảnh này."));

        let conflict = written(|s| {
            edited(s);
            let ticket = s.text.begin_save().unwrap();
            let current_version = 7;
            s.text
                .save_rejected(ticket, SaveRejection::Conflict { current_version });
        });
        assert_eq!(LeaveView::of(&conflict, None).save, LeaveSave::Blocked);
    }

    #[test]
    fn leaving_an_emptied_draft_loses_nothing_the_server_holds() {
        let emptied = |s: &mut DraftSession| {
            s.text.edited();
            s.text.observe_source("", "Mưa.");
        };
        let view = LeaveView::of(&written(emptied), None);
        assert_eq!((view.save, view.loses_work), (LeaveSave::StayToFix, false));
        assert_eq!(view.discard, "Giữ bản cũ và rời đi");
        assert_eq!(view.message, "Nếu rời đi, Vink sẽ giữ nguyên bản đã lưu.");

        let with_tags = written(|s| {
            emptied(s);
            s.tags.as_mut().unwrap().choose_form(Some("poem".into()));
        });
        let view = LeaveView::of(&with_tags, None);
        assert!(view.loses_work && view.message.ends_with("chưa lưu về thẻ."));
    }

    #[test]
    fn the_dialog_waits_in_place_until_the_awaited_save_settles() {
        let mut session = written(|s| s.text.edited());
        let mut guard = LeaveGuard::default();
        assert!(guard.request(&session, "/desk"));
        let sent = guard.save_and_leave(&mut session).unwrap().text.unwrap();
        let stage = |guard: &LeaveGuard<DraftTicket>| guard.pending().map(|intent| intent.stage);
        let view = LeaveView::of(&session, stage(&guard));
        assert_eq!(view.save, LeaveSave::Running);
        assert!(view.message.starts_with("Đang lưu…"));
        session.text.edited();
        session.text.save_succeeded(sent, 4);
        assert_eq!(guard.save_settled(&session), None);
        let view = LeaveView::of(&session, stage(&guard));
        assert_eq!(view.save, LeaveSave::Ready);
        assert!(
            view.message
                .starts_with("Đã lưu, nhưng còn thay đổi mới hơn")
        );
    }
}
