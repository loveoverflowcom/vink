//! The author's own work row on Bàn viết: status, private numbers, excerpt and the way to edit.

use leptos::prelude::*;
use vink_intl::format_vi_count;
use vink_ui::{ButtonVariant, Icon, IconName, IconSize, Link, LinkButton, LinkVariant};

use crate::timestamp::Timestamp;

const DRAFT_ROW_TITLE_CLASS: &str = "vk-draft-row__title wrap-anywhere";

/// Read-only facts supplied by the host; no DTO, request or endorsement command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorWorkSummary {
    pub title: String,
    pub untitled: bool,
    pub updated_at: String,
    /// The card's main link (#1153): where the author reads the work first. `None` leaves the
    /// card without a link; editing is never the main link.
    pub view_href: Option<String>,
    /// The separate “Sửa” action, only for a draft the author can edit.
    pub editor_href: Option<String>,
    pub status: Vec<AuthorWorkLabel>,
    pub public: Option<AuthorWorkPublic>,
    pub views: AuthorWorkViews,
    /// The author's own excerpt (VDR-DESK-TABS@r1), at most two lines on the card.
    pub excerpt: Option<String>,
    /// The flush moderation strip below the excerpt (pending or rejected edit, hidden work,
    /// public title that differs from the draft).
    pub note: Option<AuthorWorkNote>,
    /// Tone of the host's review action (the shield), carried on the row as `data-review`.
    pub review: AuthorWorkReview,
}

impl AuthorWorkSummary {
    /// True when the row renders a linked review strip, so the host hides the duplicate shield.
    pub fn has_review_link(&self) -> bool {
        self.note
            .as_ref()
            .is_some_and(|n| n.safe_destination().is_some())
    }
}

/// What the review shield signals (VDR-DESK-TABS@r1). Not a moderation authority: the host
/// derives it from the same facts as the status labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AuthorWorkReview {
    #[default]
    Quiet,
    Waiting,
    Rejected,
}

impl AuthorWorkReview {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::Waiting => "waiting",
            Self::Rejected => "rejected",
        }
    }

    /// The shield's accessible name and tooltip.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Quiet => "Xem kiểm duyệt",
            Self::Waiting => "Xem kiểm duyệt: có bản đang chờ",
            Self::Rejected => "Xem kiểm duyệt: có bản không được duyệt",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthorWorkNoteTone {
    Waiting,
    Rejected,
    Hidden,
    Quiet,
}

impl AuthorWorkNoteTone {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Rejected => "rejected",
            Self::Hidden => "hidden",
            Self::Quiet => "quiet",
        }
    }

    pub const fn icon(self) -> IconName {
        match self {
            Self::Waiting => IconName::Schedule,
            Self::Rejected => IconName::Error,
            Self::Hidden => IconName::VisibilityOff,
            Self::Quiet => IconName::InfoOutline,
        }
    }
}

/// One short sentence and optional AT-only explanation; when `href` is a safe destination,
/// the entire strip renders as a link with a trailing arrow and suppresses the row's shield.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorWorkNote {
    pub tone: AuthorWorkNoteTone,
    /// One short visible sentence (plus public title suffix when it differs from draft title).
    pub text: String,
    /// Optional extra explanation for assistive technology only (`vk-ui-visually-hidden`).
    pub detail: Option<String>,
    /// Optional DOM id for focus recovery when the strip opens the review dialog.
    pub id: Option<String>,
    /// Destination URL; when `Some` (and valid via `vink_ui::safe_href`), the entire strip
    /// renders as a link with a trailing arrow and suppresses the row's review shield.
    pub href: Option<String>,
}

impl AuthorWorkNote {
    pub fn safe_destination(&self) -> Option<&str> {
        self.href.as_deref().and_then(vink_ui::safe_href)
    }
}

/// Selective tonal emphasis for Work Views r3 status badges (no tertiary while DQ-10 is OPEN).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthorWorkLabelTone {
    Quiet,
    Ok,
    Attn,
    Bad,
}

