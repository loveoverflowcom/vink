//! One question before one action: Dialog and two Buttons with the same roles everywhere. A choice
//! with several steps, or one that reads its result back, is a [`Dialog`] of its own.

use leptos::prelude::*;

use crate::action::{ActionState, Button, ButtonVariant};
use crate::feedback::{Dialog, DialogIconTone};
use crate::icons::IconName;
use crate::state::{DialogRole, DismissPolicy, DismissReason};

/// How much the confirmed action takes away. It colours the action, never the safe choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConfirmTone {
    #[default]
    Standard,
    Danger,
}

/// An alert dialog with the safe choice first and focused; when the question does not fit, it opens
/// at its title instead, never at a button out of sight. While `state` is pending both buttons
/// are held and neither Escape nor an outside press closes it. A press confirms once: the caller
/// closes the dialog or turns `state` pending inside `on_confirm`, and either stops the next press.
#[component]
pub fn ConfirmDialog(
    #[prop(into)] id: String,
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] title: Signal<String>,
    /// One sentence on what follows; it describes the dialog.
    #[prop(optional, into)]
    consequence: Option<Signal<String>>,
    /// The id of an element among the children that describes the dialog, read after the question.
    /// Ignored when `consequence` already does.
    #[prop(optional_no_strip)]
    described_by: Option<String>,
    #[prop(into)] confirm_label: Signal<String>,
    #[prop(into)] cancel_label: Signal<String>,
    #[prop(optional, into)] tone: Signal<ConfirmTone>,
    /// Text unless the owning design gives the safe choice more weight.
    #[prop(default = ButtonVariant::Text)]
    cancel_variant: ButtonVariant,
    /// A decorative icon above the title.
    #[prop(optional, into)]
    icon: MaybeProp<IconName>,
    /// Pending while the action is sent; disabled when it cannot run but may still be cancelled.
    #[prop(optional, into)]
    state: Signal<ActionState>,
    #[prop(optional)] dismiss: DismissPolicy,
    #[prop(optional, into)] cancel_id: Option<String>,
    #[prop(optional, into)] confirm_id: Option<String>,
    #[prop(into)] on_confirm: Callback<()>,
    #[prop(into)] on_cancel: Callback<()>,
    /// More to read or decide before confirming: a reason field, the error of the last try.
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView {
    let busy = Signal::derive(move || state.with(ActionState::is_pending));
    let held = Signal::derive(move || {
        if busy.get() {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    });
    let cancel_id = cancel_id.unwrap_or_else(|| format!("{id}-cancel"));
    let confirm_id = confirm_id.unwrap_or_else(|| format!("{id}-confirm"));
    let variant = Signal::derive(move || match tone.get() {
        ConfirmTone::Standard => ButtonVariant::Filled,
        ConfirmTone::Danger => ButtonVariant::Danger,
    });
    let icon_tone = Signal::derive(move || match tone.get() {
        ConfirmTone::Standard => DialogIconTone::Neutral,
        ConfirmTone::Danger => DialogIconTone::Danger,
    });
    let confirm = move |()| {
        if open.get_untracked() && state.with_untracked(ActionState::is_enabled) {
            on_confirm.run(());
        }
    };
    let mut dialog = crate::feedback::DialogProps::builder()
        .id(id)
        .open(open)
        .title(title)
        .icon_tone(icon_tone)
        .role(DialogRole::AlertDialog)
        .dismiss(dismiss)
        .block_dismiss(busy)
        .on_dismiss(move |_: DismissReason| on_cancel.run(()))
        .actions(move || {
            view! {
                <Button id=cancel_id.clone() variant=cancel_variant state=held
                    on_press=on_cancel>{move || cancel_label.get()}</Button>
                <Button id=confirm_id.clone() variant state on_press=confirm>
                    {move || confirm_label.get()}
                </Button>
            }
        })
        .build();
    dialog.context = consequence;
    dialog.icon = icon;
    dialog.described_by = described_by;
    dialog.children = children;
    Dialog(dialog)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::render;

    fn html(tone: ConfirmTone, state: ActionState) -> String {
        render(move || {
            view! {
                <ConfirmDialog id="ask" open=false title="Xóa bộ?" consequence="Tác phẩm vẫn còn."
                    confirm_label="Xóa bộ" cancel_label="Hủy" tone state
                    on_confirm=|()| {} on_cancel=|()| {} />
            }
            .into_any()
        })
    }

    #[test]
    fn the_safe_choice_comes_first_and_long_questions_may_open_at_the_title() {
        for (tone, class) in [
            (ConfirmTone::Standard, "vk-ui-button--filled"),
            (ConfirmTone::Danger, "vk-ui-button--danger"),
        ] {
            let html = html(tone, ActionState::Enabled);
            assert!(html.contains("role=\"alertdialog\""), "{html}");
            assert!(html.contains("aria-describedby=\"ask-context\""), "{html}");
            let cancel = html.find("id=\"ask-cancel\"").unwrap();
            let confirm = html.find("id=\"ask-confirm\"").unwrap();
            assert!(cancel < confirm, "{html}");
            // Dialog focuses the first action, or the title when the content overflows. An
            // `autofocus` here would win over both.
            assert!(!html.contains("autofocus"), "{html}");
            assert!(
                html[cancel..confirm].contains("vk-ui-button--text"),
                "{html}"
            );
            assert!(html[confirm..].contains(class), "{html}");
            assert!(!html.contains("aria-busy"), "{html}");
        }
    }

    #[test]
    fn one_dialog_can_follow_the_question_it_asks() {
        let html = |danger: bool| {
            render(move || {
                let tone = Signal::derive(move || {
                    if danger {
                        ConfirmTone::Danger
                    } else {
                        ConfirmTone::Standard
                    }
                });
                let icon = Signal::derive(move || danger.then_some(IconName::Warning));
                view! {
                    <ConfirmDialog id="ask" open=false title="Dừng?" confirm_label="Dừng"
                        cancel_label="Hủy" tone icon on_confirm=|()| {} on_cancel=|()| {} />
                }
                .into_any()
            })
        };
        let stop = html(true);
        assert!(stop.contains("vk-ui-dialog__icon"), "{stop}");
        assert!(stop.contains("data-tone=\"danger\""), "{stop}");
        assert!(stop.contains("vk-ui-button--danger"), "{stop}");
        let change = html(false);
        assert!(!change.contains("vk-ui-dialog__icon"), "{change}");
        assert!(change.contains("vk-ui-button--filled"), "{change}");
    }

    #[test]
    fn a_child_can_describe_the_question_unless_a_consequence_does() {
        let html = |consequence: Option<&'static str>| {
            render(move || {
                let mut ask = ConfirmDialogProps::builder()
                    .id("ask")
                    .open(false)
                    .title("Bỏ theo dõi?")
                    .described_by(Some("kind".into()))
                    .confirm_label("Bỏ")
                    .cancel_label("Hủy")
                    .on_confirm(|()| {})
                    .on_cancel(|()| {})
                    .build();
                // Signal storage belongs to the render owner's sandboxed arena.
                ask.consequence = consequence.map(Signal::from);
                ConfirmDialog(ask).into_any()
            })
        };
        assert!(html(None).contains("aria-describedby=\"kind\""));
        assert!(html(Some("Có hệ quả.")).contains("aria-describedby=\"ask-context\""));
    }

    #[test]
    fn a_design_can_give_the_safe_choice_more_weight() {
        let html = render(|| {
            view! {
                <ConfirmDialog id="ask" open=false title="Công khai?" confirm_label="Công khai"
                    cancel_label="Hủy" cancel_variant=ButtonVariant::Tonal
                    on_confirm=|()| {} on_cancel=|()| {} />
            }
            .into_any()
        });
        let confirm = html.find("id=\"ask-confirm\"").unwrap();
        assert!(html[..confirm].contains("vk-ui-button--tonal"), "{html}");
        assert!(html[confirm..].contains("vk-ui-button--filled"), "{html}");
    }

    #[test]
    fn sending_holds_both_buttons_and_an_unready_action_leaves_the_way_out() {
        let sending = html(ConfirmTone::Danger, ActionState::pending("Đang xóa…"));
        assert_eq!(
            sending.matches("aria-disabled=\"true\"").count(),
            2,
            "{sending}"
        );
        assert_eq!(
            sending.matches("aria-busy=\"true\"").count(),
            1,
            "{sending}"
        );
        let unready = html(ConfirmTone::Danger, ActionState::Disabled { reason: None });
        assert_eq!(
            unready.matches("aria-disabled=\"true\"").count(),
            1,
            "{unready}"
        );
    }
}
