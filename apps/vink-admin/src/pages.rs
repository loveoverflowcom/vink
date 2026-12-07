//! The four groups of Vink Admin (#747 Q13): Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống
//! (gồm Nhật ký). This slice ships the shell, the session and one real administrative control
//! (automated moderation, MOD-14). The other groups state honestly what is not available here yet.

use leptos::prelude::*;
use serde::Serialize;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionState, Button, ButtonVariant, Dialog, DialogRole, DismissPolicy, DismissReason, Heading,
    HeadingLevel, IconName, InlineNotice, Link, Stack, Surface, SurfaceTone, Text, TextArea,
    TextInput, TextTone, Tone, TypeRole,
};

use crate::api::{self, Failure};
use crate::reauth::Reauth;
use crate::session::{AdminSession, Gate};

/// One administrative group: route, name, icon and what it is for.
pub struct Group {
    pub key: &'static str,
    pub href: &'static str,
    pub label: &'static str,
    pub icon: IconName,
    pub summary: &'static str,
}

pub const GROUPS: [Group; 4] = [
    Group {
        key: "members",
        href: "/thanh-vien",
        label: "Thành viên",
        icon: IconName::Person,
        summary: "Ghế Admin, quyền Moderator và nhóm kiểm duyệt.",
    },
    Group {
        key: "moderation",
        href: "/kiem-duyet",
        label: "Kiểm duyệt & AI",
        icon: IconName::VerifiedUser,
        summary: "Tự động duyệt, hàng chờ, phản đối và lịch sử quyết định.",
    },
    Group {
        key: "feedback",
        href: "/phan-hoi",
        label: "Phản hồi",
        icon: IconName::ChatBubbleOutline,
        summary: "Báo cáo nội dung và phản hồi về tài khoản, quyền riêng tư.",
    },
    Group {
        key: "system",
        href: "/he-thong",
        label: "Hệ thống",
        icon: IconName::Devices,
        summary: "Phiên quản trị, xác thực lại và nhật ký.",
    },
];

#[component]
fn PageHeader(#[prop(into)] title: String, #[prop(into)] summary: String) -> impl IntoView {
    view! {
        <header class="vk-admin-page__header">
            <Heading level=HeadingLevel::H1 id="admin-page-title">{title}</Heading>
            <Text role=TypeRole::Body tone=TextTone::Muted>{summary}</Text>
        </header>
    }
}

/// A group whose tools are not on Vink Admin yet: what exists today, without promising dates.
#[component]
fn NotYet(#[prop(into)] message: String) -> impl IntoView {
    view! {
        <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Lg>
            <Stack gap=vink_ui::Space::S2>
                <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Chưa có trên Vink Admin"</Heading>
                <Text role=TypeRole::Body>{message}</Text>
            </Stack>
        </Surface>
    }
}

