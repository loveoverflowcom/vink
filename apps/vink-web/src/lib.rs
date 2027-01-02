//! One Leptos router for the standalone browser app and the pre-cutover SSR host.
//! The CSR bundle mounts on a static document. The legacy browser entry hydrates an SSR body.

// Composition slots increase the hydration type depth without changing runtime state.
#![recursion_limit = "256"]

mod account;
pub mod api;
pub mod appearance;
pub mod author_works;
pub mod contract;
pub mod desk_state;
pub mod discovery;
pub mod discussion_reads;
pub mod discussion_state;
pub mod document;
pub mod draft_list;
pub mod editor;
pub mod endorsement_state;
pub mod follow_state;
pub mod freshness;
pub mod image_upload;
#[cfg(test)]
mod levels;
pub mod navigation;
mod notifications;
mod pages;
#[cfg(any(feature = "browser", test))]
mod profile_return;
pub mod public_list;
pub mod public_persistence;
pub mod public_reads;
pub mod public_snapshot;
pub(crate) mod public_transport;
pub mod publication_state;
pub mod read_cache;
pub mod read_events;
pub mod read_lifecycle;
mod reading_language;
pub mod routes;
pub mod saved_state;
pub mod search;
#[cfg(feature = "ssr")]
pub mod server;
pub mod session;
mod shell;
mod sketches;
pub mod tag_state;
pub mod ui;
pub mod work_view;

use leptos::prelude::*;
#[cfg(not(feature = "csr"))]
use leptos_meta::MetaTags;
use leptos_meta::provide_meta_context;
use leptos_router::components::{Route, Router, Routes};
use leptos_router::{SsrMode, path};

use pages::{DraftEditor, Home, NotFound, Reader, TagDetail};
use shell::AdaptiveShell;

#[cfg(all(feature = "wasm-split", target_family = "wasm"))]
mod split_routes;
#[cfg(all(feature = "wasm-split", target_family = "wasm"))]
use split_routes as route_views;
#[cfg(not(all(feature = "wasm-split", target_family = "wasm")))]
mod route_views {
    pub(super) use crate::notifications::CommentDecisionPage as decision;
    pub(super) use crate::notifications::EndorsersPage as endorsers;
    pub(super) use crate::notifications::InboxPage as inbox;
    pub(super) use crate::pages::DeskIndex as desk;
    pub(super) use crate::pages::collections::CollectionPage as collection;
    pub(super) use crate::pages::collections::owner::DeskCollections as collections;
    pub(super) use crate::pages::draft_read::DraftReadPage as draft_read;
    pub(super) use crate::pages::follow::FollowersList as followers;
    pub(super) use crate::pages::follow::FollowingList as following;
    pub(super) use crate::pages::handle::Author as author;
    pub(super) use crate::pages::legal::PrivacyPolicy as privacy_policy;
    pub(super) use crate::pages::legal::Terms as terms;
    pub(super) use crate::pages::me::AccountDeletionRoute as account_deletion;
    pub(super) use crate::pages::me::AccountManagementRoute as account_management;
    pub(super) use crate::pages::me::Me as account;
    pub(super) use crate::pages::me::SavedPage as saved_list;
    pub(super) use crate::pages::me::SettingsPage as settings;
    pub(super) use crate::pages::moderation::ReviewCase as review_case;
    pub(super) use crate::pages::moderation::ReviewQueue as review_queue;
    pub(super) use crate::pages::profile::EditProfile as edit_profile;
    pub(super) use crate::pages::profile::ProfilePrivacy as privacy;
    pub(super) use crate::pages::saved_profile::SavedProfile as saved;
    pub(super) use crate::pages::sketch::SketchPage as sketch;
    pub(super) use crate::pages::sketch_list::SketchList as sketch_list;
    pub(super) use crate::pages::submitted_revision::SubmittedRevisionPage as submitted;
}

// The OCI build pins SSR and hydrated views to the same public asset namespace.
// Static groups (`/pkg/<group>/…`) use their content-addressed namespace instead (#491).
fn asset_url(path: &str) -> String {
    content_url(
        option_env!("VINK_ASSET_PREFIX").unwrap_or(""),
        option_env!("VINK_STATIC_DIGESTS").unwrap_or(""),
        path,
    )
}

fn content_url(prefix: &str, digests: &str, path: &str) -> String {
    if let Some(rest) = path.strip_prefix("/pkg/")
        && let Some((group, _)) = rest.split_once('/')
        && let Some(digest) = digests
            .split_ascii_whitespace()
            .find_map(|pair| pair.strip_prefix(group)?.strip_prefix('='))
    {
        return format!("/_h/{digest}/{rest}");
    }
    format!("{prefix}{path}")
}

