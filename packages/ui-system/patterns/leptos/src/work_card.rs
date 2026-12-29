//! A published work as readers meet it: byline, card, public numbers and the Reader header.

use leptos::prelude::*;
use vink_intl::{format_vi_compact, format_vi_count};
use vink_ui::{AvatarSize, Heading, HeadingLevel, Icon, IconName, Link, LinkVariant, TypeRole};

use crate::author::{Author, AuthorIdentity};
use crate::timestamp::Timestamp;

/// Author, then the publication time of the work.
#[component]
fn WorkByline(
    author: Author,
    #[prop(optional)] is_bot: bool,
    #[prop(optional_no_strip)] profile_id: Option<String>,
    #[prop(default = AvatarSize::Feed)] size: AvatarSize,
) -> impl IntoView {
    let published_at = author.published_at.clone();
    view! {
        <div class="vk-work-byline grid [row-gap:min(var(--vk-space-1),4px)] min-w-0 wrap-anywhere" data-size=size.id()>
            <AuthorIdentity author is_bot id=profile_id size />
            // Outside the profile link: time is metadata of the work, not of the person.
            <span data-nosnippet="" class="vk-work-byline__date"><Timestamp instant=published_at disclosure=true /></span>
        </div>
    }
}

#[component]
pub fn WorkCard(
    title: String,
    author: Author,
    #[prop(into)] href: Signal<String>,
    #[prop(optional)] tags: Vec<String>,
    #[prop(optional_no_strip)] profile_id: Option<String>,
    #[prop(optional, into)] on_open: Option<Callback<leptos::ev::MouseEvent>>,
) -> impl IntoView {
    view! {
        <div class="vk-work-card p-vk-4 rounded-vk-lg [background:var(--vk-surface-container-low)]">
            <Heading level=HeadingLevel::H3 role=TypeRole::Title>
                <Link href variant=LinkVariant::Standalone attr:class="vk-public-row__link"
                    on:click=move |event| {
                        // A refreshed row may dispose its callback during click dispatch.
                        // The title is still a native link in that case.
                        if let Some(open) = on_open { let _ = open.try_run(event); }
                    }>
                    {title}
                </Link>
            </Heading>
            <WorkByline author profile_id />
            {(!tags.is_empty()).then(|| view! { <p class="vk-public-row-tags">{tags.join(" · ")}</p> })}
        </div>
    }
}

/// Title → author → text. Every Reader page is the public revision, so no label repeats it;
/// replacement pages and the author's desk name their own states.
#[component]
pub fn ReaderHeader(
    title: String,
    #[prop(into)] author: Signal<Author>,
    #[prop(optional, into)] is_bot: Signal<bool>,
    /// The source heading's anchor when the host moved a leading H1 into this header.
    #[prop(optional_no_strip)]
    title_id: Option<String>,
    #[prop(optional)] title_in_body: bool,
    /// Optional trailing action view placed at the inline-end of the byline row.
    #[prop(optional_no_strip)]
    byline_action: Option<AnyView>,
) -> impl IntoView {
    view! {
        <header id="reader-header" class="vk-reader__header grid justify-items-start">
            {(!title_in_body).then(|| view! { <Heading level=HeadingLevel::H1 role=TypeRole::Display attr:id=title_id>{title}</Heading> })}
            <div class="vk-reader__byline-row">
                {move || view! { <WorkByline author=author.get() is_bot=is_bot.get() profile_id=Some("reader-author".into()) size=AvatarSize::Reader /> }}
                {byline_action.map(|action| view! { <div data-nosnippet="" class="vk-reader__byline-action">{action}</div> })}
            </div>
        </header>
    }
}

/// One number of a public card (VIEW-07, `VDR-WORK-VIEWS@r6`): the short form beside the icon,
/// the full number and the metric's name in the tooltip and the accessible name. A confirmed zero
/// keeps only the icon and reads “Chưa có …”; “tính từ” joins both texts when the total starts
/// after the work was first public.
#[component]
fn PublicWorkStat(
    name: &'static str,
    zero: &'static str,
    icon: IconName,
    count: i64,
    #[prop(optional)] since: Option<String>,
) -> impl IntoView {
    let tail = since
        .map(|day| format!(", tính từ {day}"))
        .unwrap_or_default();
    let count = count.max(0);
    let (shown, full) = if count == 0 {
        (None, format!("{zero}{tail}"))
    } else {
        (
            Some(format_vi_compact(count.unsigned_abs())),
            format!("{} {name}{tail}", format_vi_count(count)),
        )
    };
    let title = full.clone();
    let zero = shown.is_none().then_some("true");
    view! {
        <span data-nosnippet="" class="vk-work-stat inline-flex items-center" title=title data-zero=zero>
            <Icon name=icon />
            {shown.map(|n| view! { <span aria-hidden="true">{n}</span> })}
            <span class="vk-ui-visually-hidden">{full}</span>
        </span>
    }
}

