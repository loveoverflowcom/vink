use super::super::SessionRetry;
use super::*;
use crate::contract::{DeletionMethod, DeletionProof, DeletionStage};
use vink_ui::{Dialog, DismissPolicy};

const DIALOG_TITLE: &str = "account-deletion-dialog-title";

fn has_deletion_session(standing: &crate::session::Standing) -> bool {
    matches!(
        standing,
        crate::session::Standing::Active(_)
            | crate::session::Standing::NeedsPrincipal
            | crate::session::Standing::Suspended
    )
}

fn deletion_invalid_credentials_message(needs_email: bool) -> &'static str {
    if needs_email {
        "Email hoặc mật khẩu không đúng."
    } else {
        "Mật khẩu chưa đúng."
    }
}

fn deletion_result_message(stage: Option<DeletionStage>, not_found: bool) -> &'static str {
    match stage {
        Some(DeletionStage::Deleted) => "Tài khoản đã được xóa vĩnh viễn.",
        Some(DeletionStage::Accepted) => {
            "Yêu cầu đã được tiếp nhận. Bạn đã đăng xuất và Vink đang dọn dữ liệu."
        }
        None if not_found => "Vink chưa tìm thấy yêu cầu xóa này.",
        None => "Chưa nhận được kết quả xóa tài khoản.",
    }
}

fn deletion_finished(stage: Option<DeletionStage>) -> bool {
    stage == Some(DeletionStage::Deleted)
}

// Owned by the page, never the epoch-scoped form. Only the operation ID survives a switch.
enum DeletionAttempt {
    Idle,
    Sending { epoch: u64, id: String },
    Lookup(String),
}

impl DeletionAttempt {
    fn interrupted(&self, current: u64) -> bool {
        matches!(self, Self::Sending { epoch, .. } if *epoch != current)
    }

    fn lookup_id(&self, current: u64) -> Option<&str> {
        match self {
            Self::Sending { epoch, id } if *epoch != current => Some(id),
            Self::Lookup(id) => Some(id),
            _ => None,
        }
    }

    // Called only for a ticket still owned by the submitting form.
    fn finish(&mut self, result: &Result<Reply, AuthError>) {
        if let Self::Sending { id, .. } = self {
            *self = match result {
                Ok(Reply::Deletion(_)) => Self::Lookup(std::mem::take(id)),
                Err(error) if error.uncertain() => Self::Lookup(std::mem::take(id)),
                _ => Self::Idle,
            };
        }
    }
}

