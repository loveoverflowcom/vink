//! The remaining placeholder group (UX notes for PR 4), the re-authentication dialog
//! (`#reauth-dialog`) and the Preview-only fixture bar (`#adm-fixture`).

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonKind, ButtonVariant, Checkbox, ChoiceOption, Dialog,
    DialogRole, DismissPolicy, DismissReason, Heading, HeadingLevel, IconName, InlineNotice,
    Radius, Select, Space, Stack, StatusBadge, Surface, SurfaceTone, Text, TextField, TextInput,
    TextKind, TextTone, Tone, TypeRole,
};

use super::backend::{Op, Plan, Reply, code_digits};
use super::fixture::{CODE_HINT, NOW, VIEWER_NAME, rfc3339};
use super::host::{AdminHost, failure_message};
use crate::components::log;

fn plan_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::new("normal", "Bình thường"),
        ChoiceOption::new("disconnect", "Mất kết nối (lỗi đọc / chưa rõ khi ghi)"),
        ChoiceOption::new("session-expired", "Hết phiên Staff (401)"),
        ChoiceOption::new("permission-lost", "Mất quyền Admin (403)"),
        ChoiceOption::new("concurrent", "Dữ liệu vừa đổi (xung đột / thêm ghế)"),
    ]
}

fn plan_to_id(plan: Plan) -> &'static str {
    match plan {
        Plan::Normal => "normal",
        Plan::Disconnect => "disconnect",
        Plan::SessionExpired => "session-expired",
        Plan::PermissionLost => "permission-lost",
        Plan::Concurrent => "concurrent",
    }
}

fn id_to_plan(id: Option<String>) -> Plan {
    match id.as_deref() {
        Some("disconnect") => Plan::Disconnect,
        Some("session-expired") => Plan::SessionExpired,
        Some("permission-lost") => Plan::PermissionLost,
        Some("concurrent") => Plan::Concurrent,
        _ => Plan::Normal,
    }
}

#[component]
pub fn FixtureControls() -> impl IntoView {
    let host = AdminHost::get();
    let plan_value = Signal::derive(move || Some(plan_to_id(host.plan.get()).to_string()));
    let held_count = Signal::derive(move || host.held.with(Vec::len));
    let recent_ok = Signal::derive(move || {
        host.tick.track();
        host.is_recent()
    });
    let session_epoch = Signal::derive(move || {
        host.tick.track();
        host.epoch()
    });

    view! {
        <section
            id="adm-fixture"
            class="vkp-adm-fixture"
            aria-label="Điều khiển fixture bản nháp Vink Admin (chỉ Preview)"
        >
            <div class="vkp-adm-fixture__head">
                <Text role=TypeRole::Label>
                    "Điều khiển fixture [Mẫu] · không thuộc UI thật"
                </Text>
                <div class="vkp-adm-fixture__meta" data-testid="adm-fixture-meta">
                    <StatusBadge
                        phase=Signal::derive(move || {
                            if recent_ok.get() {
                                ActionPhase::Confirmed
                            } else {
                                ActionPhase::Dirty
                            }
                        })
                        label=Signal::derive(move || {
                            format!(
                                "Phiên #{} · {}",
                                session_epoch.get(),
                                if recent_ok.get() { "Còn hạn 5 phút" } else { "Quá 5 phút (cần xác thực lại)" },
                            )
                        })
                    />
                </div>
            </div>

            <div class="vkp-adm-fixture__row">
                <div class="vkp-adm-fixture__select">
                    <Select
                        id="adm-plan"
                        label="Phản hồi kế tiếp"
                        options=plan_options()
                        value=plan_value
                        on_change=move |picked| host.plan.set(id_to_plan(picked))
                    />
                </div>

                <div class="vkp-adm-fixture__toggles">
                    <Checkbox
                        id="adm-hold"
                        label="Giữ phản hồi (thử đang gửi / phản hồi muộn)"
                        checked=host.hold
                        on_change=move |on| host.hold.set(on)
                    />
                    <div class="vkp-adm-actions">
                        <Show when=move || held_count.get() != 0>
                            <Button
                                id="adm-release-oldest"
                                variant=ButtonVariant::Filled
                                on_press=move |_| host.release_held(false)
                            >
                                {move || format!("Phát phản hồi cũ nhất ({})", held_count.get())}
                            </Button>
                            <Show when=move || 2 <= held_count.get()>
                                <Button
                                    id="adm-release-newest"
                                    variant=ButtonVariant::Tonal
                                    on_press=move |_| host.release_held(true)
                                >"Phát phản hồi mới nhất"</Button>
                            </Show>
                        </Show>
                        <Button
                            id="adm-expire-recent"
                            variant=ButtonVariant::Outlined
                            on_press=move |_| host.expire_recent()
                        >"Mô phỏng quá 5 phút"</Button>
                        <Button
                            id="adm-reset"
                            variant=ButtonVariant::Text
                            leading=IconName::Refresh
                            on_press=move |_| host.reset_fixture()
                        >"Đặt lại fixture"</Button>
                    </div>
                </div>
            </div>

            <Show when=move || held_count.get() != 0>
                <p class="vkp-adm-fixture__queue" id="adm-held-queue" role="status">
                    {move || {
                        host.held.with(|q| {
                            let labels: Vec<String> = q
                                .iter()
                                .map(|item| format!("#{} {}", item.id, item.label))
                                .collect();
                            format!("Đang giữ {}: {}", q.len(), labels.join(" · "))
                        })
                    }}
                </p>
            </Show>
        </section>
    }
}

