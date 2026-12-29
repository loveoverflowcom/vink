//! Xem bản nháp (#1153, CHOICE-01 A): the author's read-only view of their current draft, for a
//! work that has no public revision. Bàn viết opens it first; editing starts only from “Sửa”.
//!
//! Like Bản đã gửi, it is private and browser-read (`no-store`): the server renders the frame,
//! never the title or body. Each confirmed session scope owns its read, so a sign-out or an
//! account switch disposes the content and drops any reply still on its way. Nothing is created
//! or saved here, and no field takes focus (the keyboard stays closed on mobile).
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_params_map;
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, IconName, LinkButton, Menu,
    MenuItem, PanelContent, PanelKind, ProblemKind, StatePanel, TypeRole,
};

use crate::account::Session;
use crate::contract::{ApiError, Draft};
use crate::ui::empty_state::{EmptyArtwork, EmptyState};

pub(crate) fn draft_read_href(work_id: &str) -> String {
    crate::routes::desk_draft_read_href(work_id)
}

#[component]
pub fn DraftReadPage() -> impl IntoView {
    super::ResponseStatus::capture().set_private_headers();
    let params = use_params_map();
    let work_id = Memo::new(move |_| params.with(|p| p.get("id").unwrap_or_default()));
    let session = Session::current();
    view! {
        // Generic, content-free head: no title or description from the draft.
        <Title text="Xem bản nháp — Bàn viết — Vink" />
        <Meta name="robots" content=crate::routes::PRIVATE_ROBOTS_CONTENT />
        <div id="draft-read" class=super::READER_PAGE_CLASS>
            <For each=move || session.profile_scope.get().map(|scope| (scope, work_id.get())) key=Clone::clone
                children=move |(scope, work)| view! { <DraftReadScope work session scope /> } />
            <Show when=move || session.profile_scope.with(Option::is_none)>
                <DraftBack />
                {move || match session.standing.get() {
                    crate::session::Standing::Unknown | crate::session::Standing::Active(_) => view! {
                        <crate::ui::PendingRead label="Đang kiểm tra phiên đăng nhập…" />
                    }.into_any(),
                    crate::session::Standing::Unavailable => view! {
                        <Button variant=ButtonVariant::Tonal on_press=move |_| session.refresh()>"Kiểm tra lại phiên"</Button>
                    }.into_any(),
                    _ => view! { <SignInInvite work=work_id.get_untracked() /> }.into_any(),
                }}
            </Show>
        </div>
    }
}

#[component]
fn SignInInvite(work: String) -> impl IntoView {
    let open = crate::api::sign_in_open();
    let href = crate::routes::me_sign_in_href(Some(&draft_read_href(&work)));
    view! {
        <div id="draft-read-sign-in" class="vk-submitted-state">
            <StatePanel heading=HeadingLevel::H1 content=PanelContent {
                kind: PanelKind::Error(ProblemKind::AuthRequired),
                title: "Đăng nhập để xem bản nháp".into(),
                message: "Chỉ tác giả xem được bản nháp của mình.".into(),
                actions: vec![],
                code: None,
            }>
                {open.then(|| view! {
                    <LinkButton attr:id="draft-read-sign-in-link" leading=IconName::Login href=href.clone()>
                        "Đăng nhập"
                    </LinkButton>
                })}
            </StatePanel>
        </div>
    }
}

async fn load_content(work: &str) -> Result<Draft, ApiError> {
    #[cfg(feature = "browser")]
    {
        crate::api::load_draft(work.to_owned()).await
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = work;
        Err(ApiError::Unavailable)
    }
}

/// Reads the draft for the scope that asked. A reply for another scope, attempt or work is
/// never shown.
async fn fetch_content(work: &str, still_current: impl Fn() -> bool) -> Result<Draft, ApiError> {
    if !still_current() {
        return Err(ApiError::Unauthenticated);
    }
    let result = load_content(work).await;
    if !still_current() {
        return Err(ApiError::Unauthenticated);
    }
    accept_content(work, result?)
}

fn accept_content(work: &str, draft: Draft) -> Result<Draft, ApiError> {
    if draft.work_id == work {
        Ok(draft)
    } else {
        Err(ApiError::NotFound)
    }
}

