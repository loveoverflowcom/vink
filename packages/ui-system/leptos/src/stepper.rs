use leptos::prelude::*;

use crate::icons::IconName;
use crate::media::{Icon, IconSize};

/// A non-interactive progress indicator for a two-step flow. The caller owns navigation.
#[component]
pub fn CompactStepper(
    #[prop(into)] label: String,
    #[prop(into)] first: String,
    #[prop(into)] second: String,
    #[prop(into)] on_second: Signal<bool>,
) -> impl IntoView {
    let previous = move || on_second.get();
    view! {
        <ol class="vk-ui-compact-stepper" aria-label=label role="list">
            <li aria-current=move || (!previous()).then_some("step")
                data-complete=move || previous().then_some("true")>
                <span class="vk-ui-compact-stepper__mark" aria-hidden="true">
                    {move || if previous() {
                        view! { <Icon name=IconName::Check size=IconSize::Small /> }.into_any()
                    } else {
                        "1".into_any()
                    }}
                </span>
                <span>{first}</span>
            </li>
            <li aria-current=move || previous().then_some("step")>
                <span class="vk-ui-compact-stepper__mark" aria-hidden="true">"2"</span>
                <span>{second}</span>
            </li>
        </ol>
    }
}