impl AuthorWorkLabelTone {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::Ok => "ok",
            Self::Attn => "attn",
            Self::Bad => "bad",
        }
    }

    const fn classes(self) -> &'static str {
        match self {
            Self::Quiet => "py-[3px] ps-0 pe-vk-1 text-vk-on-surface-variant",
            Self::Ok => {
                "py-[3px] ps-vk-2 pe-[10px] rounded-vk-sm bg-vk-success-container text-vk-on-success-container"
            }
            Self::Attn => {
                "py-[3px] ps-vk-2 pe-[10px] rounded-vk-sm bg-vk-secondary-container text-vk-on-secondary-container"
            }
            Self::Bad => {
                "py-[3px] ps-vk-2 pe-[10px] rounded-vk-sm bg-vk-error-container text-vk-on-error-container"
            }
        }
    }
}

/// What a label says, where the row decides by meaning. The icon is only how it looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthorWorkLabelKind {
    #[default]
    Status,
    /// Only the author can read the work. The draft list already says so and leaves it out.
    Private,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthorWorkLabel {
    pub kind: AuthorWorkLabelKind,
    pub short: &'static str,
    pub detail: &'static str,
    pub icon: IconName,
    pub tone: AuthorWorkLabelTone,
}

impl AuthorWorkLabel {
    pub const fn new(
        short: &'static str,
        detail: &'static str,
        icon: IconName,
        tone: AuthorWorkLabelTone,
    ) -> Self {
        Self {
            kind: AuthorWorkLabelKind::Status,
            short,
            detail,
            icon,
            tone,
        }
    }

