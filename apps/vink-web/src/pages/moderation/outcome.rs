//! What ended a case, shown in a dialog over the queue.
use super::state::Finished;
use leptos::prelude::*;
use vink_ui::{
    ActionSurface, Dialog, DialogIconTone, DismissPolicy, DismissReason, IconButton, IconName,
};

#[component]
pub(super) fn OutcomeDialog(finished: Finished) -> impl IntoView {
    let open = RwSignal::new(true);
    let close = Callback::new(move |()| {
        open.set(false);
        crate::pages::focus_recovery("mod-queue-title");
    });
    let (title, text, icon, quote) = match finished {
        Finished::Rejected(message) => (
            "Đã từ chối",
            "Tác giả sẽ nhận lời nhắn của bạn:",
            IconName::Close,
            Some(message),
        ),
        Finished::MaybeRejected => (
            "Bản này không còn chờ duyệt",
            "Có thể lời từ chối đã được ghi, hoặc tác giả đã rút bài.",
            IconName::Info,
            None,
        ),
        Finished::Left => (
            "Bản này không còn chờ duyệt",
            "Có thể tác giả đã rút hoặc gửi bản khác.",
            IconName::Info,
            None,
        ),
    };
    let icon_tone = if quote.is_some() {
        DialogIconTone::Danger
    } else {
        DialogIconTone::Neutral
    };
    view! {
        <Dialog id="mod-outcome" open title=title.to_owned() context=Signal::stored(text.to_owned()) icon icon_tone
            focus_title=true dismiss=DismissPolicy::EscapeAndOutside
            on_dismiss=move |_: DismissReason| close.run(())
            header_action=move || view! {
                <IconButton id="mod-outcome-close" label="Đóng" icon=IconName::Close
                    surface=ActionSurface::Tonal on_press=close />
            }>
            {quote.map(|quote| view! { <blockquote class="vk-mod-quote wrap-anywhere">{quote}</blockquote> })}
        </Dialog>
    }
}