#[component]
pub fn SystemGroupPage() -> impl IntoView {
    let host = AdminHost::get();
    let recent_until = Signal::derive(move || {
        host.tick.track();
        host.recent_until()
    });
    let session_epoch = Signal::derive(move || {
        host.tick.track();
        host.epoch()
    });

    view! {
        <section id="system-page" class="vkp-adm-page vkp-adm-page--system" aria-labelledby="system-heading">
            <header class="vkp-adm-page__header">
                <div id="system-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1>"Hệ thống"</Heading>
                </div>
            </header>

            <Surface tone=SurfaceTone::Low padding=Space::S3 radius=Radius::Lg>
                <Stack gap=Space::S4>
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>
                        "Phiên quản trị [Mẫu]"
                    </Heading>
                    {move || host.system_notice.get().map(|(tone, msg)| view! {
                        <InlineNotice tone=tone message=msg />
                    })}
                    <dl class="vkp-adm-facts">
                        <dt>"Trạng thái"</dt>
                        <dd>"Đang hoạt động"</dd>
                        <dt>"Người quản trị"</dt>
                        <dd>{VIEWER_NAME}</dd>
                        <dt>"Phiên hiện tại"</dt>
                        <dd>{move || format!("#{} (độc lập với phiên vink.forum)", session_epoch.get())}</dd>
                        <dt>"Đăng nhập lúc"</dt>
                        <dd><Timestamp instant=rfc3339(NOW) mode=TimeMode::Absolute /></dd>
                        <dt>"Cửa sổ thao tác nhạy cảm (5 phút) đến"</dt>
                        <dd>{move || view! {
                            <Timestamp instant=rfc3339(recent_until.get()) mode=TimeMode::Absolute />
                        }}</dd>
                    </dl>
                    <div class="vkp-adm-actions">
                        <Button
                            id="system-reauth-btn"
                            variant=ButtonVariant::Tonal
                            leading=IconName::Key
                            has_popup="dialog"
                            on_press=move |_| {
                                host.system_notice.set(None);
                                host.request_reauth(Some(Callback::new(move |_| {
                                    host.system_notice.set(Some((
                                        Tone::Success,
                                        "Đã xác thực lại. Phiên quản trị mới (cửa sổ 5 phút mới) đã được cấp."
                                            .into(),
                                    )));
                                })));
                            }
                        >"Xác thực lại"</Button>
                    </div>
                </Stack>
            </Surface>

            <Surface tone=SurfaceTone::Low padding=Space::S3 radius=Radius::Lg>
                <Stack gap=Space::S3>
                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>
                        "Nhật ký"
                    </Heading>
                    <Text role=TypeRole::Body>
                        "Tra cứu sự kiện quản trị qua nhiều ca và người thực hiện."
                    </Text>
                    <Button
                        id="system-audit-open"
                        variant=ButtonVariant::Filled
                        on_press=move |_| {
                            host.audit_entry_scroll.set(super::host::read_scroll_top("adm-main"));
                            host.open_audit();
                        }
                    >"Mở Nhật ký"</Button>
                </Stack>
            </Surface>
        </section>
    }
}

