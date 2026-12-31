//! `/feedback`: two lane tabs (`Phản hồi tài khoản`, `Báo cáo chuyển lên`), each with its own
//! cursor (CHOICE-01). The status chips filter only the rows already loaded. Rows never carry
//! the reporter's identity or words, and never nest author links inside the report link.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, ContentRegion, EmptyKind, FilterChip, Heading,
    HeadingLevel, Icon, IconName, ListEnd, PanelContent, Problem, ProblemKind, RecoveryAction,
    RecoveryIntent, SkeletonShape, TabItem, Tabs,
};

use super::FeedbackStore;
use super::state::{
    InboxTab, PersonDisplay, StatusFilter, detail_href, item_dom_id, matches_filter, reason_label,
    row_kind_pill, show_filter_scope_note, status_kind, status_label, target_view,
};
use crate::api::StaffReportSummary;

fn tab_id(tab: InboxTab) -> String {
    format!("fb-tab-{}", tab.key())
}

fn author_inline(person: PersonDisplay) -> AnyView {
    match person.member_href {
        Some(href) => view! {
            <a class="vk-admin-row__author" href=href>{person.name}</a>
        }
        .into_any(),
        None => view! {
            <span class="vk-admin-row__author-plain">{person.name}</span>
        }
        .into_any(),
    }
}

