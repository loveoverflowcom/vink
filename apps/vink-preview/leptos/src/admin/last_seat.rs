//! Dedicated page (`#last-seat-page`) for revoking the last Admin seat:
//! Step 1 (consequences + reason + acknowledgement) → Step 2 (password) → Step 3 (email code)
//! → Done (0 seats left, Staff access lost, operator recovery via `vink-app admin add`).
//! Cancelling, switching target, session change, expiry or changed seat data invalidate the flow.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonKind, ButtonVariant, Checkbox, Heading, HeadingLevel,
    IconName, InlineNotice, Radius, Space, Stack, StatusBadge, Surface, SurfaceTone, Text,
    TextArea, TextField, TextInput, TextKind, TextTone, Tone, TypeRole,
};

use super::backend::{Failure, LastSeatProof, Op, Reply, code_digits};
use super::fixture::{CODE_HINT, VIEWER_NAME, rfc3339};
use super::flow::{Blocked, Finished, Step};
use super::host::{AdminHost, failure_message};
use crate::components::log;

#[component]
pub fn LastSeatPage(principal_id: String) -> impl IntoView {
    let host = AdminHost::get();
    let pid = StoredValue::new(principal_id);

    let reason_err = RwSignal::new(None::<String>);
    let confirm_err = RwSignal::new(None::<String>);
    let password = RwSignal::new(String::new());
    let password_err = RwSignal::new(None::<String>);
    let code = RwSignal::new(String::new());
    let code_err = RwSignal::new(None::<String>);
    let stale_basis = RwSignal::new(false);

    let target_name = Signal::derive(move || {
        let id = pid.get_value();
        host.profile
            .with(|p| {
                p.as_ref()
                    .filter(|m| m.principal_id == id)
                    .map(|m| m.display_name.clone())
            })
            .unwrap_or_else(|| VIEWER_NAME.to_string())
    });

    let current_step = Signal::derive(move || {
        let id = pid.get_value();
        host.flow
            .with(|o| o.get().filter(|f| f.target == id).map(|f| f.step))
            .unwrap_or(Step::Consequence)
    });

    let busy = Signal::derive(move || {
        let id = pid.get_value();
        host.flow
            .with(|o| o.get().filter(|f| f.target == id).is_some_and(|f| f.busy()))
    });

    let action_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang xử lý")
        } else {
            ActionState::Enabled
        }
    });

    let reason_value = Signal::derive(move || {
        let id = pid.get_value();
        host.flow.with(|o| {
            o.get()
                .filter(|f| f.target == id)
                .map(|f| f.reason.clone())
                .unwrap_or_default()
        })
    });

    let understood_value = Signal::derive(move || {
        let id = pid.get_value();
        host.flow.with(|o| {
            o.get()
                .filter(|f| f.target == id)
                .is_some_and(|f| f.understood)
        })
    });

    let expires_value = Signal::derive(move || {
        let id = pid.get_value();
        host.flow.with(|o| {
            o.get()
                .filter(|f| f.target == id)
                .and_then(|f| f.challenge_expires_at)
        })
    });

    let finished_value = Signal::derive(move || {
        let id = pid.get_value();
        host.flow
            .with(|o| o.get().filter(|f| f.target == id).and_then(|f| f.finished))
    });

    let send_password = move || {
        let id = pid.get_value();
        let secret = password.get_untracked();
        if secret.trim().is_empty() {
            password_err.set(Some("Nhập mật khẩu để gửi mã xác nhận qua email.".into()));
            return;
        }
        password_err.set(None);
        host.last_seat_notice.set(None);

        let mut ticket = None;
        host.flow.update(|o| {
            if let Some(f) = o.for_target(&id) {
                ticket = f.begin();
            }
        });
        let Some(ticket) = ticket else { return };

        host.send(
            "bắt đầu challenge ghế cuối (mật khẩu)",
            Op::StartLastSeat {
                principal_id: id.clone(),
                password: secret,
            },
            move |reply| {
                if let Err(ref err) = reply
                    && host.handle_gate_failure(err)
                {
                    return;
                }
                match reply {
                    Ok(Reply::Challenge { expires_at }) => {
                        let mut applied = false;
                        host.flow.update(|o| {
                            if let Some(f) = o.for_target(&id) {
                                applied = f.challenge_sent(ticket, expires_at);
                            }
                        });
                        if applied {
                            password.set(String::new());
                            code.set(String::new());
                            code_err.set(None);
                            host.last_seat_notice.set(Some((
                                Tone::Info,
                                format!(
                                    "Đã gửi mã 6 chữ số gắn riêng cho phiên và ghế cuối này. Mã mẫu: {CODE_HINT}."
                                ),
                            )));
                            log("admin · đã tạo challenge hai yếu tố cho ghế cuối");
                        }
                    }
                    Err(Failure::Reauth) => {
                        host.flow.update(|o| {
                            if let Some(f) = o.for_target(&id) {
                                f.refused(ticket);
                            }
                        });
                        let id_retry = id.clone();
                        host.request_reauth(Some(Callback::new(move |_| {
                            let fresh_epoch = host.epoch();
                            host.flow.update(|o| {
                                if let Some(f) = o.for_target(&id_retry) {
                                    f.restart_challenge(fresh_epoch);
                                }
                            });
                            host.last_seat_notice.set(Some((
                                Tone::Info,
                                "Đã xác thực lại phiên 5 phút. Nhập mật khẩu để cấp challenge ghế cuối cho phiên mới."
                                    .into(),
                            )));
                        })));
                    }
                    Err(Failure::Conflict("not_last_seat")) => {
                        host.flow.update(|o| {
                            if let Some(f) = o.for_target(&id) {
                                f.refused(ticket);
                            }
                        });
                        stale_basis.set(true);
                        host.last_seat_notice.set(Some((
                            Tone::Warning,
                            failure_message(&Failure::Conflict("not_last_seat")),
                        )));
                        host.reload_profile(&id);
                    }
                    Err(Failure::InvalidCredentials) => {
                        host.flow.update(|o| {
                            if let Some(f) = o.for_target(&id) {
                                f.refused(ticket);
                            }
                        });
                        password_err.set(Some("Mật khẩu không hợp lệ.".into()));
                    }
                    Err(err) => {
                        host.flow.update(|o| {
                            if let Some(f) = o.for_target(&id) {
                                f.refused(ticket);
                            }
                        });
                        host.last_seat_notice
                            .set(Some((Tone::Error, failure_message(&err))));
                    }
                    _ => {}
                }
            },
        );
    };

    let send_code = move || {
        let id = pid.get_value();
        let Some(digits) = code_digits(&code.get_untracked()) else {
            code_err.set(Some("Mã gồm 6 chữ số trong email (mẫu: 042 917).".into()));
            return;
        };
        code_err.set(None);
        host.last_seat_notice.set(None);

        // Guard: if the Staff session epoch changed since the challenge was issued,
        // refuse the old challenge immediately before hitting DELETE.
        let current_epoch = host.epoch();
        let session_matches = host.flow.with_untracked(|o| {
            o.get()
                .filter(|f| f.target == id)
                .is_some_and(|f| f.session_epoch == current_epoch)
        });
        if !session_matches {
            host.flow.update(|o| {
                if let Some(f) = o.for_target(&id) {
                    f.restart_challenge(current_epoch);
                }
            });
            code.set(String::new());
            host.last_seat_notice.set(Some((
                Tone::Warning,
                "Phiên quản trị đã thay đổi; challenge cũ không còn hiệu lực. Bắt đầu lại từ bước mật khẩu."
                    .into(),
            )));
            log("admin · từ chối challenge ghế cuối vì phiên đã đổi");
            return;
        }

        let (ticket, saved_reason) = {
            let mut res = (None, String::new());
            host.flow.update(|o| {
                if let Some(f) = o.for_target(&id) {
                    res = (f.begin(), f.reason.trim().to_string());
                }
            });
            res
        };
        let Some(ticket) = ticket else { return };

        // Assumption A-06: re-read current seats before final DELETE to catch changed data.
        let id_check = id.clone();
        host.send("đọc lại danh sách ghế trước khi thu hồi ghế cuối", Op::Seats, move |seats_reply| {
            if let Err(ref err) = seats_reply
                && host.handle_gate_failure(err)
            {
                return;
            }
            let current_seats = match seats_reply {
                Ok(Reply::Seats(list)) => list,
                Err(err) => {
                    host.flow.update(|o| {
                        if let Some(f) = o.for_target(&id_check) {
                            f.refused(ticket);
                        }
                    });
                    host.last_seat_notice
                        .set(Some((Tone::Error, failure_message(&err))));
                    return;
                }
                _ => return,
            };

            let ids: Vec<String> = current_seats
                .iter()
                .map(|s| s.principal_id.clone())
                .collect();
            let basis_ok = host.flow.with_untracked(|o| {
                o.get()
                    .filter(|f| f.target == id_check)
                    .is_some_and(|f| f.basis_holds(&ids) && ids.len() == 1)
            });
            if !basis_ok {
                host.flow.update(|o| {
                    if let Some(f) = o.for_target(&id_check) {
                        f.refused(ticket);
                    }
                });
                stale_basis.set(true);
                code.set(String::new());
                host.last_seat_notice.set(Some((
                    Tone::Warning,
                    format!(
                        "Dữ liệu ghế Admin vừa thay đổi (hiện có {} ghế). Challenge thu hồi ghế cuối cũ đã bị chặn và chưa gửi lệnh thu hồi.",
                        ids.len()
                    ),
                )));
                log("admin · chặn hoàn tất ghế cuối vì danh sách ghế vừa đổi");
                return;
            }

            let id_del = id_check.clone();
            let reason_del = saved_reason.clone();
            let digits_del = digits.clone();
            host.send(
                "thu hồi ghế Admin cuối cùng",
                Op::RemoveSeat {
                    principal_id: id_del.clone(),
                    reason: reason_del,
                    last: Some(LastSeatProof {
                        confirm: true,
                        code: Some(digits_del),
                    }),
                },
                move |del_reply| {
                    if let Err(ref err) = del_reply
                        && host.handle_gate_failure(err)
                    {
                        return;
                    }
                    match del_reply {
                        Ok(Reply::Changed {
                            member,
                            seats,
                            viewer_lost,
                        }) => {
                            let mut applied = false;
                            host.flow.update(|o| {
                                if let Some(f) = o.for_target(&id_del) {
                                    applied = f.finish(
                                        ticket,
                                        Finished {
                                            seats_left: seats,
                                            viewer_lost,
                                        },
                                    );
                                }
                            });
                            if applied {
                                code.set(String::new());
                                host.seat_count.set(seats);
                                host.list.update(|l| l.patch(&member));
                                host.profile.set(Some(member));
                                host.last_seat_notice.set(None);
                                log(format!(
                                    "admin · hoàn tất thu hồi ghế cuối (còn {seats} ghế, mất quyền Staff: {viewer_lost})"
                                ));
                            }
                        }
                        Err(Failure::CodeRejected) => {
                            host.flow.update(|o| {
                                if let Some(f) = o.for_target(&id_del) {
                                    f.refused(ticket);
                                }
                            });
                            code_err.set(Some(failure_message(&Failure::CodeRejected)));
                        }
                        Err(Failure::Reauth) => {
                            // Either the 5-minute window or the last-seat challenge expired /
                            // belonged to an older session: return to Step 2 and invalidate old code.
                            let epoch_now = host.epoch();
                            host.flow.update(|o| {
                                if let Some(f) = o.for_target(&id_del) {
                                    f.restart_challenge(epoch_now);
                                }
                            });
                            code.set(String::new());
                            host.last_seat_notice.set(Some((
                                Tone::Warning,
                                "Challenge ghế cuối hoặc cửa sổ 5 phút đã hết hạn; challenge cũ không thể dùng để hoàn tất. Xác thực lại từ bước mật khẩu."
                                    .into(),
                            )));
                            log("admin · challenge ghế cuối hết hạn/không khớp phiên");
                        }
                        Err(Failure::Uncertain) => {
                            host.flow.update(|o| {
                                if let Some(f) = o.for_target(&id_del) {
                                    f.refused(ticket);
                                }
                            });
                            host.last_seat_notice.set(Some((
                                Tone::Warning,
                                failure_message(&Failure::Uncertain),
                            )));
                        }
                        Err(err) => {
                            host.flow.update(|o| {
                                if let Some(f) = o.for_target(&id_del) {
                                    f.refused(ticket);
                                }
                            });
                            host.last_seat_notice
                                .set(Some((Tone::Error, failure_message(&err))));
                        }
                        _ => {}
                    }
                },
            );
        });
    };

    view! {
        <section id="last-seat-page" class="vkp-adm-page" aria-labelledby="last-seat-heading">
            <Show when=move || current_step.get() != Step::Done>
                <div id="last-seat-back" class="vkp-adm-backbar">
                    <Button
                        id="last-seat-cancel"
                        variant=ButtonVariant::Text
                        leading=IconName::ArrowBack
                        state=Signal::derive(move || {
                            if busy.get() {
                                ActionState::disabled("Đang xử lý")
                            } else {
                                ActionState::Enabled
                            }
                        })
                        on_press=move |_| host.cancel_last_seat(&pid.get_value())
                    >"Hủy, giữ ghế"</Button>
                </div>
            </Show>

            <header class="vkp-adm-page__header">
                <div id="last-seat-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1>
                        {move || format!("Thu hồi ghế Admin cuối cùng của {}", target_name.get())}
                    </Heading>
                </div>
                <Text role=TypeRole::Body tone=TextTone::Muted>
                    "Quy trình riêng nhiều bước cho ghế Admin duy nhất. Hủy, đổi người, hết phiên hoặc thay đổi danh sách ghế đều làm mất hiệu lực challenge cũ."
                </Text>
            </header>

            <ol id="last-seat-steps" class="vkp-adm-steps" aria-label="Các bước thu hồi ghế cuối">
                {[(1usize, "1. Hậu quả và lý do"), (2, "2. Mật khẩu"), (3, "3. Mã email")]
                    .into_iter()
                    .map(|(n, label)| {
                        let is_current = move || current_step.get().number() == n && current_step.get() != Step::Done;
                        let is_done = move || current_step.get().number() > n || current_step.get() == Step::Done;
                        view! {
                            <li
                                class="vkp-adm-step"
                                aria-current=move || is_current().then_some("step")
                                data-state=move || {
                                    if is_done() {
                                        "done"
                                    } else if is_current() {
                                        "current"
                                    } else {
                                        "upcoming"
                                    }
                                }
                            >
                                {label}
                            </li>
                        }
                    })
                    .collect_view()}
            </ol>

            <div id="last-seat-notice">
                {move || host.last_seat_notice.get().map(|(tone, message)| view! {
                    <InlineNotice tone=tone message=message />
                })}
            </div>

            {move || busy.get().then(|| view! {
                <StatusBadge
                    phase=Signal::stored(ActionPhase::Pending)
                    label=Signal::stored("Đang xác minh yêu cầu ghế cuối…".to_string())
                />
            })}

            <Show when=move || stale_basis.get() && current_step.get() != Step::Done>
                <div class="vkp-adm-actions">
                    <Button
                        id="last-seat-stale-back"
                        variant=ButtonVariant::Filled
                        on_press=move |_| host.cancel_last_seat(&pid.get_value())
                    >"Về hồ sơ (đọc lại danh sách ghế)"</Button>
                </div>
            </Show>

            <div id="last-seat-panel">
                {move || match current_step.get() {
                    Step::Consequence => view! {
                        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                            <Stack gap=Space::S4>
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title>
                                    "Bước 1 · Xác nhận hậu quả và nhập lý do"
                                </Heading>
                                <InlineNotice
                                    tone=Tone::Warning
                                    title="Hậu quả khi thu hồi ghế Admin cuối cùng"
                                    message=format!(
                                        "Tài khoản {} đang giữ ghế Admin duy nhất trên Vink. Sau khi thu hồi, hệ thống sẽ còn 0 ghế Admin và bạn sẽ mất quyền Staff ngay lập tức.",
                                        target_name.get()
                                    )
                                />
                                <Surface tone=SurfaceTone::Container padding=Space::S4 radius=Radius::Md>
                                    <Stack gap=Space::S2>
                                        <Text role=TypeRole::Label>"Đường phục hồi qua người vận hành"</Text>
                                        <Text role=TypeRole::Body>
                                            "Khi còn 0 ghế Admin, không ai có thể tự cấp lại ghế trên web. Người vận hành có quyền cơ sở dữ liệu PostgreSQL phải chạy lệnh: "
                                            <code class="vkp-adm-code">"vink-app admin add"</code>
                                            "."
                                        </Text>
                                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                                            "Tiếp theo cần xác thực mật khẩu và mã email riêng gắn đúng phiên và đúng ghế cuối này (tách khỏi cửa sổ đăng nhập gần đây 5 phút)."
                                        </Text>
                                    </Stack>
                                </Surface>

                                <TextArea
                                    id="last-seat-reason"
                                    label="Lý do thu hồi ghế cuối"
                                    value=reason_value
                                    required=true
                                    rows=3
                                    help="Bắt buộc, một dòng, tối đa 200 ký tự; được ghi vào nhật ký quản trị."
                                    error=reason_err
                                    on_input=move |input: TextInput| {
                                        let id = pid.get_value();
                                        host.flow.update(|o| {
                                            if let Some(f) = o.for_target(&id) {
                                                f.reason = input.value;
                                            }
                                        });
                                        if reason_err.get_untracked().is_some() {
                                            reason_err.set(None);
                                        }
                                    }
                                />

                                <Checkbox
                                    id="last-seat-confirm"
                                    label="Tôi hiểu hệ thống sẽ còn 0 ghế Admin, tôi sẽ mất quyền Staff ngay và chỉ người vận hành chạy vink-app admin add mới phục hồi được."
                                    checked=understood_value
                                    error=confirm_err
                                    on_change=move |checked| {
                                        let id = pid.get_value();
                                        host.flow.update(|o| {
                                            if let Some(f) = o.for_target(&id) {
                                                f.understood = checked;
                                            }
                                        });
                                        if confirm_err.get_untracked().is_some() {
                                            confirm_err.set(None);
                                        }
                                    }
                                />

                                <div class="vkp-adm-actions">
                                    <Button
                                        id="last-seat-step1-next"
                                        variant=ButtonVariant::Danger
                                        on_press=move |_| {
                                            let id = pid.get_value();
                                            let mut res = Ok(());
                                            host.flow.update(|o| {
                                                if let Some(f) = o.for_target(&id) {
                                                    res = f.proceed();
                                                }
                                            });
                                            match res {
                                                Ok(()) => {
                                                    reason_err.set(None);
                                                    confirm_err.set(None);
                                                    host.last_seat_notice.set(None);
                                                }
                                                Err(Blocked::Reason(msg)) => {
                                                    reason_err.set(Some(msg.into()));
                                                }
                                                Err(Blocked::NotUnderstood) => {
                                                    confirm_err.set(Some(
                                                        "Cần tích xác nhận đã đọc hậu quả còn 0 ghế Admin và đường phục hồi."
                                                            .into(),
                                                    ));
                                                }
                                            }
                                        }
                                    >"Tiếp tục xác thực hai yếu tố"</Button>
                                    <Button
                                        id="last-seat-step1-cancel"
                                        variant=ButtonVariant::Text
                                        on_press=move |_| host.cancel_last_seat(&pid.get_value())
                                    >"Hủy, giữ ghế"</Button>
                                </div>
                            </Stack>
                        </Surface>
                    }
                    .into_any(),

                    Step::Password => view! {
                        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                            <Stack gap=Space::S4>
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title>
                                    "Bước 2 · Nhập mật khẩu để cấp challenge riêng"
                                </Heading>
                                <dl class="vkp-adm-facts">
                                    <dt>"Đích thu hồi"</dt>
                                    <dd>{move || target_name.get()}</dd>
                                    <dt>"Lý do"</dt>
                                    <dd>{move || reason_value.get()}</dd>
                                    <dt>"Hậu quả"</dt>
                                    <dd>"Còn 0 ghế Admin · mất quyền Staff · phục hồi qua người vận hành (vink-app admin add)"</dd>
                                </dl>

                                <form
                                    id="last-seat-password-form"
                                    novalidate
                                    on:submit=move |ev| {
                                        ev.prevent_default();
                                        send_password();
                                    }
                                >
                                    <Stack gap=Space::S4>
                                        <TextField
                                            id="last-seat-password"
                                            label="Mật khẩu tài khoản quản trị"
                                            kind=TextKind::Password
                                            reveal_password=true
                                            required=true
                                            value=password
                                            error=password_err
                                            help="Dữ liệu [Mẫu]: nhập mật khẩu giả bất kỳ không rỗng."
                                            on_input=move |input: TextInput| {
                                                password.set(input.value);
                                                if password_err.get_untracked().is_some() {
                                                    password_err.set(None);
                                                }
                                            }
                                        />
                                        <div class="vkp-adm-actions">
                                            <Button
                                                id="last-seat-password-submit"
                                                kind=ButtonKind::Submit
                                                variant=ButtonVariant::Danger
                                                state=action_state
                                            >"Gửi mã email"</Button>
                                            <Button
                                                id="last-seat-back-step1"
                                                variant=ButtonVariant::Outlined
                                                state=Signal::derive(move || {
                                                    if busy.get() {
                                                        ActionState::disabled("Đang xử lý")
                                                    } else {
                                                        ActionState::Enabled
                                                    }
                                                })
                                                on_press=move |_| {
                                                    let id = pid.get_value();
                                                    host.flow.update(|o| {
                                                        if let Some(f) = o.for_target(&id) {
                                                            f.step = Step::Consequence;
                                                        }
                                                    });
                                                }
                                            >"Quay lại bước 1"</Button>
                                        </div>
                                    </Stack>
                                </form>
                            </Stack>
                        </Surface>
                    }
                    .into_any(),

                    Step::Code => view! {
                        <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                            <Stack gap=Space::S4>
                                <Heading level=HeadingLevel::H2 role=TypeRole::Title>
                                    "Bước 3 · Nhập mã email để hoàn tất thu hồi ghế cuối"
                                </Heading>
                                <dl class="vkp-adm-facts">
                                    <dt>"Đích thu hồi"</dt>
                                    <dd>{move || target_name.get()}</dd>
                                    <dt>"Lý do"</dt>
                                    <dd>{move || reason_value.get()}</dd>
                                    <dt>"Hậu quả"</dt>
                                    <dd>"Còn 0 ghế Admin · mất quyền Staff · phục hồi bằng vink-app admin add"</dd>
                                    {move || expires_value.get().map(|exp| view! {
                                        <dt>"Mã hết hạn lúc"</dt>
                                        <dd><Timestamp instant=rfc3339(exp) mode=TimeMode::Absolute /></dd>
                                    })}
                                </dl>

                                <form
                                    id="last-seat-code-form"
                                    novalidate
                                    on:submit=move |ev| {
                                        ev.prevent_default();
                                        send_code();
                                    }
                                >
                                    <Stack gap=Space::S4>
                                        <TextField
                                            id="last-seat-code"
                                            label="Mã xác nhận 6 chữ số trong email"
                                            required=true
                                            max_length=12
                                            value=code
                                            error=code_err
                                            help=format!("Mã giả của fixture: {CODE_HINT} (hoặc 042917).")
                                            on_input=move |input: TextInput| {
                                                code.set(input.value);
                                                if code_err.get_untracked().is_some() {
                                                    code_err.set(None);
                                                }
                                            }
                                        />
                                        <div class="vkp-adm-actions">
                                            <Button
                                                id="last-seat-code-submit"
                                                kind=ButtonKind::Submit
                                                variant=ButtonVariant::Danger
                                                state=action_state
                                            >"Xác nhận thu hồi ghế cuối"</Button>
                                            <Button
                                                id="last-seat-restart-password"
                                                variant=ButtonVariant::Outlined
                                                state=Signal::derive(move || {
                                                    if busy.get() {
                                                        ActionState::disabled("Đang xử lý")
                                                    } else {
                                                        ActionState::Enabled
                                                    }
                                                })
                                                on_press=move |_| {
                                                    let id = pid.get_value();
                                                    let ep = host.epoch();
                                                    host.flow.update(|o| {
                                                        if let Some(f) = o.for_target(&id) {
                                                            f.restart_challenge(ep);
                                                        }
                                                    });
                                                    code.set(String::new());
                                                }
                                            >"Nhập lại mật khẩu"</Button>
                                        </div>
                                    </Stack>
                                </form>
                            </Stack>
                        </Surface>
                    }
                    .into_any(),

                    Step::Done => {
                        let fin = finished_value.get().unwrap_or(Finished {
                            seats_left: 0,
                            viewer_lost: true,
                        });
                        view! {
                            <div id="last-seat-done">
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                    <Stack gap=Space::S4>
                                        <InlineNotice
                                            tone=Tone::Success
                                            title="Đã thu hồi ghế Admin cuối cùng"
                                            message=format!(
                                                "Ghế Admin của {} đã được thu hồi. Hệ thống hiện còn {} ghế Admin.",
                                                target_name.get(),
                                                fin.seats_left
                                            )
                                        />
                                        <dl class="vkp-adm-facts">
                                            <dt>"Tài khoản"</dt>
                                            <dd>{move || target_name.get()}</dd>
                                            <dt>"Lý do đã ghi"</dt>
                                            <dd>{move || reason_value.get()}</dd>
                                            <dt>"Số ghế Admin còn lại"</dt>
                                            <dd>{fin.seats_left.to_string()}</dd>
                                            <dt>"Quyền truy cập Staff hiện tại"</dt>
                                            <dd>
                                                {if fin.viewer_lost {
                                                    "Đã mất quyền Staff ngay lập tức."
                                                } else {
                                                    "Còn quyền Staff."
                                                }}
                                            </dd>
                                            <dt>"Đường phục hồi"</dt>
                                            <dd>
                                                "Người vận hành có quyền cơ sở dữ liệu chạy "
                                                <code class="vkp-adm-code">"vink-app admin add"</code>
                                                " để cấp lại ghế Admin."
                                            </dd>
                                        </dl>
                                        <div class="vkp-adm-actions">
                                            <Button
                                                id="last-seat-verify-lost"
                                                variant=ButtonVariant::Filled
                                                on_press=move |_| {
                                                    host.send(
                                                        "kiểm tra quyền Staff sau khi thu hồi ghế cuối",
                                                        Op::Seats,
                                                        move |reply| {
                                                            if let Err(err) = reply {
                                                                host.handle_gate_failure(&err);
                                                            }
                                                        },
                                                    );
                                                }
                                            >"Kiểm tra quyền Staff hiện tại"</Button>
                                            <Button
                                                id="last-seat-done-reset"
                                                variant=ButtonVariant::Outlined
                                                on_press=move |_| host.reset_fixture()
                                            >"Đặt lại fixture (mẫu)"</Button>
                                        </div>
                                    </Stack>
                                </Surface>
                            </div>
                        }
                        .into_any()
                    }
                }}
            </div>
        </section>
    }
}
