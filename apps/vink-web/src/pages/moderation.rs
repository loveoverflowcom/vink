//! Kiểm duyệt tác phẩm cho Moderator (#1298, `docs/domains/moderation/product-moderation-layout.md`).
//!
//! A private shell: the server renders no case data. Everything private belongs to one confirmed
//! session scope and is dropped with it. Without the right the page is an ordinary not-found and
//! sends no moderation request.
#[cfg(feature = "browser")]
mod case;
#[cfg(feature = "browser")]
mod outcome;
#[cfg(feature = "browser")]
mod pictures;
#[cfg(feature = "browser")]
mod queue;
#[cfg(any(test, feature = "browser"))]
mod state;

use crate::account::{Session, UnavailableSession};
use crate::session::Standing;
use leptos::prelude::*;
use leptos_meta::{Meta, Title};

/// The confirmed Moderator and the session scope that owns every read below it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Viewer {
    scope: String,
    principal: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Access {
    Checking,
    Unavailable,
    Denied,
    Granted(Viewer),
}

/// Whether this account reviews works, from the session answer the app already holds.
pub(crate) fn can_review(standing: &Standing) -> bool {
    matches!(standing, Standing::Active(account) if account.moderation.is_some_and(|m| m.works))
}

fn access(standing: &Standing, scope: Option<String>) -> Access {
    match standing {
        Standing::Unknown => Access::Checking,
        Standing::Unavailable => Access::Unavailable,
        Standing::Active(account) if can_review(standing) => match scope {
            Some(scope) => Access::Granted(Viewer {
                scope,
                principal: account.principal_id.clone(),
            }),
            None => Access::Checking,
        },
        _ => Access::Denied,
    }
}

#[component]
pub(crate) fn ReviewQueue() -> impl IntoView {
    guarded("vk-mod-queue", |viewer, refused| {
        #[cfg(feature = "browser")]
        return view! { <queue::Queue viewer refused /> }.into_any();
        #[cfg(not(feature = "browser"))]
        {
            let _ = (viewer, refused);
            ().into_any()
        }
    })
}

#[component]
pub(crate) fn ReviewCase() -> impl IntoView {
    let params = leptos_router::hooks::use_params_map();
    let id = Memo::new(move |_| params.with(|params| params.get("id").unwrap_or_default()));
    guarded("vk-mod-case", move |viewer, refused| {
        let id = id.get();
        #[cfg(feature = "browser")]
        return view! { <case::Case viewer id refused /> }.into_any();
        #[cfg(not(feature = "browser"))]
        {
            let _ = (viewer, id, refused);
            ().into_any()
        }
    })
}

/// `401`/`403` from any moderation call: drop the private view at once and read the session again.
type Refused = Callback<crate::contract::ApiError>;

fn guarded(
    class: &'static str,
    page: impl Fn(Viewer, Refused) -> AnyView + Send + Sync + 'static,
) -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    let session = Session::current();
    let revoked = RwSignal::new(false);
    let refused = Callback::new(move |error| {
        #[cfg(feature = "browser")]
        if error == crate::contract::ApiError::Unauthenticated {
            session.fence_profile();
        } else {
            revoked.set(true);
            session.refresh();
        }
        #[cfg(not(feature = "browser"))]
        let _ = error;
    });
    let access = Memo::new(move |_| {
        if revoked.get() {
            return Access::Denied;
        }
        let scope = session.profile_scope.get();
        session
            .standing
            .with(|standing| self::access(standing, scope))
    });
    view! {
        <Meta name="robots" content=crate::routes::PRIVATE_ROBOTS_CONTENT />
        {move || match access.get() {
            Access::Checking => view! {
                <Title text="Vink" />
                <crate::ui::PendingRead label="Đang kiểm tra phiên đăng nhập…" />
            }.into_any(),
            Access::Unavailable => view! {
                <Title text="Vink" />
                <UnavailableSession id="mod-session-retry" />
            }.into_any(),
            Access::Denied => view! { <crate::ui::empty_state::NotFoundContent /> }.into_any(),
            Access::Granted(viewer) => view! {
                <Title text="Kiểm duyệt — Vink" />
                <div class=class>{page(viewer, refused)}</div>
            }.into_any(),
        }}
    }
}

/// Runs `check` when the tab returns or the shared freshness interval passes, never while hidden.
#[cfg(feature = "browser")]
fn keep_fresh(
    policy: StoredValue<crate::read_events::WakePolicy>,
    check: impl Fn() + Clone + 'static,
) {
    use crate::read_events::{now, observe, visible};
    let due = move || {
        if visible() && policy.try_with_value(|policy| policy.due(now())) == Some(true) {
            check();
        }
    };
    observe(due.clone());
    let every = std::time::Duration::from_millis(crate::freshness::Policy::V1.jitter as u64);
    if let Ok(timer) = set_interval_with_handle(due, every) {
        on_cleanup(move || timer.clear());
    }
}

/// The author as the public card shows them, without a profile link: a reviewer stays on the work.
#[cfg(feature = "browser")]
fn author(
    name: &str,
    avatar: Option<&crate::contract::profile::AvatarRef>,
    at: &str,
) -> vink_patterns::Author {
    vink_patterns::Author {
        image: avatar.map_or_else(Default::default, |avatar| avatar.image(false)),
        name: name.to_owned(),
        key: None,
        published_at: at.to_owned(),
        profile: None,
        neutral: false,
        is_moderator: false,
    }
}

#[cfg(feature = "browser")]
fn title_or_untitled(title: Option<&str>) -> String {
    title
        .filter(|title| !title.trim().is_empty())
        .unwrap_or("Tác phẩm chưa có nhan đề")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{CurrentAccount, ModeratorCapabilities};

    fn account(moderation: Option<ModeratorCapabilities>) -> Standing {
        let mut account: CurrentAccount = serde_json::from_value(serde_json::json!({
            "principal_id": "22222222-2222-4222-8222-222222222222",
            "display_name": "Minh An",
        }))
        .unwrap();
        account.moderation = moderation;
        Standing::Active(account)
    }

    #[test]
    fn only_a_live_works_moderator_opens_the_pages() {
        let scope = || Some("principal/1".to_owned());
        let works = account(Some(ModeratorCapabilities {
            works: true,
            comments: false,
        }));
        assert!(matches!(access(&works, scope()), Access::Granted(_)));
        // A fenced scope never shows private data, even with a known account.
        assert_eq!(access(&works, None), Access::Checking);
        let comments = account(Some(ModeratorCapabilities {
            works: false,
            comments: true,
        }));
        for standing in [
            account(None),
            comments,
            Standing::Anonymous,
            Standing::NeedsPrincipal,
            Standing::Suspended,
        ] {
            assert_eq!(access(&standing, scope()), Access::Denied, "{standing:?}");
        }
        assert_eq!(access(&Standing::Unknown, None), Access::Checking);
        assert_eq!(access(&Standing::Unavailable, None), Access::Unavailable);
    }
}
