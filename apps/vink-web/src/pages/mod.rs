mod author_discovery;
pub(crate) mod collections;
mod desk;
mod desk_return;
pub(crate) mod desk_review;
mod discovery;
pub(crate) mod draft_read;
mod work_deletion;
pub use discovery::{Home, PublicTagDetail, TagDetail};
mod discussion;
mod endorsement;
pub(crate) mod follow;
pub(crate) mod handle;
pub(crate) mod legal;
#[cfg(test)]
mod levels;
pub(crate) mod me;
mod metadata;
pub(crate) mod moderation;
pub(crate) mod profile;
pub(crate) mod publication;
mod reader_images;
mod reader_outline;
mod reputation;
mod save_status;
pub(crate) mod saved_profile;
mod saved_work;
pub(crate) mod submitted_revision;
pub(crate) mod work_info;

#[cfg(all(feature = "wasm-split", feature = "csr", target_family = "wasm"))]
pub(crate) use author_discovery::{AuthorSearchRead, author_search_content};
#[cfg(all(feature = "wasm-split", target_family = "wasm"))]
pub(crate) use desk::desk_opening;
pub use desk::{DeskIndex, DraftEditor};
#[cfg(all(feature = "wasm-split", target_family = "wasm"))]
pub(crate) use desk::{DraftResource, draft_editor_content};
pub(crate) use desk_return::DeskReturn;
#[cfg(all(feature = "wasm-split", feature = "csr", target_family = "wasm"))]
pub(crate) use discovery::ranking_content;

use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_params_map;
use metadata::{PublicHead, StructuredData};

use crate::api::{self, LoadError};
use crate::canonical_url;
use crate::contract::Publication;
use crate::document::ReadingDocument;
use crate::public_reads;
use crate::reading_language::{self, CopyKey, Language};
use crate::ui::{adapters, empty_state::NotFoundContent, patterns::ReaderHeader};
use vink_ui::{
    Heading, HeadingLevel, Icon, IconName, InlineNotice, PanelContent, PanelKind, ProblemKind,
    RecoveryAction, RecoveryIntent, StatePanel, Text, TextTone, Tone, TypeRole,
};

const READER_PAGE_CLASS: &str = "vk-reader-page mx-auto mb-0 [max-inline-size:var(--reader-width,var(--vk-measure))] [margin-block-start:var(--vk-space-4)] [@media(max-width:759px)]:[margin-block-start:min(var(--vk-space-4),16px)]";

/// End-of-work boundary: a hairline divider (the design system's allowed separator), not a card.
const READER_FOOTER_CLASS: &str = "vk-reader-footer grid min-w-0 gap-vk-4 [margin-block-start:var(--vk-space-8)] [padding-block-start:var(--vk-space-4)] [border-block-start:1px_solid_var(--vk-outline-variant)] [@media(max-width:759px)]:[margin-block-start:min(var(--vk-space-6),24px)]";
const READER_FRESHNESS_NOTICE_CLASS: &str = "[margin-block:calc(-1*var(--vk-space-2))_var(--vk-space-6)] [@media(max-width:759px)]:[margin-block:-8px_min(var(--vk-space-6),24px)]";

