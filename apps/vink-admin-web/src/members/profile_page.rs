//! `/thanh-vien/:principal_id`: member profile with Moderator appointment (`ADM-01@r3`) and
//! Admin seat management — two independent decision surfaces backed by live Staff APIs.

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionPhase, ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonVariant, ChoiceOption,
    Dialog, DialogRole, DismissPolicy, DismissReason, FieldVariant, Heading, HeadingLevel, Icon,
    IconName, InlineNotice, LoadingIndicator, Radius, RecoveryAction, RecoveryIntent, Select,
    SelectVariant, Space, Stack, StatusBadge, Surface, SurfaceTone, Text, TextArea, TextInput,
    TextTone, Tone, TypeRole,
};

use super::state::{
    Action, InFlight, MAX_REASON, ModerationStatus, SubjectReads, SubjectTicket, WriteTicket,
    begin_subject_read, intent_still_valid, moderation_status, now_unix_seconds, reason_error,
    rfc3339_after_days,
};
use super::{MembersStore, browser_back};
use crate::api::{self, Failure, MemberLookup};
use crate::reauth::Reauth;
use crate::session::Answer;

#[derive(Clone, Debug, PartialEq, Eq)]
struct CardNotice {
    tone: Tone,
    message: String,
    reconcile: bool,
}

#[derive(Clone)]
struct PendingWrite {
    target_id: String,
    action: Action,
    reason: String,
    expires_at: Option<String>,
    original_appointment_id: Option<String>,
    hint: Option<String>,
}

fn term_options() -> Vec<ChoiceOption> {
    vec![
        ChoiceOption::new("indefinite", "Vô hạn"),
        ChoiceOption::new("30d", "30 ngày"),
        ChoiceOption::new("90d", "90 ngày"),
        ChoiceOption::new("365d", "1 năm"),
    ]
}

fn resolve_expires_at(term: &str, now_secs: i64) -> Option<String> {
    match term {
        "30d" => Some(rfc3339_after_days(now_secs, 30)),
        "90d" => Some(rfc3339_after_days(now_secs, 90)),
        "365d" => Some(rfc3339_after_days(now_secs, 365)),
        _ => None,
    }
}

