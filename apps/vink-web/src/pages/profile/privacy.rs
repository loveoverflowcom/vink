//! Present profile visibility without owning permission or mutation decisions.

use leptos::prelude::*;
use vink_ui::{ChoiceOption, RadioGroup, RadioVariant};

use crate::contract::profile::Visibility;

const VALUES: [Visibility; 2] = [Visibility::Everyone, Visibility::Owner];

fn wire(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Everyone => "everyone",
        Visibility::Owner => "self",
    }
}

/// The radio for one value, so a host can return focus to the stored choice.
pub(super) fn choice_id(id: &str, visibility: Visibility) -> String {
    format!("{id}-{}", wire(visibility))
}

/// Keep the stored choice selected while the host confirms or persists a change.
#[component]
pub(crate) fn PrivacySelect(
    id: &'static str,
    label: &'static str,
    help: &'static str,
    #[prop(into)] value: Signal<Visibility>,
    #[prop(into)] disabled: Signal<bool>,
    #[prop(into)] on_change: Callback<Visibility>,
) -> impl IntoView {
    let options = VALUES
        .map(|visibility| {
            let text = match visibility {
                Visibility::Everyone => "Công khai",
                Visibility::Owner => "Chỉ mình tôi",
            };
            ChoiceOption::new(wire(visibility), text)
        })
        .to_vec();
    let selected = Signal::derive(move || Some(wire(value.get()).to_owned()));
    let pick = Callback::new(move |picked: String| {
        if !disabled.get_untracked()
            && let Some(visibility) = VALUES.into_iter().find(|v| wire(*v) == picked)
        {
            on_change.run(visibility);
        }
    });
    view! {
        <RadioGroup id legend=label options value=selected on_change=pick disabled
            help variant=RadioVariant::Segmented />
    }
}
