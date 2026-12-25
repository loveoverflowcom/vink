//! `/system/audit-log`: the cross-case audit, newest first, one cursor per filter.
//!
//! CHOICE-01: each row shows every field the App returns in place. The audit has no event
//! identifier or single-event read, so a separate event page could only echo the loaded row.
//! Older records may lack the actor, target or result; the row says so instead of failing.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, ChoiceOption, ContentRegion, EmptyKind, FieldVariant,
    Heading, HeadingLevel, IconName, ListEnd, PanelContent, Problem, ProblemKind, RecoveryAction,
    RecoveryIntent, Select, SelectVariant, SkeletonShape, Text, TextField, TextInput, TextTone,
    TypeRole,
};

use super::AuditStore;
use super::state::{
    ACTIONS, AuditFilter, AuditRow, FilterErrors, FilterField, TARGETS, action_label, result_label,
    target_href, target_label,
};

#[component]
pub fn AuditLogPage() -> impl IntoView {
    let store = AuditStore::get();
    store.ensure_loaded();
    let list = store.list;
    let draft = store.draft;
    let errors = RwSignal::new(FilterErrors::default());

    let region_state = Signal::derive(move || {
        let filtered = store.applied.with(|q| q.is_filtered());
        list.with(|l| l.region(l.items.len(), filtered))
    });
    let summary = Signal::derive(move || {
        let filtered = store.applied.with(|q| q.is_filtered());
        list.with(|l| {
            let n = l.items.len();
            match (l.reading(), l.loaded()) {
                (true, false) => "Đang tải nhật ký…".to_owned(),
                (true, true) => format!("Đang tải thêm · đã tải {n} sự kiện"),
                (false, true) => format!(
                    "Đã tải {n} sự kiện{}{}",
                    if filtered { " khớp bộ lọc" } else { "" },
                    if l.has_more() {
                        " · còn trang kế"
                    } else {
                        ""
                    }
                ),
                (false, false) if l.failed().is_some() => "Chưa tải được nhật ký.".to_owned(),
                (false, false) => String::new(),
            }
        })
    });
    let problem = Signal::derive(move || {
        let failed = list.with(|l| l.failed())?;
        let mut p = match failed {
            ProblemKind::Network => Problem::new(
                failed,
                "Chưa tải được nhật ký",
                "Không kết nối được tới máy chủ. Các sự kiện đã tải trước đó (nếu có) vẫn được giữ.",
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
        if store.applied.with(|q| q.is_filtered()) {
            PanelContent::empty(
                EmptyKind::NoResults,
                "Không có sự kiện khớp bộ lọc",
                "Đổi hoặc xóa bộ lọc để xem các sự kiện khác.",
                vec![RecoveryAction {
                    intent: RecoveryIntent::ClearFilter,
                    label: "Xóa bộ lọc".into(),
                }],
            )
            .ok()
        } else {
            PanelContent::empty(
                EmptyKind::FirstUse,
                "Nhật ký đang trống",
                "Chưa có thao tác quản trị hay kiểm duyệt nào được ghi.",
                Vec::new(),
            )
            .ok()
        }
    });

    let focus_field = move |field: FilterField| {
        let id = match field {
            FilterField::Actor => "audit-actor",
            FilterField::From => "audit-from",
            FilterField::Until => "audit-until",
        };
        focus_by_id(id);
    };
    let apply = move || {
        let filter = draft.get_untracked();
        match filter.validate() {
            Ok(query) => {
                errors.set(FilterErrors::default());
                store.apply(filter, query);
            }
            Err(found) => {
                let first = found.first();
                errors.set(found);
                if let Some(field) = first {
                    focus_field(field);
                }
            }
        }
    };
    let reset = move || {
        errors.set(FilterErrors::default());
        draft.set(AuditFilter::default());
        store.apply(AuditFilter::default(), Default::default());
    };
    let on_recover = Callback::new(move |intent: RecoveryIntent| match intent {
        RecoveryIntent::Retry => store.retry(),
        RecoveryIntent::ClearFilter => reset(),
        _ => {}
    });

    let reading = Signal::derive(move || list.with(|l| l.reading()));
    let has_more = Signal::derive(move || list.with(|l| l.has_more()));
    let loaded = Signal::derive(move || list.with(|l| l.loaded()));
    let read_state = move |label: &'static str| {
        Signal::derive(move || {
            if reading.get() {
                ActionState::pending(label)
            } else {
                ActionState::Enabled
            }
        })
    };

    let choices = |table: &[(&str, &str)]| -> Vec<ChoiceOption> {
        table
            .iter()
            .map(|(key, label)| ChoiceOption::new(*key, *label))
            .collect()
    };

    view! {
           <section id="audit-page" class="vk-admin-page" aria-labelledby="admin-page-title">
               <header class="vk-admin-page__header">
                   <vink_ui::BackLink href="/system" label="Hệ thống" attr:id="audit-back" />
                   <div id="audit-heading" class="vk-admin-focus-anchor" tabindex="-1">
                       <Heading level=HeadingLevel::H1 id="admin-page-title">"Nhật ký"</Heading>
                   </div>
                   <Text role=TypeRole::Body tone=TextTone::Muted>
                       "Sự kiện mới nhất ở trên. Nhật ký chỉ hiển thị mã, loại và kết quả."
                   </Text>
               </header>

               <form id="audit-filters" class="vk-admin-filters" aria-label="Lọc nhật ký"
                   on:submit=move |ev| {
                       ev.prevent_default();
                       apply();
                   }>
                   <TextField id="audit-actor" label="Mã người thực hiện"
                       variant=FieldVariant::Underline
                       placeholder="UUID"
                       value=Signal::derive(move || draft.with(|d| d.actor.clone()))
                       error=Signal::derive(move || errors.with(|e| e.actor.map(str::to_owned)))
                       on_input=move |input: TextInput| draft.update(|d| d.actor = input.value) />
                   <Select id="audit-action" label="Hành động" placeholder="Mọi hành động"
                       variant=SelectVariant::Underline
                       options=choices(ACTIONS)
                       value=Signal::derive(move || draft.with(|d| d.action_kind.clone()))
                       on_change=Callback::new(move |v: Option<String>| draft.update(|d| d.action_kind = v)) />
                   <Select id="audit-target" label="Loại đối tượng" placeholder="Mọi đối tượng"
                       variant=SelectVariant::Underline
                       options=choices(TARGETS)
                       value=Signal::derive(move || draft.with(|d| d.target_type.clone()))
                       on_change=Callback::new(move |v: Option<String>| draft.update(|d| d.target_type = v)) />
                   <div class="vk-admin-audit-dates">
                       <TextField id="audit-from" label="Từ ngày (UTC)" placeholder="YYYY-MM-DD"
                           variant=FieldVariant::Underline
                           value=Signal::derive(move || draft.with(|d| d.from.clone()))
                           error=Signal::derive(move || errors.with(|e| e.from.map(str::to_owned)))
                           on_input=move |input: TextInput| draft.update(|d| d.from = input.value) />
                       <TextField id="audit-until" label="Đến hết ngày (UTC)" placeholder="YYYY-MM-DD"
                           variant=FieldVariant::Underline
                           value=Signal::derive(move || draft.with(|d| d.until.clone()))
                           error=Signal::derive(move || errors.with(|e| e.until.map(str::to_owned)))
                           on_input=move |input: TextInput| draft.update(|d| d.until = input.value) />
                   </div>
                   <div class="vk-admin-actions">
                       <Button id="audit-apply" variant=ButtonVariant::Filled leading=IconName::Search
                           kind=vink_ui::ButtonKind::Submit state=read_state("Đang đọc")>"Áp dụng"</Button>
                       <Button id="audit-reset" variant=ButtonVariant::Text
                           on_press=move |_| reset()>"Xóa bộ lọc"</Button>
                       <Button id="audit-reload" variant=ButtonVariant::Outlined leading=IconName::Refresh
                           state=read_state("Đang đọc") on_press=move |_| store.refresh()>"Đọc lại"</Button>
                   </div>
               </form>

               <Show when=move || draft.with(|d| store.applied_filter.with(|a| d != a))>
                   <p class="vk-admin-summary">"Bộ lọc đã thay đổi. Chọn Áp dụng để cập nhật kết quả."</p>
               </Show>
               <p id="audit-summary" class="vk-admin-summary" role="status" aria-live="polite"
    data-waiting=move || crate::awaiting_rows(region_state).then_some("true")>
                   {move || summary.get()}
               </p>

               <div id="audit-results">
                   <ContentRegion
                       state=region_state
                       label="Sự kiện nhật ký"
                       problem=problem
                       empty=empty
                       skeleton=SkeletonShape::Byline
                       rows=SkeletonShape::Byline.list_rows()
                       indicator_visible=crate::waiting_rows_visible(region_state)
                       heading=HeadingLevel::H2
                       on_recover=on_recover
                   >
                       <ul id="audit-list" class="vk-admin-event-list">
                           <For
                               each=move || list.with(|l| l.items.clone())
                               key=|row| row.key.clone()
                               children=move |row: AuditRow| view! { <AuditEventRow row /> }
                           />
                       </ul>
                       <div id="audit-more" class="vk-admin-more">
                           <Show
                               when=move || has_more.get()
                               fallback=move || view! {
                                   <Show when=move || loaded.get()>
                                       <ListEnd label="Đã hết nhật ký khớp bộ lọc." />
                                   </Show>
                               }
                           >
                               <Button id="audit-more-btn" variant=ButtonVariant::Outlined
                                   state=read_state("Đang tải thêm")
                                   on_press=move |_| store.load_more()>"Tải thêm"</Button>
                           </Show>
                       </div>
                   </ContentRegion>
               </div>
           </section>
       }
}

const NOT_RECORDED: &str = "Không ghi nhận (bản ghi cũ)";

#[component]
fn AuditEventRow(row: AuditRow) -> impl IntoView {
    let event = row.event;
    let legacy = event.actor_id.is_none() || event.result.is_none();
    let href = target_href(&event);
    let target = {
        let kind = target_label(&event.target_type);
        match (event.target_id.clone(), href) {
            (Some(id), Some(href)) => view! {
                {kind}" · "<a class="vk-ui-link vk-admin-code" href=href>{id}</a>
            }
            .into_any(),
            (Some(id), None) => {
                view! { {kind}" · "<span class="vk-admin-code">{id}</span> }.into_any()
            }
            (None, _) => view! { {kind}" · không có mã riêng" }.into_any(),
        }
    };
    view! {
        <li class="vk-admin-event" data-audit-row=row.key
            data-audit-action=event.action_kind.clone()
            data-audit-target=event.target_type.clone()
            data-audit-legacy=if legacy { "true" } else { "false" }>
            <div class="vk-admin-event__head">
                <strong>{action_label(&event.action_kind)}</strong>
                <span class="vk-admin-event__time">
                    <Timestamp instant=event.occurred_at.clone() mode=TimeMode::Absolute />
                </span>
            </div>
            <dl class="vk-admin-facts">
                <dt>"Người thực hiện"</dt>
                <dd>{match event.actor_id {
                    Some(id) => view! { <span class="vk-admin-code">{id}</span> }.into_any(),
                    None => view! { <span>{NOT_RECORDED}</span> }.into_any(),
                }}</dd>
                <dt>"Đối tượng"</dt>
                <dd>{target}</dd>
                <dt>"Kết quả"</dt>
                <dd>{event.result.as_deref().map_or_else(|| NOT_RECORDED.to_owned(), result_label)}</dd>
                {event.related_id.map(|id| view! {
                    <dt>"Liên quan"</dt>
                    <dd><span class="vk-admin-code">{id}</span></dd>
                })}
            </dl>
        </li>
    }
}

fn focus_by_id(id: &'static str) {
    #[cfg(target_arch = "wasm32")]
    request_animation_frame(move || {
        use wasm_bindgen::JsCast;
        if let Some(element) = document()
            .get_element_by_id(id)
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}
