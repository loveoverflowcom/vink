//! Bản đã gửi (PUB-SUBMITTED-READ-01, LayoutSpec R8 `#submitted-revision`, #1002): the author's
//! read-only view of one immutable revision they submitted for review.
//!
//! Both reads are browser-only and `no-store`: the server renders the frame, never the title,
//! body or tags. The content and the review load side by side; a review failure keeps the
//! content and only drops the verdict chip. Each confirmed session scope owns its reads, so a
//! sign-out or an account switch disposes the content and every reply still on its way.
use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_params_map;
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, Icon, IconName, IconSize,
    PanelContent, PanelKind, ProblemKind, StatePanel, TypeRole,
};

use super::desk_review::{self, ReviewPublication};
use crate::account::Session;
use crate::contract::moderation::AuthorWorkReview;
use crate::contract::publication::{Decision, SubmittedRevision};
use crate::contract::{ApiError, DocumentDto};
use crate::document::ReadingDocument;

/// The page's stable identity: the work and the exact revision in its URL.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Target {
    work_id: String,
    revision_id: String,
}

/// The route of one submitted revision; both IDs are one encoded path segment each.
pub(crate) fn submitted_revision_href(work: &str, revision: &str) -> String {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    const SEGMENT: percent_encoding::AsciiSet = NON_ALPHANUMERIC.remove(b'-');
    format!(
        "/ban-viet/{}/ban/{}",
        utf8_percent_encode(work, &SEGMENT),
        utf8_percent_encode(revision, &SEGMENT)
    )
}

/// A sign-in `next` may return here only for a canonical work and revision pair.
#[cfg(any(feature = "browser", test))]
pub(super) fn submitted_return_href(next: &str) -> Option<String> {
    let (work, revision) = next.strip_prefix("/ban-viet/")?.split_once("/ban/")?;
    let work = desk_review::canonical_id(work)?;
    let revision = desk_review::canonical_id(revision)?;
    Some(submitted_revision_href(&work, &revision))
}

fn sign_in_href(target: &Target) -> String {
    format!(
        "/toi?next={}",
        percent_encoding::utf8_percent_encode(
            &submitted_revision_href(&target.work_id, &target.revision_id),
            percent_encoding::NON_ALPHANUMERIC,
        )
    )
}

#[component]
pub fn SubmittedRevisionPage() -> impl IntoView {
    super::ResponseStatus::capture().set_no_store();
    let params = use_params_map();
    let target = Memo::new(move |_| {
        params.with(|params| Target {
            work_id: params.get("id").unwrap_or_default(),
            revision_id: params.get("revision").unwrap_or_default(),
        })
    });
    let session = Session::current();
    let back = Signal::derive(move || target.with(|t| desk_review::work_review_href(&t.work_id)));
    view! {
        // Generic, content-free head: no title, description or Open Graph from the revision.
        <Title text="Bản đã gửi — Bàn viết — Vink" />
        <Meta name="robots" content="noindex" />
        <div id="submitted-revision" class=super::READER_PAGE_CLASS>
            // Opens the Kiểm duyệt dialog of this very work (AC-05).
            <vink_ui::BackLink attr:id="submitted-back" href=back label="Kiểm duyệt" />
            <For each=move || session.profile_scope.get().map(|scope| (scope, target.get())) key=Clone::clone
                children=move |(scope, target)| view! { <SubmittedScope target session scope /> } />
            <Show when=move || session.profile_scope.with(Option::is_none)>
                {move || match session.standing.get() {
                    crate::session::Standing::Unknown | crate::session::Standing::Active(_) => view! {
                        <crate::ui::PendingRead label="Đang kiểm tra phiên đăng nhập…" />
                    }.into_any(),
                    crate::session::Standing::Unavailable => view! {
                        <Button variant=ButtonVariant::Tonal on_press=move |_| session.refresh()>"Kiểm tra lại phiên"</Button>
                    }.into_any(),
                    _ => view! { <SignInInvite href=sign_in_href(&target.get_untracked()) /> }.into_any(),
                }}
            </Show>
        </div>
    }
}

#[component]
fn SignInInvite(href: String) -> impl IntoView {
    let open = crate::api::sign_in_open();
    view! {
        <div id="submitted-sign-in" class="vk-submitted-state">
            <StatePanel heading=HeadingLevel::H1 content=PanelContent {
                kind: PanelKind::Error(ProblemKind::AuthRequired),
                title: "Đăng nhập để mở bản đã gửi".into(),
                message: "Chỉ tác giả mở được bản mình đã gửi duyệt.".into(),
                actions: vec![],
                code: None,
            }>
                {open.then(|| view! {
                    <a id="submitted-sign-in-link" class=ButtonVariant::Filled.classes() href=href.clone()>
                        <Icon name=IconName::Key size=IconSize::Small />
                        <span class="vk-ui-button__label">"Đăng nhập"</span>
                    </a>
                })}
            </StatePanel>
        </div>
    }
}

