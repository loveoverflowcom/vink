//! Present profile visibility without owning permission or mutation decisions.

use leptos::prelude::*;
use vink_ui::{ChoiceOption, Icon, IconName, IconSize, RadioGroup, RadioVariant};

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

fn visibility_choice(visibility: Visibility, following: bool) -> ChoiceOption {
    let (label, icon) = match visibility {
        Visibility::Everyone => ("Công khai", IconName::Public),
        Visibility::Owner => ("Chỉ mình tôi", IconName::Lock),
    };
    let icon = if following {
        super::super::follow::following_visibility_icon(visibility)
    } else {
        icon
    };
    ChoiceOption::new(wire(visibility), label).with_icon(icon)
}

/// A two-value segmented choice. The host supplies the draft value and whether the stored
/// policy is locked; a locked row stays visible, disabled and explained at the row. `help`
/// describes the row for assistive technology; the profile list does not show it.
#[component]
pub(crate) fn PrivacySelect(
    id: &'static str,
    label: &'static str,
    help: &'static str,
    #[prop(into)] value: Signal<Visibility>,
    #[prop(into)] locked: Signal<bool>,
    #[prop(into)] disabled: Signal<bool>,
    #[prop(into)] on_change: Callback<Visibility>,
    #[prop(optional)] following: bool,
) -> impl IntoView {
    let options = VALUES
        .map(|value| visibility_choice(value, following))
        .to_vec();
    let selected = Signal::derive(move || {
        let shown = if locked.get() {
            Visibility::Owner
        } else {
            value.get()
        };
        Some(wire(shown).to_owned())
    });
    let pick = Callback::new(move |picked: String| {
        if locked.get_untracked() || disabled.get_untracked() {
            return;
        }
        if let Some(visibility) = VALUES.into_iter().find(|v| wire(*v) == picked) {
            on_change.run(visibility);
        }
    });
    let lock_id = format!("{id}-lock");
    let described = lock_id.clone();
    let described_by = Signal::derive(move || locked.get().then(|| described.clone()));
    let off = Signal::derive(move || locked.get() || disabled.get());
    view! {
        <div class="vk-profile-policy min-w-0" data-locked=move || locked.get().then_some("true")>
            <RadioGroup id legend=label options value=selected on_change=pick disabled=off
                help described_by variant=RadioVariant::Segmented>
                <Show when=move || locked.get()>
                    <span id=lock_id.clone() class="flex min-w-0 items-start gap-vk-1 text-vk-caption text-vk-on-surface-variant wrap-anywhere">
                        <Icon name=IconName::Lock size=IconSize::Small />
                        <span>"Chưa thể công khai lại."</span>
                    </span>
                </Show>
            </RadioGroup>
        </div>
    }
}
