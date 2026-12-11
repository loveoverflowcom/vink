//! `/he-thong`: the Staff session, the operational facts the App lets an Admin see and the
//! entries to Thống kê and Nhật ký.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, Heading, HeadingLevel, IconName, InlineNotice, Link, Stack,
    Surface, SurfaceTone, Text, TextTone, Tone, TypeRole,
};

use super::state::{
    mode_label, policy_key, policy_label, readiness_key, readiness_label, routing_label,
    window_label,
};
use crate::api::{self, SystemStatus};
use crate::pages::{GROUPS, PageHeader};
use crate::reauth::Reauth;
use crate::session::{AdminSession, Gate};

#[component]
pub fn SystemPage() -> impl IntoView {
    view! {
        <section id="system-page" class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Hệ thống" summary=GROUPS[3].summary />
            <SessionCard />
            <StatusCard />
            <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Md label="Thống kê">
                <Stack gap=vink_ui::Space::S2>
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Thống kê"</Heading>
                    <Text role=TypeRole::Body tone=TextTone::Muted>
                        "Lượt xem, nội dung, phản hồi, thành viên và tìm kiếm toàn site theo 7 ngày, 30 ngày hoặc hôm nay."
                    </Text>
                    <p class="vk-admin-more">
                        <a class="vk-ui-link vk-ui-link--standalone" id="system-analytics-link" href="/he-thong/thong-ke">"Xem thống kê"</a>
                    </p>
                </Stack>
            </Surface>
            <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Md label="Nhật ký">
                <Stack gap=vink_ui::Space::S2>
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Nhật ký"</Heading>
                    <Text role=TypeRole::Body tone=TextTone::Muted>
                        "Tra cứu thao tác quản trị và kiểm duyệt qua nhiều ca, đối tượng và người thực hiện."
                    </Text>
                    <p class="vk-admin-more">
                        <a class="vk-ui-link vk-ui-link--standalone" id="system-audit-link" href="/he-thong/nhat-ky">"Xem nhật ký quản trị"</a>
                    </p>
                </Stack>
            </Surface>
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
        <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Md label="Phiên quản trị">
            <Stack gap=vink_ui::Space::S4>
                <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Phiên quản trị"</Heading>
                {move || renewed.get().then(|| view! {
                    <InlineNotice tone=Tone::Success message="Đã xác thực lại. Phiên quản trị mới đã được cấp." />
                })}
                {move || failure.get().map(|message| view! { <InlineNotice tone=Tone::Error message /> })}
                {move || match session.gate.get() {
                    Gate::Active { staff, times } => view! {
                        <dl class="vk-admin-facts" id="staff-session-facts">
                            <dt>"Người quản trị"</dt>
                            <dd id="staff-display-name">{staff.display_name}</dd>
                            <dt>"Đăng nhập lúc"</dt>
                            <dd><Timestamp instant=times.authenticated_at mode=TimeMode::Absolute /></dd>
                            <dt>"Thao tác nhạy cảm không cần xác thực lại đến"</dt>
                            <dd><Timestamp instant=times.recent_until mode=TimeMode::Absolute /></dd>
                            <dt>"Phiên hết hạn lúc"</dt>
                            <dd><Timestamp instant=times.expires_at mode=TimeMode::Absolute /></dd>
                        </dl>
                    }.into_any(),
                    _ => ().into_any(),
                }}
                <Text role=TypeRole::Body tone=TextTone::Muted>
                    "Phiên quản trị kéo dài 8 giờ và độc lập với phiên trên vink.forum. Thay đổi quyền, nhóm, bật lại tự động duyệt, chọn chế độ AI hoặc Kết hợp và kết luận phản đối cần đăng nhập trong 5 phút gần nhất. Dừng khẩn cấp không cần."
                </Text>
                <div class="vk-admin-actions">
                    <Button id="staff-reauthenticate" variant=ButtonVariant::Tonal leading=IconName::Key
                        has_popup="dialog"
                        on_press=move |_| {
                            renewed.set(false);
                            reauth.request(Some(Callback::new(move |_| renewed.set(true))));
                        }>"Xác thực lại"</Button>
                    <Button id="staff-logout" variant=ButtonVariant::Outlined leading=IconName::Logout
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

/// `GET /staff/system/status`: automation as the App reports it, dead outbox jobs and the
/// Staff sign-in posture. Nothing here is a control.
#[component]
fn StatusCard() -> impl IntoView {
    let session = AdminSession::get();
    let status = RwSignal::new(None::<SystemStatus>);
    let error = RwSignal::new(None::<String>);
    let reading = RwSignal::new(false);
    let seq = StoredValue::new(0_u64);

    let load = move || {
        let Some(scope) = session.scope() else { return };
        let mut ticket = 0;
        seq.update_value(|s| {
            *s += 1;
            ticket = *s;
        });
        reading.set(true);
        error.set(None);
        leptos::task::spawn_local(async move {
            let reply = api::read_system_status().await;
            if status.is_disposed()
                || session.scope().as_ref() != Some(&scope)
                || seq.get_value() != ticket
            {
                return;
            }
            reading.set(false);
            match reply {
                Ok(next) => status.set(Some(next)),
                Err(failure) => {
                    if failure.ends_session() {
                        session.refused(&failure);
                        return;
                    }
                    status.set(None);
                    error.set(Some(failure.message()));
                }
            }
        });
    };
    load();

    view! {
        <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Md label="Trạng thái vận hành">
            <div id="system-status">
            <Stack gap=vink_ui::Space::S4>
                <div class="vk-admin-backbar">
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Trạng thái vận hành"</Heading>
                    <Button id="system-status-read" variant=ButtonVariant::Outlined leading=IconName::Refresh
                        state=Signal::derive(move || if reading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        })
                        on_press=move |_| load()>"Đọc lại"</Button>
                </div>
                {move || error.get().map(|message| view! { <InlineNotice tone=Tone::Error message /> })}
                {move || (status.with(Option::is_none) && error.with(Option::is_none)).then(|| view! {
                    <p role="status">"Đang đọc trạng thái hệ thống…"</p>
                })}
                {move || status.get().map(|status| {
                    let automation = status.automation;
                    let dead = status.outbox_dead_count;
                    view! {
                        <dl class="vk-admin-facts" id="system-status-facts"
                            data-mode=automation.mode.clone() data-version=automation.version
                            data-outbox-dead=dead>
                            <dt>"Tự động duyệt (MOD-14)"</dt>
                            <dd id="system-automation-mode">{mode_label(&automation.mode)}</dd>
                            <dt>"Chế độ duyệt Works"</dt>
                            <dd id="system-automation-policy"
                                data-policy=automation.work_review_policy.map_or("unknown", policy_key)>
                                {automation.work_review_policy
                                    .map_or_else(|| "Máy chủ chưa báo".to_owned(), |p| policy_label(p).to_owned())}
                            </dd>
                            <dt>"Evaluator"</dt>
                            <dd id="system-automation-readiness"
                                data-readiness=readiness_key(automation.evaluator_readiness)>
                                {readiness_label(automation.evaluator_readiness)}
                            </dd>
                            <dt>"Lượt gửi Works mới đi tới"</dt>
                            <dd>{routing_label(automation.work_routing.as_deref())}</dd>
                            <dt>"Việc nền thất bại cần xem (outbox)"</dt>
                            <dd id="system-outbox-dead">
                                {if dead > 0 {
                                    view! { <span class="vk-admin-pill" data-kind="warn">{format!("{dead} việc")}</span> }.into_any()
                                } else {
                                    view! { <span class="vk-admin-pill" data-kind="ok">"Không có"</span> }.into_any()
                                }}
                            </dd>
                            <dt>"Đăng nhập Staff mới"</dt>
                            <dd id="system-staff-sign-in"
                                data-enabled=if status.staff.sign_in_enabled { "true" } else { "false" }>
                                {if status.staff.sign_in_enabled { "Đang mở" } else { "Đang đóng trên máy chủ này" }}
                            </dd>
                            <dt>"Cửa sổ xác thực lại"</dt>
                            <dd id="system-reauth-window">
                                {window_label(status.staff.reauthentication_window_seconds)}
                            </dd>
                        </dl>
                        <p class="vk-admin-more">
                            <Link href="/kiem-duyet">"Điều chỉnh tự động duyệt ở Kiểm duyệt & AI"</Link>
                        </p>
                    }
                })}
            </Stack>
            </div>
        </Surface>
    }
}