#[component]
pub fn Overview() -> impl IntoView {
    let session = AdminSession::get();
    let name = move || match session.gate.get() {
        Gate::Active { staff, .. } => staff.display_name,
        _ => String::new(),
    };
    view! {
        <section class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Tổng quan" summary="Chọn một nhóm để bắt đầu." />
            <Text role=TypeRole::Body>{move || format!("Xin chào, {}.", name())}</Text>
            <ul class="vk-admin-groups" role="list">
                {GROUPS.iter().map(|group| view! {
                    <li>
                        <a class="vk-admin-group-card" href=group.href data-group=group.key>
                            <span class="vk-admin-group-card__icon" aria-hidden="true">
                                <vink_ui::Icon name=group.icon />
                            </span>
                            <span class="vk-admin-group-card__label">{group.label}</span>
                            <span class="vk-admin-group-card__summary">{group.summary}</span>
                        </a>
                    </li>
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
pub fn Members() -> impl IntoView {
    view! {
        <section class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Thành viên" summary=GROUPS[0].summary />
            <NotYet message="Cấp hoặc thu hồi ghế Admin hiện do người vận hành thực hiện bằng dòng lệnh (vink-app admin). Quyền Moderator vẫn được cấp qua API Staff đã phân quyền." />
        </section>
    }
}

#[component]
pub fn Feedback() -> impl IntoView {
    view! {
        <section class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Phản hồi" summary=GROUPS[2].summary />
            <NotYet message="Thành viên chưa gửi được báo cáo nội dung. Khi kênh báo cáo mở, hàng chờ phản hồi sẽ hiển thị tại đây." />
        </section>
    }
}

#[component]
pub fn Moderation() -> impl IntoView {
    view! {
        <section class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Kiểm duyệt & AI" summary=GROUPS[1].summary />
            <AutomationPanel />
        </section>
    }
}

#[derive(Serialize)]
struct ModeChange<'a> {
    mode: &'a str,
    expected_version: i64,
    /// Required by the App for both directions; it goes into the automation audit.
    reason: &'a str,
}

impl api::proto::Encode for ModeChange<'_> {
    fn encode(&self) -> Vec<u8> {
        use api::proto::moderation::{AutomationChange, AutomationMode, automation_change::Change};
        use prost::Message;

        let mode = match self.mode {
            "enabled" => AutomationMode::Enabled,
            "paused" => AutomationMode::Paused,
            _ => AutomationMode::Unspecified,
        };
        AutomationChange {
            expected_version: Some(self.expected_version),
            change: Some(Change::Mode(mode as i32)),
            reason: Some(self.reason.into()),
        }
        .encode_to_vec()
    }
}

/// MOD-14: automated moderation of Works. Pausing is the emergency stop and never waits for a
/// sign-in; resuming is a sensitive operation (#747 Q14) that may ask for re-authentication.
#[component]
fn AutomationPanel() -> impl IntoView {
    let session = AdminSession::get();
    let reauth = Reauth::get();
    let state = RwSignal::new(None::<api::Automation>);
    let load_error = RwSignal::new(None::<String>);
    let notice = RwSignal::new(None::<(Tone, String)>);
    let confirm = RwSignal::new(None::<&'static str>);
    let reason = RwSignal::new(String::new());
    let reason_error = RwSignal::new(None::<String>);
    let pending = RwSignal::new(false);

    let load = move || {
        leptos::task::spawn_local(async move {
            match api::request_typed::<(), api::Automation>(
                &api::proto::operations::STAFF_MODERATION_AUTOMATION,
                None,
            )
            .await
            {
                Ok(automation) => {
                    load_error.set(None);
                    state.set(Some(automation));
                }
                Err(failure) => {
                    session.refused(&failure);
                    load_error.set(Some(failure.message()));
                }
            }
        });
    };
    load();

    // One confirmed change. A `reauthentication_required` refusal opens the dialog and sends
    // the same change once more after the new sign-in; any other refusal is shown.
    let send = StoredValue::new(None::<Callback<()>>);
    let change = move |mode: &'static str| {
        let Some(current) = state.get_untracked() else {
            return;
        };
        let note = reason.get_untracked().trim().to_owned();
        if note.is_empty() {
            reason_error.set(Some(
                "Nhập lý do; lý do được ghi vào nhật ký quản trị.".into(),
            ));
            return;
        }
        reason_error.set(None);
        pending.set(true);
        notice.set(None);
        leptos::task::spawn_local(async move {
            let body = ModeChange {
                mode,
                expected_version: current.version,
                reason: &note,
            };
            let reply = api::request_typed::<_, api::Automation>(
                &api::proto::operations::STAFF_MODERATION_AUTOMATION_MODE,
                Some(&body),
            )
            .await;
            pending.set(false);
            match reply {
                Ok(next) => {
                    confirm.set(None);
                    reason.set(String::new());
                    notice.set(Some((
                        Tone::Success,
                        if next.mode == "paused" {
                            "Đã dừng tự động duyệt. Lượt gửi mới chờ người duyệt.".into()
                        } else {
                            "Đã bật lại tự động duyệt cho lượt gửi mới.".into()
                        },
                    )));
                    state.set(Some(next));
                }
                Err(Failure::Reauthenticate) => {
                    let retry = send.get_value();
                    reauth.request(retry);
                }
                Err(failure @ (Failure::Network | Failure::Unexpected { status: 200..=299 })) => {
                    confirm.set(None);
                    state.set(None);
                    notice.set(Some((Tone::Warning, failure.message())));
                    load();
                }
                Err(failure @ Failure::Conflict) => {
                    confirm.set(None);
                    notice.set(Some((Tone::Warning, failure.message())));
                    load();
                }
                Err(failure) => {
                    session.refused(&failure);
                    notice.set(Some((Tone::Error, failure.message())));
                }
            }
        });
    };
    send.set_value(Some(Callback::new(move |_| {
        if let Some(mode) = confirm.get_untracked() {
            change(mode);
        }
    })));

    let enabled = move || state.with(|s| s.as_ref().is_some_and(|s| s.mode == "enabled"));
    let action_state = Signal::derive(move || {
        if pending.get() {
            ActionState::Pending {
                status: "Đang lưu".into(),
            }
        } else {
            ActionState::Enabled
        }
    });
    let confirm_title = Signal::derive(move || match confirm.get() {
        Some("paused") => "Dừng tự động duyệt?".to_string(),
        _ => "Bật lại tự động duyệt?".to_string(),
    });
    let confirm_context = Signal::derive(move || {
        match confirm.get() {
        Some("paused") => "Lượt gửi mới và việc tự động đang chờ chuyển sang hàng chờ người duyệt. Kết quả đang chạy mất hiệu lực.".to_string(),
        _ => "Chỉ áp dụng cho lượt gửi mới. Thao tác này cần xác thực trong 5 phút gần nhất.".to_string(),
    }
    });

    view! {
        <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Lg label="Tự động duyệt">
            <Stack gap=vink_ui::Space::S4>
                <Heading level=HeadingLevel::H2 role=TypeRole::Title>"Tự động duyệt tác phẩm"</Heading>
                {move || load_error.get().map(|message| view! {
                    <InlineNotice tone=Tone::Error message />
                })}
                {move || notice.get().map(|(tone, message)| view! {
                    <InlineNotice tone message />
                })}
                {move || state.get().map(|automation| {
                    let label = if automation.mode == "enabled" { "Đang bật" } else { "Đang dừng" };
                    view! {
                        <p class="vk-admin-status" id="automation-mode" data-mode=automation.mode.clone()
                            data-version=automation.version>
                            <Text role=TypeRole::Label tag=vink_ui::TextTag::Span>"Trạng thái: "</Text>
                            <Text role=TypeRole::Body tag=vink_ui::TextTag::Strong>{label}</Text>
                        </p>
                    }
                })}
                <div class="vk-admin-actions">
                    <Show when=move || state.get().is_some()>
                        <Show
                            when=enabled
                            fallback=move || view! {
                                <Button id="automation-resume" variant=ButtonVariant::Filled state=action_state
                                    has_popup="dialog" on_press=move |_| confirm.set(Some("enabled"))>
                                    "Bật lại tự động duyệt"
                                </Button>
                            }
                        >
                            <Button id="automation-pause" variant=ButtonVariant::Danger state=action_state
                                has_popup="dialog" on_press=move |_| confirm.set(Some("paused"))>
                                "Dừng tự động duyệt"
                            </Button>
                        </Show>
                    </Show>
                </div>
            </Stack>
        </Surface>
        <Dialog
            id="automation-confirm"
            open=Signal::derive(move || confirm.get().is_some())
            role=DialogRole::AlertDialog
            title=confirm_title
            context=confirm_context
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=Signal::derive(move || pending.get())
            on_dismiss=move |_: DismissReason| {
                reason_error.set(None);
                confirm.set(None);
            }
            actions=move || view! {
                <Button id="automation-cancel" variant=ButtonVariant::Text
                    on_press=move |_| {
                        reason_error.set(None);
                        confirm.set(None);
                    }>"Hủy"</Button>
                <Button id="automation-confirm-action" state=action_state
                    variant=Signal::derive(move || if confirm.get() == Some("paused") {
                        ButtonVariant::Danger
                    } else {
                        ButtonVariant::Filled
                    })
                    on_press=move |_| {
                        if let Some(mode) = confirm.get_untracked() {
                            change(mode);
                        }
                    }>"Xác nhận"</Button>
            }
        >
            <TextArea id="automation-reason" label="Lý do" value=reason required=true rows=3
                error=reason_error
                on_input=move |input: TextInput| reason.set(input.value) />
        </Dialog>
    }
}

#[component]
pub fn System() -> impl IntoView {
    let session = AdminSession::get();
    let reauth = Reauth::get();
    let signing_out = RwSignal::new(false);
    let failure = RwSignal::new(None::<String>);
    let renewed = RwSignal::new(false);
    view! {
        <section class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Hệ thống" summary=GROUPS[3].summary />
            <Surface tone=SurfaceTone::Low padding=vink_ui::Space::S6 radius=vink_ui::Radius::Lg label="Phiên quản trị">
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
                        "Phiên quản trị kéo dài 8 giờ và độc lập với phiên trên vink.forum. Thay đổi quyền, nhóm, bật lại tự động duyệt và kết luận phản đối cần đăng nhập trong 5 phút gần nhất."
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
                                    signing_out.set(false);
                                    if let Err(error) = result {
                                        failure.set(Some(error.message()));
                                    }
                                });
                            }>"Đăng xuất"</Button>
                    </div>
                </Stack>
            </Surface>
            <p class="vk-admin-more">
                <Link href="/he-thong/nhat-ky">"Xem nhật ký quản trị"</Link>
            </p>
        </section>
    }
}

#[component]
pub fn AuditLog() -> impl IntoView {
    view! {
        <section class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Nhật ký" summary="Dấu vết các thao tác quản trị và kiểm duyệt." />
            <NotYet message="Nhật ký đang được ghi trong cơ sở dữ liệu cho từng thao tác quản trị. Màn tra cứu theo tác phẩm, ca kiểm duyệt và người thực hiện chưa có ở đây." />
        </section>
    }
}

#[component]
pub fn NotFound() -> impl IntoView {
    view! {
        <section class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageHeader title="Không tìm thấy trang" summary="Đường dẫn này không có trong Vink Admin." />
            <p><Link href="/">"Về Tổng quan"</Link></p>
        </section>
    }
}
