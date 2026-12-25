//! `/moderation`: MOD-14 automation control, per-source moderation queues (`Tác phẩm`,
//! `Nhận xét`, `Phản đối`) with independent cursor pagination (CHOICE-01), in-page filter
//! over loaded items, and direct lookup by ID.

use leptos::prelude::*;
use leptos_router::hooks::use_navigate;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonKind, ButtonVariant, ChoiceOption, ContentRegion, EmptyKind,
    FieldVariant, Heading, HeadingLevel, Icon, IconName, InlineNotice, ListEnd, PanelContent,
    Problem, ProblemKind, Radius, RecoveryAction, RecoveryIntent, SearchField, SearchVariant,
    Select, SelectVariant, SkeletonShape, Space, Stack, Surface, SurfaceTone, Text, TextField,
    TextInput, TextTone, Tone, TypeRole,
};

use super::ModerationStore;
use super::state::{
    QueueTab, appeal_matches_filter, appeal_state_label, case_matches_filter, case_origin_label,
    case_queue_pill, comment_matches_filter,
};
use crate::api;

fn lookup_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::new("work", "Tác phẩm (lịch sử, hậu kiểm & sửa sai)"),
        ChoiceOption::new("case", "Ca kiểm duyệt tác phẩm"),
        ChoiceOption::new("comment", "Nhận xét (lịch sử & hậu kiểm OP-03 A)"),
        ChoiceOption::new("appeal", "Phản đối tác phẩm"),
    ]
}

fn short_id(raw: &str) -> String {
    raw.chars().take(8).collect()
}

