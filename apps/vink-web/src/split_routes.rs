//! Views whose code loads on demand. A split returns its renderer after the shared loader succeeds.
//! The standalone app mounts them when they arrive. The hydrated app first loads the group that
//! [`crate::routes::split_group`] names for the server's document, then hydrates it in place.
#[cfg(feature = "csr")]
use crate::pages::ranking_content;
use crate::pages::{DraftResource, draft_editor_content};
use leptos::{prelude::*, wasm_split::SplitLoaderError};
use std::{cell::Cell, thread::LocalKey};

/// A group's renderer once its code has arrived, so a later mount needs no pending state.
type Ready<R> = LocalKey<Cell<Option<R>>>;

macro_rules! route_group {
    (@waiting) => { opening_page };
    (@waiting $waiting:path) => { $waiting };
    ($group:ident, $load:ident, $ready:ident, $page:ident { $($entry:ident: $variant:ident => $view:path $(where waiting = $waiting:path)?),+ }) => {
        #[derive(Clone, Copy)]
        enum $page { $($variant),+ }

        thread_local!(static $ready: Cell<Option<fn($page) -> AnyView>> = const { Cell::new(None) });

        #[leptos::wasm_split::wasm_split($group, wasm_split_path = ::leptos::wasm_split, fallible)]
        fn $load() -> Result<fn($page) -> AnyView, SplitLoaderError> {
            Ok(|page| match page { $($page::$variant => $view().into_any()),+ })
        }
        $(pub(super) fn $entry() -> impl IntoView {
            deferred(&$ready, $load, route_group!(@waiting $($waiting)?), |render| render($page::$variant))
        })+
    }
}

route_group!(desk, load_desk, DESK, DeskPage {
    desk: Desk => crate::pages::DeskIndex where waiting = crate::pages::desk_opening,
    submitted: Submitted => crate::pages::submitted_revision::SubmittedRevisionPage,
    draft_read: DraftRead => crate::pages::draft_read::DraftReadPage
});

// #1298: only a Moderator who opens the page downloads it; the author's `moderation` group stays
// separate.
route_group!(moderator_review, load_moderator_review, MODERATOR_REVIEW, ModeratorPage {
    review_queue: ReviewQueue => crate::pages::moderation::ReviewQueue,
    review_case: ReviewCase => crate::pages::moderation::ReviewCase
});

route_group!(collections, load_collections, COLLECTIONS, CollectionsPage {
    collections: Collections => crate::pages::collections::owner::DeskCollections
});

route_group!(account, load_account, ACCOUNT, AccountPage {
    account: Account => crate::pages::me::Me,
    saved_list: SavedList => crate::pages::me::SavedPage,
    settings: Settings => crate::pages::me::SettingsPage,
    account_management: AccountManagement => crate::pages::me::AccountManagementRoute,
    account_deletion: AccountDeletion => crate::pages::me::AccountDeletionRoute
});

route_group!(profile, load_profile, PROFILE, ProfilePage {
    edit_profile: EditProfile => crate::pages::profile::EditProfile,
    privacy: Privacy => crate::pages::profile::ProfilePrivacy
});

route_group!(notifications, load_notifications, NOTIFICATIONS, NotificationsPage {
    inbox: Inbox => crate::notifications::InboxPage,
    decision: Decision => crate::notifications::CommentDecisionPage,
    endorsers: Endorsers => crate::notifications::EndorsersPage
});

route_group!(author, load_author, AUTHOR, AuthorPage {
    author: Author => crate::pages::handle::Author,
    followers: Followers => crate::pages::follow::FollowersList,
    following: Following => crate::pages::follow::FollowingList,
    saved: Saved => crate::pages::saved_profile::SavedProfile
});

route_group!(legal, load_legal, LEGAL, LegalPage {
    privacy_policy: PrivacyPolicy => crate::pages::legal::PrivacyPolicy,
    terms: Terms => crate::pages::legal::Terms
});

