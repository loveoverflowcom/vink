//! `/feedback`: two lane tabs (`Phản hồi tài khoản`, `Báo cáo chuyển lên`), each with its own
//! cursor (CHOICE-01). The status chips filter only the rows already loaded. Rows never carry
//! the reporter's identity or words.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, ContentRegion, EmptyKind, FilterChip, Heading,
    HeadingLevel, Icon, IconName, ListEnd, PanelContent, Problem, ProblemKind, RecoveryAction,
    RecoveryIntent, SkeletonShape,
};

use super::FeedbackStore;
use super::state::{
    InboxTab, StatusFilter, detail_href, item_dom_id, kind_label, matches_filter, reason_label,
    row_kind_pill, status_kind, status_label, target_label,
};
use crate::api::StaffReportSummary;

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
                match tab {
                    InboxTab::Feedback => {
                        "Chưa có phản hồi tài khoản, quyền riêng tư hay kỹ thuật nào gửi tới Admin."
                    }
                    InboxTab::Escalated => {
                        "Chưa có báo cáo nội dung nào được Moderator chuyển lên Admin."
                    }
                },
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
                       <div id="fb-tabs" class="vk-admin-tabs" role="tablist" aria-label="Luồng phản hồi">
                           {InboxTab::ALL
                               .into_iter()
                               .map(|tab| {
                                   let selected = Signal::derive(move || active_tab.get() == tab);
                                   let flag = move || if selected.get() { "true" } else { "false" };
                                   view! {
                                       <button
                                           type="button"
                                           role="tab"
                                           id=format!("fb-tab-{}", tab.key())
                                           class="vk-admin-tab"
                                           aria-selected=flag
                                           aria-controls="fb-panel"
                                           tabindex=move || if selected.get() { 0 } else { -1 }
                                           data-selected=flag
                                           on:click=move |_| store.select_tab(tab)
                                           on:keydown=move |event| {
                                               let next = match event.key().as_str() {
                                                   "ArrowLeft" | "ArrowRight" => match tab {
                                                       InboxTab::Feedback => InboxTab::Escalated,
                                                       InboxTab::Escalated => InboxTab::Feedback,
                                                   },
                                                   "Home" => InboxTab::Feedback,
                                                   "End" => InboxTab::Escalated,
                                                   _ => return,
                                               };
                                               event.prevent_default();
                                               store.select_tab(next);
                                               #[cfg(target_arch = "wasm32")]
                                               {
                                                   use wasm_bindgen::JsCast;
                                                   if let Some(button) = document()
                                                       .get_element_by_id(&format!("fb-tab-{}", next.key()))
                                                       .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
                                                   {
                                                       let _ = button.focus();
                                                   }
                                               }
                                           }
                                       >
                                           {tab.label()}
                                       </button>
                                   }
                               })
                               .collect_view()}
                       </div>
                       <Button
                           id="fb-reload"
                           variant=ButtonVariant::Tonal
                           leading=IconName::Refresh
                           state=read_state("Đang đọc")
                           on_press=move |_| store.refresh_active()
                       >"Đọc lại hộp"</Button>
                   </div>

                   <div id="fb-panel" role="tabpanel" aria-labelledby=move || format!("fb-tab-{}", active_tab.get().key())>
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
                   <p id="fb-filter-scope" class="vk-admin-summary">
                       "Bộ lọc trạng thái chỉ áp dụng cho các mục đã tải trong tab này."
                   </p>

                   <p id="fb-summary" class="vk-admin-summary" role="status" aria-live="polite"
    data-waiting=move || crate::awaiting_rows(region_state).then_some("true")>
                       {move || summary_text.get()}
                   </p>

                   <div id="fb-results">
                       <ContentRegion
                           state=region_state
                           label="Danh sách phản hồi theo luồng"
                           problem=problem
                           empty=empty
                           skeleton=SkeletonShape::Byline
                           rows=SkeletonShape::Byline.list_rows()
                           indicator_visible=crate::waiting_rows_visible(region_state)
                           heading=HeadingLevel::H3
                           on_recover=on_recover
                       >
                           <ul id="fb-list" class="vk-admin-list">
                               <For
                                   each=move || visible.get()
                                   key=|r| format!("{}:{}", r.report_id, r.version)
                                   children=move |report: StaffReportSummary| {
                                       let lane = active_tab.get_untracked().lane();
                                       let id = report.report_id.clone();
                                       let id_click = id.clone();
                                       let title = format!(
                                           "{} · {}",
                                           kind_label(&report.kind),
                                           reason_label(&report.reason)
                                       );
                                       let subtitle = format!("{} · hồ sơ v{}", target_label(&report), report.version);
                                       let (pill_kind, pill_label) = row_kind_pill(&report);
                                       view! {
                                           <li
                                               class="vk-admin-list__item"
                                               data-fb-item=id.clone()
                                               data-fb-kind=report.kind.clone()
                                               data-fb-status=report.status.clone()
                                           >
                                               <a
                                                   id=item_dom_id(&id)
                                                   class="vk-admin-row"
                                                   href=detail_href(lane, &id)
                                                   on:click=move |_| store.record_open(lane, &id_click)
                                               >
                                                   <span class="vk-admin-row__identity">
                                                       <span class="vk-admin-row__name">{title}</span>
                                                       <span class="vk-admin-row__handle">
                                                           {subtitle}
                                                           {" · "}
                                                           <Timestamp instant=report.created_at.clone() mode=TimeMode::Absolute />
                                                       </span>
                                                   </span>
                                                   <span class="vk-admin-row__badges">
                                                       <span class="vk-admin-pill" data-kind=pill_kind>
                                                           {pill_label}
                                                       </span>
                                                       <span class="vk-admin-pill" data-kind=status_kind(&report.status)>
                                                           {status_label(&report.status)}
                                                       </span>
                                                       <span class="vk-admin-row__chevron" aria-hidden="true">
                                                           <Icon name=IconName::ExpandMore />
                                                       </span>
                                                   </span>
                                               </a>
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
