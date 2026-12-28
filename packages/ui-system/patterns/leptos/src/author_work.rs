//! The author's own work row on Bàn viết: status, private numbers, excerpt and the way to edit.

use leptos::prelude::*;
use vink_intl::{Deed, format_vi_count, utc_instant};
use vink_ui::{ButtonVariant, Icon, IconName, IconSize, LinkButton};

use crate::timestamp::{TimeMode, Timestamp};

const DRAFT_ROW_TITLE_CLASS: &str = "vk-draft-row__title wrap-anywhere";

/// Read-only facts supplied by the host; no DTO, request or endorsement command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorWorkSummary {
    pub title: String,
    pub untitled: bool,
    pub dates: AuthorWorkDates,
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
    /// The moderation strip above the row's foot (pending or rejected edit, hidden work,
    /// public title that differs from the draft).
    pub note: Option<AuthorWorkNote>,
    /// What waits for review, carried on the row as `data-review`.
    pub review: AuthorWorkReview,
}

/// The facts behind the row's date line (#1421), as RFC 3339 instants. `None` is unknown or not
/// applicable; the row never derives one from another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthorWorkDates {
    /// The first time the work was public. Publishing a later revision does not move it.
    pub first_published_at: Option<String>,
    pub created_at: Option<String>,
    /// The draft's last save; `None` without a draft.
    pub draft_saved_at: Option<String>,
}

impl AuthorWorkDates {
    /// The date the row leads with, and the last save when it came after that date. Without a
    /// leading date the save stands alone.
    fn line(&self) -> (Option<(Deed, &str)>, Option<&str>) {
        let lead = self
            .first_published_at
            .as_deref()
            .map(|at| (Deed::Published, at))
            .or_else(|| self.created_at.as_deref().map(|at| (Deed::Created, at)));
        let edit = self.draft_saved_at.as_deref().filter(|saved| {
            lead.is_none_or(|(_, led)| {
                matches!((utc_instant(saved), utc_instant(led)), (Some(s), Some(l)) if s > l)
            })
        });
        (lead, edit)
    }
}

/// What the review shield names (VDR-DESK-TABS@r1); since #1421 it looks the same in every
/// state. Not a moderation authority: the host derives it from the same facts as the status
/// labels.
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
}

/// One visible sentence below the excerpt. With a link the whole strip opens the review, and the
/// host then offers no shield for the same work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorWorkNote {
    pub tone: AuthorWorkNoteTone,
    pub text: String,
    /// The explanation only assistive technology reads.
    pub detail: Option<&'static str>,
    pub link: Option<AuthorWorkNoteLink>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorWorkNoteLink {
    /// Lets the host return focus here after the review closes.
    pub id: String,
    pub href: String,
    /// Where the strip leads, for assistive technology: the sentence alone names no action.
    pub label: &'static str,
}

impl AuthorWorkNoteTone {
    const fn icon(self) -> IconName {
        match self {
            Self::Waiting => IconName::Schedule,
            Self::Rejected => IconName::Cancel,
            Self::Hidden => IconName::VisibilityOff,
            Self::Quiet => IconName::Info,
        }
    }
}