fn standing_label(standing: &str) -> &'static str {
    match standing {
        "active" => "Đang hoạt động",
        "suspended" => "Đang bị đình chỉ",
        "deleted" => "Đã xóa tài khoản",
        _ => "Không xác định",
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

fn action_success_message(action: Action, name: &str, seats: Option<usize>) -> String {
    match action {
        Action::Appoint => format!("Đã bổ nhiệm Moderator toàn Vink cho {name}."),
        Action::Renew => format!("Đã cập nhật thời hạn bổ nhiệm Moderator cho {name}."),
        Action::RevokeModerator => format!("Đã thu hồi bổ nhiệm Moderator của {name}."),
        Action::AddSeat => match seats {
            Some(count) => {
                format!("Đã cấp ghế Admin cho {name}. Toàn Vink hiện có {count} ghế Admin.")
            }
            None => format!("Đã cấp ghế Admin cho {name}."),
        },
        Action::RemoveSeat => match seats {
            Some(count) => {
                format!("Đã thu hồi ghế Admin của {name}. Toàn Vink còn {count} ghế Admin.")
            }
            None => format!("Đã thu hồi ghế Admin của {name}."),
        },
    }
}

async fn send_write(write: &PendingWrite) -> Result<(), Failure> {
    match write.action {
        Action::Appoint => api::appoint_moderator(
            &write.target_id,
            write.reason.clone(),
            write.expires_at.clone(),
        )
        .await
        .map(|_| ()),
        Action::Renew => api::renew_moderator(
            &write.target_id,
            write.reason.clone(),
            write.expires_at.clone(),
        )
        .await
        .map(|_| ()),
        Action::RevokeModerator => {
            api::revoke_moderator(&write.target_id, write.reason.clone()).await
        }
        Action::AddSeat => api::add_admin_seat(&write.target_id, write.reason.clone()).await,
        Action::RemoveSeat => {
            api::remove_admin_seat(&write.target_id, write.reason.clone(), false, None).await
        }
    }
}

#[component]
pub fn ProfilePage() -> impl IntoView {
    let store = MembersStore::get();
    let reauth = Reauth::get();
    let navigate = StoredValue::new_local(use_navigate());
    let params = use_params_map();
    let principal_id =
        Memo::new(move |_| params.with(|p| p.get("principal_id").unwrap_or_default()));

    let profile = RwSignal::new(None::<api::Member>);
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<String>);
    let lookup_note = RwSignal::new(None::<String>);
    let mod_notice = RwSignal::new(None::<CardNotice>);
    let seat_notice = RwSignal::new(None::<CardNotice>);
    let in_flight = RwSignal::new(InFlight::default());

    let dialog_action = RwSignal::new(None::<Action>);
    let term = RwSignal::new(Some("indefinite".to_string()));
    let reason = RwSignal::new(String::new());
    let reason_err = RwSignal::new(None::<String>);
    let dialog_err = RwSignal::new(None::<String>);
    let pending_replay = StoredValue::new(None::<PendingWrite>);
    let reads = StoredValue::new(SubjectReads::new(Default::default()));
    // Only the newest read for this page's principal and Staff session may commit; a page
    // left during an await answers `false` instead of touching disposed signals.
    let read_current = move |ticket: &SubjectTicket| {
        reads.try_with_value(|r| r.accepts(ticket)).unwrap_or(false)
            && store.session.scope().as_deref() == Some(ticket.scope.0.as_str())
            && principal_id.try_get_untracked().as_deref() == Some(ticket.scope.1.as_str())
    };

    let reload_profile = move |pid: String| {
        if pid.is_empty() || profile.is_disposed() {
            return;
        }
        let Some(scope) = store.session.scope() else {
            return;
        };
        let Some(ticket) = reads
            .try_update_value(|r| begin_subject_read(r, &scope, &pid))
            .flatten()
        else {
            return;
        };
        let hint = store.hint_for(&pid);
        loading.set(true);
        load_error.set(None);
        lookup_note.set(None);
        leptos::task::spawn_local(async move {
            let member_res = api::find_member_by_id(&pid, hint.as_deref()).await;
            if !read_current(&ticket) {
                return;
            }
            match member_res {
                Ok(MemberLookup::Found(member)) => {
                    store.sync_member(&member);
                    if !member.group_ids.is_empty() {
                        store.ensure_groups();
                    }
                    profile.set(Some(member));
                }
                Ok(MemberLookup::NotFound) => {
                    profile.set(None);
                    lookup_note.set(Some("Không tìm thấy thành viên này trong danh bạ.".into()));
                }
                Ok(MemberLookup::ScanLimitReached) => {
                    lookup_note.set(Some(
                        "Danh bạ vượt quá giới hạn quét trực tiếp (2.000 mục). Quay lại Danh sách thành viên để tìm theo tên, @handle hoặc email."
                            .into(),
                    ));
                }
                Err(err) => {
                    if err.ends_session() {
                        store.session.refused(&err);
                        return;
                    }
                    load_error.set(Some(err.message()));
                }
            }

            let seats_res = api::list_admin_seats().await;
            if !read_current(&ticket) {
                return;
            }
            reads.update_value(|r| {
                r.finish(&ticket);
            });
            match seats_res {
                Ok(seats) => store.seats.set(Some(seats)),
                Err(err) if err.ends_session() => {
                    store.session.refused(&err);
                    return;
                }
                Err(_) => {}
            }
            loading.set(false);
        });
    };

    Effect::new(move |_| {
        let pid = principal_id.get();
        pending_replay.set_value(None);
        dialog_action.set(None);
        dialog_err.set(None);
        reason_err.set(None);
        mod_notice.set(None);
        seat_notice.set(None);
        load_error.set(None);
        lookup_note.set(None);
        in_flight.update(InFlight::clear);
        let cached = store
            .profile_cache
            .with_untracked(|c| c.as_ref().filter(|m| m.principal_id == pid).cloned())
            .or_else(|| {
                store
                    .list
                    .with_untracked(|l| l.items().iter().find(|m| m.principal_id == pid).cloned())
            });
        if let Some(ref member) = cached
            && !member.group_ids.is_empty()
        {
            store.ensure_groups();
        }
        profile.set(cached);
        reload_profile(pid);
    });

    let open_dialog = move |action: Action| {
        reason.set(String::new());
        reason_err.set(None);
        dialog_err.set(None);
        if matches!(action, Action::Appoint | Action::Renew) {
            let default_term = profile.with_untracked(|p| {
                match p.as_ref().and_then(|m| m.appointment_expires_at.as_ref()) {
                    Some(_) => "90d",
                    None => "indefinite",
                }
            });
            term.set(Some(default_term.into()));
        }
        dialog_action.set(Some(action));
    };

    let finish_write = move |ticket: WriteTicket,
                             write: PendingWrite,
                             reply: Result<(), Failure>,
                             allow_reauth: bool| {
        let mut accepted = false;
        in_flight.update(|gate| accepted = gate.finish(&ticket));
        if !accepted {
            return;
        }
        let notice_signal = if write.action.is_moderator() {
            mod_notice
        } else {
            seat_notice
        };
        let Some(scope) = store.session.scope() else {
            return;
        };
        match reply {
            Ok(()) => {
                dialog_action.set(None);
                dialog_err.set(None);
                reason.set(String::new());

                let viewer_id = store.session.principal();
                if write.action == Action::RemoveSeat
                    && viewer_id.as_deref() == Some(write.target_id.as_str())
                {
                    leptos::task::spawn_local(async move {
                        match store.session.confirm_session_after_seat_change(false).await {
                            Ok(Answer::Active { .. }) => reload_profile(write.target_id),
                            Ok(Answer::Ineligible | Answer::Anonymous) => {}
                            Err(err) => {
                                if !profile.is_disposed() {
                                    notice_signal.set(Some(CardNotice {
                                        tone: Tone::Warning,
                                        message: err.message(),
                                        reconcile: true,
                                    }));
                                }
                            }
                        }
                    });
                    return;
                }

                leptos::task::spawn_local(async move {
                    let member_res =
                        api::find_member_by_id(&write.target_id, write.hint.as_deref()).await;
                    let seats_res = api::list_admin_seats().await;
                    if profile.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                        return;
                    }
                    let seat_count = match seats_res {
                        Ok(seats) => {
                            let len = seats.len();
                            store.seats.set(Some(seats));
                            Some(len)
                        }
                        Err(err) if err.ends_session() => {
                            store.session.refused(&err);
                            return;
                        }
                        Err(_) => store.seats.with_untracked(|s| s.as_ref().map(Vec::len)),
                    };
                    match member_res {
                        Ok(MemberLookup::Found(member)) => {
                            let name = member.display_name.clone();
                            store.sync_member(&member);
                            if principal_id.get_untracked() == write.target_id {
                                profile.set(Some(member));
                                notice_signal.set(Some(CardNotice {
                                    tone: Tone::Success,
                                    message: action_success_message(
                                        write.action,
                                        &name,
                                        seat_count,
                                    ),
                                    reconcile: false,
                                }));
                            }
                        }
                        Err(err) if err.ends_session() => {
                            store.session.refused(&err);
                        }
                        _ => {
                            notice_signal.set(Some(CardNotice {
                                tone: Tone::Success,
                                message: action_success_message(
                                    write.action,
                                    "thành viên",
                                    seat_count,
                                ),
                                reconcile: false,
                            }));
                        }
                    }
                });
            }
            Err(Failure::Reauthenticate) if allow_reauth => {
                dialog_action.set(None);
                dialog_err.set(None);
                pending_replay.set_value(Some(write));
                reauth.request(Some(Callback::new(move |_| {
                    let Some(replay) = pending_replay.write_value().take() else {
                        return;
                    };
                    let Some(scope) = store.session.scope() else {
                        return;
                    };
                    let mut replay_ticket = None;
                    in_flight.update(|gate| {
                        replay_ticket = gate.begin(&replay.target_id, replay.action);
                    });
                    let Some(replay_ticket) = replay_ticket else {
                        return;
                    };
                    let replay_notice = if replay.action.is_moderator() {
                        mod_notice
                    } else {
                        seat_notice
                    };
                    leptos::task::spawn_local(async move {
                        let latest_member =
                            api::find_member_by_id(&replay.target_id, replay.hint.as_deref()).await;
                        let latest_seats = api::list_admin_seats().await;
                        if profile.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                            return;
                        }
                        let (member, seats) = match (latest_member, latest_seats) {
                            (Ok(MemberLookup::Found(member)), Ok(seats)) => (member, seats),
                            (Err(err), _) | (_, Err(err)) if err.ends_session() => {
                                in_flight.update(|g| {
                                    g.finish(&replay_ticket);
                                });
                                store.session.refused(&err);
                                return;
                            }
                            (Ok(MemberLookup::NotFound), _) => {
                                in_flight.update(|g| {
                                    g.finish(&replay_ticket);
                                });
                                profile.set(None);
                                replay_notice.set(Some(CardNotice {
                                    tone: Tone::Warning,
                                    message: Failure::NotFound.message(),
                                    reconcile: false,
                                }));
                                return;
                            }
                            (Err(err), _) | (_, Err(err)) => {
                                in_flight.update(|g| {
                                    g.finish(&replay_ticket);
                                });
                                load_error.set(Some(err.message()));
                                return;
                            }
                            _ => {
                                in_flight.update(|g| {
                                    g.finish(&replay_ticket);
                                });
                                replay_notice.set(Some(CardNotice {
                                    tone: Tone::Warning,
                                    message: Failure::Conflict.message(),
                                    reconcile: true,
                                }));
                                return;
                            }
                        };

                        store.sync_member(&member);
                        store.seats.set(Some(seats.clone()));
                        if principal_id.get_untracked() == replay.target_id {
                            profile.set(Some(member.clone()));
                        }

                        if !intent_still_valid(
                            replay.action,
                            replay.original_appointment_id.as_deref(),
                            &member,
                            &seats,
                        ) {
                            in_flight.update(|g| {
                                g.finish(&replay_ticket);
                            });
                            replay_notice.set(Some(CardNotice {
                                tone: Tone::Warning,
                                message: "Dữ liệu quyền hoặc ghế đã thay đổi trước khi gửi lại; thao tác cũ không được áp dụng."
                                    .into(),
                                reconcile: false,
                            }));
                            return;
                        }

                        let reply = send_write(&replay).await;
                        if profile.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                            return;
                        }
                        match reply {
                            Ok(()) => {
                                // Handle post-success reconciliation without re-entering reauth loop.
                                let mut done = false;
                                in_flight.update(|g| done = g.finish(&replay_ticket));
                                if !done {
                                    return;
                                }
                                reason.set(String::new());
                                let viewer_id = store.session.principal();
                                if replay.action == Action::RemoveSeat
                                    && viewer_id.as_deref() == Some(replay.target_id.as_str())
                                {
                                    match store.session.confirm_session_after_seat_change(false).await
                                    {
                                        // Still Staff after dropping the own seat: read the
                                        // profile again only if this page still shows it.
                                        Ok(Answer::Active { .. }) => {
                                            if !profile.is_disposed()
                                                && principal_id.get_untracked() == replay.target_id
                                            {
                                                reload_profile(replay.target_id);
                                            }
                                        }
                                        Ok(Answer::Ineligible | Answer::Anonymous) => {}
                                        Err(err) => {
                                            if !profile.is_disposed() {
                                                replay_notice.set(Some(CardNotice {
                                                    tone: Tone::Warning,
                                                    message: err.message(),
                                                    reconcile: true,
                                                }));
                                            }
                                        }
                                    }
                                    return;
                                }
                                let after_member =
                                    api::find_member_by_id(&replay.target_id, replay.hint.as_deref()).await;
                                let after_seats = api::list_admin_seats().await;
                                if profile.is_disposed()
                                    || store.session.scope().as_ref() != Some(&scope)
                                {
                                    return;
                                }
                                let seat_count = match after_seats {
                                    Ok(s) => {
                                        let len = s.len();
                                        store.seats.set(Some(s));
                                        Some(len)
                                    }
                                    Err(err) if err.ends_session() => {
                                        store.session.refused(&err);
                                        return;
                                    }
                                    Err(_) => store.seats.with_untracked(|s| s.as_ref().map(Vec::len)),
                                };
                                if let Ok(MemberLookup::Found(updated)) = after_member {
                                    let name = updated.display_name.clone();
                                    store.sync_member(&updated);
                                    if principal_id.get_untracked() == replay.target_id {
                                        profile.set(Some(updated));
                                    }
                                    replay_notice.set(Some(CardNotice {
                                        tone: Tone::Success,
                                        message: action_success_message(
                                            replay.action,
                                            &name,
                                            seat_count,
                                        ),
                                        reconcile: false,
                                    }));
                                }
                            }
                            Err(err) if err.ends_session() => {
                                in_flight.update(|g| {
                                    g.finish(&replay_ticket);
                                });
                                dialog_action.set(None);
                                store.session.refused(&err);
                            }
                            Err(err) if err.write_outcome_uncertain() => {
                                in_flight.update(|g| {
                                    g.finish(&replay_ticket);
                                });
                                replay_notice.set(Some(CardNotice {
                                    tone: Tone::Warning,
                                    message: "Chưa rõ thao tác đã được lưu hay chưa. Hãy đọc lại hồ sơ để kiểm tra trạng thái hiện hành trên máy chủ."
                                        .into(),
                                    reconcile: true,
                                }));
                            }
                            Err(err) if err.is_state_conflict() => {
                                in_flight.update(|g| {
                                    g.finish(&replay_ticket);
                                });
                                replay_notice.set(Some(CardNotice {
                                    tone: Tone::Warning,
                                    message: err.message(),
                                    reconcile: false,
                                }));
                                reload_profile(replay.target_id);
                            }
                            Err(err) => {
                                in_flight.update(|g| {
                                    g.finish(&replay_ticket);
                                });
                                replay_notice.set(Some(CardNotice {
                                    tone: Tone::Error,
                                    message: err.message(),
                                    reconcile: false,
                                }));
                            }
                        }
                    });
                })));
            }
            Err(err) if err.ends_session() => {
                dialog_action.set(None);
                store.session.refused(&err);
            }
            Err(err) if err.write_outcome_uncertain() => {
                dialog_action.set(None);
                notice_signal.set(Some(CardNotice {
                    tone: Tone::Warning,
                    message: "Chưa rõ thao tác đã được lưu hay chưa. Hãy đọc lại hồ sơ để kiểm tra trạng thái hiện hành trên máy chủ."
                        .into(),
                    reconcile: true,
                }));
            }
            Err(err) if err.is_state_conflict() => {
                dialog_action.set(None);
                notice_signal.set(Some(CardNotice {
                    tone: Tone::Warning,
                    message: err.message(),
                    reconcile: false,
                }));
                reload_profile(write.target_id);
            }
            Err(err) => {
                dialog_err.set(Some(err.message()));
            }
        }
    };

    let submit_action = move |action: Action| {
        let target_id = principal_id.get_untracked();
        if target_id.is_empty() {
            return;
        }
        let note = reason.get_untracked().trim().to_string();
        if let Some(err) = reason_error(&note) {
            reason_err.set(Some(err.into()));
            return;
        }
        reason_err.set(None);
        dialog_err.set(None);

        let Some(scope) = store.session.scope() else {
            return;
        };

        let mut ticket = None;
        in_flight.update(|gate| ticket = gate.begin(&target_id, action));
        let Some(ticket) = ticket else {
            return;
        };

        let notice_signal = if action.is_moderator() {
            mod_notice
        } else {
            seat_notice
        };
        notice_signal.set(None);

        let expires_at = if matches!(action, Action::Appoint | Action::Renew) {
            let chosen = term
                .get_untracked()
                .unwrap_or_else(|| "indefinite".to_string());
            resolve_expires_at(&chosen, now_unix_seconds())
        } else {
            None
        };
        let original_appointment_id =
            profile.with_untracked(|p| p.as_ref().and_then(|m| m.appointment_id.clone()));
        let hint = store.hint_for(&target_id);

        let write = PendingWrite {
            target_id,
            action,
            reason: note,
            expires_at,
            original_appointment_id,
            hint,
        };

        leptos::task::spawn_local(async move {
            let reply = send_write(&write).await;
            if profile.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                return;
            }
            finish_write(ticket, write, reply, true);
        });
    };

    let busy = Signal::derive(move || in_flight.with(InFlight::busy));
    let busy_mod = Signal::derive(move || {
        in_flight.with(|g| g.current().is_some_and(|t| t.action.is_moderator()))
    });
    let busy_seat = Signal::derive(move || {
        in_flight.with(|g| g.current().is_some_and(|t| !t.action.is_moderator()))
    });
    let submit_state = Signal::derive(move || {
        if busy.get() {
            ActionState::pending("Đang lưu")
        } else {
            ActionState::Enabled
        }
    });

    let dialog_title = Signal::derive(move || {
        let name = profile.with(|p| {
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
        let viewer = store.session.principal();
        let (name, is_self) = profile.with(|p| {
            p.as_ref()
                .map(|m| {
                    (
                        m.display_name.clone(),
                        viewer.as_deref() == Some(m.principal_id.as_str()),
                    )
                })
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
        if dialog_action.get().is_some_and(Action::is_danger) {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Filled
        }
    });

    let go_back_to_list = move |_| {
        if store.can_history_back.get_untracked() && browser_back() {
            return;
        }
        navigate.with_value(|nav| nav("/thanh-vien", Default::default()));
    };

    view! {
        <section id="profile-page" class="vk-admin-page" aria-labelledby="profile-heading">
            <div id="profile-back" class="vk-admin-backbar">
                <Button
                    id="profile-back-btn"
                    variant=ButtonVariant::Text
                    leading=IconName::ArrowBack
                    on_press=go_back_to_list
                >"Danh sách thành viên"</Button>
                <Button
                    id="profile-reload"
                    variant=ButtonVariant::Outlined
                    leading=IconName::Refresh
                    state=Signal::derive(move || {
                        if loading.get() {
                            ActionState::pending("Đang đọc")
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| reload_profile(principal_id.get_untracked())
                >"Đọc lại hồ sơ"</Button>
            </div>

            {move || load_error.get().map(|message| view! {
                <InlineNotice
                    tone=Tone::Error
                    message=message
                    action=RecoveryAction {
                        intent: RecoveryIntent::Retry,
                        label: "Thử lại".into(),
                    }
                    on_recover=move |_| reload_profile(principal_id.get_untracked())
                />
            })}

            {move || lookup_note.get().map(|message| view! {
                <InlineNotice tone=Tone::Warning message=message />
            })}

            {move || match profile.get() {
                None => {
                    if loading.get() {
                        view! {
                            <header class="vk-admin-page__header">
                                <div id="profile-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                    <Heading level=HeadingLevel::H1 id="admin-page-title">"Hồ sơ thành viên"</Heading>
                                </div>
                            </header>
                            <div class="vk-admin-loading" role="status">
                                <LoadingIndicator />
                                <Text role=TypeRole::Body>"Đang đọc hồ sơ thành viên…"</Text>
                            </div>
                        }
                        .into_any()
                    } else {
                        view! {
                            <div id="profile-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                <Heading level=HeadingLevel::H1>"Hồ sơ thành viên"</Heading>
                            </div>
                        }
                        .into_any()
                    }
                }
                Some(member) => {
                    let name = member.display_name.clone();
                    let member_id = member.principal_id.clone();
                    let is_self = store.session.principal().as_deref() == Some(member_id.as_str());
                    let is_deleted = member.standing == "deleted";
                    let handle_text = member
                        .handle
                        .as_ref()
                        .map(|h| format!("@{h}"))
                        .unwrap_or_else(|| "Chưa đặt địa chỉ (@handle)".into());
                    let moderation = moderation_status(&member);
                    let has_appointment = member.appointment_id.is_some();
                    let group_ids = member.group_ids.clone();
                    let has_seat = member.admin_seat;
                    let name_appoint = name.clone();
                    let name_renew = name.clone();
                    let name_revoke = name.clone();
                    let name_add_seat = name.clone();
                    let name_rm_seat = name.clone();
                    let name_last_seat = name.clone();
                    let last_seat_pid = member_id.clone();

                    view! {
                        <header class="vk-admin-profile-head">
                            <span class="vk-admin-profile-head__avatar">
                                <Avatar
                                    name=name.clone()
                                    identity_key=member_id.clone()
                                    size=AvatarSize::Reader
                                    kind=AvatarKind::Account
                                    decorative=true
                                />
                            </span>
                            <div class="vk-admin-profile-head__text">
                            <div id="profile-heading" class="vk-admin-focus-anchor" tabindex="-1">
                                <Heading level=HeadingLevel::H1 id="admin-page-title">
                                    {name.clone()}
                                    {is_self.then_some(" (Bạn)")}
                                </Heading>
                            </div>
                            <dl id="profile-facts" class="vk-admin-facts">
                                <dt>"Địa chỉ"</dt>
                                <dd>{handle_text}</dd>
                                <dt>"Trạng thái tài khoản"</dt>
                                <dd>{standing_label(&member.standing)}</dd>
                                <dt>"Mã định danh"</dt>
                                <dd><code class="vk-admin-code">{member_id}</code></dd>
                            </dl>
                            </div>
                        </header>

                        {is_deleted.then(|| view! {
                            <InlineNotice
                                tone=Tone::Info
                                message="Tài khoản này đã xóa; máy chủ từ chối bổ nhiệm Moderator hoặc cấp ghế Admin mới."
                            />
                        })}

                        <div class="vk-admin-profile-grid">
                        <section id="profile-moderator" aria-labelledby="profile-moderator-title">
                            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md>
                                <Stack gap=Space::S4>
                                    <div class="vk-admin-card-title">
                                        <span class="vk-admin-card-icon" data-kind="mod" aria-hidden="true">
                                            <Icon name=IconName::VerifiedUserOutline />
                                        </span>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="profile-moderator-title">
                                            "Quyền Moderator toàn Vink"
                                        </Heading>
                                    </div>
                                    <Text role=TypeRole::Body tone=TextTone::Muted>
                                        "Một bổ nhiệm toàn Vink cho cả Tác phẩm (Works) và Nhận xét (Comments) trên vink.forum (ADM-01@r3). Độc lập hoàn toàn với ghế Admin."
                                    </Text>

                                    <div class="vk-admin-fact-line vk-admin-status-box" id="moderator-status">
                                        {match moderation {
                                            ModerationStatus::Appointed { expires_at: None } => view! {
                                                <StatusBadge
                                                    phase=Signal::stored(ActionPhase::Confirmed)
                                                    label=Signal::stored("Đang bổ nhiệm · Vô hạn".to_string())
                                                />
                                            }
                                            .into_any(),
                                            ModerationStatus::Appointed { expires_at: Some(ts) } => view! {
                                                <div class="vk-admin-status-row">
                                                    <StatusBadge
                                                        phase=Signal::stored(ActionPhase::Confirmed)
                                                        label=Signal::stored("Đang bổ nhiệm · Có thời hạn".to_string())
                                                    />
                                                    <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                        "Hết hạn: "
                                                        <Timestamp instant=ts mode=TimeMode::Absolute />
                                                    </Text>
                                                </div>
                                            }
                                            .into_any(),
                                            ModerationStatus::ViaGroup => view! {
                                                <StatusBadge
                                                    phase=Signal::stored(ActionPhase::Idle)
                                                    label=Signal::derive({
                                                        let group_ids = group_ids.clone();
                                                        move || {
                                                            let names: Vec<String> = group_ids
                                                                .iter()
                                                                .map(|gid| store.group_name(gid))
                                                                .collect();
                                                            format!("Có quyền qua nhóm ({})", names.join(", "))
                                                        }
                                                    })
                                                />
                                            }
                                            .into_any(),
                                            ModerationStatus::None => view! {
                                                <StatusBadge
                                                    phase=Signal::stored(ActionPhase::Idle)
                                                    label=Signal::stored("Chưa bổ nhiệm Moderator".to_string())
                                                />
                                            }
                                            .into_any(),
                                        }}
                                    </div>

                                    <div id="moderator-groups" class="vk-admin-groups-box">
                                        <Text role=TypeRole::Label>"Nhóm kiểm duyệt (chỉ đọc)"</Text>
                                        {if group_ids.is_empty() {
                                            view! {
                                                <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                    "Không thuộc nhóm kiểm duyệt nào. Quyền qua nhóm chỉ đọc tại đây."
                                                </Text>
                                            }
                                            .into_any()
                                        } else {
                                            let group_ids = group_ids.clone();
                                            view! {
                                                <ul class="vk-admin-chips" aria-label="Nhóm kiểm duyệt thuộc về">
                                                    {move || group_ids.iter().map(|gid| {
                                                        let label = store.group_name(gid);
                                                        view! {
                                                            <li>
                                                                <span class="vk-admin-pill" data-kind="mod-group">{label}</span>
                                                            </li>
                                                        }
                                                    }).collect_view()}
                                                </ul>
                                                <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                    "Thu hồi bổ nhiệm trực tiếp không gỡ thành viên khỏi nhóm."
                                                </Text>
                                            }
                                            .into_any()
                                        }}
                                    </div>

                                    {move || busy_mod.get().then(|| view! {
                                        <StatusBadge
                                            phase=Signal::stored(ActionPhase::Pending)
                                            label=Signal::stored("Đang gửi thay đổi quyền Moderator…".to_string())
                                        />
                                    })}

                                    <div id="moderator-notice">
                                        {move || mod_notice.get().map(|n| {
                                            if n.reconcile {
                                                view! {
                                                    <InlineNotice
                                                        tone=n.tone
                                                        message=n.message
                                                        action=RecoveryAction {
                                                            intent: RecoveryIntent::Reconcile,
                                                            label: "Đọc lại hồ sơ".into(),
                                                        }
                                                        on_recover=move |_| reload_profile(principal_id.get_untracked())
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

                                    <div class="vk-admin-actions">
                                        {if !has_appointment {
                                            view! {
                                                <Button
                                                    id="action-appoint"
                                                    variant=ButtonVariant::Tonal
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
                            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md>
                                <Stack gap=Space::S4>
                                    <div class="vk-admin-card-title">
                                        <span class="vk-admin-card-icon" data-kind="seat" aria-hidden="true">
                                            <Icon name=IconName::LockOutline />
                                        </span>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title id="profile-seat-title">
                                            "Ghế Admin"
                                        </Heading>
                                    </div>
                                    <Text role=TypeRole::Body tone=TextTone::Muted>
                                        "Ghế Admin cấp quyền đăng nhập và thao tác trên Vink Admin; độc lập với quyền Moderator. Mọi thay đổi ghế yêu cầu xác thực trong 5 phút gần nhất."
                                    </Text>

                                    <div class="vk-admin-status-row vk-admin-status-box" id="seat-status">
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
                                            {move || match store.seats.get() {
                                                Some(seats) => format!("Toàn Vink hiện có {} ghế Admin.", seats.len()),
                                                None => "Đang kiểm tra số ghế Admin…".to_string(),
                                            }}
                                        </Text>
                                    </div>

                                    {move || busy_seat.get().then(|| view! {
                                        <StatusBadge
                                            phase=Signal::stored(ActionPhase::Pending)
                                            label=Signal::stored("Đang gửi thay đổi ghế Admin…".to_string())
                                        />
                                    })}

                                    <div id="seat-notice">
                                        {move || seat_notice.get().map(|n| {
                                            if n.reconcile {
                                                view! {
                                                    <InlineNotice
                                                        tone=n.tone
                                                        message=n.message
                                                        action=RecoveryAction {
                                                            intent: RecoveryIntent::Reconcile,
                                                            label: "Đọc lại hồ sơ".into(),
                                                        }
                                                        on_recover=move |_| reload_profile(principal_id.get_untracked())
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

                                    <div class="vk-admin-actions">
                                        {move || {
                                            let seat_count = store.seats.with(|s| s.as_ref().map(Vec::len));
                                            if !has_seat {
                                                let label_add = format!("Cấp ghế Admin cho {name_add_seat}");
                                                view! {
                                                    <Button
                                                        id="action-add-seat"
                                                        variant=ButtonVariant::Tonal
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
                                            } else if seat_count == Some(1) && is_self {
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
                                                        on_press=move |_| {
                                                            navigate.with_value(|nav| {
                                                                nav(&format!("/thanh-vien/{target_last}/ghe-cuoi"), Default::default());
                                                            });
                                                        }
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
                        </div>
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
                    dialog_err.set(None);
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
                            if !busy.get_untracked() {
                                reason_err.set(None);
                                dialog_err.set(None);
                                dialog_action.set(None);
                            }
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
                    {move || dialog_err.get().map(|msg| view! {
                        <InlineNotice tone=Tone::Error message=msg />
                    })}
                    <Show when=move || show_term.get()>
                        <Select
                            id="member-action-term"
                            label="Thời hạn bổ nhiệm"
                            variant=SelectVariant::Underline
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
                        variant=FieldVariant::Underline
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
                    <p class="vk-admin-char-count" aria-live="off">
                        {move || format!("{}/{MAX_REASON} ký tự", reason.get().trim().chars().count())}
                    </p>
                </Stack>
            </Dialog>
        </section>
    }
}
