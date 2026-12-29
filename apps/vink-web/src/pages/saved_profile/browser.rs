use leptos::{prelude::*, task::spawn_local_scoped_with_cancellation};
mod preview;
pub(super) use list::SavedList;
pub(super) use preview::Preview;

use crate::follow_state::safe_profile_return_for_owner;
use crate::{account::Session, api, contract::profile::OwnProfile};

mod list;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct VerifiedOwner {
    pub scope: String,
    pub principal: String,
}

pub(super) fn verified_owner(handle: String) -> (Memo<Option<VerifiedOwner>>, Memo<bool>) {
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
            principal: profile?.principal_id,
        })
    });
    (owner, Memo::new(move |_| verified.with(Option::is_some)))
}

pub(super) fn route_owner(segment: String) -> Memo<Option<VerifiedOwner>> {
    let path = format!("/{segment}/da-luu");
    let Some(handle) = segment
        .strip_prefix('@')
        .filter(|handle| safe_profile_return_for_owner(&path, Some(handle)).is_some())
    else {
        return Memo::new(|_| None);
    };
    let (owner, checked) = verified_owner(handle.to_owned());
    let session = Session::current();
    Effect::new(move |_| {
        if !session.checking()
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

const HIDDEN: &str = "Nội dung đã được ẩn";
const DELETED: &str = "Nội dung đã được tác giả xoá";

/// One non-interactive byline for both states in the preview and the full list. It never adds the
/// kind of account: a work that cannot be read gains no identity here (VDR-BOT-LABEL, 3A).
#[component]
fn NeutralSaved(
    message: &'static str,
    work: crate::contract::UnreadableSavedWork,
) -> impl IntoView {
    let detail = match work.author {
        // A plain byline: the card carries no link.
        Some(author) => {
            let (name, _) = crate::ui::adapters::author_name("", Some(&author));
            let neutral = crate::ui::adapters::neutral_label(Some(&author), false);
            let image = crate::ui::adapters::author_image(Some(&author));
            let date = work
                .first_published_at
                .filter(|at| vink_intl::timestamp_millis(at).is_some());
            view! {
                <span class="vk-saved-neutral__detail">
                    <span class="vk-saved-byline" data-neutral=neutral.then_some("true")>
                        {(!neutral).then(|| view! {
                            <vink_ui::Avatar name=name.clone() image=Signal::stored(image)
                                size=vink_ui::AvatarSize::Small decorative=true />
                        })}
                        <span class="vk-saved-byline__name">{name}</span>
                    </span>
                    {date.map(|at| view! {
                        <span class="vk-saved-row__fact"><span aria-hidden="true">"·"</span>
                            <vink_patterns::Timestamp instant=at context="Đăng lần đầu"
                                mode=vink_patterns::TimeMode::Absolute /></span>
                    })}
                </span>
            }
            .into_any()
        }
        None => view! { <span class="vk-saved-neutral__detail">"Bạn vẫn đang lưu mục này."</span> }
            .into_any(),
    };
    view! {
        <span class="vk-saved-neutral">
            <span class="vk-saved-neutral__mark"><vink_ui::Icon name=vink_ui::IconName::VisibilityOff /></span>
            <span class="vk-saved-neutral__text">
                <span class="vk-saved-neutral__title">{message}</span>
                {detail}
            </span>
        </span>
    }
}