#[component]
pub fn ModerationHubPage() -> impl IntoView {
    let store = ModerationStore::get();
    let navigate = StoredValue::new_local(use_navigate());

    store.ensure_tab_loaded(store.active_tab.get_untracked());

    let lookup_kind = RwSignal::new(Some("work".to_string()));
    let lookup_id = RwSignal::new(String::new());
    let lookup_err = RwSignal::new(None::<String>);

    let active_tab = store.active_tab;
    let filter = store.filter_text;

    let visible_works = Memo::new(move |_| {
        let q = filter.get();
        store.works.with(|state| {
            state
                .items
                .iter()
                .filter(|item| case_matches_filter(item, &q))
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let visible_comments = Memo::new(move |_| {
        let q = filter.get();
        store.comments.with(|state| {
            state
                .items
                .iter()
                .filter(|item| comment_matches_filter(item, &q))
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let visible_appeals = Memo::new(move |_| {
        let q = filter.get();
        store.appeals.with(|state| {
            state
                .items
                .iter()
                .filter(|item| appeal_matches_filter(item, &q))
                .cloned()
                .collect::<Vec<_>>()
        })
    });

    let region_state = Signal::derive(move || {
        let filter_active = !filter.with(|s| s.trim().is_empty());
        match active_tab.get() {
            QueueTab::Works => {
                let count = visible_works.with(Vec::len);
                store.works.with(|q| q.region(count, filter_active))
            }
            QueueTab::Comments => {
                let count = visible_comments.with(Vec::len);
                store.comments.with(|q| q.region(count, filter_active))
            }
            QueueTab::Appeals => {
                let count = visible_appeals.with(Vec::len);
                store.appeals.with(|q| q.region(count, filter_active))
            }
        }
    });

    let summary_text = Signal::derive(move || {
        let q = filter.get();
        match active_tab.get() {
            QueueTab::Works => {
                let count = visible_works.with(Vec::len);
                store
                    .works
                    .with(|state| state.summary(QueueTab::Works, count, &q))
            }
            QueueTab::Comments => {
                let count = visible_comments.with(Vec::len);
                store
                    .comments
                    .with(|state| state.summary(QueueTab::Comments, count, &q))
            }
            QueueTab::Appeals => {
                let count = visible_appeals.with(Vec::len);
                store
                    .appeals
                    .with(|state| state.summary(QueueTab::Appeals, count, &q))
            }
        }
    });

    let authority_changed = Signal::derive(move || match active_tab.get() {
        QueueTab::Works => store.works.with(|q| q.authority_changed),
        QueueTab::Comments => false,
        QueueTab::Appeals => store.appeals.with(|q| q.authority_changed),
    });

    let problem = Signal::derive(move || {
        let failed = match active_tab.get() {
            QueueTab::Works => store.works.with(|q| q.failed()),
            QueueTab::Comments => store.comments.with(|q| q.failed()),
            QueueTab::Appeals => store.appeals.with(|q| q.failed()),
        }?;
        let mut p = match failed {
            ProblemKind::Network => Problem::new(
                failed,
                "Chưa tải được hàng chờ kiểm duyệt",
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
        let q = filter.get();
        let trimmed = q.trim();
        let raw_len = match tab {
            QueueTab::Works => store.works.with(|s| s.items.len()),
            QueueTab::Comments => store.comments.with(|s| s.items.len()),
            QueueTab::Appeals => store.appeals.with(|s| s.items.len()),
        };
        if raw_len == 0 || trimmed.is_empty() {
            PanelContent::empty(
                EmptyKind::FirstUse,
                format!("Chưa có {} chờ duyệt", tab.noun_plural()),
                "Bạn có thể mở trực tiếp theo mã UUID ở khung bên dưới.",
                Vec::new(),
            )
            .ok()
        } else {
            PanelContent::empty(
                EmptyKind::NoResults,
                "Không có mục đã tải nào khớp bộ lọc",
                format!(
                    "Bộ lọc “{trimmed}” chỉ lọc trên {raw_len} mục đã tải của tab {}. Hãy tải thêm trang hoặc xóa bộ lọc.",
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
        RecoveryIntent::ClearFilter => filter.set(String::new()),
        _ => {}
    });

    let has_more = Signal::derive(move || match active_tab.get() {
        QueueTab::Works => store.works.with(|q| q.has_more()),
        QueueTab::Comments => store.comments.with(|q| q.has_more()),
        QueueTab::Appeals => store.appeals.with(|q| q.has_more()),
    });
    let loaded = Signal::derive(move || match active_tab.get() {
        QueueTab::Works => store.works.with(|q| q.loaded()),
        QueueTab::Comments => store.comments.with(|q| q.loaded()),
        QueueTab::Appeals => store.appeals.with(|q| q.loaded()),
    });
    let reading = Signal::derive(move || match active_tab.get() {
        QueueTab::Works => store.works.with(|q| q.reading()),
        QueueTab::Comments => store.comments.with(|q| q.reading()),
        QueueTab::Appeals => store.appeals.with(|q| q.reading()),
    });

    let load_more_state = Signal::derive(move || {
        if reading.get() {
            ActionState::pending("Đang tải thêm")
        } else {
            ActionState::Enabled
        }
    });

    let reload_state = Signal::derive(move || {
        if reading.get() {
            ActionState::pending("Đang đọc")
        } else {
            ActionState::Enabled
        }
    });

    let on_lookup_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let raw_id = lookup_id.get_untracked().trim().to_owned();
        if raw_id.is_empty() {
            lookup_err.set(Some(
                "Nhập UUID của tác phẩm, ca, nhận xét hoặc phản đối.".into(),
            ));
            return;
        }
        lookup_err.set(None);
        let encoded = api::encode_query_component(&raw_id);
        let target = match lookup_kind.get_untracked().as_deref() {
            Some("case") => format!("/moderation/cases/{encoded}"),
            Some("comment") => format!("/moderation/comments/{encoded}"),
            Some("appeal") => format!("/moderation/appeals/{encoded}"),
            _ => format!("/moderation/works/{encoded}"),
        };
        navigate.with_value(|nav| nav(&target, Default::default()));
    };

    view! {
           <section id="moderation-page" class="vk-admin-page" aria-labelledby="mod-heading">
               <header class="vk-admin-page__header">
                   <div id="mod-heading" class="vk-admin-focus-anchor" tabindex="-1">
                       <Heading level=HeadingLevel::H1 id="admin-page-title">"Kiểm duyệt & AI"</Heading>
                   </div>
               </header>

               <crate::system::AutomationPanel />

               <section id="mod-queue-section" class="vk-admin-page" aria-labelledby="mod-queue-title">
                   <h2 id="mod-queue-title" class="vk-admin-sr-only">"Hàng chờ xử lý theo nguồn"</h2>
                   <div class="vk-admin-queue-head">
                       <div id="mod-tabs" class="vk-admin-tabs" role="tablist" aria-label="Nguồn hàng chờ kiểm duyệt">
                           {QueueTab::ALL
                               .into_iter()
                               .map(|tab| {
                                   let is_selected = Signal::derive(move || active_tab.get() == tab);
                                   let label = move || match tab {
                                       QueueTab::Comments => match store.comments.with(|q| q.pending_total) {
                                           Some(total) => format!("{} ({total})", tab.label()),
                                           None => tab.label().to_string(),
                                       },
                                       _ => tab.label().to_string(),
                                   };
                                   view! {
                                       <button
                                           type="button"
                                           role="tab"
                                           id=format!("mod-tab-{}", tab.key())
                                           class="vk-admin-tab"
                                           aria-selected=move || if is_selected.get() { "true" } else { "false" }
                                           data-selected=move || if is_selected.get() { "true" } else { "false" }
                                           on:click=move |_| store.select_tab(tab)
                                       >
                                           {label}
                                       </button>
                                   }
                               })
                               .collect_view()}
                       </div>
                       <Button
                           id="mod-reload-tab"
                           variant=ButtonVariant::Tonal
                           leading=IconName::Refresh
                           state=reload_state
                           on_press=move |_| store.refresh_active()
                       >"Đọc lại tab"</Button>
                   </div>

                   {move || authority_changed.get().then(|| view! {
                       <InlineNotice
                           tone=Tone::Info
                           message="Phạm vi quyền kiểm duyệt vừa thay đổi giữa các trang con trỏ; danh sách đã tự nạp lại từ trang đầu của nguồn hiện hành."
                       />
                   })}

                   <div class="vk-admin-search">
                       <div class="vk-admin-search__field">
                           <SearchField
                               id="mod-q"
                               label="Lọc nhanh trong các mục đã tải"
                               variant=SearchVariant::Bar
                               value=filter
                               on_input=Callback::new(move |input: TextInput| filter.set(input.value))
                               on_submit=Callback::new(move |val: String| filter.set(val))
                               clear_available=Signal::derive(move || !filter.with(String::is_empty))
                               clear_id="mod-q-clear"
                               on_clear=Callback::new(move |_| filter.set(String::new()))
                               placeholder="Lọc theo tiêu đề, ID, tác giả hoặc trạng thái…"
                           />
                       </div>
                   </div>
                   <p id="mod-filter-scope" class="vk-admin-summary">
                       "Chỉ lọc trên các mục đã tải ở tab đang chọn (API phân trang con trỏ không nhận tham số `q`)."
                   </p>

                   <p id="mod-summary" class="vk-admin-summary" role="status" aria-live="polite"
    data-waiting=move || crate::awaiting_rows(region_state).then_some("true")>
                       {move || summary_text.get()}
                   </p>

                   <div id="mod-results">
                       <ContentRegion
                           state=region_state
                           label="Danh sách hàng chờ theo nguồn"
                           problem=problem
                           empty=empty
                           skeleton=SkeletonShape::Byline
                           rows=SkeletonShape::Byline.list_rows()
                           indicator_visible=crate::waiting_rows_visible(region_state)
                           heading=HeadingLevel::H3
                           on_recover=on_recover
                       >
                           {move || match active_tab.get() {
                               QueueTab::Works => view! {
                                   <ul id="mod-list" class="vk-admin-list">
                                       <For
                                           each=move || visible_works.get()
                                           key=|item| format!("{}:{}", item.id, item.version)
                                           children=move |case: api::CaseSummary| {
                                               let case_id = case.id.clone();
                                               let case_id_click = case_id.clone();
                                               let href = format!("/moderation/cases/{case_id}");
                                               let link_id = format!("mod-item-case-{case_id}");
                                               let title = case
                                                   .title
                                                   .clone()
                                                   .filter(|t| !t.trim().is_empty())
                                                   .unwrap_or_else(|| format!("Tác phẩm {}", short_id(&case.work_id)));
                                               let subtitle = format!(
                                                   "{} · qđ v{} · ca v{} · mã {}",
                                                   case_origin_label(&case.origin),
                                                   case.decision_version,
                                                   case.version,
                                                   short_id(&case.work_id)
                                               );
                                               let (pill_kind, state_pill) = case_queue_pill(&case.state, &case.origin);
                                               view! {
                                                   <li class="vk-admin-list__item" data-mod-item=format!("case:{case_id}")>
                                                       <a
                                                           id=link_id
                                                           class="vk-admin-row"
                                                           href=href
                                                           on:click=move |_| store.record_open_case(&case_id_click)
                                                       >
                                                           <span class="vk-admin-row__identity">
                                                               <span class="vk-admin-row__title--reading">{title}</span>
                                                               <span class="vk-admin-row__handle">
                                                                   {subtitle}
                                                                   {" · "}
                                                                   <Timestamp instant=case.created_at mode=TimeMode::Absolute />
                                                               </span>
                                                           </span>
                                                           <span class="vk-admin-row__badges">
                                                               <span class="vk-admin-pill" data-kind=pill_kind>{state_pill}</span>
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
                               }.into_any(),
                               QueueTab::Comments => view! {
                                   <ul id="mod-list" class="vk-admin-list">
                                       <For
                                           each=move || visible_comments.get()
                                           key=|item| format!("{}:{}", item.comment_id, item.version)
                                           children=move |entry: api::CommentQueueEntry| {
                                               let cid = entry.comment_id.clone();
                                               let entry_click = entry.clone();
                                               let href = format!("/moderation/comments/{cid}");
                                               let link_id = format!("mod-item-comment-{cid}");
                                               let title = entry
                                                   .work_title
                                                   .clone()
                                                   .filter(|t| !t.trim().is_empty())
                                                   .unwrap_or_else(|| format!("Tác phẩm {}", short_id(&entry.work_id)));
                                               let snippet = entry.body_text.chars().take(120).collect::<String>();
                                               let subtitle = format!(
                                                   "{} · v{} · {}",
                                                   entry.author_display_name,
                                                   entry.version,
                                                   snippet
                                               );
                                               let pill_kind = if entry.can_decide { "neutral" } else { "warn" };
                                               let pill_text = if entry.can_decide { "Chờ duyệt" } else { "Tự né (MOD-12)" };
                                               view! {
                                                   <li class="vk-admin-list__item" data-mod-item=format!("comment:{cid}")>
                                                       <a
                                                           id=link_id
                                                           class="vk-admin-row"
                                                           href=href
                                                           on:click=move |_| store.record_open_comment(&entry_click)
                                                       >
                                                           <span class="vk-admin-row__identity">
                                                               <span class="vk-admin-row__title--reading">{title}</span>
                                                               <span class="vk-admin-row__handle">
                                                                   {subtitle}
                                                                   {" · "}
                                                                   <Timestamp instant=entry.created_at mode=TimeMode::Absolute />
                                                               </span>
                                                           </span>
                                                           <span class="vk-admin-row__badges">
                                                               <span class="vk-admin-pill" data-kind=pill_kind>{pill_text}</span>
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
                               }.into_any(),
                               QueueTab::Appeals => view! {
                                   <ul id="mod-list" class="vk-admin-list">
                                       <For
                                           each=move || visible_appeals.get()
                                           key=|item| format!("{}:{}", item.id, item.decision_version)
                                           children=move |appeal: api::Appeal| {
                                               let aid = appeal.id.clone();
                                               let aid_click = aid.clone();
                                               let href = format!("/moderation/appeals/{aid}");
                                               let link_id = format!("mod-item-appeal-{aid}");
                                               let title = format!("Phản đối tác phẩm {}", short_id(&appeal.work_id));
                                               let reason_preview = appeal
                                                   .author_reason
                                                   .as_deref()
                                                   .filter(|r| !r.trim().is_empty())
                                                   .unwrap_or("Tác giả không ghi lý do bổ sung");
                                               let subtitle = format!(
                                                   "rev {} · qđ v{} · {}",
                                                   short_id(&appeal.revision_id),
                                                   appeal.decision_version,
                                                   reason_preview
                                               );
                                               let state_pill = appeal_state_label(&appeal.state);
                                               view! {
                                                   <li class="vk-admin-list__item" data-mod-item=format!("appeal:{aid}")>
                                                       <a
                                                           id=link_id
                                                           class="vk-admin-row"
                                                           href=href
                                                           on:click=move |_| store.record_open_appeal(&aid_click)
                                                       >
                                                           <span class="vk-admin-row__identity">
                                                               <span class="vk-admin-row__title--reading">{title}</span>
                                                               <span class="vk-admin-row__handle">
                                                                   {subtitle}
                                                                   {" · "}
                                                                   <Timestamp instant=appeal.created_at mode=TimeMode::Absolute />
                                                               </span>
                                                           </span>
                                                           <span class="vk-admin-row__badges">
                                                               <span class="vk-admin-pill" data-kind="mod">{state_pill}</span>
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
                               }.into_any(),
                           }}

                           <div id="mod-more" class="vk-admin-more">
                               <Show
                                   when=move || has_more.get()
                                   fallback=move || view! {
                                       <Show when=move || loaded.get()>
                                           <ListEnd label="Đã hết trang của nguồn hiện tại." />
                                       </Show>
                                   }
                               >
                                   <Button
                                       id="mod-more-btn"
                                       variant=ButtonVariant::Tonal
                                       state=load_more_state
                                       on_press=move |_| store.load_more_active()
                                   >"Tải thêm"</Button>
                               </Show>
                           </div>
                       </ContentRegion>
                   </div>
               </section>

               <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md label="Mở trực tiếp theo mã">
                   <section id="mod-lookup-section" aria-labelledby="mod-lookup-title">
                       <Stack gap=Space::S3>
                           <Heading level=HeadingLevel::H2 role=TypeRole::Title id="mod-lookup-title">
                               "Mở trực tiếp theo mã (hậu kiểm, sửa sai & lịch sử)"
                           </Heading>
                           <Text role=TypeRole::Body tone=TextTone::Muted>
                               "Dùng khi tác phẩm đã công khai, nhận xét đã rời hàng chờ (A-12) hoặc cần tra cứu trực tiếp theo UUID."
                           </Text>
                           <form id="mod-lookup-form" class="vk-admin-lookup" on:submit=on_lookup_submit>
                               <div class="vk-admin-lookup__kind">
                                   <Select
                                       id="mod-lookup-kind"
                                       label="Loại đối tượng"
                                       variant=SelectVariant::Underline
                                       options=lookup_options()
                                       value=lookup_kind
                                       on_change=move |picked| lookup_kind.set(picked)
                                   />
                               </div>
                               <div class="vk-admin-lookup__id">
                                   <TextField
                                       id="mod-lookup-id"
                                       label="Mã UUID"
                                       variant=FieldVariant::Underline
                                       value=lookup_id
                                       error=lookup_err
                                       placeholder="Ví dụ: 0192f400-0000-7000-8000-000000000010"
                                       on_input=move |input: TextInput| {
                                           lookup_id.set(input.value);
                                           if lookup_err.get_untracked().is_some() {
                                               lookup_err.set(None);
                                           }
                                       }
                                   />
                               </div>
                               <div class="vk-admin-search__actions">
                                   <Button
                                       id="mod-lookup-submit"
                                       kind=ButtonKind::Submit
                                       variant=ButtonVariant::Tonal
                                       leading=IconName::Search
                                   >"Mở chi tiết"</Button>
                               </div>
                           </form>
                       </Stack>
                   </section>
               </Surface>
           </section>
       }
}
