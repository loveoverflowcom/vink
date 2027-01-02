//! `/feedback`: two lane tabs (`Phản hồi tài khoản`, `Báo cáo chuyển lên`), each with its own
//! cursor (CHOICE-01). Escalated reports negotiate server filtering. Rows never carry
//! the reporter's identity or words, and never nest author links inside the report link.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, ContentRegion, EmptyKind, FilterChip, Heading,
    HeadingLevel, Icon, IconButton, IconName, ListEnd, PanelContent, Problem, ProblemKind,
    RecoveryAction, RecoveryIntent, SkeletonShape, TabItem, Tabs,
};

use super::FeedbackStore;
use super::state::{
    InboxTab, PersonDisplay, StatusFilter, detail_href, item_dom_id, matches_filter, reason_label,
    row_kind_pill, show_filter_scope_note, status_kind, status_label, target_view,
};
use crate::api::StaffReportSummary;
use crate::list_view::{MoreFailed, awaiting_rows, has_list_rows, waiting_rows_visible};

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

// Keep the primary anchor mounted across status/target updates. Only the report ID
// identifies the row. The index follows it when the loaded-items filter changes.
fn feedback_row(
    store: FeedbackStore,
    visible: Memo<Vec<StaffReportSummary>>,
    index: ReadSignal<usize>,
    report: StaffReportSummary,
) -> impl IntoView {
    let lane = store.active_tab.get_untracked().lane();
    let id = report.report_id.clone();
    let id_click = id.clone();
    let title_id = format!("fb-item-title-{id}");
    let meta_id = format!("fb-item-meta-{id}");
    let labelled_by = format!("{title_id} {meta_id}");
    let (pill_kind, pill_label) = row_kind_pill(&report);
    let reason = reason_label(&report.reason);
    let created_at = report.created_at.clone();
    let report_kind = report.kind.clone();
    let is_comment = report_kind == "content_comment";
    let row = Memo::new(move |_| {
        visible.with(|rows| {
            // A removed row can still be observed until the keyed list disposes it.
            let current = rows
                .get(index.get())
                .filter(|r| r.report_id == report.report_id)
                .unwrap_or(&report);
            (current.status.clone(), target_view(current))
        })
    });
    let status = move || row.with(|(status, _)| status.clone());
    let authors =
        Memo::new(move |_| row.with(|(_, tv)| (tv.comment_author.clone(), tv.work_author.clone())));
    let byline = move || {
        let (commenter, author) = authors.get();
        let author = author?;
        Some(view! {
            <p class="vk-admin-row__byline">
                {commenter.map(|person| view! {
                    {author_inline(person)}
                    <span>" viết · bài của "</span>
                })}
                {author_inline(author)}
                {(!is_comment).then_some(" · Tác phẩm")}
            </p>
        })
    };
    view! {
        <li
            class="vk-admin-list__item"
            data-fb-item=id.clone()
            data-fb-kind=report_kind
            data-fb-status=status
        >
            <div class="vk-admin-row vk-admin-row--feedback">
                <div class="vk-admin-row__body">
                    <div class="vk-admin-row__identity">
                        <a
                            id=item_dom_id(&id)
                            class="vk-admin-row__primary"
                            href=detail_href(lane, &id)
                            aria-labelledby=labelled_by
                            on:click=move |_| store.record_open(lane, &id_click)
                        >
                            <span id=title_id class=move || row.with(|(_, tv)| {
                                if tv.uses_reading_font { "vk-admin-row__title--reading" }
                                else { "vk-admin-row__name" }
                            })>
                                {move || row.with(|(_, tv)| tv.primary_title.clone())}
                            </span>
                        </a>
                        {byline}
                        <p id=meta_id class="vk-admin-row__handle">
                            {move || row.with(|(_, tv)| {
                                if let Some(legacy) = &tv.legacy_target_label {
                                    Some(format!("{legacy} · "))
                                } else {
                                    tv.is_content.then(|| format!("{reason} · "))
                                }
                            })}
                            <Timestamp instant=created_at mode=TimeMode::Absolute />
                        </p>
                        {move || row.with(|(_, tv)| tv.state_badge).map(|(tone, label)| view! {
                            <span class="vk-admin-pill vk-admin-row__target-state" data-kind=tone>
                                {label}
                            </span>
                        })}
                    </div>
                    <div class="vk-admin-row__badges">
                        {move || row.with(|(_, tv)| !tv.is_content || tv.legacy_target_label.is_some()).then(|| view! {
                            <span class="vk-admin-pill" data-kind=pill_kind>{pill_label.clone()}</span>
                        })}
                        <span class="vk-admin-pill" data-kind=move || status_kind(&status())>
                            {move || status_label(&status())}
                        </span>
                    </div>
                </div>
                <span class="vk-admin-row__chevron" aria-hidden="true">
                    <Icon name=IconName::ChevronRight />
                </span>
            </div>
        </li>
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
            .with(|q| super::state::summary(tab, q, count, f, store.filters_on_server()))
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
        if f == StatusFilter::All {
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
                format!("Không có mục nào khớp trạng thái “{}”", f.label()),
                "",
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
        RecoveryIntent::ClearFilter => store.select_filter(StatusFilter::All),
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
        .map(|tab| TabItem::new(tab, tab_id(tab), "fb-panel", tab.label()).icon(tab.icon()))
        .to_vec();

    view! {
        <section id="feedback-page" class="vk-admin-page" aria-labelledby="feedback-heading">
            <header class="vk-admin-page__header vk-admin-page__header--action">
                <div id="feedback-heading" class="vk-admin-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1 id="admin-page-title">"Phản hồi"</Heading>
                </div>
                <IconButton
                    id="fb-reload"
                    icon=IconName::Refresh
                    label="Đọc lại hộp"
                    state=read_state("Đang đọc")
                    on_press=move |()| store.refresh_active()
                />
            </header>

            <section id="fb-queue-section" class="vk-admin-page" aria-labelledby="fb-queue-title">
                <h2 id="fb-queue-title" class="vk-admin-sr-only">"Hộp tiếp nhận theo luồng"</h2>
                <Tabs
                    id="fb-tabs"
                    class="vk-admin-tabs"
                    label="Luồng phản hồi"
                    items=tabs
                    selected=active_tab
                    on_select=move |tab| store.select_tab(tab)
                />

                <div id="fb-panel" role="tabpanel" aria-labelledby=move || tab_id(active_tab.get())>
                <div id="fb-status-filters" class="vk-admin-work-filters" role="group" aria-label="Trạng thái">
                    {move || StatusFilter::for_tab(active_tab.get())
                        .iter()
                        .copied()
                        .map(|f| view! {
                            <FilterChip
                                id=format!("fb-status-{}", f.key())
                                label=f.label()
                                icon=f.icon()
                                selected=Signal::derive(move || filter.get() == f)
                                on_toggle=Callback::new(move |_| store.select_filter(f))
                            />
                        })
                        .collect_view()}
                </div>
                <Show when=move || {
                    !store.filters_on_server() && show_filter_scope_note(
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
                    role=move || has_list_rows(region_state).then_some("status")
                    aria-live="polite"
                    data-waiting=move || awaiting_rows(region_state).then_some("true")>
                    {move || summary_text.get()}
                </p>

                <div id="fb-results">
                    <ContentRegion
                        state=region_state
                        label="Danh sách phản hồi theo luồng"
                        problem=problem
                        empty=empty
                        first_use_icon=Signal::derive(move || Some(active_tab.get().icon()))
                        skeleton=SkeletonShape::Byline
                        rows=SkeletonShape::Byline.list_rows()
                        indicator_visible=waiting_rows_visible(region_state)
                        heading=HeadingLevel::H3
                        on_recover=on_recover
                    >
                        <ul id="fb-list" class="vk-admin-list">
                            <ForEnumerate
                                each=move || visible.get()
                                key=|report| report.report_id.clone()
                                children=move |index, report| {
                                    feedback_row(store, visible, index, report)
                                }
                            />
                        </ul>
                    </ContentRegion>
                    // NoResults replaces the list, but the next page can still have matches.
                    <Show when=move || has_more.get() || visible.with(|rows| !rows.is_empty())>
                        <div id="fb-more" class="vk-admin-more">
                            <MoreFailed failed=Signal::derive(move || queue().with(|q| q.more_failed())) />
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
                    </Show>
                </div>
                </div>
            </section>
        </section>
    }
}