#[component]
pub fn MembersMovedPage() -> impl IntoView {
    view! {
        <section id="members-page" class="vkp-adm-page" aria-labelledby="members-heading">
            <header class="vkp-adm-page__header">
                <div id="members-heading" class="vkp-adm-heading" tabindex="-1">
                    <Heading level=HeadingLevel::H1>"Thành viên & ghế Admin"</Heading>
                </div>
            </header>
            <Surface tone=SurfaceTone::Low padding=Space::S4 radius=Radius::Lg>
                <InlineNotice
                    tone=Tone::Info
                    title="Đã tích hợp vào Vink Admin"
                    message="Quản lý thành viên, bổ nhiệm Moderator và ghế Admin đã chuyển từ Preview sang ứng dụng Vink Admin (/thanh-vien, issue #879). Khung Preview giữ lại cho các nhóm Kiểm duyệt, Phản hồi và Hệ thống (#880–#882)."
                />
            </Surface>
        </section>
    }
}

/// The Feedback group graduated to Vink Admin (#881); the Preview shell keeps its place in the
/// navigation without fixture data or simulation controls.
#[component]
pub fn FeedbackMovedPage() -> impl IntoView {
    view! {
        <section id="feedback-page" class="vkp-adm-page" aria-labelledby="feedback-heading">
            <header class="vkp-adm-page__header">
                <div id="feedback-heading" class="vkp-adm-heading" tabindex="-1">
                    <Heading level=HeadingLevel::H1>"Phản hồi"</Heading>
                </div>
            </header>
            <Surface tone=SurfaceTone::Low padding=Space::S4 radius=Radius::Lg>
                <InlineNotice
                    tone=Tone::Info
                    title="Đã tích hợp vào Vink Admin"
                    message="Hộp phản hồi tài khoản và báo cáo do Moderator chuyển lên đã chuyển từ Preview sang ứng dụng Vink Admin (/phan-hoi, issue #881), đọc và kết luận trực tiếp qua Staff API."
                />
            </Surface>
        </section>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReauthStep {
    Password,
    Code,
}

#[component]
pub fn ReauthDialog() -> impl IntoView {
    let host = AdminHost::get();
    let step = RwSignal::new(ReauthStep::Password);
    let password = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let pending = RwSignal::new(false);

    let reset_form = move || {
        step.set(ReauthStep::Password);
        password.set(String::new());
        code.set(String::new());
        error.set(None);
        pending.set(false);
    };

    let submit_password = move || {
        if pending.get_untracked() {
            return;
        }
        let secret = password.get_untracked();
        if secret.trim().is_empty() {
            error.set(Some(
                "Nhập mật khẩu giả bất kỳ không rỗng để tiếp tục.".into(),
            ));
            return;
        }
        pending.set(true);
        error.set(None);
        host.send(
            "xác thực lại 5 phút (mật khẩu)",
            Op::ReauthStart { password: secret },
            move |reply| {
                pending.set(false);
                if let Err(ref err) = reply
                    && host.handle_gate_failure(err)
                {
                    reset_form();
                    return;
                }
                match reply {
                    Ok(Reply::Challenge { .. }) => {
                        password.set(String::new());
                        code.set(String::new());
                        step.set(ReauthStep::Code);
                    }
                    Err(err) => error.set(Some(failure_message(&err))),
                    _ => {}
                }
            },
        );
    };

    let submit_code = move || {
        if pending.get_untracked() {
            return;
        }
        let Some(digits) = code_digits(&code.get_untracked()) else {
            error.set(Some("Mã gồm 6 chữ số trong email (mẫu: 042 917).".into()));
            return;
        };
        pending.set(true);
        error.set(None);
        host.send(
            "xác thực lại 5 phút (mã email)",
            Op::ReauthComplete { code: digits },
            move |reply| {
                pending.set(false);
                if let Err(ref err) = reply
                    && host.handle_gate_failure(err)
                {
                    reset_form();
                    return;
                }
                match reply {
                    Ok(Reply::Reauthed { .. }) => {
                        let retry = host.reauth_retry.get_value();
                        host.close_reauth();
                        reset_form();
                        log("admin · đã xác thực lại (cấp phiên mới 5 phút)");
                        if let Some(cb) = retry {
                            cb.run(());
                        }
                    }
                    Err(err) => error.set(Some(failure_message(&err))),
                    _ => {}
                }
            },
        );
    };

    let btn_state = Signal::derive(move || {
        if pending.get() {
            ActionState::pending("Đang gửi")
        } else {
            ActionState::Enabled
        }
    });

    view! {
        <Dialog
            id="reauth-dialog"
            open=host.reauth_open
            role=DialogRole::Dialog
            title=Signal::stored("Xác thực lại phiên quản trị".to_string())
            context=Signal::stored(
                "Thao tác này yêu cầu đăng nhập trong 5 phút gần nhất (độc lập với challenge ghế cuối). Nhập lại mật khẩu và mã email mẫu; phiên quản trị mới sẽ được cấp."
                    .to_string(),
            )
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=pending
            on_dismiss=move |_: DismissReason| {
                host.close_reauth();
                reset_form();
            }
            actions=move || view! {
                <Button
                    id="reauth-cancel"
                    variant=ButtonVariant::Text
                    state=Signal::derive(move || {
                        if pending.get() {
                            ActionState::disabled("Đang gửi")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| {
                        host.close_reauth();
                        reset_form();
                    }
                >"Hủy"</Button>
            }
        >
            <Stack gap=Space::S4>
                {move || error.get().map(|msg| view! {
                    <InlineNotice tone=Tone::Error message=msg />
                })}
                <Show when=move || pending.get() && host.held.with(|q| !q.is_empty())>
                    <div class="vkp-adm-fixture__inline" role="status">
                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                            "Preview đang giữ phản hồi xác thực lại."
                        </Text>
                        <Button
                            id="reauth-release-held"
                            variant=ButtonVariant::Tonal
                            on_press=move |_| host.release_held(false)
                        >"Phát phản hồi"</Button>
                    </div>
                </Show>
                <Show
                    when=move || step.get() == ReauthStep::Code
                    fallback=move || view! {
                        <form
                            id="reauth-password-form"
                            novalidate
                            on:submit=move |ev| {
                                ev.prevent_default();
                                submit_password();
                            }
                        >
                            <Stack gap=Space::S4>
                                <TextField
                                    id="reauth-password"
                                    label="Mật khẩu"
                                    kind=TextKind::Password
                                    reveal_password=true
                                    required=true
                                    value=password
                                    help="Dữ liệu [Mẫu]: nhập mật khẩu giả bất kỳ không rỗng."
                                    on_input=move |input: TextInput| password.set(input.value)
                                />
                                <Button
                                    id="reauth-password-submit"
                                    kind=ButtonKind::Submit
                                    variant=ButtonVariant::Filled
                                    state=btn_state
                                >"Tiếp tục"</Button>
                            </Stack>
                        </form>
                    }
                >
                    <form
                        id="reauth-code-form"
                        novalidate
                        on:submit=move |ev| {
                            ev.prevent_default();
                            submit_code();
                        }
                    >
                        <Stack gap=Space::S4>
                            <Text role=TypeRole::Body tone=TextTone::Muted>
                                {format!("Nhập mã 6 chữ số trong email. Mã mẫu của fixture: {CODE_HINT}.")}
                            </Text>
                            <TextField
                                id="reauth-code"
                                label="Mã email"
                                required=true
                                max_length=12
                                value=code
                                on_input=move |input: TextInput| code.set(input.value)
                            />
                            <div class="vkp-adm-actions">
                                <Button
                                    id="reauth-code-submit"
                                    kind=ButtonKind::Submit
                                    variant=ButtonVariant::Filled
                                    state=btn_state
                                >"Xác nhận"</Button>
                                <Button
                                    id="reauth-back-password"
                                    variant=ButtonVariant::Text
                                    on_press=move |_| {
                                        step.set(ReauthStep::Password);
                                        code.set(String::new());
                                        error.set(None);
                                    }
                                >"Nhập lại mật khẩu"</Button>
                            </div>
                        </Stack>
                    </form>
                </Show>
            </Stack>
        </Dialog>
    }
}
