//! Member profile (`#profile-page`): facts, Moderator whole-Vink appointment (ADM-01@r3) and
//! Admin seat management — two independent decision surfaces plus the confirmation dialog.

use leptos::prelude::*;
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonVariant, ChoiceOption, Dialog, DialogRole,
    DismissPolicy, DismissReason, Heading, HeadingLevel, IconName, InlineNotice, LoadingIndicator,
    Radius, RecoveryAction, RecoveryIntent, Select, Space, Stack, StatusBadge, Surface,
    SurfaceTone, Text, TextArea, TextInput, TextTone, Tone, TypeRole,
};

use super::backend::{Failure, Moderation, Op, Reply, Standing, reason_error};
use super::fixture::{VIEWER_ID, days, group_name, rfc3339};
use super::flow::Action;
use super::host::{AdminHost, CardNotice, Gate, failure_message, is_moderator_action};
use crate::components::log;

fn term_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::new("indefinite", "Vô hạn"),
        ChoiceOption::new("30d", "30 ngày"),
        ChoiceOption::new("90d", "90 ngày"),
        ChoiceOption::new("365d", "1 năm"),
    ]
}

fn resolve_expires_at(term: &str, now: i64) -> Option<i64> {
    match term {
        "30d" => Some(now + days(30)),
        "90d" => Some(now + days(90)),
        "365d" => Some(now + days(365)),
        _ => None,
    }
}

fn standing_label(standing: Standing) -> &'static str {
    match standing {
        Standing::Active => "Đang hoạt động",
        Standing::Suspended => "Đang bị đình chỉ",
        Standing::Deleted => "Đã xóa tài khoản",
    }
}

fn action_title(action: Action, name: &str) -> String {
    match action {
        Action::Appoint => format!("Bổ nhiệm Moderator cho {name}?"),
        Action::Renew => format!("Gia hạn bổ nhiệm Moderator cho {name}?"),
        Action::RevokeModerator => format!("Thu hồi quyền Moderator của {name}?"),
        Action::AddSeat => format!("Cấp ghế Admin cho {name}?"),
        Action::RemoveSeat => format!("Thu hồi ghế Admin của {name}?"),
    }
}

fn action_context(action: Action, name: &str, is_self: bool) -> String {
    match action {
        Action::Appoint => format!(
            "{name} sẽ nhận quyền Moderator toàn Vink cho cả Tác phẩm và Nhận xét trên vink.forum. Quyền này độc lập với ghế Admin và yêu cầu xác thực trong 5 phút gần nhất."
        ),
        Action::Renew => format!(
            "Cập nhật thời hạn bổ nhiệm Moderator hiện hành của {name}. Cần xác thực trong 5 phút gần nhất."
        ),
        Action::RevokeModerator => format!(
            "Thu hồi bổ nhiệm Moderator trực tiếp của {name}. Quyền qua nhóm kiểm duyệt (nếu có) và ghế Admin không bị thay đổi."
        ),
        Action::AddSeat => format!(
            "{name} sẽ có ghế Admin để vào Vink Admin. Ghế Admin không tự cấp quyền Moderator trên vink.forum."
        ),
        Action::RemoveSeat if is_self => {
            "Bạn đang thu hồi ghế Admin của chính mình (hệ thống vẫn còn ghế Admin khác). Sau khi hoàn tất, bạn sẽ mất quyền truy cập Vink Admin ngay lập tức."
                .into()
        }
        Action::RemoveSeat => format!(
            "{name} sẽ không còn quyền vào Vink Admin. Quyền Moderator trực tiếp (nếu có) vẫn độc lập và giữ nguyên."
        ),
    }
}