#[component]
fn DraftReadScope(work: String, session: Session, scope: String) -> impl IntoView {
    let work = StoredValue::new(work);
    let scope = StoredValue::new(scope);
    let attempt = RwSignal::new(0u64);
    let in_scope = move |expected: &str| {
        session
            .profile_scope
            .try_get_untracked()
            .flatten()
            .as_deref()
            == Some(expected)
    };
    let content = LocalResource::new(move || {
        let current = attempt.get();
        let work = work.get_value();
        let expected = scope.get_value();
        async move {
            let still = || attempt.try_get_untracked() == Some(current) && in_scope(&expected);
            (current, fetch_content(&work, still).await)
        }
    });
    view! {
        <Suspense fallback=|| view! { <DraftBack /> <crate::ui::PendingRead label="Đang mở bản nháp…" shape=vink_ui::SkeletonShape::Text { lines: 6 } /> }>
            {move || {
                let current = attempt.get();
                match content.get() {
                    Some((read, Ok(draft))) if read == current => view! {
                        <DraftContent draft />
                    }.into_any(),
                    Some((read, Err(error))) if read == current => view! {
                        <DraftBack />
                        <ContentError error work=work.get_value()
                            retry=Callback::new(move |()| {
                                if attempt.get_untracked() == read {
                                    attempt.update(|n| *n += 1);
                                }
                            }) />
                    }.into_any(),
                    _ => ().into_any(),
                }
            }}
        </Suspense>
    }
}

#[component]
fn DraftBack() -> impl IntoView {
    view! {
        <vink_ui::BackLink attr:id="draft-read-back" href=crate::pages::DeskReturn::current().href() label="Bàn viết" />
    }
}

/// The Reader's read-only renderer without Thấm, Nhận xét or view counting.
#[component]
fn DraftContent(draft: Draft) -> impl IntoView {
    // A private list label can be the first sentence or a chapter. Keep it for identifying
    // the deletion target, but never promote it to a second heading above the article.
    let list_name = crate::draft_list::display_name(&draft.title, draft.label.as_deref());
    let title = crate::draft_list::display_title(&draft.title);
    let edit_href = crate::routes::desk_draft_href(&draft.work_id);
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Action {
        Edit,
        Delete,
    }
    let navigation = use_context::<crate::navigation::NavigationGuard>();
    let deletion =
        super::work_deletion::WorkDeletion::new(Session::current(), "draft-read-actions-trigger");
    let target = (draft.work_id.clone(), list_name, draft.version);
    let items = Signal::stored(vec![
        MenuItem::new("edit", "Sửa", Action::Edit).icon(IconName::Edit),
        MenuItem::new("delete", "Xóa", Action::Delete)
            .icon(IconName::DeleteOutline)
            .danger(),
    ]);
    let continue_href = edit_href.clone();
    let on_select = Callback::new(move |action| match action {
        Action::Edit => {
            if let Some(nav) = navigation {
                nav.go(&edit_href);
            }
        }
        Action::Delete => deletion.show_draft(
            target.0.clone(),
            target.1.clone(),
            "draft-read-actions-trigger".into(),
            target.2,
        ),
    });
    let on_deleted = Callback::new(move |_: String| {
        if let Some(nav) = navigation {
            nav.go(&crate::routes::desk_tab_href(
                crate::author_works::DeskTab::Drafts,
            ));
            super::focus_recovery("desk-title");
        }
    });
    let mut reading = crate::document::ReadingDocument::working_draft(&draft.document);
    let title_id = reading.take_leading_title();
    let outline = super::reader_outline::Contents::new(reading.sections(), "draft-read-header");
    reading.show_pictures(&crate::editor::StoredPicture::linked(
        &draft.work_id,
        &draft.images,
    ));
    let empty = reading.is_empty();
    let title_in_body = reading.title_in_body();
    let body = reading.render(&title);
    view! {
        <div id="draft-read-bar">
            <DraftBack />
            {outline.toggle()}
            <Menu id="draft-read-actions" label="Thao tác bản nháp" icon=IconName::MoreHoriz items on_select />
        </div>
        {outline.rail()}
        <header id="draft-read-header" class="vk-reader__header grid justify-items-start">
            {(!title_in_body).then(|| view! {
                <Heading level=HeadingLevel::H1 role=TypeRole::Display attr:id=title_id>{title}</Heading>
            })}
            <p id="draft-read-meta">
                <span class="vk-ui-visually-hidden">"Bản nháp riêng tư. "</span>
                <span>"Cập nhật lúc "
                    <vink_patterns::Timestamp instant=draft.updated_at mode=vink_patterns::TimeMode::Absolute context="Cập nhật" />
                </span>
            </p>
        </header>
        {outline.drawer()}
        <article id="draft-read-content" class="vk-reader min-w-0" data-version=draft.version>
            {if empty {
                view! {
                    <EmptyState region=true id="draft-read-empty" artwork=EmptyArtwork::NoPublicWorks
                        message="Bản nháp chưa có nội dung.">
                        <LinkButton attr:id="draft-read-continue" leading=IconName::EditOutline href=continue_href>
                            "Viết tiếp"
                        </LinkButton>
                    </EmptyState>
                }.into_any()
            } else {
                body
            }}
        </article>
        <super::work_deletion::DeleteWorkDialog deletion on_deleted />
    }
}