#[component]
pub fn FeedbackInboxPage() -> impl IntoView {
    let store = FeedbackStore::get();
    store.ensure_loaded(store.active_tab.get_untracked());

    let active_tab = store.active_tab;
    let filter = store.filter;
    let queue = move || store.queue(active_tab.get());

    let visible = Memo::new(move |_| {
        let f = filter.get();
        queue().with(|q| {
            q.items
                .iter()
                .filter(|r| matches_filter(r, f))
                .cloned()
                .collect::<Vec<_>>()
        })
    });

    let region_state = Signal::derive(move || {
        let count = visible.with(Vec::len);
        let filter_active = filter.get() != StatusFilter::All;
        queue().with(|q| q.region(count, filter_active))
    });

    let summary_text = Signal::derive(move || {
        let tab = active_tab.get();
        let f = filter.get();
        let count = visible.with(Vec::len);
        store
            .queue(tab)
            .with(|q| super::state::summary(tab, q, count, f))
    });

    let problem = Signal::derive(move || {
        let failed = queue().with(|q| q.failed())?;
        let mut p = match failed {
            ProblemKind::Network => Problem::new(
                failed,
                "Chưa tải được hộp phản hồi",
                "Không kết nối được tới máy chủ. Các mục đã tải trước đó (nếu có) vẫn được giữ.",
            ),
            other => Problem::fallback(other),
        };
        if failed.allows(RecoveryIntent::Retry)
            && let Ok(with_retry) = p.clone().with_action(RecoveryIntent::Retry, "Thử lại")
        {
            p = with_retry;
        }
        Some(p)
    });

    let empty = Signal::derive(move || {
        let tab = active_tab.get();
        let f = filter.get();
        let raw_len = queue().with(|q| q.items.len());
        if raw_len == 0 || f == StatusFilter::All {
            PanelContent::empty(
                EmptyKind::FirstUse,
                format!("Hộp {} đang trống", tab.noun()),
                "",
                Vec::new(),
            )
            .ok()
        } else {
            PanelContent::empty(
                EmptyKind::NoResults,
                "Không có mục đã tải nào khớp trạng thái",
                format!(
                    "Trạng thái “{}” chỉ lọc trên {raw_len} mục đã tải của tab {}. Hãy tải thêm trang hoặc chọn Mọi trạng thái.",
                    f.label(),
                    tab.label()
                ),
                vec![RecoveryAction {
                    intent: RecoveryIntent::ClearFilter,
                    label: "Xóa bộ lọc".into(),
                }],
            )
            .ok()
        }
    });

    let on_recover = Callback::new(move |intent: RecoveryIntent| match intent {
        RecoveryIntent::Retry => store.retry_active(),
        RecoveryIntent::ClearFilter => filter.set(StatusFilter::All),
        _ => {}
    });

    let has_more = Signal::derive(move || queue().with(|q| q.has_more()));
    let loaded = Signal::derive(move || queue().with(|q| q.loaded()));
    let reading = Signal::derive(move || queue().with(|q| q.reading()));
    let read_state = move |label: &'static str| {
        Signal::derive(move || {
            if reading.get() {
                ActionState::pending(label)
            } else {
                ActionState::Enabled
            }
        })
    };

    let tabs = InboxTab::ALL
        .map(|tab| TabItem::new(tab, tab_id(tab), "fb-panel", tab.label()))
        .to_vec();

    view! {
        <section id="feedback-page" class="vk-admin-page" aria-labelledby="feedback-heading">
            <header class="vk-admin-page__header">
                <div id="feedback-heading" class="vk-admin-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1 id="admin-page-title">"Phản hồi"</Heading>
                </div>
            </header>

            <section id="fb-queue-section" class="vk-admin-page" aria-labelledby="fb-queue-title">
                <h2 id="fb-queue-title" class="vk-admin-sr-only">"Hộp tiếp nhận theo luồng"</h2>
                <div class="vk-admin-queue-head">
                    <Tabs
                        id="fb-tabs"
                        class="vk-admin-tabs"
                        label="Luồng phản hồi"
                        items=tabs
                        selected=active_tab
                        on_select=move |tab| store.select_tab(tab)
                    />
                    <Button
                        id="fb-reload"
                        variant=ButtonVariant::Tonal
                        leading=IconName::Refresh
                        state=read_state("Đang đọc")
                        on_press=move |_| store.refresh_active()
                    >"Đọc lại hộp"</Button>
                </div>

                <div id="fb-panel" role="tabpanel" aria-labelledby=move || tab_id(active_tab.get())>
                <div id="fb-status-filters" class="vk-admin-chips" role="group" aria-label="Trạng thái">
                    {StatusFilter::ALL
                        .into_iter()
                        .map(|f| view! {
                            <FilterChip
                                id=format!("fb-status-{}", f.key())
                                label=f.label()
                                selected=Signal::derive(move || filter.get() == f)
                                on_toggle=Callback::new(move |_| filter.set(f))
                            />
                        })
                        .collect_view()}
                </div>
                <Show when=move || {
                    show_filter_scope_note(
                        filter.get(),
                        has_more.get(),
                        queue().with(|q| q.items.len()),
                    )
                }>
                    <p id="fb-filter-scope" class="vk-admin-summary">
                        "Bộ lọc trạng thái chỉ áp dụng cho các mục đã tải trong tab này."
                    </p>
                </Show>

                <p id="fb-summary" class="vk-ui-visually-hidden"
                    role=move || crate::has_list_rows(region_state).then_some("status")
                    aria-live="polite"
                    data-waiting=move || crate::awaiting_rows(region_state).then_some("true")>
                    {move || summary_text.get()}
                </p>

                <div id="fb-results">
                    <ContentRegion
                        state=region_state
                        label="Danh sách phản hồi theo luồng"
                        problem=problem
                        empty=empty
                        first_use_icon=Signal::derive(move || Some(active_tab.get().empty_icon()))
                        skeleton=SkeletonShape::Byline
                        rows=SkeletonShape::Byline.list_rows()
                        indicator_visible=crate::waiting_rows_visible(region_state)
                        heading=HeadingLevel::H3
                        on_recover=on_recover
                    >
                        <ul id="fb-list" class="vk-admin-list">
                            <For
                                each=move || visible.get()
                                key=|r| format!("{}:{}:{}:{:?}", r.report_id, r.version, r.status, r.target)
                                children=move |report: StaffReportSummary| {
                                    let lane = active_tab.get_untracked().lane();
                                    let id = report.report_id.clone();
                                    let id_click = id.clone();
                                    let title_id = format!("fb-item-title-{id}");
                                    let meta_id = format!("fb-item-meta-{id}");
                                    let tv = target_view(&report);
                                    let show_kind_pill = !tv.is_content || tv.legacy_target_label.is_some();
                                    let (pill_kind, pill_label) = row_kind_pill(&report);
                                    let byline = if tv.is_comment {
                                        match (tv.comment_author, tv.work_author) {
                                            (Some(commenter), Some(author)) => Some(view! {
                                                <p class="vk-admin-row__byline">
                                                    {author_inline(commenter)}
                                                    <span>" viết · bài của "</span>
                                                    {author_inline(author)}
                                                </p>
                                            }.into_any()),
                                            _ => None,
                                        }
                                    } else {
                                        tv.work_author.map(|author| view! {
                                            <p class="vk-admin-row__byline">
                                                {author_inline(author)}
                                                <span>" · Tác phẩm"</span>
                                            </p>
                                        }.into_any())
                                    };
                                    let title_class = if tv.uses_reading_font {
                                        "vk-admin-row__title--reading"
                                    } else {
                                        "vk-admin-row__name"
                                    };
                                    let reason_text = reason_label(&report.reason);
                                    let legacy_label = tv.legacy_target_label;
                                    let state_badge = tv.state_badge;
                                    view! {
                                        <li
                                            class="vk-admin-list__item"
                                            data-fb-item=id.clone()
                                            data-fb-kind=report.kind.clone()
                                            data-fb-status=report.status.clone()
                                        >
                                            <div class="vk-admin-row vk-admin-row--feedback">
                                                <div class="vk-admin-row__body">
                                                    <div class="vk-admin-row__identity">
                                                        <a
                                                            id=item_dom_id(&id)
                                                            class="vk-admin-row__primary"
                                                            href=detail_href(lane, &id)
                                                            aria-labelledby=format!("{title_id} {meta_id}")
                                                            on:click=move |_| store.record_open(lane, &id_click)
                                                        >
                                                            <span id=title_id.clone() class=title_class>
                                                                {tv.primary_title}
                                                            </span>
                                                        </a>
                                                        {byline}
                                                        <p id=meta_id.clone() class="vk-admin-row__handle">
                                                            {tv.is_content.then(|| view! {
                                                                {legacy_label.map(|legacy| format!("{legacy} · "))}
                                                                {format!("{reason_text} · ")}
                                                            })}
                                                            <Timestamp instant=report.created_at.clone() mode=TimeMode::Absolute />
                                                        </p>
                                                        {state_badge.map(|(tone, label)| view! {
                                                            <span class="vk-admin-pill vk-admin-row__target-state" data-kind=tone>
                                                                {label}
                                                            </span>
                                                        })}
                                                    </div>
                                                    <div class="vk-admin-row__badges">
                                                        {show_kind_pill.then(|| view! {
                                                            <span class="vk-admin-pill" data-kind=pill_kind>
                                                                {pill_label}
                                                            </span>
                                                        })}
                                                        <span class="vk-admin-pill" data-kind=status_kind(&report.status)>
                                                            {status_label(&report.status)}
                                                        </span>
                                                    </div>
                                                </div>
                                                <span class="vk-admin-row__chevron" aria-hidden="true">
                                                    <Icon name=IconName::ExpandMore />
                                                </span>
                                            </div>
                                        </li>
                                    }
                                }
                            />
                        </ul>

                        <div id="fb-more" class="vk-admin-more">
                            <Show
                                when=move || has_more.get()
                                fallback=move || view! {
                                    <Show when=move || loaded.get()>
                                        <ListEnd label="Đã hết trang của luồng hiện tại." />
                                    </Show>
                                }
                            >
                                <Button
                                    id="fb-more-btn"
                                    variant=ButtonVariant::Tonal
                                    state=read_state("Đang tải thêm")
                                    on_press=move |_| store.load_more_active()
                                >"Tải thêm"</Button>
                            </Show>
                        </div>
                    </ContentRegion>
                </div>
                </div>
            </section>
        </section>
    }
}