async fn load_content(work: &str, revision: &str) -> Result<SubmittedRevision, ApiError> {
    #[cfg(feature = "browser")]
    {
        crate::api::load_submitted_revision(work, revision).await
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = (work, revision);
        Err(ApiError::Unavailable)
    }
}

/// Reads the revision for the scope that asked. A reply for another scope, attempt or a
/// different work/revision pair is never shown.
async fn fetch_content(
    target: &Target,
    still_current: impl Fn() -> bool,
) -> Result<SubmittedRevision, ApiError> {
    if !still_current() {
        return Err(ApiError::Unauthenticated);
    }
    // A late answer, success or refusal, belongs to the scope that asked; it is checked first.
    let result = load_content(&target.work_id, &target.revision_id).await;
    if !still_current() {
        return Err(ApiError::Unauthenticated);
    }
    accept_content(target, result?)
}

fn accept_content(
    target: &Target,
    revision: SubmittedRevision,
) -> Result<SubmittedRevision, ApiError> {
    if revision.work_id == target.work_id && revision.revision_id == target.revision_id {
        Ok(revision)
    } else {
        Err(ApiError::NotFound)
    }
}

#[component]
fn SubmittedScope(target: Target, session: Session, scope: String) -> impl IntoView {
    let target = StoredValue::new(target);
    let scope = StoredValue::new(scope);
    let content_attempt = RwSignal::new(0u64);
    let review_attempt = RwSignal::new(0u64);
    let in_scope = move |expected: &str| {
        session
            .profile_scope
            .try_get_untracked()
            .flatten()
            .as_deref()
            == Some(expected)
    };
    let content = LocalResource::new(move || {
        let attempt = content_attempt.get();
        let target = target.get_value();
        let expected = scope.get_value();
        async move {
            let still =
                || content_attempt.try_get_untracked() == Some(attempt) && in_scope(&expected);
            (attempt, fetch_content(&target, still).await)
        }
    });
    // QĐ-06: the verdict comes from the owner's review, read in parallel with the content.
    let review = LocalResource::new(move || {
        let attempt = review_attempt.get();
        let work = target.with_value(|t| t.work_id.clone());
        let expected = scope.get_value();
        async move {
            let still =
                || review_attempt.try_get_untracked() == Some(attempt) && in_scope(&expected);
            (attempt, desk_review::fetch_review(&work, still).await)
        }
    });
    // Only the banner's facts leave the review: its verdict and pointer line for this revision.
    let review_read = Memo::new(move |_| {
        let current = review_attempt.get();
        review.with(|read| match read {
            Some((attempt, Ok(review))) if *attempt == current => {
                target.with_value(|t| ReviewRead::Ready {
                    verdict: banner_verdict(review, &t.revision_id),
                    public: public_line(Some(review), &t.revision_id),
                })
            }
            Some((attempt, Err(_))) if *attempt == current => ReviewRead::Failed,
            _ => ReviewRead::Loading,
        })
    });
    let retry_review = Callback::new(move |()| review_attempt.update(|n| *n += 1));
    view! {
        <Suspense fallback=|| view! { <crate::ui::PendingRead label="Đang mở bản đã gửi…" shape=vink_ui::SkeletonShape::Text { lines: 6 } /> }>
            {move || {
                let current = content_attempt.get();
                match content.get() {
                    Some((attempt, Ok(revision))) if attempt == current => view! {
                        <SubmittedBanner revision=revision.clone() review=review_read retry=retry_review />
                        <SubmittedContent revision />
                    }.into_any(),
                    Some((attempt, Err(error))) if attempt == current => view! {
                        <ContentError error target=target.get_value()
                            retry=Callback::new(move |()| {
                                if content_attempt.get_untracked() == attempt {
                                    content_attempt.update(|n| *n += 1);
                                }
                            }) />
                    }.into_any(),
                    _ => ().into_any(),
                }
            }}
        </Suspense>
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ReviewRead {
    Loading,
    Ready {
        verdict: Option<Verdict>,
        public: PublicLine,
    },
    Failed,
}

#[component]
fn ContentError(error: ApiError, target: Target, retry: Callback<()>) -> impl IntoView {
    match error {
        ApiError::Unauthenticated => view! { <SignInInvite href=sign_in_href(&target) /> }.into_any(),
        // One answer for every refusal: no hint of which condition failed (QĐ-04).
        ApiError::NotFound | ApiError::Forbidden => view! {
            <div id="submitted-not-found" class="vk-submitted-state">
                <StatePanel heading=HeadingLevel::H1 content=PanelContent {
                    kind: PanelKind::Error(ProblemKind::NotFound),
                    title: "Không mở được bản này".into(),
                    message: "Liên kết không đúng, hoặc bản này không còn mở được từ tài khoản của bạn.".into(),
                    actions: vec![],
                    code: None,
                }>
                    <vink_ui::Link href="/ban-viet" variant=vink_ui::LinkVariant::Standalone>"Về Bàn viết"</vink_ui::Link>
                </StatePanel>
            </div>
        }.into_any(),
        _ => {
            let pending = RwSignal::new(false);
            view! {
                <div id="submitted-unavailable" class="vk-submitted-state" role="alert">
                    <StatePanel heading=HeadingLevel::H1 content=PanelContent {
                        kind: PanelKind::Error(ProblemKind::Unavailable),
                        title: "Chưa tải được bản đã gửi".into(),
                        message: "Bản này vẫn được giữ nguyên. Hãy thử lại sau ít phút.".into(),
                        actions: vec![],
                        code: None,
                    }>
                        // Thử lại only reads again (GET); nothing is resent.
                        <Button id="submitted-retry" leading=IconName::Refresh variant=ButtonVariant::Tonal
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

/// What the banner says about the public pointer (QĐ-03). Only a pointer at this exact
/// revision is “đang công khai”; an unread review claims neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PublicLine {
    Current,
    NotCurrent,
    Unknown,
}

fn public_line(review: Option<&AuthorWorkReview>, revision_id: &str) -> PublicLine {
    match review {
        None => PublicLine::Unknown,
        Some(review) => {
            if desk_review::review_publication(&review.state, revision_id)
                == ReviewPublication::Current
            {
                PublicLine::Current
            } else {
                PublicLine::NotCurrent
            }
        }
    }
}

/// The current verdict of this revision, labelled as the review dialog labels it. A revision
/// the review does not list, or one never submitted, has no chip: it is not guessed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Verdict {
    label: &'static str,
    tone: &'static str,
    icon: IconName,
}

fn banner_verdict(review: &AuthorWorkReview, revision_id: &str) -> Option<Verdict> {
    let revision = review
        .state
        .revisions
        .iter()
        .find(|revision| revision.revision_id == revision_id)?;
    if revision.moderation == Decision::Unsubmitted {
        return None;
    }
    let version = revision.decision_version;
    let appeal = desk_review::appeal_for_decision(review, revision_id, version, true);
    Some(Verdict {
        label: desk_review::verdict_label(revision.moderation, appeal, version),
        tone: desk_review::review_tone(revision.moderation),
        icon: desk_review::status_icon(revision.moderation),
    })
}

#[component]
fn SubmittedBanner(
    revision: SubmittedRevision,
    review: Memo<ReviewRead>,
    retry: Callback<()>,
) -> impl IntoView {
    let work_id = revision.work_id.clone();
    let verdict = Memo::new(move |_| {
        review.with(|read| match read {
            ReviewRead::Ready { verdict, .. } => verdict.clone(),
            _ => None,
        })
    });
    let public = Memo::new(move |_| {
        review.with(|read| match read {
            ReviewRead::Ready { public, .. } => *public,
            _ => PublicLine::Unknown,
        })
    });
    let public_href = format!("/tac-pham/{work_id}");
    let edit_href = format!("/ban-viet/{work_id}");
    view! {
        <section id="submitted-banner" class="vk-submitted-banner" aria-labelledby="submitted-banner-title"
            data-public=move || match public.get() {
                PublicLine::Current => "current",
                PublicLine::NotCurrent => "not-current",
                PublicLine::Unknown => "unknown",
            }>
            <div class="vk-submitted-banner__title">
                <p id="submitted-banner-title" class="vk-submitted-banner__heading">"Bản bạn đã gửi duyệt"</p>
                {move || verdict.get().map(|verdict| view! {
                    <span id="submitted-verdict" class="vk-submitted-chip" data-tone=verdict.tone>
                        <Icon name=verdict.icon size=IconSize::Small />
                        <span>{verdict.label}</span>
                    </span>
                })}
            </div>
            <p id="submitted-created" class="vk-submitted-banner__meta">
                "Tạo lúc "
                <vink_patterns::Timestamp instant=revision.created_at.clone() mode=vink_patterns::TimeMode::Absolute context="Tạo lúc" />
            </p>
            {move || match public.get() {
                PublicLine::Current => view! {
                    <p id="submitted-public" class="vk-submitted-banner__note">
                        <span>"Bản này đang công khai · "</span>
                        <vink_ui::Link attr:id="submitted-public-page" href=public_href.clone()>"Xem trang công khai"</vink_ui::Link>
                    </p>
                }.into_any(),
                PublicLine::NotCurrent => view! {
                    <p id="submitted-private" class="vk-submitted-banner__note">
                        "Bản này không thay đổi được · Chỉ bạn mở được trang này."
                    </p>
                }.into_any(),
                // Unread review: say only what the content read proves.
                PublicLine::Unknown => view! {
                    <p id="submitted-immutable" class="vk-submitted-banner__note">"Bản này không thay đổi được."</p>
                }.into_any(),
            }}
            <Show when=move || review.with(|read| *read == ReviewRead::Failed)>
                <div id="submitted-review-failed" class="vk-submitted-banner__retry">
                    <p role="status">"Chưa tải được kết quả kiểm duyệt."</p>
                    <Button id="submitted-review-retry" leading=IconName::Refresh variant=ButtonVariant::Text
                        on_press=move |_| retry.run(())>"Thử lại"</Button>
                </div>
            </Show>
            <div class="vk-submitted-banner__edit">
                // A real link: the immutable revision is never overwritten; the Desk opens the draft.
                <a id="submitted-edit" class=ButtonVariant::Tonal.classes() href=edit_href aria-describedby="submitted-edit-note">
                    <Icon name=IconName::Edit size=IconSize::Small />
                    <span class="vk-ui-button__label">"Sửa bài"</span>
                </a>
                <p id="submitted-edit-note" class="vk-submitted-banner__meta">"Mở bản nháp hiện tại trong Bàn viết"</p>
            </div>
        </section>
    }
}

/// The Reader's read-only renderer (Literata, paragraphs and stanzas as authored) without
/// Thấm, Nhận xét, view counting or pointer logic (QĐ-05).
#[component]
fn SubmittedContent(revision: SubmittedRevision) -> impl IntoView {
    let SubmittedRevision {
        revision_id,
        title,
        document,
        tags,
        ..
    } = revision;
    let (body, title_in_body) = reading_body(&document, &title);
    view! {
        <article id="submitted-content" class="vk-reader vk-submitted-content min-w-0" data-revision=revision_id>
            {(!title_in_body).then(|| view! {
                <header id="submitted-header" class="vk-reader__header grid justify-items-start">
                    <Heading level=HeadingLevel::H1 role=TypeRole::Display>{title}</Heading>
                </header>
            })}
            {body}
            {(!tags.is_empty()).then(|| view! {
                <footer class=super::READER_FOOTER_CLASS>
                    <super::discovery::PublicTags tags />
                </footer>
            })}
        </article>
    }
}

fn reading_body(document: &DocumentDto, title: &str) -> (AnyView, bool) {
    let reading = ReadingDocument::new(document);
    let title_in_body = reading.title_in_body();
    (reading.render(title), title_in_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::publication::{Audience, Lifecycle, PublicPointer};

    const WORK: &str = "0192f3a1-0000-7000-8000-0000000000a1";

    fn review() -> AuthorWorkReview {
        serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/publication.review.json"
        ))
        .unwrap()
    }

    fn submitted() -> SubmittedRevision {
        serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/publication.submitted_revision.json"
        ))
        .unwrap()
    }

    #[test]
    fn the_route_keeps_each_id_in_one_segment() {
        assert_eq!(
            submitted_revision_href(WORK, "r1"),
            format!("/ban-viet/{WORK}/ban/r1")
        );
        let hostile = submitted_revision_href("a/b?c#d", "../x");
        assert_eq!(hostile.matches('/').count(), 4, "{hostile}");
        assert!(!hostile.contains(['?', '#']), "{hostile}");
    }

    #[test]
    fn sign_in_returns_only_to_a_canonical_pair() {
        let upper = WORK.to_ascii_uppercase();
        assert_eq!(
            submitted_return_href(&format!("/ban-viet/{upper}/ban/{WORK}")),
            Some(format!("/ban-viet/{WORK}/ban/{WORK}"))
        );
        for next in [
            format!("/ban-viet/{WORK}"),
            format!("/ban-viet/{WORK}/ban/x"),
            format!("/ban-viet/{WORK}/ban/{WORK}/extra"),
            format!("//evil.example/ban-viet/{WORK}/ban/{WORK}"),
            "/ban-viet?review=x".into(),
        ] {
            assert_eq!(submitted_return_href(&next), None, "{next}");
        }
        let target = Target {
            work_id: WORK.into(),
            revision_id: WORK.into(),
        };
        let href = sign_in_href(&target);
        assert!(href.starts_with("/toi?next=%2Fban%2Dviet%2F"), "{href}");
    }

    #[test]
    fn a_reply_for_another_work_or_revision_is_refused() {
        let revision = submitted();
        let target = Target {
            work_id: revision.work_id.clone(),
            revision_id: revision.revision_id.clone(),
        };
        assert_eq!(
            accept_content(&target, revision.clone()),
            Ok(revision.clone())
        );
        let other = Target {
            revision_id: "44444444-4444-4444-8444-000000000000".into(),
            ..target.clone()
        };
        assert_eq!(
            accept_content(&other, revision.clone()),
            Err(ApiError::NotFound)
        );
        let other_work = Target {
            work_id: WORK.into(),
            ..target
        };
        assert_eq!(
            accept_content(&other_work, revision),
            Err(ApiError::NotFound)
        );
    }

    /// The reads here settle without a pending poll, so one poll is the whole future.
    fn settled<F: std::future::Future>(future: F) -> F::Output {
        let mut future = std::pin::pin!(future);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        match future.as_mut().poll(&mut context) {
            std::task::Poll::Ready(output) => output,
            std::task::Poll::Pending => panic!("a featureless read never waits"),
        }
    }

    #[test]
    fn a_scope_that_moved_on_never_receives_the_reply() {
        let target = Target {
            work_id: WORK.into(),
            revision_id: WORK.into(),
        };
        // Already superseded before sending: nothing is asked for.
        assert_eq!(
            settled(fetch_content(&target, || false)),
            Err(ApiError::Unauthenticated)
        );
        // Superseded while waiting (sign-out, account switch, retry): the reply is dropped.
        let calls = std::cell::Cell::new(0);
        let still = || {
            calls.set(calls.get() + 1);
            calls.get() == 1
        };
        assert_eq!(
            settled(fetch_content(&target, still)),
            Err(ApiError::Unauthenticated)
        );
        assert_eq!(calls.get(), 2, "the scope is checked again after the reply");
        // Still current: the read's own outcome comes through (here the featureless refusal).
        assert_eq!(
            settled(fetch_content(&target, || true)),
            Err(ApiError::Unavailable)
        );
    }

    #[test]
    fn only_a_pointer_at_this_revision_is_public() {
        let mut review = review();
        let revision = review.state.revisions[0].revision_id.clone();
        assert_eq!(public_line(None, &revision), PublicLine::Unknown);
        review.state.lifecycle = Lifecycle::Active;
        review.state.audience = Audience::Public;
        review.state.pointer = Some(PublicPointer {
            revision_id: revision.clone(),
            intent_generation: 1,
        });
        assert_eq!(public_line(Some(&review), &revision), PublicLine::Current);
        review.state.pointer = Some(PublicPointer {
            revision_id: "another".into(),
            intent_generation: 1,
        });
        assert_eq!(
            public_line(Some(&review), &revision),
            PublicLine::NotCurrent
        );
        review.state.pointer = None;
        review.state.audience = Audience::Private;
        assert_eq!(
            public_line(Some(&review), &revision),
            PublicLine::NotCurrent
        );
    }

    #[test]
    fn the_chip_names_the_current_verdict_and_never_guesses_one() {
        let mut review = review();
        let revision = review.state.revisions[0].clone();
        let verdict = banner_verdict(&review, &revision.revision_id).expect("a listed revision");
        assert_eq!(verdict.tone, desk_review::review_tone(revision.moderation));
        assert_eq!(banner_verdict(&review, "absent"), None);
        review.state.revisions[0].moderation = Decision::Unsubmitted;
        assert_eq!(banner_verdict(&review, &revision.revision_id), None);
        review.state.revisions[0].moderation = Decision::Unknown;
        let unknown = banner_verdict(&review, &revision.revision_id).unwrap();
        assert_eq!(unknown.tone, "neutral");
        assert_ne!(unknown.label, "Đã duyệt");
    }
}