#[component]
fn ContentError(error: ApiError, work: String, retry: Callback<()>) -> impl IntoView {
    match error {
        ApiError::Unauthenticated => view! { <SignInInvite work /> }.into_any(),
        // One answer for every refusal: a missing draft and another author's draft look alike.
        ApiError::NotFound | ApiError::Forbidden => view! {
            <div id="draft-read-not-found" class="vk-submitted-state">
                <StatePanel heading=HeadingLevel::H1 content=PanelContent {
                    kind: PanelKind::Error(ProblemKind::NotFound),
                    title: "Không mở được bản nháp này".into(),
                    message: "Liên kết không đúng, hoặc bản nháp không còn mở được từ tài khoản của bạn.".into(),
                    actions: vec![],
                    code: None,
                }>
                    <vink_ui::Link href=crate::routes::DESK_PATH variant=vink_ui::LinkVariant::Standalone>"Về Bàn viết"</vink_ui::Link>
                </StatePanel>
            </div>
        }.into_any(),
        _ => {
            let pending = RwSignal::new(false);
            view! {
                <div id="draft-read-unavailable" class="vk-submitted-state" role="alert">
                    <StatePanel heading=HeadingLevel::H1 content=PanelContent {
                        kind: PanelKind::Error(ProblemKind::Unavailable),
                        title: "Chưa tải được bản nháp".into(),
                        message: "Bản nháp vẫn được giữ nguyên. Hãy thử lại sau ít phút.".into(),
                        actions: vec![],
                        code: None,
                    }>
                        // Thử lại only reads again (GET); nothing is saved.
                        <Button id="draft-read-retry" leading=IconName::Refresh variant=ButtonVariant::Tonal
                            state=Signal::derive(move || if pending.get() { ActionState::pending("Đang tải…") } else { ActionState::Enabled })
                            on_press=move |_| {
                                if !pending.get_untracked() {
                                    pending.set(true);
                                    retry.run(());
                                }
                            }>"Thử lại"</Button>
                    </StatePanel>
                </div>
            }.into_any()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(work: &str) -> Draft {
        Draft {
            work_id: work.into(),
            title: String::new(),
            label: Some("Mưa".into()),
            version: 3,
            updated_at: "2026-12-17T10:00:00Z".into(),
            document: crate::contract::DocumentDto {
                format: crate::contract::DocumentFormatDto::Markdown,
                source: "Mưa\n\nMột câu.".into(),
            },
            images: Vec::new(),
        }
    }

    #[test]
    fn draft_heading_and_empty_state_follow_the_document() {
        for (source, empty, separate_heading) in [
            ("", true, true),
            ("  \n", true, true),
            ("Một câu.", false, true),
            ("# Mưa", true, true),
            ("# Mưa\n\n  ", true, true),
            ("# Mưa\n\n## Gió", false, true),
            ("# Mưa\n\nLời thơ", false, true),
            ("Mở đầu.\n\n# Mưa", false, true),
            ("> # Mưa\n\n## Bến", false, true),
        ] {
            let mut draft = draft("w1");
            draft.document.source = source.into();
            let html = Owner::new().with(|| {
                Session::provide();
                view! { <DraftContent draft /> }.to_html()
            });
            assert_eq!(html.contains("draft-read-empty"), empty, "{source:?}");
            assert_eq!(html.contains("Viết tiếp"), empty, "{source:?}");
            let (_, section) = html.split_once("<header").unwrap();
            let (header, _) = section.split_once("</header>").unwrap();
            assert_eq!(header.contains("<h1"), separate_heading, "{source:?}");
            assert!(header.contains("draft-read-meta"));
            if source.contains("# Mưa") && !source.starts_with("# Mưa") {
                assert!(
                    header.contains("Chưa đặt tên") && !header.contains("Mưa"),
                    "{header}"
                );
                assert!(
                    html.replace("<!>", "")
                        .contains("<h1 id=\"muc-1\">Mưa</h1>"),
                    "{html}"
                );
            }
            assert!(html.contains("Thao tác bản nháp"));
        }
    }

    #[test]
    fn a_draft_for_another_work_is_never_shown() {
        assert!(accept_content("w1", draft("w1")).is_ok());
        assert_eq!(accept_content("w1", draft("w2")), Err(ApiError::NotFound));
    }

    #[test]
    fn the_route_reads_the_draft_beside_its_editor() {
        assert_eq!(draft_read_href("w1"), "/desk/w1/read");
        assert_eq!(crate::routes::desk_draft_href("w1"), "/desk/w1");
    }
}
