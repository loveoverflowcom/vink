//! Present profile visibility without owning permission or mutation decisions.

use leptos::prelude::*;
use vink_ui::{ChoiceOption, Icon, IconName, IconSize, Select, SelectVariant};

use crate::contract::profile::Visibility;

fn visibility_choice(visibility: Visibility, following: bool) -> ChoiceOption {
    let (value, label, icon) = match visibility {
        Visibility::Everyone => ("everyone", "Công khai", IconName::Public),
        Visibility::Owner => ("self", "Chỉ mình tôi", IconName::Lock),
    };
    let icon = if following {
        super::super::follow::following_visibility_icon(visibility)
    } else {
        icon
    };
    ChoiceOption::new(value, label).with_icon(icon)
}

/// The host supplies the draft value and whether the stored policy is locked.
#[component]
pub(crate) fn PrivacySelect(
    id: &'static str,
    label: &'static str,
    #[prop(into)] value: Signal<Visibility>,
    #[prop(into)] locked: Signal<bool>,
    #[prop(into)] disabled: Signal<bool>,
    #[prop(into)] on_change: Callback<Visibility>,
    #[prop(optional)] following: bool,
    #[prop(optional_no_strip)] help: Option<&'static str>,
    #[prop(optional)] lock_description_id: Option<&'static str>,
) -> impl IntoView {
    let values = [Visibility::Everyone, Visibility::Owner];
    let options = StoredValue::new(
        values
            .map(|value| visibility_choice(value, following))
            .to_vec(),
    );
    let selected = Signal::derive(move || {
        let index = usize::from(value.get() == Visibility::Owner);
        Some(options.with_value(|options| options[index].value.clone()))
    });
    let pick = move |picked: Option<String>| {
        if locked.get_untracked() || disabled.get_untracked() {
            return;
        }
        if let Some(visibility) = options.with_value(|options| {
            options.iter().zip(values).find_map(|(option, visibility)| {
                (picked.as_deref() == Some(option.value.as_str())).then_some(visibility)
            })
        }) {
            // A proposal leaves both the displayed value and its icon on the confirmed state.
            #[cfg(feature = "browser")]
            {
                use wasm_bindgen::JsCast;
                if let Some(select) = document()
                    .get_element_by_id(id)
                    .and_then(|el| el.dyn_into::<web_sys::HtmlSelectElement>().ok())
                {
                    select.set_value(match value.get_untracked() {
                        Visibility::Everyone => "everyone",
                        Visibility::Owner => "self",
                    });
                }
            }
            on_change.run(visibility);
        }
    };
    move || {
        if locked.get() {
            let private = visibility_choice(Visibility::Owner, following);
            let label_id = format!("{id}-label");
            let group_label = label_id.clone();
            return view! {
                <div class="vk-profile-policy vk-profile-policy--locked flex min-w-0 flex-wrap items-center gap-x-vk-3 gap-y-vk-1"
                    role="group" aria-labelledby=group_label aria-describedby=lock_description_id>
                    <span id=label_id class="flex-[1_1_10rem] text-vk-label">{label}</span>
                    <span id=id class="inline-flex min-h-[48px] min-w-[min(11rem,100%)] flex-[0_1_11rem] items-center gap-vk-2 px-vk-3 text-vk-label text-vk-on-surface-variant">
                        {private.icon.map(|name| view! { <Icon name size=IconSize::Small /> })}
                        <span>{private.label}</span>
                    </span>
                </div>
            }.into_any();
        }
        let options = options.get_value();
        let select = match help {
            Some(help) => view! {
                <Select id label options value=selected on_change=pick disabled
                    help variant=SelectVariant::IconTonal inline=true />
            }
            .into_any(),
            None => view! {
                <Select id label options value=selected on_change=pick disabled
                    variant=SelectVariant::IconTonal inline=true />
            }
            .into_any(),
        };
        view! { <div class="vk-profile-policy">{select}</div> }.into_any()
    }
}
