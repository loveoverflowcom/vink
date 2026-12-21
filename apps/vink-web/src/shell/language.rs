//! One native shell dialog. It replaces a medium rail overlay instead of nesting modals.
use super::{ShellDialog, close_dialog, focus_without_scroll, restore_scroll, show_dialog};
use crate::navigation::use_navigation_guard;
use crate::reading_language::{Language, Persistence, ReadingLanguage, browser};
use leptos::{html, prelude::*};
use vink_ui::{
    Button, ButtonVariant, CloseReason, Icon, IconButton, IconName, OverlayLayer, RadioOption,
};

const DIALOG: &str = "language-dialog";
type State = RwSignal<ReadingLanguage>;

impl Language {
    fn name(self) -> &'static str {
        self.text("Tiếng Việt", "English")
    }

    fn text(self, vi: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Vi => vi,
            Self::En => en,
        }
    }
}

#[derive(Clone, Copy)]
struct OpenPicker(Callback<&'static str>);

pub(super) fn provide(
    overlays: RwSignal<OverlayLayer>,
    scroll: StoredValue<f64>,
    close_rail: impl Fn(CloseReason) -> bool + Copy + Send + Sync + 'static,
) -> ViewFn {
    let Some(state) = use_context::<State>() else {
        return ViewFn::default();
    };
    let dialog = NodeRef::<html::Dialog>::new();
    let trigger = StoredValue::new("language-rail");
    let close = move |reason| {
        close_dialog(
            DIALOG,
            reason,
            overlays,
            dialog,
            trigger.get_value(),
            scroll,
        )
    };
    let navigation = use_navigation_guard();
    let registration = navigation.set_overlay(close);
    on_cleanup(move || navigation.clear_overlay(registration));
    provide_context(OpenPicker(Callback::new(move |id| {
        let from_modal = close_rail(CloseReason::Dismiss);
        if show_dialog(DIALOG, overlays, dialog, scroll) {
            trigger.set_value(if from_modal { "language-rail" } else { id });
            focus_choice(dialog);
            restore_scroll(scroll);
        }
    })));

    let language = move || state.get().effective();
    let failed = move || state.get().persistence == Persistence::Unsaved;
    ViewFn::from(move || {
        view! {
            <ShellDialog id=DIALOG class="vk-language-dialog" label="" labelledby="language-title"
                describedby="language-scope" lang=Signal::derive(move || language().code())
                dialog on_close=Callback::new(move |reason| { close(reason); })>
                <div class="grid min-w-0 gap-[16px] wrap-anywhere">
                    <div class="flex items-center justify-between gap-[12px]">
                        <h2 id="language-title" class="m-0 font-vk-reading text-vk-page-title">
                            {move || language().text("Ngôn ngữ", "Language")}
                        </h2>
                        <IconButton icon=IconName::Close
                            label=Signal::derive(move || language().text("Đóng", "Close").to_owned())
                            on_press=move |_| { close(CloseReason::Dismiss); } />
                    </div>
                    <p id="language-scope" class="vk-ui-visually-hidden">
                        {move || language().text("Chỉ áp dụng cho các màn đọc. Lưu trên trình duyệt này.", "Reading screens only. Saved in this browser.")}
                    </p>
                    <div id="language-options" class="grid min-w-0 gap-[6px]" role="radiogroup" aria-labelledby="language-title">
                        { [None, Some(Language::Vi), Some(Language::En)].into_iter().map(|mode| choice(state, mode)).collect_view() }
                    </div>
                    <div role="status" class="vk-ui-visually-hidden">
                        {move || match state.get().persistence {
                            Persistence::Unknown => language().text("Chưa đọc được lựa chọn đã lưu.", "Couldn’t read the saved selection."),
                            Persistence::Saved => language().text("Đã lưu lựa chọn trên trình duyệt này.", "Selection saved in this browser."),
                            _ => "",
                        }}
                    </div>
                    <Show when=failed>
                        <div id="language-error" role="alert" class="flex flex-wrap items-center justify-between gap-[8px] text-vk-error">
                            <span>{move || language().text("Chưa lưu được", "Couldn’t save")}</span>
                            <Button variant=ButtonVariant::Text on_press=move |_| {
                                    state.update(|s| s.select(s.manual, browser::write));
                                    if state.get_untracked().persistence != Persistence::Unsaved {
                                        focus_choice(dialog);
                                    }
                                }>{move || language().text("Thử lại", "Retry")}</Button>
                        </div>
                    </Show>
                </div>
            </ShellDialog>
        }
    })
}

fn focus_choice(dialog: NodeRef<html::Dialog>) {
    focus_without_scroll(
        dialog
            .get_untracked()
            .and_then(|node| node.query_selector("input:checked").ok().flatten()),
    );
}

fn choice(state: State, mode: Option<Language>) -> impl IntoView {
    let language = move || state.get().effective();
    let automatic = state.get_untracked().automatic();
    view! {
        <RadioOption name="reading-language" value=mode.map_or("auto", Language::code)
            attr:class="vk-language-choice" attr:lang=move || mode.unwrap_or_else(language).code()
            selected=Signal::derive(move || state.get().manual == mode)
            on_select=move |_| state.update(|s| s.select(mode, browser::write))>
            <span class="vk-language-mark"><Icon name=IconName::Check /></span>
            <span>{move || mode.map_or_else(|| language().text("Tự động", "Automatic"), Language::name)}
                {mode.is_none().then(|| view! {
                    <span class="vk-ui-visually-hidden">
                        {move || language().text(" (hiện là ", " (currently ")}
                        <span lang=automatic.code()>{automatic.name()}</span>")"
                    </span>
                })}
            </span>
        </RadioOption>
    }
}

pub(super) fn trigger(id: &'static str) -> Option<impl IntoView> {
    let OpenPicker(open) = use_context::<OpenPicker>()?;
    let state = expect_context::<State>();
    let language = move || state.get().effective();
    if id == "language-settings" {
        return Some(view! {
            <Button id has_popup="dialog" attr:class="vk-language-settings"
                variant=ButtonVariant::Text leading=IconName::Language on_press=move |_| open.run(id)>
                <span>"Ngôn ngữ đọc"</span>
                <span class="ms-auto" lang=move || language().code()>
                    {move || state.get().manual.map_or_else(|| language().text("Tự động", "Automatic"), Language::name)}
                    {move || state.get().manual.is_none().then(|| view! {
                        <span class="vk-ui-visually-hidden">{format!(", {} {}", language().text("hiện là", "currently"), language().name())}</span>
                    })}
                </span>
                <span class="vk-account-setting-chevron -rotate-90"><Icon name=IconName::ExpandMore /></span>
            </Button>
        }.into_any());
    }
    let session = crate::account::Session::current();
    Some(view! {
        <Show when=move || matches!(session.standing.get(), crate::session::Standing::Anonymous)>
            <Button id attr:class="vk-language-trigger" has_popup="dialog"
                variant=ButtonVariant::Tonal leading=IconName::Language
                accessible_label=Signal::derive(move || format!("Ngôn ngữ · Language: {}", language().name()))
                attr:lang=move || language().code() on_press=move |_| open.run(id)>
                {move || language().text("VI", "EN")}
            </Button>
        </Show>
    }.into_any())
}
