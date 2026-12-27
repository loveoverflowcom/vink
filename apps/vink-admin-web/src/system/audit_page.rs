//! `/system/audit-log`: the cross-case audit, newest first, one cursor per filter.
//!
//! CHOICE-01: each row shows every field the App returns in place. The audit has no event
//! identifier or single-event read, so a separate event page could only echo the loaded row.
//! Older records may lack the actor, target or result; the row says so instead of failing.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonVariant, ChoiceOption,
    ContentRegion, Heading, HeadingLevel, Icon, IconName, ListEnd, Problem, ProblemKind,
    RecoveryIntent, Select, SkeletonShape, TextField, TextInput,
};

use super::AuditStore;
use super::people_picker::PeoplePicker;
use super::state::{
    ACTIONS, AuditFilter, AuditRow, FilterErrors, FilterField, TARGETS, action_label,
    actor_role_label, result_label, result_tone, short_id, target_href, target_label,
};

use crate::api::{PersonRef, encode_query_component};
use crate::identity::avatar_image;
use crate::pages::PageState;

#[component]
pub fn AuditLogPage() -> impl IntoView {
    let store = AuditStore::get();
    store.ensure_loaded();
    let list = store.list;
    let draft = store.draft;
    let errors = RwSignal::new(FilterErrors::default());
    let filters_open = RwSignal::new(false);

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
            ProblemKind::Forbidden | ProblemKind::SessionExpired => Problem::fallback(failed),
            other => Problem::new(other, "Chưa tải được nhật ký.", ""),
        };
        if failed.allows(RecoveryIntent::Retry)
            && let Ok(with_retry) = p.clone().with_action(RecoveryIntent::Retry, "Thử lại")
        {
            p = with_retry;
        }
        Some(p)
    });
    // Without a single event the list gives way to one state of its own.
    let nothing = Memo::new(move |_| {
        list.with(|l| {
            if l.reading() || !l.items.is_empty() {
                None
            } else if let Some(failed) = l.failed() {
                Some(Nothing::Failed(failed.allows(RecoveryIntent::Retry)))
            } else if !l.loaded() {
                None
            } else if store.applied.with(|q| q.is_filtered()) {
                Some(Nothing::NoMatch)
            } else {
                Some(Nothing::Recorded)
            }
        })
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
    let on_recover = Callback::new(move |intent: RecoveryIntent| {
        if intent == RecoveryIntent::Retry {
            store.retry();
        }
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

    // Only another person rebuilds the picker, never a letter typed into it.
    let actor = Memo::new(move |_| draft.with(|d| d.actor.clone()));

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
            </header>

            // Only a narrow page folds the filters away; CSS shows them at once on a wide one.
            <div class="vk-admin-filters-toggle">
                <Button id="audit-filters-toggle" variant=ButtonVariant::Text
                    controls="audit-filters" expanded=filters_open
                    on_press=move |()| filters_open.update(|open| *open = !*open)>
                    <span>"Lọc nhật ký"</span>
                    <Icon name=IconName::ExpandMore />
                </Button>
            </div>
            <form id="audit-filters" class="vk-admin-filters" aria-label="Lọc nhật ký"
                data-open=move || filters_open.get().to_string()
                on:submit=move |ev| {
                    ev.prevent_default();
                    apply();
                }>
                <PeoplePicker id="audit-actor" label="Người thực hiện"
                    text=Signal::derive(move || draft.with(|d| d.actor_text.clone()))
                    person=actor
                    error=Signal::derive(move || errors.with(|e| e.actor.map(str::to_owned)))
                    on_text=Callback::new(move |text| {
                        draft.update(|d| d.actor_text = text);
                        errors.update(|e| e.actor = None);
                    })
                    on_pick=Callback::new(move |person| draft.update(|d| {
                        d.actor = person;
                        d.actor_text.clear();
                    })) />
                <Select id="audit-action" label="Hành động" placeholder="Mọi hành động"
                                           options=choices(ACTIONS)
                    value=Signal::derive(move || draft.with(|d| d.action_kind.clone()))
                    on_change=Callback::new(move |v: Option<String>| draft.update(|d| d.action_kind = v)) />
                <Select id="audit-target" label="Loại đối tượng" placeholder="Mọi đối tượng"
                                           options=choices(TARGETS)
                    value=Signal::derive(move || draft.with(|d| d.target_type.clone()))
                    on_change=Callback::new(move |v: Option<String>| draft.update(|d| d.target_type = v)) />
                    <TextField id="audit-from" label="Từ ngày (UTC)" placeholder="2026-12-26"
                                                   value=Signal::derive(move || draft.with(|d| d.from.clone()))
                        error=Signal::derive(move || errors.with(|e| e.from.map(str::to_owned)))
                        on_input=move |input: TextInput| draft.update(|d| d.from = input.value) />
                    <TextField id="audit-until" label="Đến hết ngày (UTC)" placeholder="2026-12-26"
                                                   value=Signal::derive(move || draft.with(|d| d.until.clone()))
                        error=Signal::derive(move || errors.with(|e| e.until.map(str::to_owned)))
                        on_input=move |input: TextInput| draft.update(|d| d.until = input.value) />
                <div class="vk-admin-actions">
                    <Button id="audit-apply" variant=ButtonVariant::Filled
                        kind=vink_ui::ButtonKind::Submit state=read_state("Đang đọc")>"Áp dụng"</Button>
                    <Button id="audit-reset" variant=ButtonVariant::Text
                        on_press=move |_| reset()>"Xóa bộ lọc"</Button>
                </div>
            </form>

            <p id="audit-summary" class="vk-ui-visually-hidden" role="status" aria-live="polite">
                {move || summary.get()}
            </p>

            <div id="audit-results">
                {move || nothing.get().map(|nothing| match nothing {
                    Nothing::Failed(retry) => view! {
                        <PageState icon=IconName::Warning failed=true title="Chưa tải được nhật ký."
                            title_id="audit-state-title" level=HeadingLevel::H2>
                            {retry.then(|| view! {
                                <Button variant=ButtonVariant::Tonal leading=IconName::Refresh
                                    on_press=move |_| store.retry()>"Thử lại"</Button>
                            })}
                        </PageState>
                    },
                    Nothing::NoMatch => view! {
                        <PageState icon=IconName::FilterList title="Không có sự kiện khớp"
                            title_id="audit-state-title" level=HeadingLevel::H2>
                            {Some(view! {
                                <Button variant=ButtonVariant::Tonal
                                    on_press=move |_| reset()>"Xóa bộ lọc"</Button>
                            })}
                        </PageState>
                    },
                    Nothing::Recorded => view! {
                        <PageState icon=IconName::History title="Nhật ký đang trống"
                            title_id="audit-state-title" level=HeadingLevel::H2>
                            {None::<()>}
                        </PageState>
                    },
                }.into_any())}
                <Show when=move || nothing.get().is_none()>
                <ContentRegion
                    state=region_state
                    label="Sự kiện nhật ký"
                    problem=problem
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
                            <Button id="audit-more-btn" variant=ButtonVariant::Tonal
                                state=read_state("Đang tải thêm")
                                on_press=move |_| store.load_more()>"Tải thêm"</Button>
                        </Show>
                    </div>
                </ContentRegion>
                </Show>
            </div>
        </section>
    }
}

/// Why the list shows no event at all.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Nothing {
    /// Whether trying again can help.
    Failed(bool),
    NoMatch,
    Recorded,
}

const NOT_RECORDED: &str = "Không ghi nhận (bản ghi cũ)";

fn profile_link(person: &PersonRef) -> impl IntoView + use<> {
    view! {
        <a class="vk-ui-link" href=format!("/members/{}", encode_query_component(&person.principal_id))>
            {person.display_name.clone()}
        </a>
    }
}

/// One event: when, what and who, on what, and how it ended. The labels that the layout replaces
/// stay for assistive technology.
#[component]
fn AuditEventRow(row: AuditRow) -> impl IntoView {
    let event = row.event;
    let own = AuditStore::get().session.principal();
    let legacy = event.actor_id.is_none() || event.result.is_none();
    let href = target_href(&event);
    let role = event
        .actor_role
        .as_deref()
        .map(|role| format!(" · {}", actor_role_label(role)));
    let actor = match (event.actor, event.actor_id.clone()) {
        (Some(person), _) => {
            let own = own.as_deref() == Some(person.principal_id.as_str());
            view! {
                <Avatar
                    name=person.display_name.clone()
                    identity_key=person.principal_id.clone()
                    image=Signal::stored(avatar_image(person.avatar.as_ref()))
                    size=AvatarSize::Small
                    kind=AvatarKind::Account
                    decorative=true
                />
                <span>{if own { "Bạn".into_any() } else { view! { {profile_link(&person)}{role} }.into_any() }}</span>
            }
            .into_any()
        }
        (None, Some(id)) => view! {
            <span><span class="vk-admin-code">{short_id(&id)}</span>{role}</span>
        }
        .into_any(),
        (None, None) => NOT_RECORDED.into_any(),
    };
    let kind = target_label(&event.target_type);
    let target = match (event.target_person, event.target_id.clone(), href) {
        (Some(person), _, _) => view! { <span>{kind}</span>{profile_link(&person)} }.into_any(),
        (None, Some(id), href) => view! {
            {match href {
                Some(href) => view! { <a class="vk-ui-link" href=href>{kind}</a> }.into_any(),
                None => view! { <span>{kind}</span> }.into_any(),
            }}
            <span class="vk-admin-summary">"Mã "<span class="vk-admin-code">{short_id(&id)}</span></span>
        }
        .into_any(),
        (None, None, _) => view! { <span>{kind}</span> }.into_any(),
    };
    let result = event.result.as_deref().map(|raw| {
        view! { <span class="vk-admin-pill" data-kind=result_tone(raw)>{result_label(raw)}</span> }
    });
    view! {
        <li class="vk-admin-audit-row" data-audit-row=row.key
            data-audit-action=event.action_kind.clone()
            data-audit-target=event.target_type.clone()
            data-audit-actor-id=event.actor_id
            data-audit-target-id=event.target_id
            data-audit-legacy=if legacy { "true" } else { "false" }>
            <span class="vk-admin-audit-row__time">
                <Timestamp instant=event.occurred_at.clone() mode=TimeMode::Day />
            </span>
            <div class="vk-admin-audit-row__what">
                <strong>{action_label(&event.action_kind)}</strong>
                <span class="vk-admin-audit-row__who">
                    <span class="vk-ui-visually-hidden">"Người thực hiện: "</span>
                    {actor}
                </span>
            </div>
            <div class="vk-admin-audit-row__target">
                <span class="vk-ui-visually-hidden">"Đối tượng: "</span>
                {target}
            </div>
            <div class="vk-admin-audit-row__result">
                <span class="vk-ui-visually-hidden">"Kết quả: "</span>
                {match result {
                    Some(result) => result.into_any(),
                    None => view! { <span class="vk-admin-summary">"Không ghi nhận"</span> }.into_any(),
                }}
            </div>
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
