//! `/moderation`: MOD-14 automation control, per-source moderation queues (`Tác phẩm`,
//! `Nhận xét`, `Phản đối`) with independent cursor pagination (CHOICE-01), in-page filter
//! over loaded items, and direct lookup by ID.

use leptos::prelude::*;
use leptos_router::hooks::use_navigate;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonKind, ButtonVariant, ChoiceOption,
    ContentRegion, EmptyKind, FieldVariant, FilterChip, Heading, HeadingLevel, Icon, IconName,
    InlineNotice, ListEnd, PanelContent, Problem, ProblemKind, Radius, RecoveryAction,
    RecoveryIntent, SearchBar, Select, SelectVariant, SkeletonShape, Space, Stack, Surface,
    SurfaceTone, TabItem, Tabs, Text, TextField, TextInput, TextTone, Tone, TypeRole,
};

use super::ModerationStore;
use super::state::{
    QueueTab, appeal_matches_filter, appeal_state_label, case_matches_filter,
    comment_matches_filter, is_bot_case, work_empty_title, work_queue_hold_badge,
    work_queue_level_badge, work_queue_origin_label,
};
use crate::api;
use crate::identity::{BotLabel, avatar_image, short_id};

fn focus_queue_control(id: &'static str) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        request_animation_frame(move || {
            if let Some(el) = document()
                .get_element_by_id(id)
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = el.focus();
            }
        });
    }
}

fn lookup_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::new("work", "Tác phẩm (lịch sử, hậu kiểm & sửa sai)"),
        ChoiceOption::new("case", "Ca kiểm duyệt tác phẩm"),
        ChoiceOption::new("comment", "Nhận xét (lịch sử & hậu kiểm OP-03 A)"),
        ChoiceOption::new("appeal", "Phản đối tác phẩm"),
    ]
}

