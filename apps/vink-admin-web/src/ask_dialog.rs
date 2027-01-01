//! The one confirmation frame of Vink Admin: an [`Ask`] on the shared `ConfirmDialog`, with the
//! typed text, its rule and its draft. Moderation, member and automation dialogs add only what
//! they alone show.

use leptos::prelude::*;
use vink_ui::{
    ActionState, ButtonVariant, ConfirmDialog, ConfirmTone, DismissPolicy, FieldVariant, IconName,
    Space, Stack, TextArea, TextInput,
};

use crate::ask::{Ask, Field};
use crate::drafts::{Drafts, dialog_key};

/// The DOM ids of one dialog.
#[derive(Clone, Copy, Debug)]
pub struct AskIds {
    pub dialog: &'static str,
    pub cancel: &'static str,
    pub confirm: &'static str,
    pub field: &'static str,
}

/// Asks what `ask` says and hands over the trimmed text once it passes the field's rule; an ask
/// without a field submits an empty text. The typed text is kept under `place` until it is sent
/// or the person cancels.
#[component]
pub fn AskConfirm(
    ids: AskIds,
    #[prop(into)] ask: Signal<Option<Ask>>,
    #[prop(into)] place: Signal<String>,
    /// The change is being sent: nothing answers or closes the dialog.
    #[prop(into)]
    busy: Signal<bool>,
    /// The choice above the field cannot be sent yet; the person can still cancel.
    #[prop(optional, into)]
    unready: Signal<bool>,
    #[prop(into)] on_close: Callback<()>,
    on_submit: Callback<String>,
    /// What this dialog alone shows, above the field.
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView {
    let drafts = Drafts::get();
    let text = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let said = move |read: fn(&Ask) -> String| {
        Signal::derive(move || ask.with(|ask| ask.as_ref().map(read)).unwrap_or_default())
    };
    let is = move |read: fn(&Ask) -> bool| ask.with(|ask| ask.as_ref().is_some_and(read));
    let field = Memo::new(move |_| ask.with(|ask| ask.as_ref().and_then(Ask::field)));
    let draft = Signal::derive(move || {
        ask.with(|ask| {
            ask.as_ref()
                .filter(|ask| ask.field().is_some())
                .map(|ask| dialog_key(&place.get(), ask))
        })
    });
    drafts.keep(draft, text);

    let close = move |()| {
        if let Some(key) = draft.get_untracked() {
            drafts.forget(&key);
        }
        error.set(None);
        on_close.run(());
    };
    let confirm = move |()| {
        let Some(field) = field.get_untracked() else {
            on_submit.run(String::new());
            return;
        };
        let raw = text.get_untracked();
        if let Some(message) = field.error(&raw) {
            error.set(Some(message));
            return;
        }
        error.set(None);
        on_submit.run(raw.trim().to_owned());
    };

    view! {
        <ConfirmDialog
            id=ids.dialog
            open=Signal::derive(move || ask.with(Option::is_some))
            title=said(Ask::title)
            consequence=said(Ask::consequence)
            confirm_label=said(|ask| ask.confirm().to_owned())
            cancel_label="Hủy"
            cancel_variant=ButtonVariant::Tonal
            tone=Signal::derive(move || if is(Ask::danger) {
                ConfirmTone::Danger
            } else {
                ConfirmTone::Standard
            })
            icon=Signal::derive(move || is(Ask::warns).then_some(IconName::Warning))
            state=Signal::derive(move || if busy.get() {
                ActionState::pending("Đang gửi…")
            } else if unready.get() {
                ActionState::Disabled { reason: None }
            } else {
                ActionState::Enabled
            })
            dismiss=DismissPolicy::EscapeOnly
            cancel_id=ids.cancel
            confirm_id=ids.confirm
            on_confirm=confirm
            on_cancel=close
        >
            {children.map(|children| children())}
            {move || field.get().map(|field| view! { <AskField id=ids.field field text error /> })}
        </ConfirmDialog>
    }
}

/// The one text field of a dialog or of a decision card: its label names who reads it. It starts
/// at one line and grows with the text.
#[component]
pub fn AskField(
    id: &'static str,
    field: Field,
    text: RwSignal<String>,
    error: RwSignal<Option<String>>,
) -> impl IntoView {
    view! {
        <Stack gap=Space::S1>
            <TextArea
                id
                label=field.label()
                value=text
                required=true
                variant=FieldVariant::Underline
                rows=1
                grow=true
                error=error
                on_input=move |input: TextInput| {
                    text.set(input.value);
                    if error.get_untracked().is_some() {
                        error.set(None);
                    }
                }
            />
            <p class="vk-admin-char-count">{move || text.with(|text| field.count(text))}</p>
        </Stack>
    }
}