route_group!(sketches, load_sketches, SKETCHES, SketchPage {
    sketch_list: List => crate::pages::sketch_list::SketchList,
    sketch: Sketch => crate::pages::sketch::SketchPage
});

route_group!(collection, load_collection, COLLECTION, CollectionPage {
    collection: Collection => crate::pages::collections::CollectionPage
});

type EditorRenderer = fn(DraftResource) -> AnyView;

thread_local!(static EDITOR: Cell<Option<EditorRenderer>> = const { Cell::new(None) });
#[leptos::wasm_split::wasm_split(editor, wasm_split_path = ::leptos::wasm_split, fallible)]
fn load_editor() -> Result<EditorRenderer, SplitLoaderError> {
    Ok(|draft| draft_editor_content(draft).into_any())
}
pub(crate) fn editor(draft: DraftResource) -> impl IntoView {
    deferred(&EDITOR, load_editor, opening_page, move |render| {
        render(draft)
    })
}

// `/` and `/tags/…` can render these inside the server's document, so the hydrated app keeps them
// in its core and only the standalone app splits them.
#[cfg(feature = "csr")]
type RankingRenderer = fn(RwSignal<bool>) -> AnyView;

#[cfg(feature = "csr")]
thread_local!(static RANKING: Cell<Option<RankingRenderer>> = const { Cell::new(None) });
#[cfg(feature = "csr")]
#[leptos::wasm_split::wasm_split(ranking, wasm_split_path = ::leptos::wasm_split, fallible)]
fn load_ranking() -> Result<RankingRenderer, SplitLoaderError> {
    Ok(|stuck| ranking_content(stuck).into_any())
}
#[cfg(feature = "csr")]
pub(crate) fn ranking(stuck: RwSignal<bool>) -> impl IntoView {
    deferred(
        &RANKING,
        load_ranking,
        || opening_list(vink_ui::SkeletonShape::Ranked),
        move |render| render(stuck),
    )
}

#[cfg(feature = "csr")]
type SearchRenderer =
    fn(crate::discovery::ExploreContext, crate::pages::AuthorSearchRead, RwSignal<u64>) -> AnyView;

#[cfg(feature = "csr")]
thread_local!(static SEARCH: Cell<Option<SearchRenderer>> = const { Cell::new(None) });
#[cfg(feature = "csr")]
#[leptos::wasm_split::wasm_split(search, wasm_split_path = ::leptos::wasm_split, fallible)]
fn load_search() -> Result<SearchRenderer, SplitLoaderError> {
    Ok(|context, read, refresh| {
        crate::pages::author_search_content(context, read, refresh).into_any()
    })
}
#[cfg(feature = "csr")]
pub(crate) fn author_search(
    context: crate::discovery::ExploreContext,
    read: crate::pages::AuthorSearchRead,
    refresh: RwSignal<u64>,
) -> impl IntoView {
    deferred(
        &SEARCH,
        load_search,
        || opening_list(vink_ui::SkeletonShape::Byline),
        move |render| render(context.clone(), read, refresh),
    )
}

type ReviewRenderer =
    fn(crate::pages::desk_review::ReviewTarget, crate::account::Session, String) -> AnyView;

thread_local!(static REVIEW: Cell<Option<ReviewRenderer>> = const { Cell::new(None) });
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
    // The desk dialog holds only this view: a page-high wait would open tall, then shrink.
    let waiting: fn() -> AnyView = if target.is_exact() {
        opening_page
    } else {
        || view! { <crate::ui::PendingRead label=OPENING /> }.into_any()
    };
    deferred(&REVIEW, load_review, waiting, move |render| {
        render(target.clone(), session, scope.clone())
    })
}

async fn fetch<R: Copy + 'static>(
    ready: &'static Ready<R>,
    load: impl Future<Output = Result<R, SplitLoaderError>>,
) -> Option<R> {
    let render = load.await.ok()?;
    ready.set(Some(render));
    Some(render)
}

