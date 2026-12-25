//! What ended a case, handed from its page to the queue and shown there in a dialog.
use leptos::prelude::*;
use std::cell::RefCell;
use vink_ui::{
    ActionSurface, Dialog, DialogIconTone, DismissPolicy, DismissReason, IconButton, IconName,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Finished {
    Rejected(String),
    /// A rejection whose answer was lost and whose case is no longer readable.
    MaybeRejected,
    Left,
}

thread_local! {
    /// In memory, for one navigation and one session scope.
    static OUTCOME: RefCell<Option<(String, Finished)>> = const { RefCell::new(None) };
}

pub(super) fn hand_over(scope: String, finished: Finished) {
    OUTCOME.set(Some((scope, finished)));
}

pub(super) fn take(scope: &str) -> Option<Finished> {
    OUTCOME
        .take()
        .filter(|(owner, _)| owner == scope)
        .map(|(_, finished)| finished)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outcome_reaches_only_the_session_that_produced_it_and_only_once() {
        hand_over("a/1".into(), Finished::Left);
        assert_eq!(take("b/1"), None, "another account never sees it");
        assert_eq!(take("a/1"), None, "nor does it wait for a later visit");
        hand_over("a/1".into(), Finished::Rejected("Ghi rõ nguồn".into()));
        assert_eq!(take("a/1"), Some(Finished::Rejected("Ghi rõ nguồn".into())));
        assert_eq!(take("a/1"), None);
    }
}