// An SSR document can be at an earlier history entry when hydration starts.
// Identify its route without reflecting the requested path, query or retired Handle into HTML.
#[cfg(not(feature = "csr"))]
fn route_fingerprint(path: &str, query: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(path.as_bytes());
    hash.update([0]);
    hash.update(query.as_bytes());
    hash.finalize()[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// HTML document around the app, rendered on the server only.
#[cfg(not(feature = "csr"))]
pub fn shell(options: LeptosOptions) -> impl IntoView {
    let fixture = api::local_discussion_fixture_scope();
    let rendered_route = use_context::<leptos_router::location::RequestUrl>()
        .and_then(|request| request.parse().ok())
        .map(|url| route_fingerprint(url.path(), url.search()));
    view! {
        <!DOCTYPE html>
        <html lang="vi" data-rendered-route=rendered_route>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <meta name="color-scheme" content="light dark" />
                {appearance::browser_bar("light", vink_ui::ColorRole::BgPage.light().css())}
                {appearance::browser_bar("dark", vink_ui::ColorRole::BgPage.dark().css())}
                {fixture.map(|scope| view! { <meta name="vink-local-discussion-fixture" content=scope /> })}
                {api::password_recovery_open().then(||view! { <meta name="vink-password-recovery" content="open"/> })}
                {api::sign_in_open().then(|| view! { <meta name="vink-sign-in" content="open" /> })}
                {api::reputation_reads_enabled().then(|| view! { <meta name="vink-reputation-reads" content="enabled" /> })}
                {api::following_feed_enabled().then(|| view! { <meta name="vink-following-feed" content="enabled" /> })}
                {api::legal_pages_open().then(|| view! { <meta name="vink-legal-draft" content="enabled" /> })}
                {api::work_images_enabled().then(|| view! { <meta name="vink-work-images" content="enabled" /> })}
                <link rel="icon" type="image/png" sizes="96x96" href="/pkg/brand/quote-badge-96.png" />
                <link id="vink-favicon" rel="icon" type="image/svg+xml" sizes="any" href=asset_url("/pkg/brand/quote-mark-light.svg") />
                <link rel="apple-touch-icon" sizes="180x180" href=asset_url("/pkg/brand/quote-tile-180.png") />
                <link id="vink-manifest" rel="manifest" href=asset_url("/pkg/brand/quote-manifest-light.webmanifest") />
                <script inner_html=appearance::BOOTSTRAP></script>
                <link as="image" rel="preload" href=asset_url("/pkg/brand/quote-mark-light.svg") type="image/svg+xml" />
                <link as="image" rel="preload" href=asset_url("/pkg/brand/quote-mark-dark.svg") type="image/svg+xml" />
                // The server's text paints as soon as this stylesheet arrives (#490). On a slow phone
                // every other early download shares its bandwidth, so fonts are left to CSS discovery
                // (`font-display: swap`) and `defer` gives the JS and WASM hints a low priority.
                <link rel="stylesheet" href=asset_url("/pkg/vink.css?brand=quote") />
                <HydrationScripts options root=option_env!("VINK_ASSET_PREFIX").unwrap_or("").to_string() defer=true />
                <MetaTags />
            </head>
            <body class="m-0 flex min-h-screen flex-col">
                <App />
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    let visible = vink_ui::document_visibility();
    vink_ui::provide_motion_activity(visible);
    vink_patterns::provide_display_clock(visible);
    #[cfg(feature = "hydrate")]
    mark_hydrated();
    navigation::NavigationGuard::provide();
    view! {
        <leptos_meta::Title formatter=format_page_title />
        <Router>
            <Chrome />
        </Router>
    }
}

// leptos_meta 0.8.7 writes the server title directly into HTML. The browser setter
// takes plain text, so it must receive the original title during and after hydration.
fn format_page_title(title: String) -> String {
    #[cfg(feature = "ssr")]
    {
        html_escape::encode_text(&title).into_owned()
    }
    #[cfg(not(feature = "ssr"))]
    {
        title
    }
}

/// Everything inside the router. Connects the shared [`navigation::NavigationGuard`], which
/// links, back/forward and later navigation surfaces consult before leaving unconfirmed text.
#[component]
fn Chrome() -> impl IntoView {
    navigation::use_navigation_guard().connect_router();
    #[cfg(feature = "browser")]
    {
        use crate::profile_return::mount_profile_navigation;
        Effect::new(move |_| mount_profile_navigation());
    }
    view! {
        <AdaptiveShell>
            <main id="noi-dung" class="vk-main w-full [margin:0_auto]" tabindex="-1">
                <Routes fallback=NotFound>
                    <Route path=path!("/") view=Home ssr=SsrMode::Async />
                    <Route path=path!("/tags/:tagId/:slug") view=pages::PublicTagDetail ssr=SsrMode::Async />
                    <Route path=path!("/the/:slug") view=TagDetail ssr=SsrMode::Async />
                    <Route path=path!("/w/:id") view=Reader ssr=SsrMode::Async />
                    <Route path=path!("/w/:id/:slug") view=Reader ssr=SsrMode::Async />
                    <Route path=path!("/tac-pham/:id") view=Reader ssr=SsrMode::Async />
                    <Route path=path!("/sketches") view=route_views::sketch_list ssr=SsrMode::Async />
                    <Route path=path!("/sketches/:id") view=route_views::sketch ssr=SsrMode::Async />
                    <Route path=path!("/sketches/:id/:slug") view=route_views::sketch ssr=SsrMode::Async />
                    <Route path=path!("/collections/:id") view=route_views::collection ssr=SsrMode::Async />
                    <Route path=path!("/collections/:id/:slug") view=route_views::collection ssr=SsrMode::Async />
                    <Route path=path!("/bo-suu-tap/:id") view=route_views::collection ssr=SsrMode::Async />
                    <Route path=path!("/desk/collections") view=route_views::collections />
                    <Route path=path!("/desk") view=route_views::desk />
                    <Route path=path!("/desk/:id") view=DraftEditor />
                    // PUB-SUBMITTED-READ-01 (#1002): private, browser-read; never SsrMode::Async.
                    <Route path=path!("/desk/:id/revisions/:revision") view=route_views::submitted />
                    // #1153: the author's private read of a draft; browser-read like the above.
                    <Route path=path!("/desk/:id/read") view=route_views::draft_read />
                    // #1298: private and browser-read; without the right both are a not-found page.
                    <Route path=path!("/moderation") view=route_views::review_queue />
                    <Route path=path!("/moderation/cases/:id") view=route_views::review_case />
                    <Route path=path!("/notifications") view=route_views::inbox />
                    <Route path=path!("/notifications/comments/:id/:version") view=route_views::decision />
                    <Route path=path!("/notifications/works/:id/endorsers/:revision") view=route_views::endorsers />
                    <Route path=path!("/me") view=route_views::account />
                    <Route path=path!("/me/saved") view=route_views::saved_list />
                    <Route path=path!("/me/edit") view=route_views::edit_profile />
                    <Route path=path!("/settings") view=route_views::settings />
                    <Route path=path!("/settings/account") view=route_views::account_management />
                    <Route path=path!("/settings/account/delete") view=route_views::account_deletion />
                    <Route path=path!("/settings/privacy") view=route_views::privacy />
                    <Route path=path!("/privacy") view=route_views::privacy_policy ssr=SsrMode::Async />
                    <Route path=path!("/terms") view=route_views::terms ssr=SsrMode::Async />
                    <Route path=path!("/:author") view=route_views::author ssr=SsrMode::Async />
                    <Route path=path!("/:author/followers") view=route_views::followers ssr=SsrMode::Async />
                    <Route path=path!("/:author/nguoi-theo-doi") view=route_views::followers ssr=SsrMode::Async />
                    <Route path=path!("/:author/following") view=route_views::following ssr=SsrMode::Async />
                    <Route path=path!("/:author/dang-theo-doi") view=route_views::following ssr=SsrMode::Async />
                    <Route path=path!("/:author/da-luu") view=route_views::saved ssr=SsrMode::Async />
                </Routes>
            </main>
        </AdaptiveShell>
    }
}

/// Absolute URL on the public origin, for canonical links.
pub(crate) fn canonical_url(path: &str) -> String {
    #[cfg(feature = "ssr")]
    let origin = use_context::<server::SiteOrigin>()
        .map(|origin| origin.0)
        .unwrap_or_default();
    #[cfg(not(feature = "ssr"))]
    let origin = browser_origin();
    format!("{origin}{path}")
}

#[cfg(not(feature = "ssr"))]
fn browser_origin() -> String {
    #[cfg(feature = "browser")]
    {
        window().location().origin().unwrap_or_default()
    }
    #[cfg(not(feature = "browser"))]
    {
        String::new()
    }
}

/// Sets `data-hydrated` on `<html>` once the browser app is live (used by browser checks).
#[cfg(feature = "hydrate")]
fn mark_hydrated() {
    Effect::new(|_| {
        if let Some(root) = document().document_element() {
            let _ = root.set_attribute("data-hydrated", "true");
        }
    });
}

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    if !document_matches_entry() {
        return;
    }
    console_error_panic_hook::set_once();
    #[cfg(all(feature = "wasm-split", target_family = "wasm"))]
    if let Some(group) = window()
        .location()
        .pathname()
        .ok()
        .and_then(|path| routes::split_group(&path))
    {
        wasm_bindgen_futures::spawn_local(hydrate_split_route(group));
        return;
    }
    leptos::mount::hydrate_body(App);
}

/// Hydration walks the server's HTML, so the route's own code must be here first (#490). Without
/// it the page stays as the server sent it: text and links work, and a retry is offered.
#[cfg(all(feature = "wasm-split", feature = "hydrate", target_family = "wasm"))]
async fn hydrate_split_route(group: routes::SplitGroup) {
    if split_routes::preload(group).await {
        // Back or Forward can reach another entry of this document while the code loads.
        if document_matches_entry() {
            leptos::mount::hydrate_body(App);
        }
    } else {
        split_routes::offer_reload();
    }
}

#[cfg(feature = "hydrate")]
fn document_matches_entry() -> bool {
    let location = window().location();
    let (Ok(path), Ok(query)) = (location.pathname(), location.search()) else {
        return true;
    };
    crate::profile_return::can_hydrate_current_entry(&route_fingerprint(
        &path,
        query.strip_prefix('?').unwrap_or(&query),
    ))
}

/// A static document has no server-rendered nodes or hydration payload.
#[cfg(feature = "csr")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn mount() {
    // Before the first reactive render, release the verified pre-JS head to leptos_meta.
    for selector in ["link[data-vink-document]", "meta[data-vink-document]"] {
        while let Ok(Some(node)) = document().query_selector(selector) {
            node.remove();
        }
    }
    console_error_panic_hook::set_once();
    let language = reading_language::browser::bootstrap();
    leptos::mount::mount_to_body(move || {
        if let Some(language) = language {
            provide_context(RwSignal::new(language));
        }
        App()
    });
}

#[cfg(test)]
mod asset_url_tests {
    use super::content_url;

    #[test]
    fn static_groups_leave_the_release_namespace_only_when_their_digest_is_known() {
        let digests = "brand=aa empty=bb fonts=cc";
        let prefix = "/_v/0123";
        assert_eq!(
            content_url(prefix, digests, "/pkg/fonts/literata-variable.woff2"),
            "/_h/cc/fonts/literata-variable.woff2"
        );
        assert_eq!(
            content_url(prefix, digests, "/pkg/brand/quote-mark-light.svg"),
            "/_h/aa/brand/quote-mark-light.svg"
        );
        // Release-bound outputs and unknown groups keep the release namespace.
        assert_eq!(
            content_url(prefix, digests, "/pkg/vink.css?brand=quote"),
            "/_v/0123/pkg/vink.css?brand=quote"
        );
        assert_eq!(
            content_url(prefix, "brandx=dd", "/pkg/brand/a.svg"),
            "/_v/0123/pkg/brand/a.svg"
        );
        // Development builds have neither map nor prefix.
        assert_eq!(
            content_url("", "", "/pkg/empty/a.webp"),
            "/pkg/empty/a.webp"
        );
    }
}

/// Unit tests build with `ssr` only (`cargo xtask verify unit web`). A test in a module that exists
/// only in the browser compiles nowhere, and the lane still passes.
#[cfg(test)]
mod browser_only_modules {
    use std::path::{Path, PathBuf};

    fn sources(path: &Path, found: &mut Vec<PathBuf>) {
        if path.is_dir() {
            for entry in std::fs::read_dir(path).unwrap() {
                sources(&entry.unwrap().path(), found);
            }
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path.to_owned());
        }
    }

    /// The names declared right under a `cfg` for one of the browser features.
    fn declared(source: &str) -> impl Iterator<Item = &str> {
        const ONLY: [&str; 3] = ["browser", "csr", "hydrate"];
        let lines = || source.lines().map(str::trim);
        lines().zip(lines().skip(1)).filter_map(|(cfg, item)| {
            let feature = cfg
                .strip_prefix("#[cfg(feature = \"")?
                .strip_suffix("\")]")?;
            let (_, name) = item.strip_suffix(';')?.rsplit_once("mod ")?;
            ONLY.contains(&feature).then_some(name)
        })
    }

    #[test]
    fn hold_no_unit_test() {
        let mut all = Vec::new();
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        let (mut modules, mut unseen) = (0, Vec::new());
        for file in &all {
            let children = match file.file_name().unwrap().to_str().unwrap() {
                "lib.rs" | "mod.rs" => file.parent().unwrap().to_owned(),
                _ => file.with_extension(""),
            };
            for name in declared(&std::fs::read_to_string(file).unwrap()) {
                modules += 1;
                let mut owned = Vec::new();
                for path in [children.join(name), children.join(format!("{name}.rs"))] {
                    if path.exists() {
                        sources(&path, &mut owned);
                    }
                }
                assert!(!owned.is_empty(), "{name} declared in {}", file.display());
                owned.retain(|path| std::fs::read_to_string(path).unwrap().contains("#[test]"));
                unseen.extend(owned);
            }
        }
        assert!(modules > 0, "the scan finds the browser-only modules");
        assert!(unseen.is_empty(), "these tests never run: {unseen:#?}");
    }
}
