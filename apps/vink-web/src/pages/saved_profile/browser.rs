use leptos::{prelude::*, task::spawn_local_scoped_with_cancellation};
use vink_ui::{Icon, IconName};

use crate::follow_state::safe_profile_return_for_owner;
use crate::{account::Session, api, contract::profile::OwnProfile};

mod list;
pub(super) use list::SavedList;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct VerifiedOwner {
    pub scope: String,
    pub profile: OwnProfile,
}

fn verified_owner(handle: String) -> (Memo<Option<VerifiedOwner>>, Memo<bool>) {
    let session = Session::current();
    let handle = StoredValue::new(handle);
    let loaded = RwSignal::new(None::<(String, u64, Option<OwnProfile>)>);
    let revision = RwSignal::new(0u64);
    super::super::profile::observe_changes(move || revision.update(|revision| *revision += 1));
    Effect::new(move |_| {
        let stamp = revision.get();
        let scope = session.profile_scope.get();
        loaded.set(None);
        let Some(scope) = scope else {
            return;
        };
        spawn_local_scoped_with_cancellation(async move {
            let profile = api::load_own_profile().await.ok();
            if session.profile_scope.try_get_untracked().flatten().as_ref() == Some(&scope)
                && revision.try_get_untracked() == Some(stamp)
            {
                let profile = profile.filter(|profile| {
                    session.principal.get_untracked().as_ref() == Some(&profile.principal_id)
                        && handle.with_value(|handle| *handle == profile.handle)
                });
                loaded.set(Some((scope, stamp, profile)));
            }
        });
    });
    let verified = Memo::new(move |_| {
        let scope = session.profile_scope.get()?;
        let stamp = revision.get();
        loaded
            .get()
            .filter(|(key, checked, _)| *key == scope && *checked == stamp)
    });
    let owner = Memo::new(move |_| {
        let (scope, _, profile) = verified.get()?;
        Some(VerifiedOwner {
            scope,
            profile: profile?,
        })
    });
    (owner, Memo::new(move |_| verified.with(Option::is_some)))
}

pub(super) fn route_owner(handle: &str, saved: Memo<bool>) -> Memo<Option<VerifiedOwner>> {
    let path = format!("/@{handle}/da-luu");
    if safe_profile_return_for_owner(&path, Some(handle)).is_none() {
        return Memo::new(|_| None);
    }
    let (owner, checked) = verified_owner(handle.to_owned());
    let session = Session::current();
    Effect::new(move |_| {
        if saved.get()
            && !session.checking()
            && !session.private_scope_fenced()
            && owner.with(Option::is_none)
            && (checked.get()
                || matches!(
                    session.standing.get(),
                    crate::session::Standing::Anonymous
                        | crate::session::Standing::NeedsPrincipal
                        | crate::session::Standing::Unavailable
                        | crate::session::Standing::Suspended
                ))
        {
            list::focus_denied_return(&path);
        }
    });
    owner
}

#[component]
pub(super) fn Modes(handle: String, saved: Memo<bool>) -> impl IntoView {
    let works_href = format!("/@{handle}");
    let saved_target = format!("{works_href}/da-luu");
    let saved_href = safe_profile_return_for_owner(&saved_target, Some(&handle))
        .expect("verified canonical profile handle");
    const PRIVACY: &str = "profile-saved-privacy";
    let compact = NodeRef::<leptos::html::Details>::new();
    Effect::new(move |_| {
        saved.track();
        if let Some(menu) = compact.get_untracked().filter(|menu| menu.open()) {
            let focused = document()
                .active_element()
                .is_some_and(|el| menu.contains(Some(&el)));
            menu.set_open(false);
            if focused {
                crate::shell::focus_without_scroll(menu.query_selector("summary").ok().flatten());
            }
        }
    });
    let links = move |suffix: &str| {
        [
            (false, "Tác phẩm", works_href.clone()),
            (true, "Đã lưu", saved_href.clone()),
        ]
        .into_iter()
        .map(|(is_saved, label, href)| {
            let id = if is_saved {
                "profile-mode-saved"
            } else {
                "profile-mode-works"
            };
            view! {
                <a id=format!("{id}{suffix}") href=href data-noscroll=""
                    aria-current=move || (is_saved == saved.get()).then_some("page")
                    aria-describedby=is_saved.then_some(PRIVACY)>
                    <Icon name=if is_saved { IconName::Lock } else { IconName::Check } />
                    {label}
                </a>
            }
        })
        .collect_view()
    };
    view! {
        <nav id="profile-modes" class="vk-profile-modes" aria-label="Hồ sơ của tôi">
            <span id=PRIVACY class="vk-ui-visually-hidden">"Danh sách riêng tư, chỉ bạn xem được."</span>
            <div class="vk-explore-modes vk-profile-modes__wide">{links("")}</div>
            <details node_ref=compact class="vk-profile-modes__compact">
                <summary aria-describedby=move || saved.get().then_some(PRIVACY)>
                    {move || saved.get().then(|| view! { <Icon name=IconName::Lock /> })}
                    {move || if saved.get() { "Đã lưu" } else { "Tác phẩm" }}
                </summary>
                <div class="vk-explore-modes">{links("-compact")}</div>
            </details>
        </nav>
    }
}
