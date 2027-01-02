//! `/system`: the Admin's own session and the operational facts the App lets an Admin see, with
//! the change of review mode and the ways to Nhật ký and Thống kê (#1353).

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, Icon, IconName, IconSize,
    InlineNotice, Stack, Surface, SurfaceTone, Tone,
};

use super::state::{UNREAD, evaluator_fact};
use crate::api::{self, SystemStatus};
use crate::automation::{
    AutomationDesk, AutomationDialog, AutomationNotice, policy_key, policy_label, readiness_key,
};
use crate::identity::OwnIdentity;
use crate::reauth::Reauth;
use crate::session::{AdminSession, Gate};

#[component]
pub fn SystemPage() -> impl IntoView {
    let desk = AutomationDesk::open();
    view! {
        <section id="system-page" class="vk-admin-page" aria-labelledby="admin-page-title">
            <Heading level=HeadingLevel::H1 id="admin-page-title">"Hệ thống"</Heading>
            <div class="vk-admin-system-grid">
                <SessionCard />
                <StatusCard desk />
            </div>
            <nav class="vk-admin-system-tools" aria-label="Công cụ hệ thống">
                <SystemLink id="system-audit-link" href="/system/audit-log" icon=IconName::History>"Nhật ký quản trị"</SystemLink>
                <SystemLink id="system-analytics-link" href="/system/analytics" icon=IconName::TrendingUp>"Thống kê"</SystemLink>
            </nav>
            <AutomationDialog desk />
        </section>
    }
}

#[component]
fn SessionCard() -> impl IntoView {
    let session = AdminSession::get();
    let reauth = Reauth::get();
    let signing_out = RwSignal::new(false);
    let failure = RwSignal::new(None::<String>);
    let renewed = RwSignal::new(false);
    view! {
        <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Lg label="Phiên của bạn">
            <Stack gap=vink_ui::Space::S4>
                <Heading level=HeadingLevel::H2 >"Phiên của bạn"</Heading>
                <OwnIdentity name_id="staff-display-name" />
                {move || renewed.get().then(|| view! {
                    <InlineNotice tone=Tone::Success message="Đã xác thực lại." />
                })}
                {move || failure.get().map(|message| view! { <InlineNotice tone=Tone::Error message /> })}
                {move || match session.gate.get() {
                    Gate::Active { times, .. } => view! {
                        <dl class="vk-admin-facts vk-admin-facts--rows vk-admin-system-facts" id="staff-session-facts">
                            <div>
                                <dt>"Xác thực gần nhất"</dt>
                                <dd id="staff-authenticated-at"><Timestamp instant=times.authenticated_at mode=TimeMode::Day /></dd>
                            </div>
                            <div>
                                <dt>"Phiên hết hạn"</dt>
                                <dd id="staff-expires-at"><Timestamp instant=times.expires_at mode=TimeMode::Day /></dd>
                            </div>
                        </dl>
                    }.into_any(),
                    _ => ().into_any(),
                }}
                <div class="vk-admin-actions">
                    <Button id="staff-reauthenticate" variant=ButtonVariant::Tonal
                        has_popup="dialog"
                        on_press=move |_| {
                            renewed.set(false);
                            reauth.sign_in(Callback::new(move |_| renewed.set(true)));
                        }>"Xác thực lại"</Button>
                    <Button id="staff-logout" variant=ButtonVariant::Text
                        state=Signal::derive(move || if signing_out.get() {
                            ActionState::Pending { status: "Đang đăng xuất".into() }
                        } else {
                            ActionState::Enabled
                        })
                        on_press=move |_| {
                            signing_out.set(true);
                            failure.set(None);
                            leptos::task::spawn_local(async move {
                                let result = session.sign_out().await;
                                if signing_out.is_disposed() {
                                    return;
                                }
                                signing_out.set(false);
                                if let Err(error) = result {
                                    failure.set(Some(error.message()));
                                }
                            });
                        }>"Đăng xuất"</Button>
                </div>
            </Stack>
        </Surface>
    }
}

