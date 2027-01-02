//! The choice of a term in the appointment dialog.

use leptos::prelude::*;

/// Native radios inside a dialog as one row of short names that wraps, given as `(key, label)`.
/// Each radio has the id `{id}-{key}`. Options that need a sentence use
/// [`vink_ui::RadioVariant::Tiles`].
#[component]
pub fn OptionRow(
    id: &'static str,
    legend: &'static str,
    options: Vec<(&'static str, &'static str)>,
    #[prop(into)] value: Signal<Option<String>>,
    #[prop(into)] disabled: Signal<bool>,
    on_change: Callback<&'static str>,
) -> impl IntoView {
    view! {
        <fieldset id=id class="vk-admin-options">
            <legend class="vk-ui-field__label">{legend}</legend>
            {options.into_iter().map(|(key, label)| {
                let input = format!("{id}-{key}");
                view! {
                    <label class="vk-admin-option" for=input.clone()>
                        <input type="radio" id=input.clone() name=id value=key
                            prop:checked=move || value.with(|v| v.as_deref() == Some(key))
                            disabled=disabled
                            on:change=move |_| on_change.run(key) />
                        <span class="vk-admin-option__label">{label}</span>
                    </label>
                }
            }).collect_view()}
        </fieldset>
    }
}
