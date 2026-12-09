//! `/thanh-vien/:principal_id/ghe-cuoi`: dedicated multi-step flow for revoking the last
//! Admin seat (`Step::Consequence` -> `Step::Credentials` -> `Step::Code`), bound to the
//! active Staff session and current seat holder set.

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_patterns::{TimeMode, Timestamp};
use vink_ui::{
    ActionPhase, ActionState, Button, ButtonKind, ButtonVariant, Checkbox, FieldVariant, Heading,
    HeadingLevel, IconName, InlineNotice, LoadingIndicator, Radius, Space, Stack, StatusBadge,
    Surface, SurfaceTone, Text, TextArea, TextField, TextInput, TextKind, TextTone, Tone, TypeRole,
};

use super::MembersStore;
use super::state::{
    Blocked, FlowOwner, MAX_REASON, Step, SubjectReads, begin_subject_read, code_digits,
};
use crate::api::{self, Failure, MemberLookup};
use crate::reauth::Reauth;
use crate::session::Answer;

#[component]
pub fn LastSeatPage() -> impl IntoView {
    let store = MembersStore::get();
    let reauth = Reauth::get();
    let navigate = use_navigate();
    let params = use_params_map();
    let principal_id =
        Memo::new(move |_| params.with(|p| p.get("principal_id").unwrap_or_default()));

    let loading = RwSignal::new(true);
    let stale_basis = RwSignal::new(false);
    let uncertain = RwSignal::new(false);
    let notice = RwSignal::new(None::<(Tone, String)>);
    let reason_err = RwSignal::new(None::<String>);
    let confirm_err = RwSignal::new(None::<String>);
    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let credentials_err = RwSignal::new(None::<String>);
    let code = RwSignal::new(String::new());
    let code_err = RwSignal::new(None::<String>);
    let target_display = RwSignal::new(None::<String>);
    let reads = StoredValue::new(SubjectReads::new(Default::default()));

    Effect::new(move |_| {
        let pid = principal_id.get();
        // Every run fences the previous load, including one that ends early below.
        reads.update_value(SubjectReads::invalidate);
        loading.set(true);
        stale_basis.set(false);
        uncertain.set(false);
        notice.set(None);
        reason_err.set(None);
        confirm_err.set(None);
        credentials_err.set(None);
        code_err.set(None);
        username.set(String::new());
        password.set(String::new());
        code.set(String::new());
        store.flow.update(FlowOwner::close);

        if pid.is_empty() {
            loading.set(false);
            stale_basis.set(true);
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
        // A page left during an await answers `false` instead of touching disposed signals.
        let current = move || {
            reads
                .try_with_value(|r| r.accepts(&ticket))
                .unwrap_or(false)
                && store.session.scope().as_deref() == Some(ticket.scope.0.as_str())
                && principal_id.try_get_untracked().as_deref() == Some(ticket.scope.1.as_str())
        };
        let hint = store.hint_for(&pid);
        leptos::task::spawn_local(async move {
            let seats_res = api::list_admin_seats().await;
            if !current() {
                return;
            }
            let seats = match seats_res {
                Ok(seats) => seats,
                Err(err) => {
                    loading.set(false);
                    if err.ends_session() {
                        store.session.refused(&err);
                    } else {
                        stale_basis.set(true);
                        notice.set(Some((Tone::Error, err.message())));
                    }
                    return;
                }
            };
            store.seats.set(Some(seats.clone()));

            let member_res = api::find_member_by_id(&pid, hint.as_deref()).await;
            if !current() {
                return;
            }
            if let Ok(MemberLookup::Found(member)) = member_res {
                target_display.set(Some(member.display_name.clone()));
                store.sync_member(&member);
            }

            let viewer = store.session.principal();
            let valid_last_seat = viewer.as_deref() == Some(pid.as_str())
                && seats.len() == 1
                && seats[0].principal_id == pid;
            if valid_last_seat {
                if target_display.get_untracked().is_none() {
                    target_display.set(Some(seats[0].display_name.clone()));
                }
                store.flow.update(|owner| {
                    owner.open(&pid, scope.clone(), &seats);
                });
            } else {
                stale_basis.set(true);
                notice.set(Some((
                    Tone::Warning,
                    "Chỉ người đang giữ ghế Admin duy nhất mới có thể thực hiện thu hồi ghế cuối cho chính mình."
                        .into(),
                )));
            }
            loading.set(false);
        });
    });

    let target_name = Signal::derive(move || {
        target_display
            .get()
            .unwrap_or_else(|| "quản trị viên hiện tại".to_string())
    });

    let current_step = Signal::derive(move || {
        let id = principal_id.get();
        store
            .flow
            .with(|o| o.get().filter(|f| f.target == id).map(|f| f.step))
            .unwrap_or(Step::Consequence)
    });

    let busy = Signal::derive(move || {
        let id = principal_id.get();
        store
            .flow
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
        let id = principal_id.get();
        store.flow.with(|o| {
            o.get()
                .filter(|f| f.target == id)
                .map(|f| f.reason.clone())
                .unwrap_or_default()
        })
    });

    let understood_value = Signal::derive(move || {
        let id = principal_id.get();
        store.flow.with(|o| {
            o.get()
                .filter(|f| f.target == id)
                .is_some_and(|f| f.understood)
        })
    });

    let expires_value = Signal::derive(move || {
        let id = principal_id.get();
        store.flow.with(|o| {
            o.get()
                .filter(|f| f.target == id)
                .and_then(|f| f.challenge_expires_at.clone())
        })
    });

    let back_to_profile = Callback::new({
        let navigate = navigate.clone();
        move |()| {
            let pid = principal_id.get_untracked();
            store.flow.update(FlowOwner::close);
            username.set(String::new());
            password.set(String::new());
            code.set(String::new());
            if !pid.is_empty() {
                navigate(&format!("/thanh-vien/{pid}"), Default::default());
            } else {
                navigate("/thanh-vien", Default::default());
            }
        }
    });

    let reconcile_session = {
        let navigate = navigate.clone();
        move |_| {
            let pid = principal_id.get_untracked();
            let Some(scope) = store.session.scope() else {
                return;
            };
            let nav = navigate.clone();
            leptos::task::spawn_local(async move {
                match store.session.confirm_session_after_seat_change(true).await {
                    Ok(Answer::Ineligible | Answer::Anonymous) => {}
                    Ok(Answer::Active { .. }) => {
                        if loading.is_disposed() || store.session.scope().as_ref() != Some(&scope) {
                            return;
                        }
                        uncertain.set(false);
                        let seats_res = api::list_admin_seats().await;
                        if let Ok(seats) = seats_res {
                            store.seats.set(Some(seats));
                        }
                        notice.set(Some((
                            Tone::Info,
                            "Ghế Admin vẫn còn hiệu lực trên phiên hiện tại. Bạn có thể kiểm tra lại danh sách ghế."
                                .into(),
                        )));
                        if !pid.is_empty() {
                            nav(&format!("/thanh-vien/{pid}"), Default::default());
                        }
                    }
                    Err(err) => {
                        if !loading.is_disposed() {
                            notice.set(Some((Tone::Error, err.message())));
                        }
                    }
                }
            });
        }
    };

    let send_credentials = move || {
        let id = principal_id.get_untracked();
        let name = username.get_untracked().trim().to_owned();
        let secret = password.get_untracked();
        if name.is_empty() || secret.is_empty() {
            credentials_err.set(Some(
                "Nhập tên đăng nhập và mật khẩu để gửi mã xác nhận qua email.".into(),
            ));
            return;
        }
        let Some(scope) = store.session.scope() else {
            return;
        };
        credentials_err.set(None);
        notice.set(None);

        let mut ticket = None;
        store.flow.update(|o| {
            if let Some(f) = o.for_target(&id) {
                ticket = f.begin();
            }
        });
        let Some(ticket) = ticket else { return };

        leptos::task::spawn_local(async move {
            let reply = api::start_last_seat_reauth(&id, &name, &secret).await;
            if loading.is_disposed()
                || store.session.scope().as_ref() != Some(&scope)
                || principal_id.get_untracked() != id
            {
                return;
            }
            match reply {
                Ok(sent) => {
                    let mut applied = false;
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            applied = f.challenge_sent(ticket, sent.expires_at);
                        }
                    });
                    if applied {
                        password.set(String::new());
                        code.set(String::new());
                        code_err.set(None);
                        notice.set(Some((
                            Tone::Info,
                            "Đã gửi mã 6 chữ số tới email đã xác minh, gắn riêng cho phiên và ghế cuối này."
                                .into(),
                        )));
                        crate::focus_target("last-seat-code");
                    }
                }
                Err(Failure::Reauthenticate) => {
                    password.set(String::new());
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    let id_retry = id.clone();
                    reauth.request(Some(Callback::new(move |_| {
                        let Some(new_scope) = store.session.scope() else {
                            return;
                        };
                        store.flow.update(|o| {
                            if let Some(f) = o.for_target(&id_retry) {
                                f.restart_challenge(new_scope);
                            }
                        });
                        notice.set(Some((
                            Tone::Info,
                            "Đã xác thực lại cửa sổ 5 phút. Nhập lại thông tin để cấp challenge ghế cuối cho phiên mới."
                                .into(),
                        )));
                    })));
                }
                Err(err) if err.ends_session() => {
                    store.session.refused(&err);
                }
                Err(Failure::NotLastSeat) => {
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    stale_basis.set(true);
                    notice.set(Some((Tone::Warning, Failure::NotLastSeat.message())));
                }
                Err(Failure::InvalidCredentials) => {
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    credentials_err.set(Some(Failure::InvalidCredentials.message()));
                }
                Err(err) => {
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    notice.set(Some((Tone::Error, err.message())));
                }
            }
        });
    };

    let send_code = move || {
        let id = principal_id.get_untracked();
        let Some(digits) = code_digits(&code.get_untracked()) else {
            code_err.set(Some("Mã gồm 6 chữ số trong email.".into()));
            return;
        };
        code_err.set(None);
        notice.set(None);

        let Some(scope) = store.session.scope() else {
            return;
        };
        let session_ok = store.flow.with_untracked(|o| {
            o.get()
                .filter(|f| f.target == id)
                .is_some_and(|f| f.session_matches(Some(&scope)))
        });
        if !session_ok {
            store.flow.update(|o| {
                if let Some(f) = o.for_target(&id) {
                    f.restart_challenge(scope.clone());
                }
            });
            code.set(String::new());
            notice.set(Some((
                Tone::Warning,
                "Phiên quản trị đã thay đổi; challenge cũ không còn hiệu lực. Bắt đầu lại từ bước nhập mật khẩu."
                    .into(),
            )));
            return;
        }

        let (ticket, saved_reason) = {
            let mut out = (None, String::new());
            store.flow.update(|o| {
                if let Some(f) = o.for_target(&id) {
                    out = (f.begin(), f.reason.trim().to_string());
                }
            });
            out
        };
        let Some(ticket) = ticket else { return };

        leptos::task::spawn_local(async move {
            let seats_res = api::list_admin_seats().await;
            if loading.is_disposed()
                || store.session.scope().as_ref() != Some(&scope)
                || principal_id.get_untracked() != id
            {
                return;
            }
            let current_seats = match seats_res {
                Ok(seats) => seats,
                Err(err) => {
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    if err.ends_session() {
                        store.session.refused(&err);
                    } else {
                        notice.set(Some((Tone::Error, err.message())));
                    }
                    return;
                }
            };
            store.seats.set(Some(current_seats.clone()));

            let basis_ok = store.flow.with_untracked(|o| {
                o.get()
                    .filter(|f| f.target == id)
                    .is_some_and(|f| f.basis_holds(&current_seats))
            });
            if !basis_ok {
                store.flow.update(|o| {
                    if let Some(f) = o.for_target(&id) {
                        f.refused(ticket);
                    }
                });
                stale_basis.set(true);
                code.set(String::new());
                notice.set(Some((
                    Tone::Warning,
                    format!(
                        "Dữ liệu ghế Admin vừa thay đổi (hiện có {} ghế). Challenge thu hồi ghế cuối cũ đã bị chặn và chưa gửi lệnh thu hồi.",
                        current_seats.len()
                    ),
                )));
                return;
            }

            let del_reply = api::remove_admin_seat(&id, saved_reason, true, Some(digits)).await;
            if loading.is_disposed()
                || store.session.scope().as_ref() != Some(&scope)
                || principal_id.get_untracked() != id
            {
                return;
            }
            match del_reply {
                Ok(()) => {
                    let mut applied = false;
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            applied = f.finish(ticket);
                        }
                    });
                    if applied {
                        code.set(String::new());
                        store.flow.update(FlowOwner::close);
                        match store.session.confirm_session_after_seat_change(true).await {
                            Ok(Answer::Ineligible | Answer::Anonymous) => {}
                            Ok(Answer::Active { .. }) => {
                                if !loading.is_disposed() {
                                    stale_basis.set(true);
                                    notice.set(Some((
                                        Tone::Warning,
                                        "Đã gửi lệnh thu hồi nhưng phiên vẫn báo còn hiệu lực; hãy đọc lại danh sách ghế."
                                            .into(),
                                    )));
                                }
                            }
                            Err(err) => {
                                if !loading.is_disposed() {
                                    uncertain.set(true);
                                    notice.set(Some((Tone::Warning, err.message())));
                                }
                            }
                        }
                    }
                }
                Err(Failure::CodeRejected) => {
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    code_err.set(Some(Failure::CodeRejected.message()));
                }
                Err(Failure::Reauthenticate) => {
                    code.set(String::new());
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    let id_retry = id.clone();
                    reauth.request(Some(Callback::new(move |_| {
                        let Some(new_scope) = store.session.scope() else {
                            return;
                        };
                        store.flow.update(|o| {
                            if let Some(f) = o.for_target(&id_retry) {
                                f.restart_challenge(new_scope);
                            }
                        });
                        notice.set(Some((
                            Tone::Info,
                            "Đã xác thực lại cửa sổ 5 phút. Xác thực mật khẩu để cấp challenge ghế cuối cho phiên mới."
                                .into(),
                        )));
                    })));
                }
                Err(Failure::ChallengeClosed) => {
                    let fresh_scope = store.session.scope().unwrap_or(scope);
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.restart_challenge(fresh_scope);
                        }
                    });
                    code.set(String::new());
                    notice.set(Some((
                        Tone::Warning,
                        "Challenge ghế cuối đã hết hạn hoặc đã được dùng; challenge cũ không thể dùng để hoàn tất. Xác thực lại từ bước mật khẩu."
                            .into(),
                    )));
                }
                Err(err @ (Failure::NotLastSeat | Failure::LastSeatConfirmationRequired)) => {
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    stale_basis.set(true);
                    code.set(String::new());
                    notice.set(Some((Tone::Warning, err.message())));
                }
                Err(err) if err.ends_session() => {
                    store.session.refused(&err);
                }
                Err(err) if err.write_outcome_uncertain() => {
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    uncertain.set(true);
                    notice.set(Some((
                        Tone::Warning,
                        "Chưa rõ lệnh thu hồi ghế cuối đã được lưu hay chưa. Hãy kiểm tra lại phiên và danh sách ghế thay vì gửi lại."
                            .into(),
                    )));
                }
                Err(err) => {
                    store.flow.update(|o| {
                        if let Some(f) = o.for_target(&id) {
                            f.refused(ticket);
                        }
                    });
                    notice.set(Some((Tone::Error, err.message())));
                }
            }
        });
    };

    view! {
        <section id="last-seat-page" class="vk-admin-page" aria-labelledby="last-seat-heading">
            <div id="last-seat-back" class="vk-admin-backbar">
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
                    on_press=back_to_profile
                >"Hủy, giữ ghế"</Button>
            </div>

            <header class="vk-admin-page__header">
                <div id="last-seat-heading" class="vk-admin-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1 id="admin-page-title">
                        // Only the sole seat holder reaches this page for their own seat (R2 03).
                        "Thu hồi ghế Admin cuối cùng của bạn"
                    </Heading>
                </div>
                <Text role=TypeRole::Body tone=TextTone::Muted>
                    "Quy trình riêng nhiều bước cho ghế Admin duy nhất. Hủy, đổi người, hết phiên hoặc thay đổi danh sách ghế đều làm mất hiệu lực challenge cũ."
                </Text>
            </header>

            <ol id="last-seat-steps" class="vk-admin-steps" aria-label="Các bước thu hồi ghế cuối">
                {[(1usize, "Hậu quả và lý do"), (2, "Mật khẩu"), (3, "Mã email")]
                    .into_iter()
                    .map(|(n, label)| {
                        let is_current = move || current_step.get().number() == n;
                        let is_done = move || current_step.get().number() > n;
                        view! {
                            <li
                                class="vk-admin-step"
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
                                <span class="vk-admin-step__number" aria-hidden="true">{n}</span>
                                <span class="vk-admin-step__label">
                                    <span class="vk-ui-visually-hidden">{format!("Bước {n}: ")}</span>
                                    {label}
                                </span>
                            </li>
                        }
                    })
                    .collect_view()}
            </ol>

            <div id="last-seat-notice">
                {move || notice.get().map(|(tone, message)| view! {
                    <InlineNotice tone=tone message=message />
                })}
            </div>

            {move || busy.get().then(|| view! {
                <StatusBadge
                    phase=Signal::stored(ActionPhase::Pending)
                    label=Signal::stored("Đang xác minh yêu cầu ghế cuối…".to_string())
                />
            })}

            <Show when=move || uncertain.get()>
                <div class="vk-admin-actions">
                    <Button
                        id="last-seat-reconcile"
                        variant=ButtonVariant::Filled
                        on_press=reconcile_session.clone()
                    >"Kiểm tra lại phiên và ghế"</Button>
                </div>
            </Show>

            <Show when=move || stale_basis.get()>
                <div class="vk-admin-actions">
                    <Button
                        id="last-seat-stale-back"
                        variant=ButtonVariant::Filled
                        on_press=back_to_profile
                    >"Về hồ sơ (đọc lại danh sách ghế)"</Button>
                </div>
            </Show>

            <Show
                when=move || !loading.get() && !stale_basis.get() && !uncertain.get()
                fallback=move || view! {
                    <Show when=move || loading.get()>
                        <div class="vk-admin-loading" role="status">
                            <LoadingIndicator />
                            <Text role=TypeRole::Body>"Đang xác minh danh sách ghế Admin hiện hành…"</Text>
                        </div>
                    </Show>
                }
            >
                <div class="vk-admin-last-seat-layout">
                <div id="last-seat-panel">
                    {move || match current_step.get() {
                        Step::Consequence => {
                            view! {
                                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md>
                                    <Stack gap=Space::S4>
                                        <Heading level=HeadingLevel::H2 role=TypeRole::Title>
                                            "Bước 1 · Xác nhận hậu quả và nhập lý do"
                                        </Heading>
                                        <InlineNotice
                                            tone=Tone::Error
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
                                                    <code class="vk-admin-code">"vink-app admin add"</code>
                                                    "."
                                                </Text>
                                                <Text role=TypeRole::Caption tone=TextTone::Muted>
                                                    "Tiếp theo cần xác thực tên đăng nhập, mật khẩu và mã email riêng gắn đúng phiên và đúng ghế cuối này."
                                                </Text>
                                            </Stack>
                                        </Surface>

                                        <TextArea
                                            id="last-seat-reason"
                                            label="Lý do thu hồi ghế cuối"
                                            variant=FieldVariant::Underline
                                            value=reason_value
                                            required=true
                                            rows=3
                                            help="Bắt buộc, một dòng, tối đa 200 ký tự; được ghi vào nhật ký quản trị."
                                            error=reason_err
                                            on_input=move |input: TextInput| {
                                                let id = principal_id.get_untracked();
                                                store.flow.update(|o| {
                                                    if let Some(f) = o.for_target(&id) {
                                                        f.reason = input.value;
                                                    }
                                                });
                                                if reason_err.get_untracked().is_some() {
                                                    reason_err.set(None);
                                                }
                                            }
                                        />
                                        <p class="vk-admin-char-count" aria-live="off">
                                            {move || format!("{}/{MAX_REASON} ký tự", reason_value.get().trim().chars().count())}
                                        </p>

                                        <Checkbox
                                            id="last-seat-confirm"
                                            label="Tôi hiểu hệ thống sẽ còn 0 ghế Admin, tôi sẽ mất quyền Staff ngay và chỉ người vận hành chạy vink-app admin add mới phục hồi được."
                                            checked=understood_value
                                            error=confirm_err
                                            on_change=move |checked| {
                                                let id = principal_id.get_untracked();
                                                store.flow.update(|o| {
                                                    if let Some(f) = o.for_target(&id) {
                                                        f.understood = checked;
                                                    }
                                                });
                                                if confirm_err.get_untracked().is_some() {
                                                    confirm_err.set(None);
                                                }
                                            }
                                        />

                                        <div class="vk-admin-actions">
                                            <Button
                                                id="last-seat-step1-next"
                                                variant=ButtonVariant::Tonal
                                                on_press=move |_| {
                                                    let id = principal_id.get_untracked();
                                                    let mut res = Ok(());
                                                    store.flow.update(|o| {
                                                        if let Some(f) = o.for_target(&id) {
                                                            res = f.proceed();
                                                        }
                                                    });
                                                    match res {
                                                        Ok(()) => {
                                                            reason_err.set(None);
                                                            confirm_err.set(None);
                                                            notice.set(None);
                                                            crate::focus_target("last-seat-username");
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
                                                on_press=back_to_profile
                                            >"Hủy, giữ ghế"</Button>
                                        </div>
                                    </Stack>
                                </Surface>
                            }
                            .into_any()
                        }

                        Step::Credentials => view! {
                            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md>
                                <Stack gap=Space::S4>
                                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>
                                        "Bước 2 · Nhập mật khẩu để cấp challenge riêng"
                                    </Heading>
                                    <dl class="vk-admin-facts">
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
                                            send_credentials();
                                        }
                                    >
                                        <Stack gap=Space::S4>
                                            {move || credentials_err.get().map(|msg| view! {
                                                <InlineNotice tone=Tone::Error message=msg />
                                            })}
                                            <TextField
                                                id="last-seat-username"
                                                label="Tên đăng nhập"
                                                variant=FieldVariant::Underline
                                                autocomplete="username"
                                                required=true
                                                leading=IconName::Person
                                                value=username
                                                on_input=move |input: TextInput| {
                                                    username.set(input.value);
                                                    if credentials_err.get_untracked().is_some() {
                                                        credentials_err.set(None);
                                                    }
                                                }
                                            />
                                            <TextField
                                                id="last-seat-password"
                                                label="Mật khẩu tài khoản quản trị"
                                                variant=FieldVariant::Underline
                                                kind=TextKind::Password
                                                reveal_password=true
                                                autocomplete="current-password"
                                                required=true
                                                leading=IconName::Key
                                                value=password
                                                on_input=move |input: TextInput| {
                                                    password.set(input.value);
                                                    if credentials_err.get_untracked().is_some() {
                                                        credentials_err.set(None);
                                                    }
                                                }
                                            />
                                            <div class="vk-admin-actions">
                                                <Button
                                                    id="last-seat-password-submit"
                                                    kind=ButtonKind::Submit
                                                    variant=ButtonVariant::Filled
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
                                                        let id = principal_id.get_untracked();
                                                        username.set(String::new());
                                                        password.set(String::new());
                                                        credentials_err.set(None);
                                                        store.flow.update(|o| {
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
                            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Md>
                                <Stack gap=Space::S4>
                                    <Heading level=HeadingLevel::H2 role=TypeRole::Title>
                                        "Bước 3 · Nhập mã email để hoàn tất thu hồi ghế cuối"
                                    </Heading>
                                    <dl class="vk-admin-facts">
                                        <dt>"Lý do"</dt>
                                        <dd>{move || reason_value.get()}</dd>
                                        <dt>"Hậu quả"</dt>
                                        <dd>"Còn 0 ghế Admin · mất quyền Staff · phục hồi bằng vink-app admin add"</dd>
                                        {move || expires_value.get().map(|exp| view! {
                                            <dt>"Mã hết hạn lúc"</dt>
                                            <dd><Timestamp instant=exp mode=TimeMode::Absolute /></dd>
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
                                                variant=FieldVariant::Underline
                                                autocomplete="one-time-code"
                                                required=true
                                                max_length=12
                                                leading=IconName::Mail
                                                value=code
                                                error=code_err
                                                on_input=move |input: TextInput| {
                                                    code.set(input.value);
                                                    if code_err.get_untracked().is_some() {
                                                        code_err.set(None);
                                                    }
                                                }
                                            />
                                            <div class="vk-admin-actions">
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
                                                        let id = principal_id.get_untracked();
                                                        let Some(scope) = store.session.scope() else {
                                                            return;
                                                        };
                                                        store.flow.update(|o| {
                                                            if let Some(f) = o.for_target(&id) {
                                                                f.restart_challenge(scope);
                                                            }
                                                        });
                                                        code.set(String::new());
                                                        code_err.set(None);
                                                    }
                                                >"Nhập lại mật khẩu"</Button>
                                            </div>
                                        </Stack>
                                    </form>
                                </Stack>
                            </Surface>
                        }
                        .into_any(),
                    }}
                </div>
                <aside id="last-seat-binding" class="vk-admin-binding" aria-labelledby="last-seat-binding-title">
                    <Heading level=HeadingLevel::H2 role=TypeRole::Label id="last-seat-binding-title">
                        "Thao tác gắn với"
                    </Heading>
                    <dl class="vk-admin-binding__facts">
                        <dt>"Người thực hiện"</dt>
                        <dd>{move || target_name.get()}</dd>
                        <dt>"Ghế bị thu hồi"</dt>
                        <dd>{move || format!("Ghế Admin của {}", target_name.get())}</dd>
                        <dt>"Mã định danh"</dt>
                        <dd><code class="vk-admin-code">{move || principal_id.get()}</code></dd>
                        <dt>"Ghế hiện hành"</dt>
                        <dd>"1 ghế Admin (duy nhất)"</dd>
                    </dl>
                </aside>
                </div>
            </Show>
        </section>
    }
}