/// HTTP status for the server response; a no-op in the browser.
#[derive(Clone)]
pub(crate) struct ResponseStatus(#[cfg(feature = "ssr")] Option<leptos_axum::ResponseOptions>);

impl ResponseStatus {
    /// Must be called synchronously in a component body, where the request context exists.
    pub(crate) fn capture() -> Self {
        Self(
            #[cfg(feature = "ssr")]
            use_context::<leptos_axum::ResponseOptions>(),
        )
    }

    fn set(&self, _code: u16) {
        #[cfg(feature = "ssr")]
        if let (Some(options), Ok(code)) = (&self.0, http::StatusCode::from_u16(_code)) {
            options.set_status(code);
        }
    }
    fn redirect(&self, _href: &str) {
        #[cfg(feature = "ssr")]
        if let Some(options) = &self.0
            && let Ok(location) = http::HeaderValue::from_str(_href)
        {
            options.set_status(http::StatusCode::PERMANENT_REDIRECT);
            options.insert_header(http::header::LOCATION, location);
        }
    }

    pub(crate) fn set_no_store(&self) {
        #[cfg(feature = "ssr")]
        if let Some(options) = &self.0 {
            options.insert_header(
                http::header::CACHE_CONTROL,
                http::HeaderValue::from_static("no-store"),
            );
        }
    }

    pub(crate) fn set_private_headers(&self) {
        #[cfg(feature = "ssr")]
        if let Some(options) = &self.0 {
            options.insert_header(
                http::header::CACHE_CONTROL,
                http::HeaderValue::from_static("no-store"),
            );
            options.insert_header(
                http::header::HeaderName::from_static("x-robots-tag"),
                http::HeaderValue::from_static(crate::routes::PRIVATE_ROBOTS_CONTENT),
            );
        }
    }
}

#[component]
pub fn Reader() -> impl IntoView {
    // Native Back may reuse an HTML response without validating its bylines.
    // The public API keeps its conditional reads and tab cache.
    ResponseStatus::capture().set_no_store();
    let params = use_params_map();
    let work_id = Memo::new(move |_| params.read().get("id").unwrap_or_default());
    view! { <For each=move || vec![work_id.get()] key=|id| id.clone()
    children=move |id| view! { <ReaderScope id /> } /> }
}

#[component]
fn ReaderScope(id: String) -> impl IntoView {
    let work_id = Memo::new(move |_| id.clone());
    let context = discovery::reader_context();
    let return_href = Memo::new(move |_| context.get().href(Some(&work_id.get())));
    let reader = public_reads::reader_resource(work_id);
    let status = ResponseStatus::capture();
    view! {
        <Suspense fallback=|| view! {
            <crate::ui::PendingRead
                label=TextProp::from(move || reading_language::copy(CopyKey::ReaderLoading).to_owned())
                slow_label=TextProp::from(move || reading_language::current().copy(CopyKey::ReaderSlow).to_owned())
                lang=Signal::derive(reading_language::current_code)
                shape=vink_ui::SkeletonShape::Text { lines: 6 } />
        }>
            {move || {
                let status = status.clone();
                Suspend::new(async move {
                    match reader.await {
                        Ok(reader) => {
                            if !matches!(reader, crate::contract::ReaderResponse::Published(_)) {
                                status.set(200);
                            }
                            view! { <ReaderLoaded initial=reader return_href=return_href.get_untracked() /> }.into_any()
                        }
                        Err(LoadError::NotFound) => {
                            status.set(404);
                            view! { <Meta name="robots" content="noindex" />
                                <NotFoundContent return_href=return_href.get_untracked() reader_copy=true /> }.into_any()
                        }
                        Err(_) => {
                            status.set(503);
                            view! {
                                <Title text=move || format!("{} — Vink", reading_language::current().copy(CopyKey::ReaderErrorTitle)) />
                                <Meta name="robots" content="noindex" />
                                <Unavailable return_href=return_href.get_untracked() heading=HeadingLevel::H1
                                    on_retry=Some(Callback::new(move |()| reader.refetch())) />
                            }.into_any()
                        }
                    }
                })
            }}
        </Suspense>
    }
}

/// Control transitions replace the whole private-safe projection; publication changes keep
/// the mounted reading/composer owner until the reader explicitly applies the new revision.
#[component]
fn ReaderLoaded(initial: crate::contract::ReaderResponse, return_href: String) -> impl IntoView {
    use crate::contract::ReaderResponse;
    let id = match &initial {
        ReaderResponse::Published(p) => p.work_id.clone(),
        ReaderResponse::Hidden { work_id }
        | ReaderResponse::ReviewWithdrawn { work_id, .. }
        | ReaderResponse::AuthorDeleted { work_id } => work_id.clone(),
    };
    let live = public_reads::follow_reader(id, initial.clone());
    let data = live.data;
    let removed = live.removed;
    let rejected = live.rejected;
    // OQ-3A: only an intentional open whose initial settled authority was Published may count;
    // leaving Published (Hidden / ReviewWithdrawn / Removed / Rejected) permanently disarms it.
    let visit_eligible = RwSignal::new(matches!(initial, ReaderResponse::Published(_)));
    // Published revision identity is deliberately absent: background updates cannot remount
    // the article, endorsement state or composer and cannot replace a text selection.
    let control = Memo::new(move |_| {
        if removed.get() {
            return (3, None);
        }
        if rejected.get().is_some() {
            return (4, None);
        }
        match data.get() {
            ReaderResponse::Published(_) => (0, None),
            ReaderResponse::Hidden { work_id } => (1, Some((work_id, None))),
            ReaderResponse::AuthorDeleted { work_id } => (5, Some((work_id, None))),
            ReaderResponse::ReviewWithdrawn {
                work_id,
                author_name,
                account_kind,
            } => (2, Some((work_id, Some((author_name, account_kind))))),
        }
    });
    Effect::new(move |_| {
        let (kind, _) = control.get();
        if kind != 0 && visit_eligible.get_untracked() {
            visit_eligible.set(false);
        }
    });
    move || {
        let (kind, replacement) = control.get();
        match kind {
            0 => {
                let ReaderResponse::Published(publication) = data.get_untracked() else {
                    unreachable!()
                };
                let fallback = publication.clone();
                let publication_live = public_reads::Live {
                    data: Signal::derive(move || match data.get() {
                        ReaderResponse::Published(p) => p,
                        _ => fallback.clone(),
                    }),
                    cached_unverified: live.cached_unverified,
                    refreshing: live.refreshing,
                    failed: live.failed,
                    removed: live.removed,
                    rejected: live.rejected,
                    key: live.key.clone(),
                };
                view! { <PublicationView publication live=publication_live visit_eligible /> }
                    .into_any()
            }
            1 | 2 | 5 => {
                let (work_id, attribution) = replacement.unwrap();
                let deleted = kind == 5;
                view! { <ReplacementView work_id attribution deleted return_href=return_href.clone() /> }
                    .into_any()
            }
            3 => view! { <Meta name="robots" content="noindex" />
            <NotFoundContent return_href=return_href.clone() reader_copy=true /> }
            .into_any(),
            _ => view! { <Meta name="robots" content="noindex" />
            <Unavailable return_href=return_href.clone() /> }
            .into_any(),
        }
    }
}

#[component]
fn PublicationView(
    publication: Publication,
    live: public_reads::Live<Publication>,
    visit_eligible: RwSignal<bool>,
) -> impl IntoView {
    let latest = live.data;
    #[cfg(not(feature = "browser"))]
    let _ = visit_eligible;
    let shown = RwSignal::new(publication);
    #[cfg(feature = "browser")]
    {
        crate::work_view::track_publication_visit(shown, visit_eligible);
        saved_profile::record_visit(shown, visit_eligible, live.cached_unverified, live.failed);
    }
    let update = Memo::new(move |_| {
        latest.with(|l| {
            shown.with(|s| {
                l.revision_id != s.revision_id
                    || l.title != s.title
                    || l.document != s.document
                    || l.images != s.images
                    || l.tags != s.tags
                    || l.child_tags != s.child_tags
            })
        })
    });
    move || view! { <PublicationContent publication=shown.get() live=live.clone() update shown /> }
}

/// O-17@r2: the old URL after a moderator or admin rejected the public revision. Only the
/// author's display name, the fixed line and the eligible discussion; never body, title, tags,
/// description or canonical metadata of the removed revision.
#[component]
fn ReplacementView(
    work_id: String,
    attribution: Option<(String, Option<crate::contract::AccountKind>)>,
    deleted: bool,
    return_href: String,
) -> impl IntoView {
    let context = discovery::reader_context();
    // The replacement keeps eligible comments and their public summaries. Its discussion
    // only renders confirmed counts and never exposes endorsement write controls.
    endorsement::Endorsements::provide(work_id.clone(), Callback::new(|()| {}));
    let (badge_key, notice_key, detail_key, state, test_id) = match (deleted, attribution.is_some())
    {
        (true, _) => (
            CopyKey::ReaderDeletedBadge,
            CopyKey::ReaderDeletedTitle,
            CopyKey::ReaderDeletedDetail,
            "author-deleted",
            "reader-author-deleted",
        ),
        (false, false) => (
            CopyKey::ReaderHiddenBadge,
            CopyKey::ReaderHiddenTitle,
            CopyKey::ReaderHiddenDetail,
            "hidden",
            "reader-hidden",
        ),
        (false, true) => (
            CopyKey::ReaderWithdrawnBadge,
            CopyKey::ReaderWithdrawnTitle,
            CopyKey::ReaderWithdrawnDetail,
            "review-withdrawn",
            "reader-review-withdrawn",
        ),
    };
    let ui_lang = Signal::derive(reading_language::current_code);
    view! {
        <Title text=move || format!("{} — Vink", reading_language::copy(notice_key)) />
        <Meta name="robots" content="noindex" />
        <div id="reader" class=READER_PAGE_CLASS data-state=state data-nosnippet="">
            <vink_ui::Link attr:id="reader-return" attr:lang=move || ui_lang.get() variant=vink_ui::LinkVariant::Standalone href=return_href>
                <Icon name=IconName::ArrowBack /> <span data-nosnippet="">{move || {
                    let key = if context.get().query.q.is_empty() { CopyKey::NavExplore } else { CopyKey::NavResults };
                    reading_language::copy(key)
                }}</span>
            </vink_ui::Link>
            <article id="reader-paper" class="vk-reader vk-reader--replacement min-w-0 rounded-vk-xl bg-vk-surface-container-low p-[20px] [&_p]:m-0" data-testid=test_id>
                <header id="reader-header" class="vk-reader__header mb-0 grid justify-items-start gap-vk-3" lang=move || ui_lang.get()>
                    <p class="vk-reader-replacement-badge inline-flex items-center gap-[6px] py-[4px] px-[12px] rounded-vk-full bg-vk-surface-container-high text-vk-on-surface-variant text-[length:var(--vk-type-caption-size)] font-vk-role-label">
                        <Icon name=IconName::VisibilityOff size=vink_ui::IconSize::Small />
                        <span>{move || reading_language::copy(badge_key)}</span>
                    </p>
                    {attribution.map(|(name, kind)| {
                        let bot = kind == Some(crate::contract::AccountKind::Bot) && !name.trim().is_empty();
                        view! {
                            <div class="flex min-w-0 flex-wrap items-center gap-vk-2 wrap-anywhere">
                                <Text attr:lang="vi" role=TypeRole::Caption tone=TextTone::Muted>{name}</Text>
                                {bot.then(|| view! { <vink_ui::BotBadge /> })}
                            </div>
                        }
                    })}
                    <Heading level=HeadingLevel::H1 role=TypeRole::Title>
                        {move || reading_language::copy(notice_key)}
                    </Heading>
                    <p class="vk-muted">{move || reading_language::copy(detail_key)}</p>
                </header>
            </article>
            <discussion::ReaderDiscussion work_id=work_id read_only=true />
        </div>
    }
}

#[component]
fn PublicationContent(
    publication: Publication,
    live: public_reads::Live<Publication>,
    update: Memo<bool>,
    shown: RwSignal<Publication>,
) -> impl IntoView {
    let latest = live.data;
    let failed = live.failed;
    let refreshing = live.refreshing;
    let cached = live.cached_unverified;
    let is_bot =
        Memo::new(move |_| latest.with(|p| adapters::work_bot(p.author.as_ref(), cached.get())));
    let author = Memo::new(move |_| latest.with(|p| adapters::publication_author(p, cached.get())));
    let context = discovery::reader_context();
    let id = publication.work_id.clone();
    let return_href = Memo::new(move |_| context.get().href(Some(&id)));
    let mut document = ReadingDocument::new(&publication.document);
    let mut description = document.description();
    if description.is_empty() {
        description.clone_from(&publication.title);
    }
    // The opening H1 leads the header; a later H1 keeps its place in the author's text.
    let title_id = document.take_leading_title();
    let title_in_body = document.title_in_body();
    let outline = reader_outline::Contents::new(document.sections(), "reader-header");
    reader_images::place(&mut document, &publication, &live);
    let body = document.render(&publication.title);
    let canonical = canonical_url(
        &crate::routes::Page::Work.href(&publication.work_id, Some(&publication.title)),
    );
    let creative_work = serde_json::json!({
        "@context": "https://schema.org", "@type": "CreativeWork",
        "name": publication.title, "url": canonical, "description": description,
    });
    // Identity follows the same revalidated byline as the displayed work.
    let share_title = publication.title.clone();
    let metadata = move || {
        if cached.get() || failed.get() || update.get() {
            // The reading buffer can stay on screen while authority is unavailable or
            // a newer revision awaits the reader. Only advertise a verified revision.
            return view! { <Title text="Tác phẩm — Vink" /><Meta name="robots" content="noindex" /> }.into_any();
        }
        let mut work = creative_work.clone();
        let page_title = author.with(|byline| {
            metadata::work_title(
                &mut work,
                &share_title,
                &byline.name,
                byline.neutral,
                is_bot.get(),
            )
        });
        view! {
            <Title text=page_title />
            <PublicHead title=share_title.clone() description=description.clone() canonical=canonical.clone() kind="article" />
            <StructuredData value=work />
        }.into_any()
    };
    let discussion_work = publication.work_id.clone();
    // LVE #73: one endorsement state per shown revision; a newer revision reported by the
    // server asks READ-02 to revalidate, which then offers “Xem bản mới”.
    let on_superseded = {
        let live = live.clone();
        Callback::new(move |()| live.refresh())
    };
    endorsement::Endorsements::provide(publication.work_id.clone(), on_superseded);
    // One sign-in dialog for the composers (#328) and “Lưu” (#388); it returns to its caller.
    let reader_auth = discussion::ReaderAuth::provide();
    // Discussion owns comment-mode state and CAS writes; the header menu only reads/triggers it.
    let discussion_mode = discussion::DiscussionModeSlot::provide();
    let work_summary = api::work_endorsement_resource(publication.work_id.clone());
    let endorsement_title = StoredValue::new(publication.title.clone());
    let endorsement_search = leptos_router::hooks::use_location().search;
    let revision = publication.revision_id.clone();
    let author_menu = view! {
        <ReaderAuthorMenu work_id=publication.work_id.clone() discussion_mode />
    }
    .into_any();
    let ui_lang = Signal::derive(reading_language::current_code);
    view! {
        {metadata}
        <div id="reader" class=READER_PAGE_CLASS>
        <div class="vk-read-bar">
        <vink_ui::Link attr:id="reader-return" attr:lang=move || ui_lang.get() variant=vink_ui::LinkVariant::Standalone href=return_href>
            <Icon name=IconName::ArrowBack /> <span data-nosnippet="">{move || {
                let key = if context.get().query.q.is_empty() { CopyKey::NavExplore } else { CopyKey::NavResults };
                reading_language::copy(key)
            }}</span>
        </vink_ui::Link>
        {outline.toggle()}
        </div>
        <div data-nosnippet="" id="reader-freshness" class="vk-reader-freshness" lang=move || ui_lang.get() data-refreshing=move || refreshing.get().to_string()>
            <Show when=move || cached.get() && !failed.get() && !update.get()>
                <p class=READER_FRESHNESS_NOTICE_CLASS class:vk-muted=true data-testid="reader-cached" role="status">{move || reading_language::copy(CopyKey::ReaderCached)}</p>
            </Show>
            <Show when=move || update.get()>
                <div class=READER_FRESHNESS_NOTICE_CLASS data-testid="reader-update">
                    <InlineNotice tone=Tone::Info title=move || reading_language::copy(CopyKey::ReaderUpdated)
                        message=move || reading_language::copy(CopyKey::ReaderUpdateHint)
                        action=RecoveryAction { intent: RecoveryIntent::Reconcile, label: Language::Vi.copy(CopyKey::ReaderShowUpdate).into() }
                        action_label=move || reading_language::copy(CopyKey::ReaderShowUpdate)
                        on_recover=move |_| {
                            shown.set(latest.get_untracked());
                            focus_recovery("noi-dung");
                        } />
                </div>
            </Show>
            <Show when=move || failed.get() && !update.get()>
                <div class=READER_FRESHNESS_NOTICE_CLASS data-testid="reader-refresh-failed">
                    <InlineNotice tone=Tone::Warning
                        message=move || reading_language::copy(CopyKey::ReaderRefreshError)
                        action=RecoveryAction { intent: RecoveryIntent::Retry, label: Language::Vi.copy(CopyKey::ActionRetry).into() }
                        action_label=move || reading_language::copy(CopyKey::ActionRetry)
                        on_recover={let live = live.clone(); move |_| live.refresh()} />
                </div>
            </Show>
        </div>
        {outline.rail()}
        <article id="reader-paper" class="vk-reader min-w-0" lang="vi" data-revision=publication.revision_id>
            <ReaderHeader title=publication.title is_bot=is_bot author=Signal::from(author) title_id title_in_body byline_action=Some(author_menu) />
            {outline.drawer()}
            {body}
            // #711: the work ends in one footer that owns its tags and Thấm/Lưu, so the
            // header leads straight into the text and Nhận xét starts as a separate surface.
            <footer class=READER_FOOTER_CLASS>
                <discovery::PublicTags tags=publication.tags child_tags=publication.child_tags />
                // SSR resolves the summary before HTML. On a client read, the fallback
                // reserves the pair and the inline affordance inside the same footer group.
                <div data-nosnippet="" id="work-endorsement" tabindex="-1" class="vk-reader-endorsement min-w-0">
                    <Suspense fallback=|| view! {
                        <crate::ui::patterns::ActionPairPlaceholder />
                    }>
                        {move || {
                            let revision = revision.clone();
                            Suspend::new(async move {
                                let summaries = work_summary.await.ok();
                                view! { <endorsement::WorkEndorsement revision_id=revision summaries title=endorsement_title.get_value() search=Signal::from(endorsement_search) /> }
                            })
                        }}
                    </Suspense>
                </div>
            </footer>
        </article>
        <div class="contents" data-nosnippet="">
            <collections::ReaderCollections work=discussion_work.clone() />
            <discussion::ReaderDiscussion work_id=discussion_work />
            <discussion::ReaderAuthDialog host=reader_auth />
        </div>
        </div>
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReaderAuthorIntent {
    Edit,
    ToggleComments,
}

/// Author action menu at the inline-end of the Reader byline row.
/// Renders nothing on SSR, for guests, or for other readers: "Sửa bài viết" appears only after
/// the browser confirms an editable private draft in the current session scope, and
/// "Tắt nhận xét" / "Mở nhận xét" follows `ReaderDiscussion`'s authoritative slot.
#[component]
fn ReaderAuthorMenu(
    work_id: String,
    discussion_mode: discussion::DiscussionModeSlot,
) -> impl IntoView {
    let editable = editable_draft(&work_id);
    let edit_href = StoredValue::new(crate::routes::desk_draft_href(&work_id));
    let navigate = leptos_router::hooks::use_navigate();
    let items = Signal::derive(move || {
        let mut list = Vec::new();
        if editable.get() {
            list.push(
                vink_ui::MenuItem::new("edit", "Sửa bài viết", ReaderAuthorIntent::Edit)
                    .icon(IconName::Edit),
            );
        }
        if discussion_mode.visible.get() {
            let open = discussion_mode.comments_open.get();
            let mut item = vink_ui::MenuItem::new(
                "comments-mode",
                if open {
                    "Tắt nhận xét"
                } else {
                    "Mở nhận xét"
                },
                ReaderAuthorIntent::ToggleComments,
            )
            .icon(if open {
                IconName::LockOutline
            } else {
                IconName::ChatBubbleOutline
            })
            .disabled(discussion_mode.disabled.get());
            if !list.is_empty() {
                item = item.separated();
            }
            list.push(item);
        }
        list
    });
    let on_select = Callback::new(move |intent: ReaderAuthorIntent| match intent {
        ReaderAuthorIntent::Edit => {
            navigate(&edit_href.get_value(), Default::default());
        }
        ReaderAuthorIntent::ToggleComments => {
            if let Some(toggle) = discussion_mode.toggle.get_untracked() {
                toggle.run(());
            }
        }
    });
    view! {
        <Show when=move || !items.with(Vec::is_empty)>
            <vink_ui::Menu
                id="reader-author-menu"
                label="Thao tác khác"
                icon=IconName::MoreHoriz
                items=items
                on_select=on_select
            />
        </Show>
    }
}

fn editable_draft(work_id: &str) -> RwSignal<bool> {
    #[cfg(not(feature = "browser"))]
    let _ = work_id;
    let editable = RwSignal::new(false);
    #[cfg(feature = "browser")]
    {
        let session = crate::account::Session::current();
        let work = StoredValue::new(work_id.to_owned());
        Effect::new(move |_| {
            let scope = session.profile_scope.get();
            editable.set(false);
            let Some(scope) = scope else {
                return;
            };
            let work = work.get_value();
            leptos::task::spawn_local(async move {
                let in_scope = || {
                    session
                        .profile_scope
                        .try_get_untracked()
                        .flatten()
                        .as_deref()
                        == Some(scope.as_str())
                };
                if !in_scope() {
                    return;
                }
                let owned = matches!(
                    api::load_draft(work.clone()).await,
                    Ok(draft) if draft.work_id == work && draft.version >= 1
                );
                if owned && in_scope() {
                    editable.try_set(true);
                }
            });
        });
    }
    editable
}

#[component]
pub(crate) fn Unavailable(
    /// Where to leave to, when the current surface has a distinct destination.
    #[prop(optional, into)]
    return_href: Option<String>,
    #[prop(default = HeadingLevel::H2)] heading: HeadingLevel,
    #[prop(optional_no_strip)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let ready = client_read_action_ready();
    let retrying = RwSignal::new(false);
    let has_return = return_href.is_some();
    let panel = Signal::derive(move || {
        let lang = reading_language::current();
        let message = if has_return {
            lang.copy(CopyKey::ReaderContentError)
        } else {
            lang.copy(CopyKey::ReaderListError)
        };
        PanelContent {
            kind: PanelKind::Error(ProblemKind::Unavailable),
            title: lang.copy(CopyKey::ReaderLoadError).into(),
            message: message.into(),
            actions: vec![],
            code: None,
        }
    });
    view! {
        <div data-nosnippet="" data-testid="public-unavailable" role="alert" lang=reading_language::current_code>
            <StatePanel heading content=panel>
                {on_retry.map(|on_retry| view! {
                    <vink_ui::Button id="retry-public" leading=vink_ui::IconName::Refresh variant=vink_ui::ButtonVariant::Tonal
                        state=Signal::derive(move || {
                            if retrying.get() {
                                vink_ui::ActionState::pending(reading_language::copy(CopyKey::ReaderRefreshing))
                            } else {
                                localized_retry_state(ready.get(), reading_language::current())
                            }
                        })
                        on_press=move |_| {
                            if !retrying.get_untracked() {
                                retrying.set(true);
                                on_retry.run(());
                            }
                        }>{move || reading_language::copy(CopyKey::ActionRetry)}</vink_ui::Button>
                })}
                {return_href.clone().map(|href| {
                    let is_home = href.split('#').next() == Some("/");
                    view! {
                        <vink_ui::Link href variant=vink_ui::LinkVariant::Standalone>{move || match reading_language::current() {
                            Language::Vi => "Về Khám phá",
                            Language::En if is_home => Language::En.copy(CopyKey::NavExplore),
                            Language::En => Language::En.copy(CopyKey::NavBack),
                        }}</vink_ui::Link>
                    }
                })}
            </StatePanel>
        </div>
    }
}

fn client_read_action_ready() -> RwSignal<bool> {
    let ready = RwSignal::new(false);
    #[cfg(feature = "browser")]
    Effect::new(move |_| ready.set(true));
    ready
}

fn read_retry_state(ready: bool) -> vink_ui::ActionState {
    localized_retry_state(ready, Language::Vi)
}

fn localized_retry_state(ready: bool, lang: Language) -> vink_ui::ActionState {
    if ready {
        vink_ui::ActionState::Enabled
    } else {
        vink_ui::ActionState::disabled(lang.copy(CopyKey::ReaderRetryRequiresJs))
    }
}

/// The recovery control can unmount as its state resolves. Focus an enduring field/heading
/// after that render; never scroll a different route in response to a stale frame.
pub(super) fn focus_recovery(id: impl Into<String>) {
    let id = id.into();
    #[cfg(feature = "browser")]
    {
        use wasm_bindgen::JsCast;
        let path = window().location().pathname().ok();
        request_animation_frame(move || {
            if window().location().pathname().ok() == path
                && let Some(element) = document().get_element_by_id(&id)
                && let Ok(element) = element.dyn_into::<web_sys::HtmlElement>()
            {
                let _ = element.focus();
            }
        });
    }
    #[cfg(not(feature = "browser"))]
    let _ = id;
}

#[cfg(feature = "browser")]
use crate::profile_return::{
    clear_profile_return, has_profile_return, profile_return_href, profile_return_work,
};

#[cfg(feature = "browser")]
fn is_primary_link_click(event: &web_sys::MouseEvent) -> bool {
    !event.default_prevented()
        && event.button() == 0
        && !event.meta_key()
        && !event.ctrl_key()
        && !event.alt_key()
        && !event.shift_key()
}

/// Mark only the current history entry. A new tab/modifier click must not move it.
#[cfg(feature = "browser")]
fn remember_public_position(
    event: &web_sys::MouseEvent,
    context: &crate::discovery::ExploreContext,
    work_id: &str,
    navigate: &impl Fn(&str, leptos_router::NavigateOptions),
) -> bool {
    if !is_primary_link_click(event) {
        return false;
    }
    if let Ok(history) = window().history() {
        clear_profile_return();
        // Use the router's replace so its path stack also learns the row fragment. A raw
        // replaceState leaves the prior path in Leptos: Back doesn't pop Reader, so opening
        // that same Reader again may render its tree without pushing its URL.
        navigate(
            &context.href(Some(work_id)),
            leptos_router::NavigateOptions {
                replace: true,
                scroll: false,
                state: leptos_router::location::State::new(history.state().ok()),
                ..Default::default()
            },
        );
        true
    } else {
        false
    }
}

#[cfg(feature = "browser")]
#[derive(Clone, PartialEq, Eq)]
enum ExploreRestore {
    Public,
    Feed {
        ticket: crate::read_lifecycle::ReadTicket<String>,
        anchor: Option<String>,
    },
}

/// Restore a row fragment once for the settled route, not on background list refresh.
#[cfg(feature = "browser")]
fn restore_public_position(stream: NodeRef<leptos::html::Section>, settled: Memo<bool>) {
    let ready = Signal::derive(move || settled.get().then_some(ExploreRestore::Public));
    restore_explore_position(stream, ready, None);
}

#[cfg(feature = "browser")]
fn restore_explore_position(
    stream: NodeRef<leptos::html::Section>,
    ready: Signal<Option<ExploreRestore>>,
    private: Option<(&'static str, RwSignal<bool>)>,
) {
    use leptos_router::hooks::use_location;
    use wasm_bindgen::JsCast;

    let location = use_location();
    Effect::new(move |_| {
        let path = location.pathname.get();
        let query = location.search.get();
        let hash = location.hash.get();
        let fallback_heading = private.map(|(heading, _)| heading);
        let author_work = private.and_then(|_| profile_return_work());
        let author_href = author_work.as_ref().and_then(|_| profile_return_href());
        let id = hash.trim_start_matches('#');
        if author_work.is_none() && id != "community-stream" && !id.starts_with("work-") {
            return;
        }
        let row_id = author_work
            .as_ref()
            .map_or_else(|| id.to_owned(), |work| format!("work-{work}"));
        let Some(permit) = ready.get() else {
            return;
        };
        let Some(stream) = stream.get() else {
            return;
        };
        let align = move || {
            let address = window().location();
            // Own the exact mounted result region and URL. Same row IDs can occur in
            // several queries, even when a stale callback sees the same path and hash.
            // A later author click can intentionally leave that row fragment in place.
            if !stream.is_connected()
                || ready.try_get_untracked().flatten().as_ref() != Some(&permit)
                || if fallback_heading.is_some() {
                    author_work != profile_return_work()
                } else {
                    has_profile_return()
                }
                || address.pathname().ok().as_deref() != Some(path.as_str())
                || address
                    .search()
                    .ok()
                    .as_deref()
                    .map(|s| s.trim_start_matches('?'))
                    != Some(query.as_str())
                || address.hash().ok().as_deref() != Some(hash.as_str())
            {
                return;
            }
            let allow_anchor = match permit {
                ExploreRestore::Public => true,
                ExploreRestore::Feed { ref anchor, .. } => anchor
                    .as_ref()
                    .is_some_and(|work| row_id.strip_prefix("work-") == Some(work.as_str())),
            };
            let row = allow_anchor
                .then(|| document().get_element_by_id(&row_id))
                .flatten()
                .filter(|row| {
                    row.class_list().contains("vk-public-row") && stream.contains(Some(row))
                });
            let anchor = row.as_ref().and_then(|row| {
                let selector = if author_work.is_some() {
                    "a[data-profile-return]"
                } else {
                    ".vk-public-row__link"
                };
                row.query_selector(selector)
                    .ok()
                    .flatten()
                    .filter(|link| {
                        author_work.is_none() || link.get_attribute("href") == author_href
                    })
                    .and_then(|link| link.dyn_into::<web_sys::HtmlElement>().ok())
            });
            let fallback = match fallback_heading {
                Some(id) => stream
                    .query_selector("[data-explore-restore-heading]")
                    .ok()
                    .flatten()
                    .or_else(|| document().get_element_by_id(id))
                    .filter(|heading| stream.contains(Some(heading)))
                    .and_then(|heading| heading.dyn_into::<web_sys::HtmlElement>().ok()),
                None => Some(stream.clone().unchecked_into()),
            };
            let Some(target) = anchor.as_ref().or(fallback.as_ref()) else {
                return;
            };
            if let Some((_, completed)) = private {
                completed.set(true);
            }
            // The result may arrive after the reader has already focused search or another
            // control. Leave both their focus and viewport alone in that case.
            if document().active_element().is_some_and(|active| {
                active.tag_name() != "BODY"
                    && active.id() != "community-stream"
                    && !fallback_heading
                        .is_some_and(|id| active.id() == id || active.id() == "noi-dung")
                    && !row.as_ref().is_some_and(|row| row == &active)
                    && !target.is_same_node(Some(&active))
            }) {
                return;
            }
            if author_work.is_none()
                && let (Some(row), Some(_)) = (row, anchor.as_ref())
            {
                row.scroll_into_view();
            } else {
                target.scroll_into_view();
            }
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = target.focus_with_options(&options);
        };

        // A newly mounted result can still use the previous viewport's row sizes in its
        // first rendering opportunity. Align once after that layout has been painted.
        let pending = StoredValue::new(None);
        if let Ok(first) = request_animation_frame_with_handle(move || {
            pending.set_value(request_animation_frame_with_handle(align).ok());
        }) {
            pending.set_value(Some(first));
            on_cleanup(move || {
                if let Some(Some(frame)) = pending.try_get_value() {
                    frame.cancel();
                }
            });
        }
    });
}

#[component]
pub fn NotFound() -> impl IntoView {
    ResponseStatus::capture().set(404);
    #[cfg(feature = "browser")]
    {
        let location = leptos_router::hooks::use_location();
        let navigate = leptos_router::hooks::use_navigate();
        let legacy_redirect = Memo::new(move |_| {
            let path = location.pathname.get();
            let search = location.search.get();
            let hash = location.hash.get();
            let mut target = crate::routes::resolve_static_redirect(&path, &search)?;
            if !target.contains('#') && !hash.is_empty() {
                if !hash.starts_with('#') {
                    target.push('#');
                }
                target.push_str(&hash);
            }
            let current = format!(
                "{}{}{}",
                path,
                if search.is_empty() {
                    String::new()
                } else if search.starts_with('?') {
                    search
                } else {
                    format!("?{search}")
                },
                hash
            );
            (target != current).then_some(target)
        });
        Effect::new(move |_| {
            if let Some(target) = legacy_redirect.get() {
                navigate(
                    &target,
                    leptos_router::NavigateOptions {
                        replace: true,
                        ..Default::default()
                    },
                );
            }
        });
        view! {
            <Meta name="robots" content="noindex, nofollow" />
            <Show when=move || legacy_redirect.with(Option::is_none)>
                <NotFoundContent />
            </Show>
        }
        .into_any()
    }
    #[cfg(not(feature = "browser"))]
    view! { <Meta name="robots" content="noindex" /><NotFoundContent /> }.into_any()
}

#[cfg(feature = "browser")]
mod list_position;
