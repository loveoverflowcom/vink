//! The Hệ thống → Nhật ký drill-down in the Leptos Preview.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonKind, ButtonVariant, ChoiceOption, Content, ContentRegion,
    EmptyKind, Heading, HeadingLevel, IconName, InlineNotice, ListEnd, PanelContent, Phase,
    Problem, ProblemKind, Radius, RecoveryAction, RecoveryIntent, RegionState, Select,
    SkeletonShape, Space, Stack, Surface, SurfaceTone, Tone,
};

use super::audit_fixture::{AuditEvent, AuditFilters, Label, choices};
use super::audit_host::AuditState;
use super::host::AdminHost;

#[component]
pub fn AuditPage() -> impl IntoView {
    let host = AdminHost::get();
    let events = Memo::new(move |_| host.audit.with(|state| state.events.clone()));
    let region = Signal::derive(move || {
        host.audit.with(|state| {
            let content = if !state.loaded {
                Content::Absent
            } else if state.events.is_empty() {
                Content::Empty(EmptyKind::NoResults)
            } else {
                Content::PRESENT
            };
            let phase = if state.failed {
                Phase::Failed(ProblemKind::Network)
            } else if state.reading || !state.loaded {
                Phase::LOADING
            } else {
                Phase::Idle
            };
            RegionState::new(content, phase)
        })
    });
    let empty = Signal::derive(move || {
        let (title, message, actions) = if host.audit.with(AuditState::filtered) {
            (
                "Không có sự kiện khớp bộ lọc",
                "Thử đổi người thực hiện, hành động, loại đối tượng hoặc khoảng ngày.",
                vec![RecoveryAction {
                    intent: RecoveryIntent::ClearFilter,
                    label: "Xóa bộ lọc".into(),
                }],
            )
        } else {
            (
                "Nhật ký đang trống",
                "Chưa có sự kiện quản trị.",
                Vec::new(),
            )
        };
        PanelContent::empty(EmptyKind::NoResults, title, message, actions).ok()
    });
    let problem = Problem::new(
        ProblemKind::Network,
        "Chưa tải được Nhật ký",
        "Kết nối bị gián đoạn. Bạn có thể thử lại.",
    )
    .with_action(RecoveryIntent::Retry, "Thử lại")
    .ok();

    view! {
        <section id="audit-page" class="vkp-adm-page vkp-adm-page--system" aria-labelledby="audit-heading">
            <header class="vkp-adm-page__header">
                <div class="vkp-adm-backbar">
                    <Button
                        id="audit-back-system"
                        variant=ButtonVariant::Text
                        leading=IconName::ArrowBack
                        on_press=move |_| host.back_to_system()
                    >"Về Hệ thống"</Button>
                </div>
                <div id="audit-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1>"Nhật ký"</Heading>
                </div>
            </header>
            <AuditFilterForm />
            <div id="audit-results">
                <ContentRegion
                    state=region
                    label="Sự kiện Nhật ký"
                    problem=Signal::stored(problem)
                    empty=empty
                    heading=HeadingLevel::H2
                    skeleton=SkeletonShape::Text { lines: 3 }
                    on_recover=move |intent| match intent {
                        RecoveryIntent::ClearFilter => host.clear_audit_filters(),
                        RecoveryIntent::Retry => host.retry_audit(),
                        _ => {}
                    }
                >
                    <p id="audit-count" class="vkp-adm-summary" role="status">
                        {move || format!("Đã tải {} sự kiện", events.with(Vec::len))}
                    </p>
                    <ul id="audit-list" class="vkp-adm-list">
                        <For each=move || events.get() key=|event| event.id children=move |event| {
                            view! { <AuditRow event=event /> }
                        } />
                    </ul>
                    <div class="vkp-adm-more">
                        <Show
                            when=move || host.audit.with(|state| state.next.is_some())
                            fallback=|| view! { <ListEnd label="Đã hết sự kiện" /> }
                        >
                            <Button
                                id="audit-more"
                                variant=ButtonVariant::Tonal
                                state=Signal::derive(move || {
                                    if host.audit.with(|state| state.reading) {
                                        ActionState::pending("Đang tải thêm")
                                    } else {
                                        ActionState::Enabled
                                    }
                                })
                                on_press=move |_| host.more_audit()
                            >"Tải thêm"</Button>
                        </Show>
                    </div>
                </ContentRegion>
            </div>
        </section>
    }
}