/// Presentation density and ink for [`PublicWorkStats`] (CHOICE-01 A, #1346).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WorkStatsVariant {
    /// Card default (VDR-DESK-TABS@r1): `on-surface`, 22/20/20 icons, 8/24 px gaps.
    #[default]
    Default,
    /// Flat work-row foot (VDR-DESK-TABS@r2): `on-surface-variant`, 20 px icons, 14/400 numbers,
    /// 5 px icon-to-number and 14 px between metrics. Shared by Khám phá, hồ sơ and Bàn viết.
    Quiet,
}

/// Thấm → Nhận xét → Lượt xem on a public card (DISC-CARD-01): Khám phá, Đang theo dõi and the
/// profile list. `views` is `None` before counting started, so no “0” stands for a missing
/// number; `since` is the display day (dd/mm/yyyy) of the counting start, when it applies.
#[component]
pub fn PublicWorkStats(
    tham: i64,
    comments: i64,
    #[prop(optional)] views: Option<(i64, Option<String>)>,
    #[prop(optional)] variant: WorkStatsVariant,
) -> impl IntoView {
    let quiet = variant == WorkStatsVariant::Quiet;
    view! {
        <p
            class="vk-work-stats flex flex-wrap items-center"
            class:vk-work-stats--quiet=quiet
            data-variant=quiet.then_some("quiet")
            data-testid="public-work-stats"
        >
            <PublicWorkStat name="Thấm" zero="Chưa có Thấm" icon=IconName::PenFlight count=tham />
            <PublicWorkStat name="nhận xét" zero="Chưa có nhận xét" icon=IconName::ChatBubbleOutline count=comments />
            {views.map(|(count, since)| match since {
                Some(since) => view! {
                    <PublicWorkStat name="lượt xem" zero="Chưa có lượt xem" icon=IconName::VisibilityOutline count since />
                }.into_any(),
                None => view! {
                    <PublicWorkStat name="lượt xem" zero="Chưa có lượt xem" icon=IconName::VisibilityOutline count />
                }.into_any(),
            })}
        </p>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_composition_escapes_user_text_and_never_invents_a_profile() {
        let html = Owner::new().with(|| view! {
            <WorkCard title="<script>private()</script>".into()
                author=Author { image: Default::default(), name: "<b>Tác giả</b>".into(), key: None, profile: None, published_at: "2026-11-02T02:00:00Z".into(), neutral: false, is_moderator: false }
                href="/tac-pham/public?q=tho" />
        }.to_html());
        assert!(
            !html.contains("<script>") && !html.contains("<b>"),
            "{html}"
        );
        assert!(
            html.contains("&lt;script&gt;") && html.contains("02/11/2026"),
            "{html}"
        );
        assert_eq!(
            html.matches("href=").count(),
            1,
            "no invented profile link: {html}"
        );
        assert!(
            html.contains("data-tone=\"neutral\""),
            "no author ID: {html}"
        );
    }

    #[test]
    fn public_work_stats_quiet_variant_preserves_zero_and_compact_semantics() {
        let default_html = Owner::new().with(|| {
            view! { <PublicWorkStats tham=0 comments=1528 views=(96, Some("01/12/2026".into())) /> }
                .to_html()
        });
        assert!(
            default_html.contains("vk-work-stats")
                && !default_html.contains("vk-work-stats--quiet")
                && !default_html.contains("data-variant=\"quiet\""),
            "{default_html}"
        );
        assert!(
            default_html.contains("title=\"Chưa có Thấm\"")
                && default_html.contains("data-zero=\"true\"")
                && default_html.contains("title=\"1.528 nhận xét\"")
                && default_html.contains("aria-hidden=\"true\">1,5 N</span>")
                && default_html.contains("title=\"96 lượt xem, tính từ 01/12/2026\""),
            "{default_html}"
        );

        let quiet_html = Owner::new().with(|| {
            view! {
                <PublicWorkStats tham=24 comments=0 variant=WorkStatsVariant::Quiet />
            }
            .to_html()
        });
        assert!(
            quiet_html.contains("vk-work-stats--quiet")
                && quiet_html.contains("data-variant=\"quiet\"")
                && quiet_html.contains("title=\"24 Thấm\"")
                && quiet_html.contains("title=\"Chưa có nhận xét\"")
                && !quiet_html.contains("lượt xem"),
            "{quiet_html}"
        );
    }
}