/// A page whose code is still on its way waits in the middle of the window (`.vk-opening-page`).
pub(crate) fn opening_page() -> AnyView {
    view! {
        <div class="vk-opening-page">
            <crate::ui::PendingRead label=OPENING size=vink_ui::LoadingSize::Xxl />
        </div>
    }
    .into_any()
}

/// A list inside a page that is already on screen keeps the place of its first rows (LIST-WAIT).
#[cfg(feature = "csr")]
fn opening_list(shape: vink_ui::SkeletonShape) -> AnyView {
    view! { <crate::ui::PendingList label=OPENING shape /> }.into_any()
}

const OPENING: &str = "Đang mở trang…";

fn deferred<R, F>(
    ready: &'static Ready<R>,
    load: impl Fn() -> F + 'static,
    waiting: impl Fn() -> AnyView + Send + Sync + 'static,
    mount: impl Fn(R) -> AnyView + Send + Sync + 'static,
) -> AnyView
where
    R: Copy + Send + Sync + 'static,
    F: Future<Output = Result<R, SplitLoaderError>> + 'static,
{
    if let Some(render) = ready.get() {
        return untrack(|| mount(render));
    }
    let page = LocalResource::new(move || fetch(ready, load()));
    (move || match page.get() {
        None => waiting(),
        Some(Some(render)) => untrack(|| mount(render)),
        Some(None) => view! {
            <crate::ui::empty_state::ReadFailure
                message=LOAD_FAILED
                retry=Callback::new(move |()| {
                    crate::pages::focus_recovery("noi-dung");
                    page.refetch();
                }) />
        }
        .into_any(),
    })
    .into_any()
}

const LOAD_FAILED: &str = "Không tải được trang. Kiểm tra kết nối rồi thử lại.";

/// Loads the code of the route that the server rendered. `false` when it did not arrive.
#[cfg(feature = "hydrate")]
pub(crate) async fn preload(group: crate::routes::SplitGroup) -> bool {
    use crate::routes::SplitGroup;
    match group {
        SplitGroup::Account => fetch(&ACCOUNT, load_account()).await.is_some(),
        SplitGroup::Author => fetch(&AUTHOR, load_author()).await.is_some(),
        SplitGroup::Sketches => fetch(&SKETCHES, load_sketches()).await.is_some(),
        SplitGroup::Collection => fetch(&COLLECTION, load_collection()).await.is_some(),
        SplitGroup::Collections => fetch(&COLLECTIONS, load_collections()).await.is_some(),
        SplitGroup::Desk => fetch(&DESK, load_desk()).await.is_some(),
        SplitGroup::Editor => fetch(&EDITOR, load_editor()).await.is_some(),
        SplitGroup::Legal => fetch(&LEGAL, load_legal()).await.is_some(),
        SplitGroup::ModeratorReview => fetch(&MODERATOR_REVIEW, load_moderator_review())
            .await
            .is_some(),
        SplitGroup::Notifications => fetch(&NOTIFICATIONS, load_notifications()).await.is_some(),
        SplitGroup::Profile => fetch(&PROFILE, load_profile()).await.is_some(),
    }
}

/// A notice above the server's content, which nothing else will hydrate.
#[cfg(feature = "hydrate")]
pub(crate) fn offer_reload() {
    use wasm_bindgen::JsCast;
    let Some(main) = document().get_element_by_id("noi-dung") else {
        return;
    };
    let Some(slot) = document()
        .create_element("div")
        .ok()
        .and_then(|slot| slot.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    if main.prepend_with_node_1(&slot).is_ok() {
        leptos::mount::mount_to(slot, || {
            view! {
                <crate::ui::empty_state::ReadFailure inline=true message=LOAD_FAILED
                    retry=Callback::new(|()| { let _ = window().location().reload(); }) />
            }
        })
        .forget();
    }
}