fn tab_id(tab: QueueTab) -> String {
    format!("mod-tab-{}", tab.key())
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
    let work_filter = store.work_filter;
    let viewer_principal = Memo::new(move |_| {
        store.session.gate.with(|gate| match gate {
            crate::session::Gate::Active { staff, .. } => Some(staff.principal_id.clone()),
            _ => None,
        })
    });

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
                let wf = work_filter.get();
                store.works.with(|q| {
                    q.region(
                        count,
                        (wf.is_active() && !q.has_more()) || (filter_active && !q.items.is_empty()),
                    )
                })
            }
            QueueTab::Comments => {
                let count = visible_comments.with(Vec::len);
                store
                    .comments
                    .with(|q| q.region(count, filter_active && !q.items.is_empty()))
            }
            QueueTab::Appeals => {
                let count = visible_appeals.with(Vec::len);
                store
                    .appeals
                    .with(|q| q.region(count, filter_active && !q.items.is_empty()))
            }
        }
    });

    let summary_text = Signal::derive(move || {
        let q = filter.get();
        match active_tab.get() {
            QueueTab::Works => {
                let count = visible_works.with(Vec::len);
                let wf = work_filter.get();
                store.works.with(|state| {
                    if !state.reading() && state.loaded() && state.items.is_empty() {
                        if state.has_more() {
                            "Còn bài ở trang tiếp theo.".to_owned()
                        } else {
                            work_empty_title(wf).to_owned()
                        }
                    } else {
                        state.summary(QueueTab::Works, count, &q)
                    }
                })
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
        if tab == QueueTab::Works && raw_len == 0 {
            if store.works.with(|s| s.has_more()) {
                return PanelContent::empty(
                    EmptyKind::FirstUse,
                    "Đã xử lý các bài đã tải",
                    "Tải thêm để xem các bài tiếp theo.",
                    Vec::new(),
                )
                .ok();
            }
            let wf = work_filter.get();
            if wf.is_active() {
                return PanelContent::empty(
                    EmptyKind::NoResults,
                    work_empty_title(wf),
                    "Bỏ bộ lọc để xem toàn bộ bài đang chờ duyệt.",
                    vec![RecoveryAction {
                        intent: RecoveryIntent::ClearFilter,
                        label: "Bỏ lọc".into(),
                    }],
                )
                .ok();
            }
            return PanelContent::empty(
                EmptyKind::FirstUse,
                work_empty_title(wf),
                "Bạn có thể mở trực tiếp theo mã UUID ở khung bên dưới.",
                Vec::new(),
            )
            .ok();
        }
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
                    "Bộ lọc “{trimmed}” chỉ áp dụng cho {raw_len} mục đã tải của tab {}.",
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
        RecoveryIntent::ClearFilter => {
            if active_tab.get_untracked() == QueueTab::Works
                && store.works.with_untracked(|s| s.items.is_empty())
                && store.work_filter.get_untracked().is_active()
            {
                store.clear_work_filters();
                filter.set(String::new());
                focus_queue_control("mod-filter-level-admin");
            } else {
                filter.set(String::new());
                focus_queue_control("mod-q");
            }
        }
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

    let tabs = QueueTab::ALL
        .map(|tab| {
            let label = Signal::derive(move || {
                let pending = (tab == QueueTab::Comments)
                    .then(|| store.comments.with(|q| q.pending_total))
                    .flatten();
                match pending {
                    Some(total) => format!("{} ({total})", tab.label()),
                    None => tab.label().to_owned(),
                }
            });
            TabItem::new(tab, tab_id(tab), "mod-panel", label)
        })
        .to_vec();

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
                       <Tabs
                           id="mod-tabs"
                           class="vk-admin-tabs"
                           label="Nguồn hàng chờ kiểm duyệt"
                           items=tabs
                           selected=active_tab
                           on_select=move |tab| store.select_tab(tab)
                       />
                       <Button
                           id="mod-reload-tab"
                           variant=ButtonVariant::Tonal
                           leading=IconName::Refresh
                           state=reload_state
                           on_press=move |_| store.refresh_active()
                       >"Đọc lại tab"</Button>
                   </div>

                   <div id="mod-panel" role="tabpanel" aria-labelledby=move || tab_id(active_tab.get())>
                   {move || authority_changed.get().then(|| view! {
                       <InlineNotice
                           tone=Tone::Info
                           message="Phạm vi quyền kiểm duyệt vừa thay đổi giữa các trang con trỏ; danh sách đã tự nạp lại từ trang đầu của nguồn hiện hành."
                       />
                   })}

                   <div class="vk-admin-search">
                       <Show when=move || active_tab.get() == QueueTab::Works>
                           <div id="mod-work-filters" class="vk-admin-work-filters" role="group" aria-label="Lọc hàng chờ">
                               <FilterChip
                                   id="mod-filter-level-admin"
                                   label="Cần Admin duyệt"
                                   selected=Signal::derive(move || work_filter.with(|f| f.level == Some(api::WorkLevelFilter::Admin)))
                                   on_toggle=Callback::new(move |_| store.toggle_work_level(api::WorkLevelFilter::Admin))
                               />
                               <FilterChip
                                   id="mod-filter-level-moderator"
                                   label="Moderator duyệt được"
                                   selected=Signal::derive(move || work_filter.with(|f| f.level == Some(api::WorkLevelFilter::Moderator)))
                                   on_toggle=Callback::new(move |_| store.toggle_work_level(api::WorkLevelFilter::Moderator))
                               />
                               <FilterChip
                                   id="mod-filter-bot"
                                   label="Bài của bot"
                                   selected=Signal::derive(move || work_filter.with(|f| f.bot_only))
                                   on_toggle=Callback::new(move |_| store.toggle_work_bot())
                               />
                           </div>
                       </Show>
                       <div class="vk-admin-search__field">
                           <SearchBar
                               id="mod-q"
                               label="Lọc nhanh trong các mục đã tải"
                               value=filter
                               on_input=Callback::new(move |input: TextInput| filter.set(input.value))
                               on_submit=Callback::new(move |val: String| filter.set(val))
                               clear_available=Signal::derive(move || !filter.with(String::is_empty))
                               clear_id="mod-q-clear"
                               on_clear=Callback::new(move |_| filter.set(String::new()))
                               placeholder="Lọc nhanh"
                           />
                       </div>
                   </div>
                   <p id="mod-filter-scope" class="vk-admin-summary">
                       "Ô lọc nhanh chỉ tìm trong các mục đã tải ở tab đang chọn."
                   </p>

                   <p id="mod-summary" class="vk-admin-summary"
                       role=move || crate::has_list_rows(region_state).then_some("status")
    data-waiting=move || crate::awaiting_rows(region_state).then_some("true")>
                       {move || summary_text.get()}
                   </p>

                   <div id="mod-results">
                       <ContentRegion
                           state=region_state
                           label="Danh sách hàng chờ theo nguồn"
                           problem=problem
                           empty=empty
                           first_use_icon=Signal::derive(move || Some(active_tab.get().empty_icon()))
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
                                           key=|item| (
                                               item.id.clone(),
                                               item.version,
                                               item.state.clone(),
                                               item.claimed_by.clone(),
                                               item.review_level.clone(),
                                               item.author_kind.clone(),
                                           )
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
                                               let excerpt = case
                                                   .excerpt
                                                   .clone()
                                                   .filter(|e| !e.trim().is_empty());
                                               let author_name = if case.author_name.trim().is_empty() {
                                                   "Tác giả".to_owned()
                                               } else {
                                                   case.author_name.clone()
                                               };
                                               let bot = is_bot_case(&case);
                                               let level_badge = work_queue_level_badge(&case);
                                               let origin_label = work_queue_origin_label(&case);
                                               let origin_attr = (!bot).then(|| case.origin.clone());
                                               let case_for_hold = case.clone();
                                               let hold_badge = Signal::derive(move || {
                                                   let me = viewer_principal.get();
                                                   work_queue_hold_badge(&case_for_hold, me.as_deref())
                                               });
                                               let avatar_name = author_name.clone();
                                               let avatar_key = case.work_id.clone();
                                               let avatar_state = avatar_image(case.avatar.as_ref());
                                               view! {
                                                   <li class="vk-admin-list__item" data-mod-item=format!("case:{case_id}")>
                                                       <a
                                                           id=link_id
                                                           class="vk-admin-row vk-admin-work-card"
                                                           href=href
                                                           on:click=move |_| store.record_open_case(&case_id_click)
                                                       >
                                                           <span class="vk-admin-work-card__top">
                                                               <span class="vk-admin-row__handle">
                                                                   <Timestamp instant=case.created_at mode=TimeMode::Absolute />
                                                               </span>
                                                               {move || hold_badge.get().map(|(kind, label)| view! {
                                                                   <span class="vk-admin-pill vk-admin-work-card__hold" data-kind=kind>{label}</span>
                                                               })}
                                                           </span>
                                                           <span class="vk-admin-work-card__body">
                                                               <span class="vk-admin-row__title--reading">{title}</span>
                                                               {excerpt.map(|text| view! {
                                                                   <span class="vk-admin-work-card__excerpt">{text}</span>
                                                               })}
                                                           </span>
                                                           <span class="vk-admin-work-card__foot">
                                                               <span class="vk-admin-work-card__author">
                                                                   <Avatar
                                                                       name=avatar_name
                                                                       identity_key=avatar_key
                                                                       image=avatar_state
                                                                       size=AvatarSize::Small
                                                                       kind=AvatarKind::Account
                                                                       decorative=true
                                                                   />
                                                                   <span class="vk-admin-row__name">{author_name}</span>
                                                                   {bot.then(|| view! { " "<BotLabel /> })}
                                                               </span>
                                                               <span class="vk-admin-work-card__meta">
                                                                   {level_badge.map(|(kind, label, shield)| view! {
                                                                       <span class="vk-admin-pill vk-admin-work-card__level" data-kind=kind>
                                                                           {shield.then(|| view! { <Icon name=IconName::VerifiedUser /> })}
                                                                           <span>{label}</span>
                                                                       </span>
                                                                   })}
                                                                   {origin_label.zip(origin_attr).map(|(label, origin)| view! {
                                                                       <span class="vk-admin-work-card__origin" data-case-origin=origin>{label}</span>
                                                                   })}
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
                       </ContentRegion>
                       <div id="mod-more" class="vk-admin-more">
                           <Show
                               when=move || has_more.get()
                               fallback=move || view! {
                                   <Show when=move || loaded.get() && crate::has_list_rows(region_state)>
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
                   </div>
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
