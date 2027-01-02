//! The days Nhật ký covers: one control that opens the usual stretches and two day fields.
//! Choosing a stretch closes the panel; a typed day counts as soon as both fields can be read,
//! so what the control says is always what the list was asked for.
//!
//! Nhật ký is the only caller in Vink Admin, so this stays here, like the people picker.

use leptos::ev;
use leptos::prelude::*;
use vink_ui::{
    Button, ButtonVariant, DropdownChip, FieldVariant, Icon, IconName, IconSize, TextField,
    TextInput,
};

use super::state::{DayErrors, DayFilter, RecentDays, typed_day};

use crate::page_nav::focus_target;

/// `id` names the control, `{id}-panel` the panel, `{id}-any|today|week|month` its choices and
/// `{id}-from`, `{id}-until` its fields.
#[component]
pub fn DayPicker(
    id: &'static str,
    label: &'static str,
    #[prop(into)] days: Signal<DayFilter>,
    /// Every choice, also the one already made: choosing it again reads the list again. Days typed
    /// into the fields arrive only when both can be read and they differ from `days`.
    on_change: Callback<DayFilter>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    // Owned here, not by the panel: removing a focused field still sends its last events.
    let from = RwSignal::new(String::new());
    let until = RwSignal::new(String::new());
    let errors = RwSignal::new(DayErrors::default());
    let toggle = move || {
        if !open.get_untracked() {
            let (first, last) = vink_patterns::viewer_today()
                .map_or((None, None), |today| days.get_untracked().bounds(today));
            from.set(first.map(typed_day).unwrap_or_default());
            until.set(last.map(typed_day).unwrap_or_default());
            errors.set(DayErrors::default());
        }
        open.update(|open| *open = !*open);
    };
    let close = move || {
        open.set(false);
        focus_target(id);
    };
    let root = NodeRef::<leptos::html::Div>::new();
    let pressed = window_event_listener(ev::pointerdown, move |event| {
        if open.get_untracked() && !holds(root, event.target()) {
            open.set(false);
        }
    });
    on_cleanup(move || pressed.remove());

    let panel = move || {
        let read = move || read_days(&from.get_untracked(), &until.get_untracked());
        // A day still being typed is not a mistake yet; leaving the field or Enter says it is.
        let typed = move || {
            errors.set(DayErrors::default());
            if let Ok(next) = read()
                && next != days.get_untracked()
            {
                on_change.run(next);
            }
        };
        let check = move || {
            let found = read().err().unwrap_or_default();
            errors.set(found);
            found
        };
        let choice = move |key: &'static str, label: &'static str, value: DayFilter| {
            view! {
                <Button id=format!("{id}-{key}") variant=ButtonVariant::Text
                    pressed=Signal::derive(move || days.get() == value)
                    on_press=move |()| {
                        on_change.run(value);
                        close();
                    }>
                    <span class="vk-ui-menu__check" aria-hidden="true">
                        <Show when=move || days.get() == value>
                            <Icon name=IconName::Check size=IconSize::Small />
                        </Show>
                    </span>
                    <span>{label}</span>
                </Button>
            }
        };
        view! {
            <div id=format!("{id}-panel") class="vk-admin-day-picker__panel" role="group" aria-label=label>
                {choice("any", "Mọi ngày", DayFilter::Any)}
                {RecentDays::ALL
                    .map(|recent| choice(recent.key(), recent.label(), DayFilter::Recent(recent)))
                    .collect_view()}
                <div class="vk-admin-day-picker__fields"
                    on:focusout=move |_| {
                        if open.try_get_untracked() == Some(true) {
                            check();
                        }
                    }
                    on:keydown=move |event| {
                        if event.key() == "Enter" {
                            event.prevent_default();
                            let found = check();
                            if found == DayErrors::default() {
                                close();
                            } else if found.from.is_some() {
                                focus_target(format!("{id}-from"));
                            } else {
                                focus_target(format!("{id}-until"));
                            }
                        }
                    }>
                    <TextField id=format!("{id}-from") label="Từ ngày" placeholder="NN/TT/NNNN"
                        variant=FieldVariant::Underline autocomplete="off" value=from
                        error=Signal::derive(move || errors.get().from.map(str::to_owned))
                        on_input=move |input: TextInput| {
                            from.set(input.value);
                            typed();
                        } />
                    <TextField id=format!("{id}-until") label="Đến hết ngày" placeholder="NN/TT/NNNN"
                        variant=FieldVariant::Underline autocomplete="off" value=until
                        error=Signal::derive(move || errors.get().until.map(str::to_owned))
                        on_input=move |input: TextInput| {
                            until.set(input.value);
                            typed();
                        } />
                </div>
            </div>
        }
    };

    view! {
        <div class="vk-admin-day-picker" node_ref=root
            on:keydown=move |event| {
                if event.key() == "Escape" && open.get_untracked() {
                    event.prevent_default();
                    event.stop_propagation();
                    close();
                }
            }
            on:focusout=move |event| {
                // No next element means the window lost focus or the pointer took it.
                let next = event.related_target();
                if next.is_some() && !holds(root, next) {
                    open.set(false);
                }
            }>
            <DropdownChip id label icon=IconName::Schedule controls=format!("{id}-panel") expanded=open
                value=Signal::derive(move || {
                    let days = days.get();
                    (days != DayFilter::Any).then(|| days.label())
                })
                on_press=move |()| toggle() />
            <Show when=move || open.get()>{panel()}</Show>
        </div>
    }
}

// A valid Gregorian date may be absent from the viewer's calendar (Apia, 2011-12-30).
// Validate only the two dates the viewer entered, never the exclusive upper bound.
fn read_days(from: &str, until: &str) -> Result<DayFilter, DayErrors> {
    let days = DayFilter::parse(from, until)?;
    if let DayFilter::Between { from, until } = days {
        let missing = |day| {
            (super::day_start(day).date() != day)
                .then_some("Ngày này không có trong múi giờ của bạn.")
        };
        let errors = DayErrors {
            from: from.and_then(missing),
            until: until.and_then(missing),
        };
        if errors != DayErrors::default() {
            return Err(errors);
        }
    }
    Ok(days)
}

fn holds(root: NodeRef<leptos::html::Div>, target: Option<web_sys::EventTarget>) -> bool {
    use wasm_bindgen::JsCast;
    let node = target.and_then(|target| target.dyn_into::<web_sys::Node>().ok());
    root.get_untracked()
        .is_some_and(|root| root.contains(node.as_ref()))
}