/// `GET /staff/system/status`: automation as the App reports it, dead background jobs and the
/// Staff sign-in posture. The one control opens the same mode dialog as `/moderation`. A failed
/// read leaves every value
/// “Chưa đọc được”, never “Không có” or 0.
#[component]
fn StatusCard(desk: AutomationDesk) -> impl IntoView {
    let session = AdminSession::get();
    let status = RwSignal::new(None::<SystemStatus>);
    let failed = RwSignal::new(false);
    let seq = StoredValue::new(0_u64);

    let load = move || {
        let Some(scope) = session.scope() else { return };
        let mut ticket = 0;
        seq.update_value(|s| {
            *s += 1;
            ticket = *s;
        });
        failed.set(false);
        leptos::task::spawn_local(async move {
            let reply = api::read_system_status().await;
            if status.is_disposed()
                || session.scope().as_ref() != Some(&scope)
                || seq.get_value() != ticket
            {
                return;
            }
            match reply {
                Ok(next) => status.set(Some(next)),
                Err(failure) => {
                    if failure.ends_session() {
                        session.refused(&failure);
                        return;
                    }
                    status.set(None);
                    failed.set(true);
                }
            }
        });
    };
    // The facts follow a mode changed from this card.
    let version = desk.version();
    Effect::new(move |seen: Option<Option<i64>>| {
        let seen = seen.map(|seen| seen.or(version.get_untracked()));
        let now = version.get();
        if seen.is_none_or(|seen| now.is_some() && now != seen) {
            load();
        }
        now.or(seen.flatten())
    });

    // While the first read runs nothing is known yet, so nothing is claimed either.
    let fact = move |known: fn(&SystemStatus) -> String| {
        Signal::derive(
            move || match (status.with(|s| s.as_ref().map(known)), failed.get()) {
                (Some(value), _) => value,
                (None, true) => UNREAD.to_owned(),
                (None, false) => "Đang đọc".to_owned(),
            },
        )
    };
    let policy = fact(|s| {
        s.automation
            .work_review_policy
            .map_or(UNREAD, policy_label)
            .to_owned()
    });
    // A mode the App did not name as either gets no label, never a guess.
    let running = Memo::new(move |_| {
        status.with(|s| match s.as_ref()?.automation.mode.as_str() {
            "paused" => Some(("danger", IconName::Warning, "Đang dừng")),
            "enabled" => Some(("ok", IconName::Check, "Đang chạy")),
            _ => None,
        })
    });
    let evaluator = fact(|s| evaluator_fact(s.automation.evaluator_readiness).to_owned());
    let dead = fact(|s| s.outbox_dead_count.to_string());
    let sign_in = fact(|s| {
        if s.staff.sign_in_enabled {
            "Đang mở".to_owned()
        } else {
            "Đang đóng".to_owned()
        }
    });

    view! {
        <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Lg label="Vận hành">
            <Stack gap=vink_ui::Space::S4 attr:id="system-status">
                <Heading level=HeadingLevel::H2>"Vận hành"</Heading>
                <dl class="vk-admin-facts vk-admin-facts--rows vk-admin-system-facts" id="system-status-facts" aria-live="polite"
                    data-read=move || if failed.get() { "failed" } else if status.with(Option::is_some) { "ready" } else { "reading" }
                    data-mode=move || status.with(|s| s.as_ref().map(|s| s.automation.mode.clone()))
                    data-version=move || status.with(|s| s.as_ref().map(|s| s.automation.version))
                    data-outbox-dead=move || status.with(|s| s.as_ref().map(|s| s.outbox_dead_count))>
                    <div>
                    <dt>"Chế độ duyệt tác phẩm"</dt>
                    <dd id="system-automation-policy"
                        data-policy=move || status.with(|s| s.as_ref().map(|s| s.automation.work_review_policy.map_or("unknown", policy_key)))>
                        <span>{policy}</span>
                        {move || running.get().map(|(kind, icon, label)| view! {
                            " "
                            <span id="system-automation-mode" class="vk-admin-pill" data-kind=kind>
                                <Icon name=icon size=IconSize::Small />
                                {label}
                            </span>
                        })}
                    </dd>
                    </div>
                    <div>
                    <dt>"Bộ đánh giá"</dt>
                    <dd id="system-automation-readiness"
                        data-readiness=move || status.with(|s| s.as_ref().map(|s| readiness_key(s.automation.evaluator_readiness)))>
                        {evaluator}
                    </dd>
                    </div>
                    <div>
                    <dt>"Việc nền bị lỗi"</dt>
                    <dd id="system-outbox-dead">{dead}</dd>
                    </div>
                    <div>
                    <dt>"Đăng nhập quản trị mới"</dt>
                    <dd id="system-staff-sign-in"
                        data-enabled=move || status.with(|s| s.as_ref().map(|s| if s.staff.sign_in_enabled { "true" } else { "false" }))>
                        {sign_in}
                    </dd>
                    </div>
                </dl>
                <AutomationNotice desk />
                <div class="vk-admin-actions">
                    <Button id="system-policy" variant=ButtonVariant::Tonal has_popup="dialog"
                        state=Signal::derive(move || if desk.version().get().is_some() {
                            desk.action_state().get()
                        } else {
                            ActionState::Disabled { reason: None }
                        })
                        on_press=move |_| desk.ask_policy()>"Đổi chế độ duyệt"</Button>
                    {move || failed.get().then(|| view! {
                        <Button id="system-status-read" variant=ButtonVariant::Text leading=IconName::Refresh
                            on_press=move |_| load()>"Thử lại"</Button>
                    })}
                </div>
            </Stack>
        </Surface>
    }
}

#[component]
fn SystemLink(
    id: &'static str,
    href: &'static str,
    icon: IconName,
    children: Children,
) -> impl IntoView {
    view! {
        <a class="vk-admin-system-link" id=id href=href>
            <Icon name=icon />
            <span>{children()}</span>
            <Icon name=IconName::ChevronRight />
        </a>
    }
}