fn action_success_message(action: Action, name: &str, seats: usize) -> String {
    match action {
        Action::Appoint => format!("Đã bổ nhiệm Moderator toàn Vink cho {name}."),
        Action::Renew => format!("Đã cập nhật thời hạn bổ nhiệm Moderator cho {name}."),
        Action::RevokeModerator => format!("Đã thu hồi bổ nhiệm Moderator của {name}."),
        Action::AddSeat => {
            format!("Đã cấp ghế Admin cho {name}. Toàn Vink hiện có {seats} ghế Admin.")
        }
        Action::RemoveSeat => {
            format!("Đã thu hồi ghế Admin của {name}. Toàn Vink còn {seats} ghế Admin.")
        }
    }
}

fn is_danger(action: Action) -> bool {
    matches!(action, Action::RevokeModerator | Action::RemoveSeat)
}

#[component]
pub fn ProfilePage(principal_id: String) -> impl IntoView {
    let host = AdminHost::get();
    let pid = StoredValue::new(principal_id);

    let dialog_action = RwSignal::new(None::<Action>);
    let term = RwSignal::new(Some("indefinite".to_string()));
    let reason = RwSignal::new(String::new());
    let reason_err = RwSignal::new(None::<String>);

    let send_retry = StoredValue::new(None::<Callback<()>>);

    let open_dialog = move |action: Action| {
        reason.set(String::new());
        reason_err.set(None);
        if matches!(action, Action::Appoint | Action::Renew) {
            let default_term = host.profile.with_untracked(|p| {
                match p.as_ref().and_then(|m| m.appointment_expires_at) {
                    Some(_) => "90d",
                    None => "indefinite",
                }
            });
            term.set(Some(default_term.into()));
        }
        dialog_action.set(Some(action));
    };

    let submit_action = move |action: Action| {
        let target_id = pid.get_value();
        let target_name = host.profile.with_untracked(|p| {
            p.as_ref()
                .map(|m| m.display_name.clone())
                .unwrap_or_default()
        });
        let note = reason.get_untracked().trim().to_string();
        if let Some(err) = reason_error(&note) {
            reason_err.set(Some(err.into()));
            return;
        }
        reason_err.set(None);

        // Single in-flight write gate: a second press while sending creates no second request.
        let mut ticket = None;
        host.in_flight.update(|gate| {
            ticket = gate.begin(&target_id, action);
        });
        let Some(ticket) = ticket else {
            log("admin · chặn gửi lặp khi thao tác trước đang xử lý");
            return;
        };

        let notice_signal = if is_moderator_action(action) {
            host.mod_notice
        } else {
            host.seat_notice
        };
        notice_signal.set(None);

        let now = host.now();
        let chosen_term = term
            .get_untracked()
            .unwrap_or_else(|| "indefinite".to_string());
        let expires_at = resolve_expires_at(&chosen_term, now);
        let request = match action {
            Action::Appoint => Op::Appoint {
                principal_id: target_id.clone(),
                reason: note.clone(),
                expires_at,
            },
            Action::Renew => Op::Renew {
                principal_id: target_id.clone(),
                reason: note.clone(),
                expires_at,
            },
            Action::RevokeModerator => Op::RevokeModerator {
                principal_id: target_id.clone(),
                reason: note.clone(),
            },
            Action::AddSeat => Op::AddSeat {
                principal_id: target_id.clone(),
                reason: note.clone(),
            },
            Action::RemoveSeat => Op::RemoveSeat {
                principal_id: target_id.clone(),
                reason: note.clone(),
                last: None,
            },
        };
        let label = format!("{:?} cho {target_name}", action);

        host.send(label, request, move |reply| {
            let mut accepted = false;
            host.in_flight.update(|gate| {
                accepted = gate.finish(&ticket);
            });
            if !accepted {
                return;
            }
            match reply {
                Ok(Reply::Changed {
                    member,
                    seats,
                    viewer_lost,
                }) => {
                    dialog_action.set(None);
                    reason.set(String::new());
                    host.seat_count.set(seats);
                    host.list.update(|l| l.patch(&member));
                    if viewer_lost {
                        host.list.update(super::list::ListState::clear);
                        host.profile.set(None);
                        host.gate.set(Gate::PermissionLost);
                        log("admin · đã tự thu hồi ghế Admin → mất quyền Staff");
                        return;
                    }
                    let still_here = host.history.with_untracked(|h| {
                        matches!(h.current(), super::history::Route::Profile(cur) if *cur == ticket.subject)
                    });
                    if still_here {
                        host.profile.set(Some(member.clone()));
                        notice_signal.set(Some(CardNotice {
                            tone: Tone::Success,
                            message: action_success_message(action, &member.display_name, seats),
                            reconcile: false,
                        }));
                    }
                    log(format!(
                        "admin · hoàn tất {:?} cho {}",
                        action, member.display_name
                    ));
                }
                Err(Failure::Reauth) => {
                    let retry = send_retry.get_value();
                    host.request_reauth(retry);
                }
                Err(Failure::Conflict("last_seat_confirmation_required")) => {
                    dialog_action.set(None);
                    notice_signal.set(Some(CardNotice {
                        tone: Tone::Warning,
                        message: failure_message(&Failure::Conflict(
                            "last_seat_confirmation_required",
                        )),
                        reconcile: false,
                    }));
                    host.reload_profile(&ticket.subject);
                }
                Err(Failure::Uncertain) => {
                    dialog_action.set(None);
                    notice_signal.set(Some(CardNotice {
                        tone: Tone::Warning,
                        message: failure_message(&Failure::Uncertain),
                        reconcile: true,
                    }));
                }
                Err(err) => {
                    if host.handle_gate_failure(&err) {
                        dialog_action.set(None);
                        return;
                    }
                    let is_conflict_or_gone =
                        matches!(err, Failure::Conflict(_) | Failure::NotFound);
                    if is_conflict_or_gone {
                        dialog_action.set(None);
                    }
                    notice_signal.set(Some(CardNotice {
                        tone: if is_conflict_or_gone {
                            Tone::Warning
                        } else {
                            Tone::Error
                        },
                        message: failure_message(&err),
                        reconcile: false,
                    }));
                    if is_conflict_or_gone {
                        host.reload_profile(&ticket.subject);
                    }
                }
                _ => {}
            }
        });
    };

    send_retry.set_value(Some(Callback::new(move |_| {
        if let Some(action) = dialog_action.get_untracked() {
            submit_action(action);
        }
    })));

    let busy = Signal::derive(move || host.in_flight.with(|g| g.busy()));
    let busy_mod = Signal::derive(move || {
        host.in_flight
            .with(|g| g.current().is_some_and(|t| is_moderator_action(t.action)))
    });
    let busy_seat = Signal::derive(move || {
        host.in_flight
            .with(|g| g.current().is_some_and(|t| !is_moderator_action(t.action)))
    });
    let submit_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else {
            ActionState::Enabled
        }
    });

    let dialog_title = Signal::derive(move || {
        let name = host.profile.with(|p| {
            p.as_ref()
                .map(|m| m.display_name.clone())
                .unwrap_or_default()
        });
        dialog_action
            .get()
            .map(|a| action_title(a, &name))
            .unwrap_or_default()
    });
    let dialog_context = Signal::derive(move || {
        let (name, is_self) = host.profile.with(|p| {
            p.as_ref()
                .map(|m| (m.display_name.clone(), m.principal_id == VIEWER_ID))
                .unwrap_or_default()
        });
        dialog_action
            .get()
            .map(|a| action_context(a, &name, is_self))
            .unwrap_or_default()
    });
    let show_term = Signal::derive(move || {
        matches!(dialog_action.get(), Some(Action::Appoint | Action::Renew))
    });
    let confirm_variant = Signal::derive(move || {
        if dialog_action.get().is_some_and(is_danger) {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Filled
        }
    });

    view! {
        <section id="profile-page" class="vkp-adm-page" aria-labelledby="profile-heading">
            <div id="profile-back" class="vkp-adm-backbar">
                <Button
                    id="profile-back-btn"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=move |_| host.back_to_members()
                >"Danh sách thành viên"</Button>
                <Button
                    id="profile-reload"
                    variant=ButtonVariant::Outlined
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if host.profile_loading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| host.reload_profile(&pid.get_value())
                >"Đọc lại hồ sơ"</Button>
            </div>

            {move || host.profile_error.get().map(|message| view! {
                <InlineNotice
                    tone=Tone::Error
                    message=message
                    action=RecoveryAction {
                        intent: RecoveryIntent::Retry,
                        label: "Thử lại".into(),
                    }
                    on_recover=move |_| host.reload_profile(&pid.get_value())
                />
            })}

            {move || match host.profile.get() {
                None => view! {
                    <div class="vkp-adm-loading" role="status">
                        <LoadingIndicator />
                        <Text role=TypeRole::Body>"Đang đọc hồ sơ thành viên…"</Text>
                    </div>
                }
                .into_any(),
                Some(member) => {
                    let name = member.display_name.clone();
                    let member_id = member.principal_id.clone();
                    let is_self = member_id == VIEWER_ID;
                    let is_deleted = member.standing == Standing::Deleted;
                    let handle_text = member
                        .handle
                        .as_ref()
                        .map(|h| format!("@{h}"))
                        .unwrap_or_else(|| "Chưa đặt địa chỉ (@handle)".into());
                    let moderation = member.moderation();
                    let has_appointment = member.appointment_id.is_some();
                    let group_names: Vec<&'static str> =
                        member.group_ids.iter().map(|id| group_name(id)).collect();
                    let has_seat = member.admin_seat;
                    let name_appoint = name.clone();
                    let name_renew = name.clone();
                    let name_revoke = name.clone();
                    let name_add_seat = name.clone();
                    let name_rm_seat = name.clone();
                    let name_last_seat = name.clone();
                    let last_seat_pid = member_id.clone();

                    view! {
                        <header class="vkp-adm-page__header">
                            <div id="profile-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                                <Heading level=HeadingLevel::H1>
                                    {name.clone()}
                                    {is_self.then_some(" (Bạn)")}
                                </Heading>
                            </div>
                            <dl id="profile-facts" class="vkp-adm-facts">
                                <dt>"Địa chỉ"</dt>
                                <dd>{handle_text}</dd>
                                <dt>"Trạng thái tài khoản"</dt>
                                <dd>{standing_label(member.standing)}</dd>
                                <dt>"Mã định danh"</dt>
                                <dd><code class="vkp-adm-code">{member_id}</code></dd>
                            </dl>
                        </header>

                        {is_deleted.then(|| view! {
                            <InlineNotice
                                tone=Tone::Info
                                message="Tài khoản này đã xóa; máy chủ từ chối bổ nhiệm Moderator hoặc cấp ghế Admin mới."
                            />
                        })}

                        <section id="profile-moderator" aria-labelledby="profile-moderator-title">
                            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                <Stack gap=Space::S4>
                                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id="profile-moderator-title">
                                        "Quyền Moderator toàn Vink"
                                    </Heading>
                                    <Text role=TypeRole::Body tone=TextTone::Muted>
                                        "Một bổ nhiệm toàn Vink cho cả Tác phẩm (Works) và Nhận xét (Comments) trên vink.forum (ADM-01@r3). Độc lập hoàn toàn với ghế Admin."
                                    </Text>

                                    <div class="vkp-adm-fact-line" id="moderator-status">
                                        {match moderation {
                                            Moderation::Appointed { expires_at: None } => view! {
                                                <StatusBadge
                                                    phase=Signal::stored(ActionPhase::Confirmed)
                                                    label=Signal::stored("Đang bổ nhiệm · Vô hạn".to_string())
                                                />
                                            }
                                            .into_any(),
                                            Moderation::Appointed { expires_at: Some(ts) } => view! {
                                                <div class="vkp-adm-status-row">
                                                    <StatusBadge
                                                        phase=Signal::stored(ActionPhase::Confirmed)
                                                        label=Signal::stored("Đang bổ nhiệm · Có thời hạn".to_string())
                                                    />
                                                    <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                        "Hết hạn: "
                                                        <Timestamp instant=rfc3339(ts) mode=TimeMode::Absolute />
                                                    </Text>
                                                </div>
                                            }
                                            .into_any(),
                                            Moderation::ViaGroup => view! {
                                                <StatusBadge
                                                    phase=Signal::stored(ActionPhase::Idle)
                                                    label=Signal::stored(format!(
                                                        "Có quyền qua nhóm ({})",
                                                        group_names.join(", ")
                                                    ))
                                                />
                                            }
                                            .into_any(),
                                            Moderation::None => view! {
                                                <StatusBadge
                                                    phase=Signal::stored(ActionPhase::Idle)
                                                    label=Signal::stored("Chưa bổ nhiệm Moderator".to_string())
                                                />
                                            }
                                            .into_any(),
                                        }}
                                    </div>

                                    {(!group_names.is_empty()).then(|| view! {
                                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                                            {format!(
                                                "Thuộc nhóm kiểm duyệt: {}. Thu hồi bổ nhiệm trực tiếp không gỡ thành viên khỏi nhóm.",
                                                group_names.join(", ")
                                            )}
                                        </Text>
                                    })}

                                    {move || busy_mod.get().then(|| view! {
                                        <StatusBadge
                                            phase=Signal::stored(ActionPhase::Pending)
                                            label=Signal::stored("Đang gửi thay đổi quyền Moderator…".to_string())
                                        />
                                    })}

                                    <div id="moderator-notice">
                                        {move || host.mod_notice.get().map(|n| {
                                            if n.reconcile {
                                                view! {
                                                    <InlineNotice
                                                        tone=n.tone
                                                        message=n.message
                                                        action=RecoveryAction {
                                                            intent: RecoveryIntent::Reconcile,
                                                            label: "Đọc lại hồ sơ".into(),
                                                        }
                                                        on_recover=move |_| host.reload_profile(&pid.get_value())
                                                    />
                                                }
                                                .into_any()
                                            } else {
                                                view! {
                                                    <InlineNotice tone=n.tone message=n.message />
                                                }
                                                .into_any()
                                            }
                                        })}
                                    </div>

                                    <div class="vkp-adm-actions">
                                        {if !has_appointment {
                                            view! {
                                                <Button
                                                    id="action-appoint"
                                                    variant=ButtonVariant::Filled
                                                    has_popup="dialog"
                                                    accessible_label=Signal::stored(format!("Bổ nhiệm Moderator cho {name_appoint}"))
                                                    state=Signal::derive(move || {
                                                        if is_deleted {
                                                            ActionState::disabled("Tài khoản đã xóa")
                                                        } else if busy.get() {
                                                            ActionState::pending("Đang lưu")
                                                        } else {
                                                            ActionState::Enabled
                                                        }
                                                    })
                                                    on_press=move |_| open_dialog(Action::Appoint)
                                                >"Bổ nhiệm Moderator"</Button>
                                            }
                                            .into_any()
                                        } else {
                                            view! {
                                                <Button
                                                    id="action-renew"
                                                    variant=ButtonVariant::Tonal
                                                    has_popup="dialog"
                                                    accessible_label=Signal::stored(format!("Gia hạn bổ nhiệm Moderator cho {name_renew}"))
                                                    state=Signal::derive(move || {
                                                        if busy.get() {
                                                            ActionState::pending("Đang lưu")
                                                        } else {
                                                            ActionState::Enabled
                                                        }
                                                    })
                                                    on_press=move |_| open_dialog(Action::Renew)
                                                >"Gia hạn bổ nhiệm"</Button>
                                                <Button
                                                    id="action-revoke-mod"
                                                    variant=ButtonVariant::Danger
                                                    has_popup="dialog"
                                                    accessible_label=Signal::stored(format!("Thu hồi Moderator của {name_revoke}"))
                                                    state=Signal::derive(move || {
                                                        if busy.get() {
                                                            ActionState::pending("Đang lưu")
                                                        } else {
                                                            ActionState::Enabled
                                                        }
                                                    })
                                                    on_press=move |_| open_dialog(Action::RevokeModerator)
                                                >"Thu hồi Moderator"</Button>
                                            }
                                            .into_any()
                                        }}
                                    </div>
                                </Stack>
                            </Surface>
                        </section>

                        <section id="profile-seat" aria-labelledby="profile-seat-title">
                            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                                <Stack gap=Space::S4>
                                    <Heading level=HeadingLevel::H2 role=TypeRole::Title id="profile-seat-title">
                                        "Ghế Admin"
                                    </Heading>
                                    <Text role=TypeRole::Body tone=TextTone::Muted>
                                        "Ghế Admin cấp quyền đăng nhập và thao tác trên Vink Admin; độc lập với quyền Moderator. Mọi thay đổi ghế yêu cầu xác thực trong 5 phút gần nhất."
                                    </Text>

                                    <div class="vkp-adm-status-row" id="seat-status">
                                        <StatusBadge
                                            phase=Signal::stored(if has_seat {
                                                ActionPhase::Confirmed
                                            } else {
                                                ActionPhase::Idle
                                            })
                                            label=Signal::stored(if has_seat {
                                                "Đang giữ ghế Admin".to_string()
                                            } else {
                                                "Không giữ ghế Admin".to_string()
                                            })
                                        />
                                        <Text role=TypeRole::Caption tone=TextTone::Muted>
                                            {move || format!("Toàn Vink hiện có {} ghế Admin.", host.seat_count.get())}
                                        </Text>
                                    </div>

                                    {move || busy_seat.get().then(|| view! {
                                        <StatusBadge
                                            phase=Signal::stored(ActionPhase::Pending)
                                            label=Signal::stored("Đang gửi thay đổi ghế Admin…".to_string())
                                        />
                                    })}

                                    <div id="seat-notice">
                                        {move || host.seat_notice.get().map(|n| {
                                            if n.reconcile {
                                                view! {
                                                    <InlineNotice
                                                        tone=n.tone
                                                        message=n.message
                                                        action=RecoveryAction {
                                                            intent: RecoveryIntent::Reconcile,
                                                            label: "Đọc lại hồ sơ".into(),
                                                        }
                                                        on_recover=move |_| host.reload_profile(&pid.get_value())
                                                    />
                                                }
                                                .into_any()
                                            } else {
                                                view! {
                                                    <InlineNotice tone=n.tone message=n.message />
                                                }
                                                .into_any()
                                            }
                                        })}
                                    </div>

                                    <div class="vkp-adm-actions">
                                        {move || {
                                            let seats = host.seat_count.get();
                                            if !has_seat {
                                                let label_add = format!("Cấp ghế Admin cho {name_add_seat}");
                                                view! {
                                                    <Button
                                                        id="action-add-seat"
                                                        variant=ButtonVariant::Filled
                                                        has_popup="dialog"
                                                        accessible_label=Signal::stored(label_add)
                                                        state=Signal::derive(move || {
                                                            if is_deleted {
                                                                ActionState::disabled("Tài khoản đã xóa")
                                                            } else if busy.get() {
                                                                ActionState::pending("Đang lưu")
                                                            } else {
                                                                ActionState::Enabled
                                                            }
                                                        })
                                                        on_press=move |_| open_dialog(Action::AddSeat)
                                                    >"Cấp ghế Admin"</Button>
                                                }
                                                .into_any()
                                            } else if seats <= 1 && is_self {
                                                let label_last = format!("Thu hồi ghế Admin cuối cùng của {name_last_seat}");
                                                let target_last = last_seat_pid.clone();
                                                view! {
                                                    <Button
                                                        id="action-last-seat"
                                                        variant=ButtonVariant::Danger
                                                        accessible_label=Signal::stored(label_last)
                                                        state=Signal::derive(move || {
                                                            if busy.get() {
                                                                ActionState::pending("Đang lưu")
                                                            } else {
                                                                ActionState::Enabled
                                                            }
                                                        })
                                                        on_press=move |_| host.open_last_seat(&target_last)
                                                    >"Thu hồi ghế cuối…"</Button>
                                                }
                                                .into_any()
                                            } else {
                                                let label_rm = format!("Thu hồi ghế Admin của {name_rm_seat}");
                                                view! {
                                                    <Button
                                                        id="action-remove-seat"
                                                        variant=ButtonVariant::Danger
                                                        has_popup="dialog"
                                                        accessible_label=Signal::stored(label_rm)
                                                        state=Signal::derive(move || {
                                                            if busy.get() {
                                                                ActionState::pending("Đang lưu")
                                                            } else {
                                                                ActionState::Enabled
                                                            }
                                                        })
                                                        on_press=move |_| open_dialog(Action::RemoveSeat)
                                                    >"Thu hồi ghế Admin"</Button>
                                                }
                                                .into_any()
                                            }
                                        }}
                                    </div>
                                </Stack>
                            </Surface>
                        </section>
                    }
                    .into_any()
                }
            }}

            <Dialog
                id="member-action-dialog"
                open=Signal::derive(move || dialog_action.get().is_some())
                role=DialogRole::AlertDialog
                title=dialog_title
                context=dialog_context
                dismiss=DismissPolicy::EscapeOnly
                block_dismiss=busy
                on_dismiss=move |_: DismissReason| {
                    reason_err.set(None);
                    dialog_action.set(None);
                }
                actions=move || view! {
                    <Button
                        id="member-action-cancel"
                        variant=ButtonVariant::Text
                        state=Signal::derive(move || {
                            if busy.get() {
                                ActionState::disabled("Đang gửi")
                            } else {
                                ActionState::Enabled
                            }
                        })
                        on_press=move |_| {
                            reason_err.set(None);
                            dialog_action.set(None);
                        }
                    >"Hủy"</Button>
                    <Button
                        id="member-action-confirm"
                        variant=confirm_variant
                        state=submit_state
                        on_press=move |_| {
                            if let Some(action) = dialog_action.get_untracked() {
                                submit_action(action);
                            }
                        }
                    >"Xác nhận"</Button>
                }
            >
                <Stack gap=Space::S4>
                    <Show when=move || show_term.get()>
                        <Select
                            id="member-action-term"
                            label="Thời hạn bổ nhiệm"
                            options=term_options()
                            value=term
                            required=true
                            disabled=busy
                            help="API nhận RFC 3339 hoặc vô hạn (O-18 còn mở)."
                            on_change=move |picked| term.set(picked)
                        />
                    </Show>
                    <TextArea
                        id="member-action-reason"
                        label="Lý do"
                        value=reason
                        required=true
                        rows=3
                        help="Một dòng, tối đa 200 ký tự; được ghi vào nhật ký quản trị."
                        error=reason_err
                        on_input=move |input: TextInput| {
                            reason.set(input.value);
                            if reason_err.get_untracked().is_some() {
                                reason_err.set(None);
                            }
                        }
                    />
                    <Show when=move || busy.get() && host.held.with(|q| !q.is_empty())>
                        <div class="vkp-adm-fixture__inline" role="status">
                            <Text role=TypeRole::Caption tone=TextTone::Muted>
                                "Preview đang giữ phản hồi khi đang gửi."
                            </Text>
                            <Button
                                id="dialog-release-held"
                                variant=ButtonVariant::Tonal
                                on_press=move |_| host.release_held(false)
                            >"Phát phản hồi"</Button>
                        </div>
                    </Show>
                </Stack>
            </Dialog>
        </section>
    }
}