impl AuthorWorkSummary {
    /// Whether the strip itself leads to the review.
    pub fn note_opens_review(&self) -> bool {
        self.note.as_ref().is_some_and(|note| note.link.is_some())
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
    /// No public revision yet. In the draft tab this is implicit, even during review.
    Unpublished,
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
            // #1421: the counting start reads in the tooltip and to assistive technology only.
            let spoken = match &counted_since {
                Some(date) => format!(" lượt xem, tính từ {date}"),
                None => " lượt xem".into(),
            };
            let title = format!("{formatted}{spoken}");
            view! {
                <span
                    class="vk-author-work__count vk-author-work__views inline-flex flex-wrap items-center gap-y-vk-1 [column-gap:8px] [max-inline-size:100%]"
                    class:vk-author-work__views--historical=historical
                    data-testid="author-work-views"
                    data-views-state="counted"
                    title=title
                >
                    <span class="vk-author-work__views-value inline-flex items-center [gap:5px] [max-inline-size:100%]">
                        <Icon name=IconName::VisibilityOutline />
                        <span class="wrap-anywhere whitespace-normal">
                            {formatted}
                            <span class="vk-ui-visually-hidden">{spoken}</span>
                        </span>
                    </span>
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
) -> impl IntoView {
    // CHOICE-01 B: keep selectable text inside the native read link. The explicit name
    // excludes the excerpt, and the same content stays visible when there is no read target.
    let content = move || {
        view! {
            <h3 class=DRAFT_ROW_TITLE_CLASS class:vk-author-work__untitled=move || work.with(|w| w.untitled)>
                {move || work.get().title}
            </h3>
            {move || work.get().excerpt.map(|text| view! {
                <p class="vk-author-work__excerpt m-0 wrap-anywhere" data-testid="author-work-excerpt">{text}</p>
            })}
        }
    };
    let note = Memo::new(move |_| work.with(|w| w.note.clone()));
    view! {
        <div class="vk-author-work" data-review=move || work.with(|w| w.review.id())>
            <div class="vk-draft-meta vk-author-work__status vk-author-work__eyebrow flex flex-wrap items-center gap-y-vk-1 [column-gap:10px] m-0 wrap-anywhere text-vk-on-surface-variant text-[length:var(--vk-type-caption-size)] font-vk-role-caption [&>span]:min-w-0 [&>span]:wrap-anywhere">
                <Show when=move || draft.get()>
                    <span class="vk-ui-visually-hidden">"Bản nháp"</span>
                </Show>
                {move || work.get().status.into_iter().filter(|label| !draft.get() || !matches!(label.kind, AuthorWorkLabelKind::Private | AuthorWorkLabelKind::Unpublished)).map(|label| {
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
                // #1421: publication (else creation) leads; a later save follows it.
                <span class="vk-author-work__time">
                    {move || {
                        let dates = work.with(|w| w.dates.clone());
                        let (lead, edit) = dates.line();
                        view! {
                            {lead.map(|(deed, at)| view! {
                                <span class="vk-author-work__time-lead">
                                    <Timestamp instant=at.to_owned() mode=TimeMode::Deed(deed) />
                                </span>
                            })}
                            {edit.map(|at| view! {
                                <span class="vk-author-work__time-edit">
                                    {lead.map(|_| view! { <span aria-hidden="true">"·"</span> })}
                                    <Timestamp instant=at.to_owned() mode=TimeMode::Deed(Deed::Edited) />
                                </span>
                            })}
                        }
                    }}
                </span>
            </div>
            <Show when=move || work.with(|w| w.view_href.is_some()) fallback=content>
                <a class=AUTHOR_WORK_LINK_CLASS href=move || work.get().view_href.unwrap_or_default()
                    aria-label=move || work.get().title draggable="false">
                    {content()}
                </a>
            </Show>
            <Show when=move || work.with(|w| w.editor_href.is_none())>
                <p class=AUTHOR_WORK_CONTEXT_CLASS>"Không có bản nháp để sửa"</p>
            </Show>
            // Its own memo: a new count or date must not rebuild a strip that may hold focus.
            {move || note.get().map(|note| {
                let tone = note.tone;
                let label = note.link.as_ref().map(|link| link.label);
                let body = view! {
                    <Icon name=tone.icon() />
                    <span class="vk-author-work__note-text">
                        {note.text}
                        {[note.detail, label].into_iter().flatten().map(|spoken| view! {
                            <span class="vk-ui-visually-hidden">". " {spoken}</span>
                        }).collect_view()}
                    </span>
                    {label.map(|_| view! { <Icon name=IconName::ArrowForward /> })}
                };
                match note.link {
                    Some(link) => view! {
                        <a class="vk-author-work__note" id=link.id href=link.href data-tone=tone.id() data-testid="author-work-note">
                            {body}
                        </a>
                    }.into_any(),
                    None => view! {
                        <p class="vk-author-work__note" data-tone=tone.id() data-testid="author-work-note">{body}</p>
                    }.into_any(),
                }
            })}
            <div class="vk-author-work__foot">
                <div class="vk-author-work__actions">
                    {move || work.get().editor_href.map(|href| {
                        let label = format!("Sửa {}", work.with(|w| w.title.clone()));
                        view! {
                            <LinkButton class:vk-author-work__edit=true attr:title=label.clone() attr:aria-label=label
                                attr:data-testid="author-work-edit" variant=ButtonVariant::Text leading=IconName::Edit href>
                                "Sửa"
                            </LinkButton>
                        }
                    })}
                    {review_action.map(|action| action())}
                </div>
                {move || {
                    let current = work.get();
                    let has_metrics = !draft.get() && (current.public.is_some() || current.views.shows_in_metrics());
                    let historical = current.public.is_none();
                    let never_public = !draft.get() && current.views == AuthorWorkViews::NeverPublic;
                    // Bàn viết keeps real zeros and full numbers (VIEW-12).
                    view! {
                        {has_metrics.then(|| {
                            let public = current.public.clone();
                            let views = current.views.clone();
                            view! {
                                <p class="vk-author-work__metrics flex flex-wrap items-center gap-y-vk-1 wrap-anywhere" data-testid="author-work-metrics">
                                    {public.map(|p| view! {
                                        <AuthorWorkCount name="Thấm" icon=IconName::PenFlight count=p.tham />
                                        <AuthorWorkCount name="nhận xét" icon=IconName::ChatBubbleOutline count=p.comments />
                                    })}
                                    <AuthorWorkViewsMetric views historical />
                                </p>
                            }
                        })}
                        {never_public.then(|| view! {
                            <span class="vk-ui-visually-hidden" data-testid="author-work-views-never-public">
                                "Lượt xem: chưa có số vì tác phẩm chưa từng công khai"
                            </span>
                        })}
                    }
                }}
            </div>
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
            dates: saved("2026-12-17T10:00:00Z"),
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

    fn saved(at: &str) -> AuthorWorkDates {
        AuthorWorkDates {
            draft_saved_at: Some(at.into()),
            ..Default::default()
        }
    }

    #[test]
    fn author_work_date_line_leads_with_publication_or_creation_then_a_later_edit() {
        // #1421: both tabs, visible and spoken alike.
        const CREATED: &str = "2026-11-10T10:00:00Z";
        const PUBLISHED: &str = "2026-11-12T10:00:00Z";
        const SAVED: &str = "2026-11-15T10:00:00Z";
        let render =
            |draft: bool, first: Option<&str>, created: Option<&str>, save: Option<&str>| {
                let work = AuthorWorkSummary {
                    title: "Mưa".into(),
                    untitled: false,
                    dates: AuthorWorkDates {
                        first_published_at: first.map(Into::into),
                        created_at: created.map(Into::into),
                        draft_saved_at: save.map(Into::into),
                    },
                    view_href: None,
                    editor_href: None,
                    status: vec![],
                    public: None,
                    views: AuthorWorkViews::NeverPublic,
                    excerpt: None,
                    note: None,
                    review: AuthorWorkReview::Quiet,
                };
                Owner::new()
                    .with(|| view! { <AuthorWorkRow work=Signal::stored(work) draft /> }.to_html())
            };
        let said = |day: &str| format!("lúc {day}/11/2026, 10:00 UTC");
        for draft in [false, true] {
            let html = render(draft, Some(PUBLISHED), Some(CREATED), Some(SAVED));
            let lead = html
                .find(&format!("Đăng {}", said("12")))
                .expect("publication leads");
            let edit = html
                .find(&format!("Sửa {}", said("15")))
                .expect("later edit");
            assert!(lead < edit && !html.contains("Tạo "), "{html}");

            let html = render(draft, None, Some(CREATED), Some(SAVED));
            let lead = html
                .find(&format!("Tạo {}", said("10")))
                .expect("creation leads");
            let edit = html
                .find(&format!("Sửa {}", said("15")))
                .expect("later edit");
            assert!(lead < edit && !html.contains("Đăng "), "{html}");

            // No draft, a save that is not later, or an unreadable save: the lead stands alone.
            for save in [None, Some(CREATED), Some("2026-02-30T10:00:00Z")] {
                let html = render(draft, None, Some(CREATED), save);
                assert!(
                    html.contains("Tạo lúc ") && !html.contains("Sửa lúc ") && !html.contains("·"),
                    "{save:?}: {html}"
                );
            }
            // Saved before it was first published.
            let html = render(draft, Some(SAVED), Some(CREATED), Some(PUBLISHED));
            assert!(
                html.contains("Đăng lúc ") && !html.contains("Sửa lúc "),
                "{html}"
            );

            // A provider without the dates: the save is all that is known.
            let html = render(draft, None, None, Some(SAVED));
            assert!(
                html.contains("Sửa lúc ") && !html.contains("Tạo ") && !html.contains("·"),
                "{html}"
            );
        }
    }

    #[test]
    fn drafts_omit_redundant_visibility_labels_by_meaning_not_by_icon() {
        let render = |draft: bool, label: AuthorWorkLabel| {
            let work = AuthorWorkSummary {
                title: "Mưa".into(),
                untitled: false,
                dates: saved("2026-12-17T10:00:00Z"),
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
            let unpublished = AuthorWorkLabel {
                kind: AuthorWorkLabelKind::Unpublished,
                ..AuthorWorkLabel::new(
                    "Chưa có bản công khai",
                    "Chưa có bản công khai",
                    icon,
                    AuthorWorkLabelTone::Quiet,
                )
            };
            assert!(render(false, unpublished).contains("Chưa có bản công khai"));
            assert!(!render(true, unpublished).contains("Chưa có bản công khai"));
            assert!(render(true, label).contains("Chỉ mình tôi"), "{icon:?}");
        }
    }

    #[test]
    fn author_work_row_has_excerpt_review_tone_and_a_sibling_note_link() {
        // VDR-DESK-TABS@r2: title link → excerpt → strip link → Sửa; the shield's tone is a
        // row fact.
        let summary = AuthorWorkSummary {
            title: "Chiều ga cũ".into(),
            untitled: false,
            dates: saved("2026-12-17T10:00:00Z"),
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
                detail: Some("Người đọc vẫn thấy bản đang đăng"),
                link: Some(AuthorWorkNoteLink {
                    id: "review-w1".into(),
                    href: "/desk?review=w1".into(),
                    label: "Xem kiểm duyệt",
                }),
            }),
            review: AuthorWorkReview::Waiting,
        };
        let render = |summary: AuthorWorkSummary| {
            Owner::new().with(|| view! { <AuthorWorkRow work=Signal::stored(summary) /> }.to_html())
        };
        let mut unlinked = summary.clone();
        unlinked.note.as_mut().unwrap().link = None;
        assert!(summary.note_opens_review() && !unlinked.note_opens_review());
        let html = render(summary);
        let main = html.find("href=\"/w/w1\"").unwrap();
        let excerpt = html.find("author-work-excerpt").unwrap();
        let edit = html.find("href=\"/desk/w1\"").unwrap();
        let note = html.find("href=\"/desk?review=w1\"").unwrap();
        assert!(main < excerpt && excerpt < note && note < edit, "{html}");
        assert!(
            html.contains("data-review=\"waiting\"")
                && html.contains("data-tone=\"waiting\"")
                && html.contains("id=\"review-w1\"")
                && html.contains("Xem kiểm duyệt")
                && html.contains("data-icon=\"arrow-forward\""),
            "{html}"
        );
        // The link contains the excerpt, but its accessible name is the title alone (AC-07).
        let link = &html[main..main + html[main..].find("</a>").unwrap()];
        assert!(
            link.contains("aria-label=\"Chiều ga cũ\"")
                && link.contains("Sân ga")
                && !link.contains("<svg"),
            "{link}"
        );
        // Without a way on the strip is plain text and shows no arrow.
        let html = render(unlinked);
        assert!(
            html.contains("author-work-note")
                && !html.contains("Xem kiểm duyệt")
                && !html.contains("data-icon=\"arrow-forward\""),
            "{html}"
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
            dates: saved("2026-11-25T10:00:00Z"),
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
                    "Chưa rõ bản mới",
                    "Chưa rõ trạng thái bản mới",
                    IconName::Help,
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
                && public_counted.contains("title=\"12.345 lượt xem, tính từ 01/12/2026\"")
                && public_counted.contains(" lượt xem, tính từ 01/12/2026</span>")
                && !public_counted.contains("Tính từ")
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