    pub const fn private(self) -> Self {
        Self {
            kind: AuthorWorkLabelKind::Private,
            ..self
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorWorkPublic {
    pub title: Option<String>,
    pub tham: Option<i64>,
    pub comments: Option<i64>,
}

/// Author-private view totals (`VIEW-07..12`, `UX-01..10`), independent of `current_public`
/// so historical totals survive when a work becomes private or withdrawn (`OQ-1 = A`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthorWorkViews {
    Counted {
        count: i64,
        counted_since: Option<String>,
    },
    NotStarted,
    NeverPublic,
    Unavailable,
}

impl AuthorWorkViews {
    pub fn shows_in_metrics(&self) -> bool {
        !matches!(self, Self::NeverPublic)
    }
}

const AUTHOR_WORK_LINK_CLASS: &str = "vk-draft-row__link";

const AUTHOR_WORK_CONTEXT_CLASS: &str = "vk-author-work__context m-0 wrap-anywhere";

#[component]
fn AuthorWorkCount(name: &'static str, icon: IconName, count: Option<i64>) -> impl IntoView {
    let formatted = count.map(format_vi_count);
    let title = formatted.as_ref().map_or_else(
        || format!("Chưa tải được số {name}"),
        |n| format!("{n} {name}"),
    );
    view! {
        <span class="vk-author-work__count inline-flex items-center [gap:5px] wrap-anywhere [max-inline-size:100%]" title=title>
            <Icon name=icon />
            {match formatted {
                Some(n) => view! { <span>{n}<span class="vk-ui-visually-hidden">" " {name}</span></span> }.into_any(),
                None => view! { <span>"— " {name}<span class="vk-ui-visually-hidden">" (chưa tải được)"</span></span> }.into_any(),
            }}
        </span>
    }
}

#[component]
fn AuthorWorkViewsMetric(views: AuthorWorkViews, historical: bool) -> impl IntoView {
    match views {
        AuthorWorkViews::Counted {
            count,
            counted_since,
        } => {
            let formatted = format_vi_count(count);
            let title = match &counted_since {
                Some(date) => format!("{formatted} lượt xem, tính từ {date}"),
                None => format!("{formatted} lượt xem"),
            };
            view! {
                <span
                    class="vk-author-work__count vk-author-work__views inline-flex flex-wrap items-center gap-y-vk-1 [column-gap:5px] [max-inline-size:100%]"
                    class:vk-author-work__views--historical=historical
                    data-testid="author-work-views"
                    data-views-state="counted"
                    title=title
                >
                    <span class="vk-author-work__views-value inline-flex items-center [gap:5px] [max-inline-size:100%]">
                        <Icon name=IconName::VisibilityOutline />
                        <span class="wrap-anywhere whitespace-normal">
                            {formatted}
                            <span class="vk-ui-visually-hidden">" lượt xem"</span>
                        </span>
                    </span>
                    {counted_since.map(|date| view! {
                        <span class="vk-author-work__views-since">{format!("Tính từ {date}")}</span>
                    })}
                </span>
            }
            .into_any()
        }
        state @ (AuthorWorkViews::NotStarted | AuthorWorkViews::Unavailable) => {
            let (state, value, description) = if state == AuthorWorkViews::NotStarted {
                ("not_started", "0", "0 lượt xem, chưa bắt đầu thống kê")
            } else {
                ("unavailable", "—", "Lượt xem: chưa tải được")
            };
            view! {
                <span
                    class="vk-author-work__count vk-author-work__views inline-flex items-center [gap:5px] [max-inline-size:100%]"
                    class:vk-author-work__views--historical=historical
                    class:vk-author-work__views--off=state == "unavailable"
                    data-testid="author-work-views"
                    data-views-state=state
                >
                    <Icon name=IconName::VisibilityOutline />
                    <span aria-hidden="true">{value}</span>
                    <span class="vk-ui-visually-hidden">{description}</span>
                </span>
            }
            .into_any()
        }
        AuthorWorkViews::NeverPublic => ().into_any(),
    }
}

#[component]
pub fn AuthorWorkRow(
    #[prop(into)] work: Signal<AuthorWorkSummary>,
    #[prop(optional, into)] draft: Signal<bool>,
    #[prop(optional)] review_action: Option<Children>,
    #[prop(optional)] on_review_note: Option<Callback<leptos::ev::MouseEvent>>,
) -> impl IntoView {
    // Flat row (VDR-DESK-TABS@r2, CHOICE-01 A): title-only main link stays first in DOM and
    // stretches over the row via `::after`; eyebrow draws above it via CSS order. Note strip,
    // actions and metrics sit above the overlay in Tab order: title → note → Sửa → shield.
    let has_review_action = review_action.is_some();
    let review_slot = review_action.map(|action| action());
    view! {
        <div class="vk-author-work [min-inline-size:0]"
            data-review=move || work.with(|w| w.review.id())>
            <div class="vk-author-work__main">
                <h3 class=DRAFT_ROW_TITLE_CLASS class:vk-author-work__untitled=move || work.with(|w| w.untitled)>
                    <Show
                        when=move || work.with(|w| w.view_href.is_some())
                        fallback=move || view! { {move || work.get().title} }
                    >
                        <Link
                            href=Signal::derive(move || work.get().view_href.unwrap_or_default())
                            attr:class=AUTHOR_WORK_LINK_CLASS
                            variant=LinkVariant::Standalone
                        >
                            {move || work.get().title}
                        </Link>
                    </Show>
                </h3>
                <div class="vk-draft-meta vk-author-work__status vk-author-work__eyebrow flex flex-wrap items-center gap-y-vk-1 [column-gap:10px] m-0 wrap-anywhere text-vk-on-surface-variant text-[length:var(--vk-type-caption-size)] font-vk-role-caption [&>span]:min-w-0 [&>span]:wrap-anywhere">
                    <Show when=move || draft.get()>
                        <span class="vk-ui-visually-hidden">"Bản nháp "</span>
                    </Show>
                    {move || work.get().status.into_iter().filter(|label| !draft.get() || label.kind != AuthorWorkLabelKind::Private).map(|label| {
                        // The “Đã đăng” tab already says it: a live public work shows no chip and
                        // keeps the words for assistive technology only.
                        if label.tone == AuthorWorkLabelTone::Ok {
                            return view! {
                                <span class="vk-ui-visually-hidden" data-tone=label.tone.id()>{label.detail}</span>
                            }.into_any();
                        }
                        let class = format!(
                            "vk-author-work__label inline-flex items-center gap-vk-1 [max-inline-size:100%] {}",
                            label.tone.classes()
                        );
                        view! {
                            <span class=class data-tone=label.tone.id() title=label.detail>
                                <Icon name=label.icon size=IconSize::Small />
                                <span aria-hidden="true">{label.short}</span>
                                <span class="vk-ui-visually-hidden">{label.detail}</span>
                            </span>
                        }.into_any()
                    }).collect_view()}
                    // In “Bản nháp” only the date shows visually; “Cập nhật ” stays for AT.
                    <span class="vk-author-work__time">
                        <span class:vk-ui-visually-hidden=move || draft.get()>"Cập nhật "</span>
                        {move || view! { <Timestamp instant=work.get().updated_at /> }}
                    </span>
                </div>
                {move || work.get().excerpt.map(|text| view! {
                    <p class="vk-author-work__excerpt m-0 wrap-anywhere" data-testid="author-work-excerpt">{text}</p>
                })}
                <Show when=move || work.with(|w| w.editor_href.is_none())>
                    <p class=AUTHOR_WORK_CONTEXT_CLASS>"Không có bản nháp để sửa"</p>
                </Show>
            </div>
            {move || work.get().note.map(|note| {
                let icon = note.tone.icon();
                let tone = note.tone.id();
                let id = note.id.clone();
                let href = note.safe_destination().map(str::to_owned);
                let text = note.text;
                let detail = note.detail;
                let body = view! {
                    <span class="vk-author-work__note-icon" aria-hidden="true">
                        <Icon name=icon size=IconSize::Small />
                    </span>
                    <span class="vk-author-work__note-body">
                        {text}
                        {detail.map(|d| view! {
                            <span class="vk-ui-visually-hidden">" " {d}</span>
                        })}
                    </span>
                };
                if let Some(href) = href {
                    view! {
                        <a
                            id=id
                            class="vk-author-work__note vk-author-work__note--link"
                            data-tone=tone
                            data-testid="author-work-note"
                            href=href
                            on:click=move |ev| {
                                if let Some(cb) = on_review_note {
                                    cb.run(ev);
                                }
                            }
                        >
                            {body}
                            <span class="vk-author-work__note-arrow" aria-hidden="true">
                                <Icon name=IconName::ArrowForward size=IconSize::Small />
                            </span>
                        </a>
                    }
                    .into_any()
                } else {
                    view! {
                        <p
                            id=id
                            class="vk-author-work__note m-0 wrap-anywhere"
                            data-tone=tone
                            data-testid="author-work-note"
                        >
                            {body}
                        </p>
                    }
                    .into_any()
                }
            })}
            <div class="vk-author-work__foot">
                <div class="vk-author-work__actions flex flex-wrap items-center [min-inline-size:0] [max-inline-size:100%]">
                    {move || work.get().editor_href.map(|href| {
                        let label = format!("Sửa {}", work.with(|w| w.title.clone()));
                        view! {
                            <LinkButton class:vk-author-work__edit=true attr:title=label.clone() attr:aria-label=label
                                attr:data-testid="author-work-edit" variant=ButtonVariant::Text leading=IconName::Edit href>
                                "Sửa"
                            </LinkButton>
                        }
                    })}
                    {has_review_action.then_some(review_slot)}
                </div>
                {move || {
                    let current = work.get();
                    let has_metrics = !draft.get() && (current.public.is_some() || current.views.shows_in_metrics());
                    let historical = current.public.is_none();
                    // Bàn viết keeps real zeros (VIEW-12); an all-zero row only steps back.
                    let zero = current.public.as_ref().is_none_or(|p| p.tham == Some(0) && p.comments == Some(0))
                        && matches!(current.views, AuthorWorkViews::Counted { count: 0, .. } | AuthorWorkViews::NotStarted);
                    has_metrics.then(|| {
                        let public = current.public.clone();
                        let views = current.views.clone();
                        view! {
                            <p class="vk-author-work__metrics flex flex-wrap items-center gap-y-vk-1 [column-gap:14px] wrap-anywhere"
                                class:vk-author-work__metrics--zero=zero data-testid="author-work-metrics">
                                {public.map(|p| view! {
                                    <AuthorWorkCount name="Thấm" icon=IconName::PenFlight count=p.tham />
                                    <AuthorWorkCount name="nhận xét" icon=IconName::ChatBubbleOutline count=p.comments />
                                })}
                                <AuthorWorkViewsMetric views historical />
                            </p>
                        }
                    })
                }}
            </div>
            <Show when=move || !draft.get() && work.with(|w| w.views == AuthorWorkViews::NeverPublic)>
                <span class="vk-ui-visually-hidden" data-testid="author-work-views-never-public">
                    "Lượt xem: chưa có số vì tác phẩm chưa từng công khai"
                </span>
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn author_work_row_reads_first_and_keeps_edit_a_separate_link() {
        // #1153: the main link opens the view; “Sửa” is its sibling and only with a draft.
        let summary = |view: Option<&str>, edit: Option<&str>| AuthorWorkSummary {
            title: "Mưa".into(),
            untitled: false,
            updated_at: "2026-12-17T10:00:00Z".into(),
            view_href: view.map(Into::into),
            editor_href: edit.map(Into::into),
            status: vec![],
            public: None,
            views: AuthorWorkViews::NeverPublic,
            excerpt: None,
            note: None,
            review: AuthorWorkReview::Quiet,
        };
        let render = |summary: AuthorWorkSummary| {
            Owner::new().with(|| view! { <AuthorWorkRow work=Signal::stored(summary) /> }.to_html())
        };
        let both = render(summary(Some("/w/w1"), Some("/desk/w1")));
        let main = both
            .find("href=\"/w/w1\"")
            .expect("main link opens the view");
        let edit = both.find("href=\"/desk/w1\"").expect("edit link");
        assert!(main < edit, "{both}");
        assert_eq!(
            both.matches("<a").count(),
            2,
            "two sibling links, none nested: {both}"
        );
        assert!(both.contains("aria-label=\"Sửa Mưa\""), "{both}");
        let read_only = render(summary(Some("/w/w1"), None));
        assert!(
            !read_only.contains("author-work-edit")
                && read_only.contains("Không có bản nháp để sửa")
        );
        let static_card = render(summary(None, Some("/desk/w1")));
        assert_eq!(
            static_card.matches("<a").count(),
            1,
            "only Sửa is a link: {static_card}"
        );
    }

    #[test]
    fn the_draft_list_drops_the_private_label_by_meaning_not_by_icon() {
        let render = |draft: bool, label: AuthorWorkLabel| {
            let work = AuthorWorkSummary {
                title: "Mưa".into(),
                untitled: false,
                updated_at: "2026-12-17T10:00:00Z".into(),
                view_href: Some("/w/w1".into()),
                editor_href: None,
                status: vec![label],
                public: None,
                views: AuthorWorkViews::NeverPublic,
                excerpt: None,
                note: None,
                review: AuthorWorkReview::Quiet,
            };
            Owner::new()
                .with(|| view! { <AuthorWorkRow work=Signal::stored(work) draft /> }.to_html())
        };
        for icon in [IconName::Lock, IconName::VisibilityOff] {
            let label = AuthorWorkLabel::new(
                "Chỉ mình tôi",
                "Chỉ mình tôi",
                icon,
                AuthorWorkLabelTone::Quiet,
            );
            assert!(render(false, label.private()).contains("Chỉ mình tôi"));
            assert!(!render(true, label.private()).contains("Chỉ mình tôi"));
            assert!(render(true, label).contains("Chỉ mình tôi"), "{icon:?}");
        }
    }

    #[test]
    fn author_work_row_v3_has_excerpt_review_tone_and_a_sibling_note_link() {
        // VDR-DESK-TABS@r2, CHOICE-01 A: title link first in DOM; linked review strip sits
        // between main content and foot actions/metrics and carries an arrow; unsafe href falls
        // back to a static note without an arrow.
        let summary = AuthorWorkSummary {
            title: "Chiều ga cũ".into(),
            untitled: false,
            updated_at: "2026-12-17T10:00:00Z".into(),
            view_href: Some("/w/w1".into()),
            editor_href: Some("/desk/w1".into()),
            status: vec![],
            public: Some(AuthorWorkPublic {
                title: None,
                tham: Some(0),
                comments: Some(0),
            }),
            views: AuthorWorkViews::Counted {
                count: 0,
                counted_since: None,
            },
            excerpt: Some("Sân ga cũ còn chiếc ghế đá\ntàu đi rồi gió vẫn chưa đi…".into()),
            note: Some(AuthorWorkNote {
                tone: AuthorWorkNoteTone::Waiting,
                text: "Bản sửa đang chờ duyệt".into(),
                detail: Some("Người đọc vẫn thấy bản đang đăng.".into()),
                id: Some("desk-review-note-w1".into()),
                href: Some("/desk?review=w1".into()),
            }),
            review: AuthorWorkReview::Waiting,
        };
        assert!(summary.has_review_link());
        let html = Owner::new()
            .with(|| view! { <AuthorWorkRow work=Signal::stored(summary.clone()) /> }.to_html());
        let main = html.find("href=\"/w/w1\"").unwrap();
        let excerpt = html.find("author-work-excerpt").unwrap();
        let note = html.find("href=\"/desk?review=w1\"").unwrap();
        let edit = html.find("href=\"/desk/w1\"").unwrap();
        let metrics = html.find("data-testid=\"author-work-metrics\"").unwrap();
        assert!(
            main < excerpt && excerpt < note && note < edit && edit < metrics,
            "{html}"
        );
        assert!(
            html.contains("data-review=\"waiting\"")
                && html.contains("data-tone=\"waiting\"")
                && html.contains("id=\"desk-review-note-w1\"")
                && html.contains("vk-author-work__note--link")
                && html.contains("data-icon=\"arrow-forward\"")
                && html.contains("Người đọc vẫn thấy bản đang đăng.")
                && html.contains("vk-author-work__metrics--zero")
                && !html.contains("Bản công khai:")
                && !html.contains("bg-vk-bg-content")
                && !html.contains("rounded-vk-card"),
            "{html}"
        );
        // Main link encloses only the title (metrics and status stay outside).
        let main_end = html[main..].find("</a>").unwrap() + main;
        let main_slice = &html[main..main_end];
        assert!(
            main_slice.contains("Chiều ga cũ")
                && !main_slice.contains("author-work-metrics")
                && !main_slice.contains("author-work-excerpt"),
            "{main_slice}"
        );

        let mut static_note = summary.clone();
        static_note.note = Some(AuthorWorkNote {
            tone: AuthorWorkNoteTone::Quiet,
            text: "Người đọc đang thấy “Bản cũ”.".into(),
            detail: None,
            id: None,
            href: None,
        });
        assert!(!static_note.has_review_link());
        let static_html = Owner::new()
            .with(|| view! { <AuthorWorkRow work=Signal::stored(static_note) /> }.to_html());
        assert!(
            static_html.contains("<p")
                && static_html.contains("data-tone=\"quiet\"")
                && !static_html.contains("arrow-forward")
                && !static_html.contains("vk-author-work__note--link"),
            "{static_html}"
        );

        let mut unsafe_note = summary;
        unsafe_note.note = Some(AuthorWorkNote {
            tone: AuthorWorkNoteTone::Waiting,
            text: "Bản sửa đang chờ duyệt".into(),
            detail: None,
            id: None,
            href: Some("javascript:alert(1)".into()),
        });
        assert!(!unsafe_note.has_review_link());
        let unsafe_html = Owner::new()
            .with(|| view! { <AuthorWorkRow work=Signal::stored(unsafe_note) /> }.to_html());
        assert!(
            !unsafe_html.contains("javascript:")
                && !unsafe_html.contains("arrow-forward")
                && !unsafe_html.contains("vk-author-work__note--link"),
            "{unsafe_html}"
        );

        // Draft tab keeps visible “Sửa”, hides “Bản nháp ” and “Cập nhật ” visually, and has no
        // folded-page icon.
        let draft_work = AuthorWorkSummary {
            title: "Nháp mới".into(),
            untitled: false,
            updated_at: "2026-12-17T10:00:00Z".into(),
            view_href: Some("/desk/d1/read".into()),
            editor_href: Some("/desk/d1".into()),
            status: vec![],
            public: None,
            views: AuthorWorkViews::NeverPublic,
            excerpt: None,
            note: None,
            review: AuthorWorkReview::Quiet,
        };
        let draft_html = Owner::new().with(|| {
            view! { <AuthorWorkRow work=Signal::stored(draft_work) draft=true /> }.to_html()
        });
        assert!(
            draft_html.contains(">Sửa<")
                && draft_html.contains("class=\"vk-ui-visually-hidden\">Bản nháp </span>")
                && !draft_html.contains("insert-drive-file-outline"),
            "{draft_html}"
        );

        assert_eq!(
            AuthorWorkReview::Rejected.label(),
            "Xem kiểm duyệt: có bản không được duyệt"
        );
    }

    #[test]
    fn author_work_row_enforces_d01_order_d02_no_read_and_all_view_states() {
        let base = |public: Option<AuthorWorkPublic>, views: AuthorWorkViews| AuthorWorkSummary {
            title: "Mưa trên phố cũ".into(),
            untitled: false,
            updated_at: "2026-11-25T10:00:00Z".into(),
            view_href: Some("/w/w1".into()),
            editor_href: Some("/desk/w1".into()),
            status: vec![
                AuthorWorkLabel::new(
                    "Đã đăng",
                    "Đã đăng",
                    IconName::Check,
                    AuthorWorkLabelTone::Ok,
                ),
                AuthorWorkLabel::new(
                    "Bản mới chờ duyệt",
                    "Bản mới chờ duyệt",
                    IconName::Schedule,
                    AuthorWorkLabelTone::Attn,
                ),
                AuthorWorkLabel::new(
                    "Có bản sửa",
                    "Đã đăng · Có bản sửa",
                    IconName::Edit,
                    AuthorWorkLabelTone::Quiet,
                ),
            ],
            public,
            views,
            excerpt: None,
            note: None,
            review: AuthorWorkReview::Quiet,
        };
        let render = |summary: AuthorWorkSummary| {
            Owner::new().with(|| view! { <AuthorWorkRow work=Signal::stored(summary) /> }.to_html())
        };

        let public_counted = render(base(
            Some(AuthorWorkPublic {
                title: None,
                tham: Some(1_004),
                comments: Some(25),
            }),
            AuthorWorkViews::Counted {
                count: 12_345,
                counted_since: Some("01/12/2026".into()),
            },
        ));
        let idx_tham = public_counted.find("data-icon=\"pen-flight\"").unwrap();
        let idx_comments = public_counted
            .find("data-icon=\"chat-bubble-outline\"")
            .unwrap();
        let idx_views = public_counted
            .find("data-icon=\"visibility-outline\"")
            .unwrap();
        assert!(
            idx_tham < idx_comments && idx_comments < idx_views,
            "D-01 order Thấm -> Nhận xét -> Lượt xem: {public_counted}"
        );
        assert!(
            !public_counted.contains("vk-author-work__reader")
                && !public_counted.contains("Đọc bản công khai"),
            "D-02 removes Read link completely: {public_counted}"
        );
        assert!(
            public_counted.contains("1.004")
                && public_counted.contains("12.345")
                && public_counted.contains("Tính từ 01/12/2026")
                && public_counted.contains("data-views-state=\"counted\"")
                && public_counted.contains("data-tone=\"ok\"")
                && public_counted.contains("data-tone=\"attn\"")
                && public_counted.contains("data-tone=\"quiet\""),
            "{public_counted}"
        );

        let private_historical = render(base(
            None,
            AuthorWorkViews::Counted {
                count: 3,
                counted_since: None,
            },
        ));
        assert!(
            private_historical.contains("vk-author-work__views--historical")
                && private_historical.contains("data-icon=\"visibility-outline\"")
                && !private_historical.contains("data-icon=\"pen-flight\"")
                && !private_historical.contains("data-icon=\"chat-bubble-outline\""),
            "OQ-1=A keeps historical views without Thấm/Nhận xét: {private_historical}"
        );

        let counted_zero = render(base(
            None,
            AuthorWorkViews::Counted {
                count: 0,
                counted_since: None,
            },
        ));
        assert!(counted_zero.contains("data-views-state=\"counted\""));
        assert!(counted_zero.contains("title=\"0 lượt xem\""));
        assert!(!counted_zero.contains("chưa bắt đầu thống kê"));

        for (views, state, value, reason) in [
            (
                AuthorWorkViews::NotStarted,
                "not_started",
                "0",
                "0 lượt xem, chưa bắt đầu thống kê",
            ),
            (
                AuthorWorkViews::Unavailable,
                "unavailable",
                "—",
                "Lượt xem: chưa tải được",
            ),
        ] {
            let off = render(base(None, views));
            assert!(
                off.contains(&format!("data-views-state=\"{state}\"")),
                "{off}"
            );
            assert!(off.contains("data-icon=\"visibility-outline\""), "{off}");
            assert!(
                off.contains(&format!("aria-hidden=\"true\">{value}</span>")),
                "{off}"
            );
            assert!(
                off.contains(&format!("class=\"vk-ui-visually-hidden\">{reason}</span>"))
                    && !off.contains(&format!("title=\"{reason}\"")),
                "{off}"
            );
        }

        let never_public = render(base(None, AuthorWorkViews::NeverPublic));
        assert!(
            !never_public.contains("data-testid=\"author-work-metrics\"")
                && never_public.contains("data-testid=\"author-work-views-never-public\""),
            "{never_public}"
        );
    }
}