#[component]
pub(in crate::account) fn AccountDeletion() -> impl IntoView {
    let session = Session::current();
    let now = use_clock();
    let open = RwSignal::new(false);
    let attempt = RwSignal::new(DeletionAttempt::Idle);
    let receipt = Memo::new(move |_| {
        attempt.with(|state| state.lookup_id(session.epoch.get()).map(str::to_owned))
    });
    let stage = RwSignal::<Option<DeletionStage>>::new(None);
    let error = RwSignal::<Option<AuthError>>::new(None);
    let session_expired_midway = RwSignal::new(false);
    let was_signed_in = RwSignal::new(false);
    Effect::new(move |_| {
        if stage.with(Option::is_some)
            && matches!(
                session.standing.get(),
                crate::session::Standing::Active(_) | crate::session::Standing::NeedsPrincipal
            )
        {
            attempt.set(DeletionAttempt::Idle);
            stage.set(None);
            open.set(false);
            error.set(None);
            session_expired_midway.set(false);
            was_signed_in.set(false);
        }
    });
    Effect::new(move |_| {
        let standing = session.standing.get();
        if open.get() && receipt.with(Option::is_none) {
            if has_deletion_session(&standing) {
                session_expired_midway.set(false);
                was_signed_in.set(true);
            } else if was_signed_in.get_untracked()
                && standing == crate::session::Standing::Anonymous
            {
                session_expired_midway.set(true);
                was_signed_in.set(false);
            }
        }
    });
    let available = move || {
        !matches!(
            session.standing.get(),
            crate::session::Standing::Unknown | crate::session::Standing::Unavailable
        )
    };
    let idle = Signal::derive(move || {
        if session.auth.with(|gate| gate.active().is_some()) {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    });
    let showing = Memo::new(move |_| {
        open.get()
            && receipt.with(Option::is_none)
            && session.standing.get() != crate::session::Standing::Unavailable
    });
    let close = move || {
        open.set(false);
        error.set(None);
        session_expired_midway.set(false);
        was_signed_in.set(false);
    };
    // A lookup can miss a pending operation or one owned by another session.
    let not_found = Memo::new(move |_| {
        stage.with(Option::is_none) && error.get() == Some(AuthError::ChallengeClosed)
    });
    #[cfg(feature = "browser")]
    Effect::new(move |_| {
        if receipt.with(Option::is_some) {
            stage.track();
            // The rest of the page is inert until Dialog has actually closed.
            request_animation_frame(move || {
                if receipt.try_with_untracked(Option::is_some) == Some(true) {
                    focus("account-deletion-result");
                }
            });
        }
    });
    let status_action = session.action(Operation::DeletionStatus, now);
    let check = move || {
        let Some(id) = receipt.get_untracked() else {
            return;
        };
        session.dispatch_on_start(
            session.epoch.get_untracked(),
            Command::DeletionStatus(id.clone()),
            move || attempt.set(DeletionAttempt::Lookup(id)),
            move |result| match result {
                Ok(Reply::Deletion(next)) => {
                    let _ = stage.try_set(Some(next));
                    let _ = error.try_set(None);
                }
                Err(failure) => {
                    let _ = error.try_set(Some(failure));
                }
                _ => {}
            },
        );
    };
    // A switch fences the confirmation, even A → B → A. Reconcile once after the
    // write drains and the new session is confirmed. A 409 leaves retries to the user.
    Effect::new(move |_| {
        if attempt.with(|state| state.interrupted(session.epoch.get()))
            && available()
            && status_action.with(ActionState::is_enabled)
        {
            check();
        }
    });
    view! {
        <div class="vk-account-setting">
            <Show when=move || available() && receipt.with(Option::is_none)>
                <Button id="open-account-deletion" variant=ButtonVariant::Tonal state=idle
                    leading=IconName::Warning has_popup="dialog"
                    on_press=move |_| {
                        error.set(None);
                        session_expired_midway.set(false);
                        was_signed_in.set(has_deletion_session(&session.standing.get_untracked()));
                        open.set(true);
                    }>
                    "Xóa tài khoản"
                </Button>
            </Show>
            <Show when=move || !showing.get()>
                <SessionRetry />
            </Show>
            // An outside click must not drop a typed password or code.
            <Dialog id="account-deletion-dialog" open=showing title="Xóa vĩnh viễn tài khoản" focus_title=true
                context=Signal::stored("Tác phẩm và bản nháp sẽ bị xóa. Bạn sẽ đăng xuất trên mọi thiết bị. Không thể khôi phục.".to_owned())
                dismiss=DismissPolicy::EscapeOnly
                block_dismiss=Signal::derive(move || !idle.with(ActionState::is_enabled))
                on_dismiss=move |_| close()
                actions=move || view! {
                    <Button id="cancel-account-deletion" variant=ButtonVariant::Tonal state=idle
                        on_press=move |_| close()>"Hủy"</Button>
                }>
                <Show when=move || showing.get()>
                    <SessionRetry />
                </Show>
                {move || {
                    let epoch = session.epoch.get();
                    (available() && showing.get()).then(|| view! {
                        <DeletionForm epoch now attempt stage error session_expired_midway />
                    })
                }}
            </Dialog>
            <Show when=move || receipt.with(Option::is_some)>
                <div class="vk-account-form">
                    <p id="account-deletion-result" role="status" tabindex="-1">
                        {move || deletion_result_message(stage.get(), not_found.get())}
                    </p>
                    <Show when=move || !deletion_finished(stage.get())>
                        {move || error.get().filter(|_| !not_found.get()).map(|failure| view! {
                            <p class="vk-account-error" role="alert">{failure.message()}</p>
                        })}
                        <Button id="check-account-deletion" variant=ButtonVariant::Tonal state=status_action
                            on_press=move |_| check()>"Kiểm tra kết quả"</Button>
                        <Show when=move || not_found.get()>
                            <Button id="restart-account-deletion" variant=ButtonVariant::Text state=idle
                                on_press=move |_| {
                                    close();
                                    attempt.set(DeletionAttempt::Idle);
                                    #[cfg(feature = "browser")]
                                    request_animation_frame(move || {
                                        if open.try_get_untracked() == Some(false) {
                                            focus("open-account-deletion");
                                        }
                                    });
                                }>"Bắt đầu lại"</Button>
                        </Show>
                    </Show>
                </div>
            </Show>
        </div>
    }
}

#[component]
fn DeletionForm(
    epoch: u64,
    now: ReadSignal<Millis>,
    attempt: RwSignal<DeletionAttempt>,
    stage: RwSignal<Option<DeletionStage>>,
    error: RwSignal<Option<AuthError>>,
    session_expired_midway: RwSignal<bool>,
) -> impl IntoView {
    let session = Session::current();
    let email_mode = RwSignal::new(false);
    let challenge = RwSignal::<Option<String>>::new(None);
    let remembered_email = RwSignal::new(String::new());
    let identifier = InputValue::new();
    let identifier_error = RwSignal::new(None::<LoginIdentifierError>);
    let password = InputValue::new();
    let email = InputValue::new();
    let code = InputValue::new();
    // An ordinary focus refresh checks the cookie too, but does not invalidate input.
    let needs_check = Memo::new(move |_| session.auth.with(|gate| gate.needs_check()));
    let mode = Signal::derive(move || {
        if needs_check.get() {
            FieldMode::Disabled
        } else {
            FieldMode::Editable
        }
    });
    Effect::new(move |_| {
        if needs_check.get() {
            password.clear();
            code.clear();
        }
    });
    let confirm_action = session.action(Operation::ConfirmDeletion, now);
    let challenge_action = session.action(Operation::DeletionChallenge, now);
    let needs_email = Memo::new(move |_| {
        !has_deletion_session(&session.standing.get()) || session_expired_midway.get()
    });
    let idle = Signal::derive(move || {
        if needs_check.get() || session.auth.with(|gate| gate.active().is_some()) {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    });
    let focused_expired = StoredValue::new(false);
    Effect::new(move |_| {
        if session_expired_midway.get() && !email_mode.get() {
            if !focused_expired.get_value() {
                focused_expired.set_value(true);
                identifier.focus_on_mount(true);
            }
        } else if !focused_expired.get_value() {
            // The session can change under an open popup and replace the focused field.
            focus(DIALOG_TITLE);
        }
    });
    let confirm = move |method: DeletionMethod, sent_without_email: bool| {
        let Some(id) = operation_id() else {
            error.set(Some(AuthError::Network));
            return;
        };
        session.dispatch_on_start(
            epoch,
            Command::ConfirmDeletion(DeletionProof {
                operation_id: id.clone(),
                method,
            }),
            move || {
                error.set(None);
                attempt.set(DeletionAttempt::Sending { epoch, id });
            },
            move |result| {
                let _ = attempt.try_update(|state| state.finish(&result));
                match result {
                    Ok(Reply::Deletion(next)) => {
                        let _ = session_expired_midway.try_set(false);
                        let _ = stage.try_set(Some(next));
                        let _ = error.try_set(None);
                    }
                    Err(failure) if failure.uncertain() => {
                        let _ = session_expired_midway.try_set(false);
                        let _ = error.try_set(None);
                    }
                    Err(reason @ (AuthError::InvalidEmail | AuthError::Unauthenticated))
                        if sent_without_email =>
                    {
                        let _ = error.try_set(None);
                        let _ = session_expired_midway.try_set(true);
                        // The auth lane already rereads the session after a 401.
                        if reason == AuthError::InvalidEmail {
                            session.refresh();
                        }
                    }
                    Err(failure) => {
                        if failure == AuthError::InvalidCredentials {
                            password.focus();
                        }
                        let _ = error.try_set(Some(failure));
                    }
                    _ => {}
                }
            },
        );
    };
    let send = move || {
        let Some(value) = email.read() else { return };
        if !value.contains('@') {
            error.set(Some(AuthError::InvalidEmail));
            email.focus();
            return;
        }
        session.dispatch(
            epoch,
            Command::StartDeletion(value.trim().into()),
            move |result| match result {
                Ok(Reply::DeletionChallenge(id)) => {
                    let _ = error.try_set(None);
                    let _ = challenge.try_set(Some(id));
                }
                Err(failure) => {
                    let _ = error.try_set(Some(failure));
                }
                _ => {}
            },
        );
    };
    let switch_method = move |use_email| {
        if email_mode.get_untracked() == use_email {
            return;
        }
        // Do not restore an older address after someone edits or clears it.
        let source = if use_email { identifier } else { email };
        if let Some(node) = source.node.get_untracked() {
            let raw = node.value();
            let trimmed = raw.trim();
            remembered_email.set(if valid_email(trimmed) {
                trimmed.to_owned()
            } else {
                String::new()
            });
        }
        error.set(None);
        identifier_error.set(None);
        identifier.reset();
        password.clear();
        email.reset();
        code.clear();
        email_mode.set(use_email);
    };
    let password_error = Signal::derive(move || {
        if password.blocked.get() {
            return Some("Bộ gõ chưa xác nhận nội dung. Hãy gõ lại ký tự cuối rồi gửi lại.".into());
        }
        if password.missing.get() {
            return Some("Hãy nhập mật khẩu.".to_owned());
        }
        error.with(|e| match e {
            Some(AuthError::InvalidCredentials) if !needs_email.get() => {
                Some(deletion_invalid_credentials_message(false).to_owned())
            }
            Some(err) if secret_error(err) => Some(err.message()),
            _ => None,
        })
    });
    let identifier_field_error = Signal::derive(move || {
        if identifier.blocked.get() {
            return Some("Bộ gõ chưa xác nhận nội dung. Hãy gõ lại ký tự cuối rồi gửi lại.".into());
        }
        if let Some(problem) = identifier_error.get() {
            return Some(problem.message().to_owned());
        }
        error.with(|err| {
            matches!(err, Some(AuthError::InvalidEmail))
                .then(|| LoginIdentifierError::InvalidEmail.message().to_owned())
        })
    });
    view! {
        <div id="delete-account-form" class="vk-account-form">
            <div class="vk-account-actions vk-deletion-methods">
                <Button id="account-delete-with-password" variant=ButtonVariant::Text state=idle
                    on_press=move |_| switch_method(false)>"Dùng mật khẩu"</Button>
                <Button id="account-delete-with-email" variant=ButtonVariant::Text state=idle
                    on_press=move |_| switch_method(true)>"Dùng mã email"</Button>
            </div>
            {move || if !email_mode.get() {
                let require_email = needs_email.get();
                let initial_identifier = Signal::stored(remembered_email.get_untracked());
                view! {
                    <form class="vk-account-form" method="post" novalidate on:submit=move |event| {
                        event.prevent_default();
                        error.set(None);
                        identifier_error.set(None);
                        let require_email = needs_email.get_untracked();
                        if require_email {
                            let Some(raw_identifier) = identifier.read() else { return; };
                            let Some(value) = password.read() else { return; };
                            let no_secret = value.is_empty();
                            password.missing.set(no_secret);
                            let parsed = match parse_login_identifier(&raw_identifier) {
                                Ok(parsed) => parsed,
                                Err(problem) => {
                                    identifier_error.set(Some(problem));
                                    identifier.focus();
                                    return;
                                }
                            };
                            if no_secret {
                                password.focus();
                                return;
                            }
                            let (email_value, username_value) = parsed.into_deletion_pair();
                            password.clear();
                            confirm(
                                DeletionMethod::Password {
                                    email: email_value,
                                    username: username_value,
                                    password: value,
                                },
                                false,
                            );
                        } else {
                            let Some(value) = password.read() else { return; };
                            let no_secret = value.is_empty();
                            password.missing.set(no_secret);
                            if no_secret {
                                password.focus();
                                return;
                            }
                            password.clear();
                            confirm(
                                DeletionMethod::Password {
                                    email: None,
                                    username: None,
                                    password: value,
                                },
                                true,
                            );
                        }
                    }>
                        {move || session_expired_midway.get().then(|| view! {
                            <p id="account-delete-session-expired" class="vk-account-error" role="alert">
                                "Phiên đã hết. Nhập thêm email để tiếp tục."
                            </p>
                        })}
                        {require_email.then(|| view! {
                            <TextField
                                id="account-delete-password-email"
                                name="email"
                                label="Email"
                                leading=IconName::Mail
                                kind=TextKind::Text
                                inputmode="email"
                                autocomplete="username"
                                autocapitalize="none"
                                autocorrect="off"
                                spellcheck="false"
                                variant=FieldVariant::Underline mode=mode
                                required=true
                                input_ref=identifier.node
                                value=initial_identifier
                                on_input=Callback::new(move |input: TextInput| {
                                    let committed = !input.composing;
                                    identifier.record_edit(input);
                                    if committed {
                                        identifier_error.set(None);
                                        if error.with_untracked(|err| {
                                            matches!(
                                                err,
                                                Some(AuthError::InvalidEmail | AuthError::InvalidCredentials)
                                            )
                                        }) {
                                            error.set(None);
                                        }
                                    }
                                })
                                error=identifier_field_error
                            />
                        })}
                        <TextField
                            id="account-delete-password"
                            name="password"
                            label="Mật khẩu"
                            leading=IconName::LockOutline
                            kind=TextKind::Password
                            autocomplete="current-password"
                            variant=FieldVariant::Underline mode=mode
                            reveal_password=true
                            required=true
                            input_ref=password.node
                            value=empty_value()
                            on_input=password.edit_error(error, |error| {
                                secret_error(error) || *error == AuthError::InvalidCredentials
                            })
                            error=password_error
                        />
                        <Button id="confirm-account-deletion-password" variant=ButtonVariant::Danger kind=ButtonKind::Submit
                            state=confirm_action>"Xóa vĩnh viễn"</Button>
                    </form>
                }.into_any()
            } else if let Some(challenge_id) = challenge.get() {
                code.focus_on_mount(true);
                view! {
                    <form class="vk-account-form" method="post" on:submit=move |event| {
                        event.prevent_default();
                        if let Some(value) = code_value(code, error) {
                            confirm(
                                DeletionMethod::EmailCode {
                                    challenge_id: challenge_id.clone(),
                                    code: value,
                                },
                                false,
                            );
                        }
                    }>
                        <p role="status">"Nếu email đã được xác minh trên tài khoản, Vink sẽ gửi mã đến địa chỉ đó."</p>
                        <TextField id="account-delete-code" name="code" label="Mã 6 chữ số" required=true
                            autocomplete="one-time-code" variant=FieldVariant::Underline mode=mode
                            input_ref=code.node value=empty_value() on_input=code.edit()
                            error=field_error(code, error, |e| matches!(e, AuthError::CodeRejected | AuthError::InvalidCode)) />
                        <div class="vk-account-actions">
                            <Button id="confirm-account-deletion-code" variant=ButtonVariant::Danger kind=ButtonKind::Submit
                                state=confirm_action>"Xóa vĩnh viễn"</Button>
                            <Button variant=ButtonVariant::Text state=idle on_press=move |_| {
                                code.clear(); error.set(None); challenge.set(None);
                            }>"Xin mã mới"</Button>
                        </div>
                    </form>
                }.into_any()
            } else {
                let initial_email = Signal::stored(remembered_email.get_untracked());
                view! {
                    <form class="vk-account-form" method="post" on:submit=move |event| { event.prevent_default(); send(); }>
                        <TextField id="account-delete-email" name="email" label="Email đã xác minh"
                            leading=IconName::Mail
                            kind=TextKind::Email required=true autocomplete="email" max_length=254
                            variant=FieldVariant::Underline mode=mode input_ref=email.node value=initial_email
                            on_input=email.edit() error=field_error(email, error, |e| *e == AuthError::InvalidEmail) />
                        <Button id="send-account-deletion-code" variant=ButtonVariant::Tonal kind=ButtonKind::Submit
                            state=challenge_action>"Gửi mã xác minh"</Button>
                    </form>
                }.into_any()
            }}
            {move || error.get().map(|failure| {
                let is_password_mode = !email_mode.get();
                let require_email = needs_email.get();
                if is_password_mode && failure == AuthError::InvalidCredentials {
                    let message = deletion_invalid_credentials_message(require_email);
                    if require_email {
                        view! { <p class="vk-account-error" role="alert">{message}</p> }.into_any()
                    } else {
                        view! { <p class="vk-ui-visually-hidden" role="alert">{message}</p> }.into_any()
                    }
                } else {
                    view! {
                        <p class="vk-account-error" role="alert">{action_error(Operation::ConfirmDeletion, &failure)}</p>
                    }.into_any()
                }
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::CurrentAccount;
    use crate::session::Standing;

    #[test]
    fn deletion_switch_recovers_only_an_admitted_attempt_across_epochs() {
        let mut attempt = DeletionAttempt::Idle;
        assert!(attempt.lookup_id(1).is_none());
        attempt = DeletionAttempt::Sending {
            epoch: 1,
            id: "first".into(),
        };
        assert!(attempt.lookup_id(1).is_none());
        for epoch in [2, 3] {
            assert!(attempt.interrupted(epoch));
            assert!(attempt.lookup_id(epoch) == Some("first"));
        }
        attempt = DeletionAttempt::Lookup("first".into());
        assert!(!attempt.interrupted(3));
        assert!(attempt.lookup_id(4) == Some("first"));
    }

    #[test]
    fn deletion_current_reply_discards_a_refusal_but_preserves_a_lost_ack() {
        for (reply, keep) in [
            (Err(AuthError::InvalidCredentials), false),
            (Err(AuthError::CodeRejected), false),
            (Err(AuthError::ChallengeClosed), false),
            (Err(AuthError::Network), true),
            (Err(AuthError::Unexpected { status: 202 }), true),
            (Ok(Reply::Deletion(DeletionStage::Accepted)), true),
            (Ok(Reply::Deletion(DeletionStage::Deleted)), true),
        ] {
            let mut attempt = DeletionAttempt::Sending {
                epoch: 1,
                id: "first".into(),
            };
            attempt.finish(&reply);
            assert_eq!(attempt.lookup_id(1).is_some(), keep);
            assert_eq!(attempt.lookup_id(2).is_some(), keep);
            assert!(!attempt.interrupted(2));
        }
    }

    #[test]
    fn deletion_result_distinguishes_accepted_deleted_uncertain_and_not_found() {
        let accepted = deletion_result_message(Some(DeletionStage::Accepted), false);
        assert!(accepted.contains("đã được tiếp nhận"));
        assert!(!accepted.contains("đã được xóa vĩnh viễn"));
        assert!(!deletion_finished(Some(DeletionStage::Accepted)));

        let deleted = deletion_result_message(Some(DeletionStage::Deleted), false);
        assert!(deleted.contains("đã được xóa vĩnh viễn"));
        assert!(deletion_finished(Some(DeletionStage::Deleted)));

        let uncertain = deletion_result_message(None, false);
        assert!(uncertain.contains("Chưa nhận được kết quả"));
        assert!(!uncertain.contains("đã được xóa vĩnh viễn"));
        assert!(!deletion_finished(None));

        let missing = deletion_result_message(None, true);
        assert!(missing.contains("chưa tìm thấy yêu cầu xóa"));
        assert!(!deletion_finished(None));
    }

    #[test]
    fn deletion_session_detection_and_error_copy_match_spec() {
        let active = Standing::Active(CurrentAccount {
            moderation: None,
            notification_scope: None,
            web_push_available: false,
            account_kind: None,
            avatar: None,
            principal_id: "p".into(),
            display_name: "An".into(),
        });
        assert!(has_deletion_session(&active));
        assert!(has_deletion_session(&Standing::NeedsPrincipal));
        assert!(has_deletion_session(&Standing::Suspended));
        assert!(!has_deletion_session(&Standing::Anonymous));
        assert!(!has_deletion_session(&Standing::Unknown));
        assert!(!has_deletion_session(&Standing::Unavailable));

        assert_eq!(
            deletion_invalid_credentials_message(false),
            "Mật khẩu chưa đúng."
        );
        assert_eq!(
            deletion_invalid_credentials_message(true),
            "Email hoặc mật khẩu không đúng."
        );
    }
}