#[component]
fn AuditFilterForm() -> impl IntoView {
    let host = AdminHost::get();
    let invalid = Signal::derive(move || !host.audit.with(|state| state.draft.dates_ordered()));
    view! {
        <Surface tone=SurfaceTone::Low padding=Space::S4 radius=Radius::Lg>
            <form id="audit-filters" aria-label="Lọc Nhật ký" on:submit=move |ev| {
                ev.prevent_default();
                host.apply_audit_filters();
            }>
                <Stack gap=Space::S4>
                    <div class="vkp-adm-audit-filters">
                        <AuditSelect
                            id="audit-actor" title="Người thực hiện"
                            choice=|event| event.actor get=|filters| &filters.actor set=|filters| &mut filters.actor
                        />
                        <AuditSelect
                            id="audit-action" title="Hành động"
                            choice=|event| event.action get=|filters| &filters.action set=|filters| &mut filters.action
                        />
                        <AuditSelect
                            id="audit-subject" title="Loại đối tượng"
                            choice=|event| event.subject get=|filters| &filters.subject set=|filters| &mut filters.subject
                        />
                        <div class="vk-ui-field">
                            <label class="vk-ui-field__label" for="audit-from">"Từ ngày (UTC)"</label>
                            <input
                                type="date"
                                min="0001-01-01"
                                max="9999-12-31"
                                id="audit-from"
                                class="vk-ui-input"
                                prop:value=move || host.audit.with(|state| state.draft.from.clone())
                                on:input=move |ev| host.audit.update(|state| state.draft.from = event_target_value(&ev))
                            />
                        </div>
                        <div class="vk-ui-field">
                            <label class="vk-ui-field__label" for="audit-through">"Đến ngày (UTC)"</label>
                            <input
                                type="date"
                                min="0001-01-01"
                                max="9999-12-31"
                                id="audit-through"
                                class="vk-ui-input"
                                aria-invalid=move || invalid.get().then_some("true")
                                aria-describedby=move || invalid.get().then_some("audit-date-error")
                                prop:value=move || host.audit.with(|state| state.draft.through.clone())
                                on:input=move |ev| host.audit.update(|state| state.draft.through = event_target_value(&ev))
                            />
                        </div>
                    </div>
                    <Show when=move || invalid.get()>
                        <p id="audit-date-error" role="status">
                            "Ngày kết thúc phải từ ngày bắt đầu trở đi."
                        </p>
                    </Show>
                    <div class="vkp-adm-actions">
                        <Button id="audit-apply" variant=ButtonVariant::Filled kind=ButtonKind::Submit>
                            "Áp dụng"
                        </Button>
                        <Button id="audit-clear" variant=ButtonVariant::Text on_press=move |_| host.clear_audit_filters()>
                            "Xóa bộ lọc"
                        </Button>
                    </div>
                </Stack>
            </form>
        </Surface>
    }
}

#[component]
fn AuditSelect(
    id: &'static str,
    title: &'static str,
    choice: fn(&AuditEvent) -> Label,
    get: fn(&AuditFilters) -> &Option<String>,
    set: fn(&mut AuditFilters) -> &mut Option<String>,
) -> impl IntoView {
    let host = AdminHost::get();
    let options = choices(choice)
        .into_iter()
        .map(|label| ChoiceOption::new(label.key, label.text))
        .collect();
    let value = Signal::derive(move || host.audit.with(|state| get(&state.draft).clone()));
    view! {
        <Select
            id=id label=title options=options value=value placeholder="Tất cả"
            on_change=move |value| host.audit.update(|state| *set(&mut state.draft) = value)
        />
    }
}

#[component]
fn AuditRow(event: AuditEvent) -> impl IntoView {
    let host = AdminHost::get();
    view! {
        <li class="vkp-adm-list__item" data-audit-event=event.id data-audit-subject=event.subject.key>
            <button
                id=format!("audit-item-{}", event.id)
                class="vkp-adm-row vkp-adm-audit-row"
                type="button"
                on:click=move |_| host.open_audit_event(event.id)
            >
                <span class="vkp-adm-row__identity">
                    <span class="vkp-adm-row__name">{event.action.text}</span>
                    <span class="vkp-adm-row__handle">
                        {event.target}" · "{event.actor.text}
                    </span>
                </span>
                <Timestamp instant=event.at.to_owned() mode=TimeMode::Absolute />
            </button>
        </li>
    }
}

#[component]
pub fn AuditEventPage(id: &'static str) -> impl IntoView {
    let host = AdminHost::get();
    let event = Memo::new(move |_| {
        host.audit
            .with(|state| state.events.iter().find(|event| event.id == id).copied())
    });
    view! {
        <section id="audit-event-page" class="vkp-adm-page vkp-adm-page--system" aria-labelledby="audit-event-heading">
            <header class="vkp-adm-page__header">
                <div class="vkp-adm-backbar">
                    <Button id="audit-back" variant=ButtonVariant::Text leading=IconName::ArrowBack
                        on_press=move |_| host.back_to_audit()
                    >"Về Nhật ký"</Button>
                </div>
                <div id="audit-event-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1>"Chi tiết sự kiện"</Heading>
                </div>
            </header>
            <Surface tone=SurfaceTone::Low padding=Space::S3 radius=Radius::Lg>
                {move || match event.get() {
                    Some(event) => view! {
                        <Stack gap=Space::S4>
                            <dl class="vkp-adm-facts">
                                <dt>"Thời điểm"</dt><dd><Timestamp instant=event.at.to_owned() mode=TimeMode::Absolute /></dd>
                                <dt>"Người thực hiện"</dt><dd>{event.actor.text}</dd>
                                <dt>"Hành động"</dt><dd>{event.action.text}</dd>
                                <dt>"Đối tượng"</dt><dd>{event.subject.text}" · "{event.target}</dd>
                                <dt>"Kết quả"</dt><dd>{event.result}</dd>
                                <dt>"Lý do"</dt><dd>{event.reason.unwrap_or("Chưa có dữ liệu")}</dd>
                            </dl>
                            {event.reason.is_none().then(|| view! {
                                <div id="audit-legacy">
                                    <InlineNotice tone=Tone::Info
                                        message="Bản ghi cũ thiếu bằng chứng về người thực hiện và lý do."
                                    />
                                </div>
                            })}
                        </Stack>
                    }.into_any(),
                    None => view! {
                        <InlineNotice tone=Tone::Info message="Quay về Nhật ký để đọc lại sự kiện." />
                    }.into_any(),
                }}
            </Surface>
        </section>
    }
}
