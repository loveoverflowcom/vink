//! `/system/audit-log`: the cross-case audit, newest first, one cursor per filter.
//!
//! CHOICE-01: each row shows every field the App returns in place. The audit has no event
//! identifier or single-event read, so a separate event page could only echo the loaded row.
//! Older records may lack the actor; the row says so instead of failing. Most kinds of event
//! never carry a result, so a row without one says nothing about it.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp, day_heading};
use vink_ui::{
    ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonVariant, ContentRegion, Heading,
    HeadingLevel, IconButton, IconName, ListEnd, Menu, MenuItem, Problem, ProblemKind,
    RecoveryIntent, SkeletonShape,
};

use super::AuditStore;
use super::day_picker::DayPicker;
use super::people_picker::PeoplePicker;
use super::state::{
    ACTIONS, AuditDay, AuditFilter, AuditRow, DayFilter, TARGETS, action_label, actor_role_label,
    audit_days, result_label, result_tone, target_href, target_label,
};

use crate::api::{PersonRef, encode_query_component};
use crate::identity::{avatar_image, short_id};
use crate::list_view::{MoreFailed, waiting_rows_visible};
use crate::notice::PageState;
use crate::page_nav::focus_target;

#[component]
pub fn AuditLogPage() -> impl IntoView {
    let store = AuditStore::get();
    store.ensure_loaded();
    let list = store.list;
    let filter = store.filter;
    let actor_error = RwSignal::new(None::<&'static str>);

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
    let count = Signal::derive(move || list.with(|l| l.summary("sự kiện", l.items.len())));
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

    // Every choice reads the list at once. A name still being typed waits for its person.
    let choose = move |change: &dyn Fn(&mut AuditFilter)| {
        filter.update(|f| change(f));
        store.apply();
    };
    // The button that asked may be gone with the filter, so focus goes back to the page title.
    let reset = move || {
        actor_error.set(None);
        choose(&|f| *f = AuditFilter::default());
        focus_target("audit-heading");
    };
    let filtered = Signal::derive(move || store.applied.with(|q| q.is_filtered()));
    let on_recover = Callback::new(move |intent: RecoveryIntent| {
        if intent == RecoveryIntent::Retry {
            store.retry();
        }
    });

    let reading = Signal::derive(move || list.with(|l| l.reading()));
    let has_more = Signal::derive(move || list.with(|l| l.has_more()));
    let loaded = Signal::derive(move || list.with(|l| l.loaded()));
    let more_state = Signal::derive(move || {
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
    let heading = day_heading();
    let days = Memo::new(move |_| list.with(|l| audit_days(&l.items, heading)));

    // Only another person rebuilds the picker, never a letter typed into it.
    let actor = Memo::new(move |_| filter.with(|f| f.actor.clone()));

    // The empty key is the choice that filters nothing.
    let choices = |any: &str, table: &[(&str, &str)]| -> Vec<MenuItem<Option<String>>> {
        std::iter::once(MenuItem::new("", any, None))
            .chain(
                table
                    .iter()
                    .map(|(key, label)| MenuItem::new(*key, *label, Some((*key).to_owned()))),
            )
            .collect()
    };

    view! {
        <section id="audit-page" class="vk-admin-page" aria-labelledby="admin-page-title">
            <header class="vk-admin-page__header">
                <vink_ui::BackLink href="/system" label="Hệ thống" attr:id="audit-back" />
                <div class="vk-admin-page__header vk-admin-page__header--action">
                    <div id="audit-heading" class="vk-admin-focus-anchor" tabindex="-1">
                        <Heading level=HeadingLevel::H1 id="admin-page-title">"Nhật ký"</Heading>
                    </div>
                    // `apply`, not `refresh`: “Hôm nay” is another day after midnight.
                    <IconButton id="audit-reload" icon=IconName::Refresh label="Đọc lại"
                        state=reload_state on_press=move |()| store.apply() />
                </div>
            </header>

            <form id="audit-filters" class="vk-admin-queue-tools" aria-label="Lọc nhật ký"
                // Only Enter in the name field gets here: choosing is what filters.
                on:submit=move |ev| {
                    ev.prevent_default();
                    if filter.with_untracked(|f| f.actor.is_none() && !f.actor_text.trim().is_empty()) {
                        actor_error.set(Some("Chọn một người trong danh sách."));
                    }
                }>
                <PeoplePicker id="audit-actor" label="Người thực hiện"
                    text=Signal::derive(move || filter.with(|f| f.actor_text.clone()))
                    person=actor
                    error=Signal::derive(move || actor_error.get().map(str::to_owned))
                    on_text=Callback::new(move |text| {
                        filter.update(|f| f.actor_text = text);
                        actor_error.set(None);
                    })
                    on_pick=Callback::new(move |person: Option<PersonRef>| choose(&|f| {
                        f.actor = person.clone();
                        f.actor_text.clear();
                    })) />
                <div class="vk-admin-work-filters">
                    <Menu id="audit-action" label="Hành động" icon=IconName::FilterList chip=true
                        items=choices("Mọi hành động", ACTIONS)
                        text=Signal::derive(move || filter.with(|f| {
                            f.action_kind.as_deref().map(action_label).unwrap_or_default()
                        }))
                        selected=Signal::derive(move || filter.with(|f| f.action_kind.clone().unwrap_or_default()))
                        on_select=Callback::new(move |kind: Option<String>| {
                            choose(&|f| f.action_kind = kind.clone())
                        }) />
                    <Menu id="audit-target" label="Đối tượng" icon=IconName::DescriptionOutline chip=true
                        items=choices("Mọi đối tượng", TARGETS)
                        text=Signal::derive(move || filter.with(|f| {
                            f.target_type.as_deref().map(target_label).unwrap_or_default()
                        }))
                        selected=Signal::derive(move || filter.with(|f| f.target_type.clone().unwrap_or_default()))
                        on_select=Callback::new(move |kind: Option<String>| {
                            choose(&|f| f.target_type = kind.clone())
                        }) />
                    <DayPicker id="audit-days" label="Ngày"
                        days=Signal::derive(move || filter.with(|f| f.days))
                        on_change=Callback::new(move |days: DayFilter| choose(&|f| f.days = days)) />
                    <Show when=move || filtered.get()>
                        <Button id="audit-reset" variant=ButtonVariant::Text
                            on_press=move |_| reset()>"Xóa bộ lọc"</Button>
                    </Show>
                </div>
            </form>

            // The status line below says it in full to assistive technology.
            <p id="audit-count" class="vk-admin-queue-count" aria-hidden="true"
                hidden=move || count.with(String::is_empty)>
                {move || count.get()}
            </p>
            <p id="audit-summary" class="vk-ui-visually-hidden" role="status" aria-live="polite">
                {move || summary.get()}
            </p>

            <div id="audit-results">
                {move || nothing.get().map(|nothing| match nothing {
                    Nothing::Failed(retry) => view! {
                        <PageState icon=IconName::Error failed=true title="Chưa tải được nhật ký."
                            title_id="audit-state-title" level=HeadingLevel::H2>
                            {retry.then(|| view! {
                                <Button variant=ButtonVariant::Tonal leading=IconName::Refresh
                                    on_press=move |_| store.retry()>"Thử lại"</Button>
                            })}
                        </PageState>
                    },
                    Nothing::NoMatch => view! {
                        <PageState icon=IconName::Search title="Không có sự kiện khớp"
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
                    indicator_visible=waiting_rows_visible(region_state)
                    heading=HeadingLevel::H2
                    on_recover=on_recover
                >
                    <div id="audit-list">
                        <For
                            each=move || days.get()
                            key=AuditDay::key
                            children=move |day: AuditDay| view! { <AuditDayRows day days /> }
                        />
                    </div>
                    <div id="audit-more" class="vk-admin-more">
                        <MoreFailed failed=Signal::derive(move || list.with(|l| l.more_failed())) />
                        <Show
                            when=move || has_more.get()
                            fallback=move || view! {
                                <Show when=move || loaded.get()>
                                    <ListEnd label="Đã hết danh sách" />
                                </Show>
                            }
                        >
                            <Button id="audit-more-btn" variant=ButtonVariant::Tonal
                                state=more_state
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

/// One day of the list. Its rows come from the list, so a later page can add to the last day.
#[component]
fn AuditDayRows(day: AuditDay, days: Memo<Vec<AuditDay>>) -> impl IntoView {
    let key = day.key();
    let title_id = format!("audit-day-{}", day.rows.first().map_or("", |row| &row.key));
    let rows = move || {
        days.with(|days| {
            days.iter()
                .find(|day| day.key() == key)
                .map(|day| day.rows.clone())
                .unwrap_or_default()
        })
    };
    view! {
        <div class="vk-admin-audit-day">
            <h2 id=title_id.clone() class="vk-admin-audit-day__title">{day.heading}</h2>
            <ul class="vk-admin-audit-day__rows" aria-labelledby=title_id>
                <For
                    each=rows
                    key=|row| row.key.clone()
                    children=move |row: AuditRow| view! { <AuditEventRow row /> }
                />
            </ul>
        </div>
    }
}

/// One event: when, what and who, on what, and how it ended. The labels that the layout replaces
/// stay for assistive technology.
#[component]
fn AuditEventRow(row: AuditRow) -> impl IntoView {
    let event = row.event;
    let own = AuditStore::get().session.principal();
    let legacy = event.actor_id.is_none();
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
        view! {
            <span class="vk-admin-audit-row__result">
                <span class="vk-ui-visually-hidden">"Kết quả: "</span>
                <span class="vk-admin-pill" data-kind=result_tone(raw)>{result_label(raw)}</span>
            </span>
        }
    });
    view! {
        <li class="vk-admin-audit-row" data-audit-row=row.key
            data-audit-action=event.action_kind.clone()
            data-audit-target=event.target_type.clone()
            data-audit-actor-id=event.actor_id
            data-audit-target-id=event.target_id
            data-audit-legacy=if legacy { "true" } else { "false" }>
            <span class="vk-admin-audit-row__time">
                <Timestamp instant=event.occurred_at.clone() mode=TimeMode::Clock />
            </span>
            <div class="vk-admin-audit-row__what">
                <span class="vk-admin-audit-row__action">
                    <strong>{action_label(&event.action_kind)}</strong>
                    {result}
                </span>
                <span class="vk-admin-audit-row__who">
                    <span class="vk-ui-visually-hidden">"Người thực hiện: "</span>
                    {actor}
                </span>
            </div>
            <div class="vk-admin-audit-row__target">
                <span class="vk-ui-visually-hidden">"Đối tượng: "</span>
                {target}
            </div>
        </li>
    }
}
