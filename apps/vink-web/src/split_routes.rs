//! On-demand standalone CSR views. A split returns its renderer after the shared loader succeeds.
use crate::pages::{DraftResource, draft_editor_content, ranking_content};
use leptos::{prelude::*, wasm_split::SplitLoaderError};

macro_rules! route_group {
    ($group:ident, $load:ident, $page:ident { $($entry:ident: $variant:ident => $view:path),+ }) => {
        #[derive(Clone, Copy)]
        enum $page { $($variant),+ }

        #[leptos::wasm_split::wasm_split($group, wasm_split_path = ::leptos::wasm_split, fallible)]
        fn $load() -> Result<fn($page) -> AnyView, SplitLoaderError> {
            Ok(|page| match page { $($page::$variant => $view().into_any()),+ })
        }
        $(pub(super) fn $entry() -> impl IntoView {
            deferred($load, |render| render($page::$variant))
        })+
    }
}

route_group!(desk, load_desk, DeskPage {
    desk: Desk => crate::pages::DeskIndex,
    submitted: Submitted => crate::pages::submitted_revision::SubmittedRevisionPage,
    draft_read: DraftRead => crate::pages::draft_read::DraftReadPage
});

route_group!(collections, load_collections, CollectionsPage {
    collections: Collections => crate::pages::collections::owner::DeskCollections
});

route_group!(account, load_account, AccountPage {
    account: Account => crate::pages::me::Me,
    saved_list: SavedList => crate::pages::me::SavedPage,
    settings: Settings => crate::pages::me::SettingsPage,
    account_management: AccountManagement => crate::pages::me::AccountManagementRoute,
    account_deletion: AccountDeletion => crate::pages::me::AccountDeletionRoute
});

route_group!(profile, load_profile, ProfilePage {
    edit_profile: EditProfile => crate::pages::profile::EditProfile,
    privacy: Privacy => crate::pages::profile::ProfilePrivacy
});

route_group!(notifications, load_notifications, NotificationsPage {
    inbox: Inbox => crate::notifications::InboxPage,
    decision: Decision => crate::notifications::CommentDecisionPage,
    endorsers: Endorsers => crate::notifications::EndorsersPage
});

route_group!(author, load_author, AuthorPage {
    author: Author => crate::pages::handle::Author,
    followers: Followers => crate::pages::follow::FollowersList,
    following: Following => crate::pages::follow::FollowingList,
    saved: Saved => crate::pages::saved_profile::SavedProfile
});

route_group!(legal, load_legal, LegalPage {
    privacy_policy: PrivacyPolicy => crate::pages::legal::PrivacyPolicy,
    terms: Terms => crate::pages::legal::Terms
});

route_group!(collection, load_collection, CollectionPage {
    collection: Collection => crate::pages::collections::CollectionPage
});

#[leptos::wasm_split::wasm_split(editor, wasm_split_path = ::leptos::wasm_split, fallible)]
fn load_editor() -> Result<fn(DraftResource) -> AnyView, SplitLoaderError> {
    Ok(|draft| draft_editor_content(draft).into_any())
}
pub(crate) fn editor(draft: DraftResource) -> impl IntoView {
    deferred(load_editor, move |render| render(draft))
}

#[leptos::wasm_split::wasm_split(ranking, wasm_split_path = ::leptos::wasm_split, fallible)]
fn load_ranking() -> Result<fn(RwSignal<bool>) -> AnyView, SplitLoaderError> {
    Ok(|stuck| ranking_content(stuck).into_any())
}
pub(crate) fn ranking(stuck: RwSignal<bool>) -> impl IntoView {
    deferred(load_ranking, move |render| render(stuck))
}

type SearchRenderer =
    fn(crate::discovery::ExploreContext, crate::pages::AuthorSearchRead, RwSignal<u64>) -> AnyView;

#[leptos::wasm_split::wasm_split(search, wasm_split_path = ::leptos::wasm_split, fallible)]
fn load_search() -> Result<SearchRenderer, SplitLoaderError> {
    Ok(|context, read, refresh| {
        crate::pages::author_search_content(context, read, refresh).into_any()
    })
}
pub(crate) fn author_search(
    context: crate::discovery::ExploreContext,
    read: crate::pages::AuthorSearchRead,
    refresh: RwSignal<u64>,
) -> impl IntoView {
    deferred(load_search, move |render| {
        render(context.clone(), read, refresh)
    })
}

type ReviewRenderer =
    fn(crate::pages::desk_review::ReviewTarget, crate::account::Session, String) -> AnyView;

#[leptos::wasm_split::wasm_split(moderation, wasm_split_path = ::leptos::wasm_split, fallible)]
fn load_review() -> Result<ReviewRenderer, SplitLoaderError> {
    Ok(|target, session, scope| {
        crate::pages::desk_review::review_content_view(target, session, scope).into_any()
    })
}
pub(crate) fn review(
    target: crate::pages::desk_review::ReviewTarget,
    session: crate::account::Session,
    scope: String,
) -> impl IntoView {
    deferred(load_review, move |render| {
        render(target.clone(), session, scope.clone())
    })
}

fn deferred<R, F>(
    load: impl Fn() -> F + 'static,
    mount: impl Fn(R) -> AnyView + Send + Sync + 'static,
) -> impl IntoView
where
    R: Copy + Send + Sync + 'static,
    F: Future<Output = Result<R, SplitLoaderError>> + 'static,
{
    let page = LocalResource::new(move || {
        let next = load();
        async move { next.await.ok() }
    });
    move || match page.get() {
        None => view! { <crate::ui::PendingRead label="Đang mở trang…" /> }.into_any(),
        Some(Some(render)) => untrack(|| mount(render)),
        Some(None) => view! {
            <crate::ui::empty_state::ReadFailure
                message="Không tải được trang. Kiểm tra kết nối rồi thử lại."
                retry=Callback::new(move |()| {
                    crate::pages::focus_recovery("noi-dung");
                    page.refetch();
                }) />
        }
        .into_any(),
    }
}
