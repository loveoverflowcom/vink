use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Email,
    Code,
    Password,
    Uncertain,
    Closed,
    Done,
}

impl Step {
    fn has_field_error(self, error: &AuthError) -> bool {
        matches!(
            (self, error),
            (Self::Email, AuthError::InvalidEmail)
                | (Self::Code, AuthError::InvalidCode | AuthError::CodeRejected)
                | (
                    Self::Password,
                    AuthError::InvalidPassword | AuthError::InvalidPasswordLength
                )
        )
    }
}

#[component]
pub(super) fn RecoveryForm(
    epoch: u64,
    now: ReadSignal<Millis>,
    switch: Callback<Mode>,
) -> impl IntoView {
    let session = Session::current();
    let step = RwSignal::new(Step::Email);
    let error = RwSignal::new(None::<AuthError>);
    let email = InputValue::new();
    let code = InputValue::new();
    let password = InputValue::new();
    let address = StoredValue::new(String::new());
    let request_id = StoredValue::new(String::new());
    let operation = StoredValue::new(String::new());
    let proof = StoredValue::new(String::new());
    let receipt_absent = RwSignal::new(false);
    let expiry = RwSignal::new(0);
    let focus_next = StoredValue::new(true);
    let issue_state = session.action(Operation::RecoveryChallenge, now);
    let commit_state = session.action(Operation::CompleteRecovery, now);
    let check_state = session.action(Operation::RecoveryStatus, now);
    let busy = move || session.auth.with_untracked(|gate| gate.active().is_some());
    let navigation = Signal::derive(move || {
        if session.auth.with(|gate| gate.active().is_some()) {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    });
    let transition = move |next| {
        focus_next.set_value(focus_within("#password-recovery"));
        step.set(next);
        #[cfg(feature = "browser")]
        if focus_next.get_value() {
            let action = match next {
                Step::Uncertain => Some("recovery-status"),
                Step::Closed => Some("recovery-restart"),
                Step::Done => Some("recovery-back"),
                _ => None,
            };
            if let Some(id) = action {
                request_animation_frame(move || {
                    if step.try_get_untracked() == Some(next) {
                        focus(id);
                    }
                });
            }
        }
    };
    let reset = move || {
        email.reset();
        code.clear();
        password.clear();
        proof.set_value(String::new());
        request_id.set_value(String::new());
        receipt_absent.set(false);
        operation.set_value(String::new());
        error.set(None);
        focus_next.set_value(true);
        step.set(Step::Email);
    };
    let failed = move |failure: AuthError| {
        if matches!(
            failure,
            AuthError::ChallengeClosed | AuthError::RecoveryContextChanged
        ) {
            proof.set_value(String::new());
            transition(Step::Closed);
        }
        error.set(Some(failure));
    };
    let issue = move |resend: bool| {
        if busy() {
            return;
        }
        let (mail, previous) = if resend {
            (address.get_value(), Some(request_id.get_value()))
        } else {
            let Some(value) = email.read() else { return };
            let value = value.trim().to_owned();
            if !value.contains('@') {
                error.set(Some(AuthError::InvalidEmail));
                email.focus();
                return;
            }
            (value, None)
        };
        error.set(None);
        session.dispatch(
            epoch,
            Command::RequestRecovery(mail.clone(), previous),
            move |reply| {
                if step.try_get_untracked().is_none() {
                    return;
                }
                match reply {
                    Ok(Reply::RecoveryChallenge(id, expires)) => {
                        email.reset();
                        address.set_value(mail);
                        receipt_absent.set(false);
                        request_id.set_value(id);
                        expiry.set(expires);
                        proof.set_value(String::new());
                        code.clear();
                        transition(Step::Code);
                    }
                    Err(e) => {
                        if e.uncertain() {
                            reset();
                        }
                        failed(e);
                    }
                    _ => {}
                }
            },
        );
    };
    let complete = move || {
        if busy() {
            return;
        }
        let Some(secret) = password.read() else {
            return;
        };
        if let Err(problem) = validate_new_password_length(&secret) {
            error.set(Some(problem));
            password.focus();
            return;
        }
        let Some(id) = operation_id() else {
            error.set(Some(AuthError::Network));
            return;
        };
        operation.set_value(id.clone());
        error.set(None);
        session.dispatch(
            epoch,
            Command::CompleteRecovery(crate::contract::RecoveryProof {
                request_id: request_id.get_value(),
                operation_id: id,
                code: proof.get_value(),
                password: secret,
            }),
            move |reply| {
                if step.try_get_untracked().is_none() {
                    return;
                }
                match reply {
                    Ok(Reply::Done) => {
                        password.clear();
                        proof.set_value(String::new());
                        transition(Step::Done);
                    }
                    Err(e) if e.uncertain() => {
                        password.clear();
                        proof.set_value(String::new());
                        transition(Step::Uncertain);
                    }
                    Err(AuthError::CodeRejected) => {
                        password.clear();
                        proof.set_value(String::new());
                        transition(Step::Code);
                        error.set(Some(AuthError::CodeRejected));
                    }
                    Err(e) => failed(e),
                    _ => {}
                }
            },
        );
    };
    let check = move |_| {
        error.set(None);
        session.dispatch(
            epoch,
            Command::RecoveryStatus(request_id.get_value(), operation.get_value()),
            move |reply| {
                if step.try_get_untracked().is_none() {
                    return;
                }
                match reply {
                    Ok(Reply::RecoveryReceipt(true)) => transition(Step::Done),
                    Ok(Reply::RecoveryReceipt(false)) => {
                        receipt_absent.set(true);
                        transition(Step::Code);
                        error.set(None);
                    }
                    Err(e) => failed(e),
                    _ => {}
                }
            },
        );
    };
    view! {
        <div id="password-recovery" class="grid min-w-0 gap-vk-6">
            <AuthHeading title="Đặt lại mật khẩu"/>
            {move || match step.get() {
                Step::Email => {
                    email.focus_on_mount(focus_next.get_value());
                    view! { <form class="vk-account-form" method="post" novalidate on:submit=move |ev|{ev.prevent_default();issue(false);}>
                        <TextField id="recovery-email" label="Email đã xác minh" name="email" kind=TextKind::Email
                            autocomplete="email" required=true variant=FieldVariant::Underline leading=IconName::Mail
                            input_ref=email.node value=empty_value() on_input=email.edit() error=field_error(email, error, |e| Step::Email.has_field_error(e))/>
                        <p>"Bạn cần truy cập được hộp thư đã xác minh của tài khoản."</p>
                        <div class="vk-account-actions">
                            <Button id="recovery-request" kind=ButtonKind::Submit variant=ButtonVariant::Filled leading=IconName::Mail pending_in_leading=true state=issue_state>"Yêu cầu mã"</Button>
                        </div>
                    </form> }.into_any()
                }
                Step::Code=>{
                    code.focus_on_mount(focus_next.get_value());
                    view!{ <form class="vk-account-form" method="post" novalidate on:submit=move |ev|{
                        ev.prevent_default();
                        if !busy() && let Some(otp)=code_value(code,error) {
                            proof.set_value(otp);code.clear();error.set(None);transition(Step::Password);
                        }
                    }>
                        <p role="status">"Nếu email đủ điều kiện, bạn sẽ nhận được mã đặt lại." {move || instant(expiry.get())}</p>
                        {move || receipt_absent.get().then(||view!{<p role="status">"Chưa ghi nhận lần đặt lại vừa rồi. Bạn có thể nhập lại mã."</p>})}
                        <TextField id="recovery-code" name="code" label="Mã 6 chữ số" autocomplete="one-time-code" required=true
                            variant=FieldVariant::Underline input_ref=code.node value=empty_value() on_input=code.edit()
                            error=field_error(code, error, |e| Step::Code.has_field_error(e))/>
                        <div class="vk-account-actions">
                            <Button id="recovery-next" kind=ButtonKind::Submit variant=ButtonVariant::Filled state=navigation>"Tiếp tục"</Button>
                            <Button id="recovery-resend" variant=ButtonVariant::Text leading=IconName::Mail pending_in_leading=true state=issue_state on_press=move |_| issue(true)>"Yêu cầu mã mới"</Button>
                            <Button id="recovery-change-email" variant=ButtonVariant::Text state=navigation on_press=move |_| reset()>"Đổi email"</Button>
                        </div>
                    </form> }.into_any()
                }
                Step::Password=>{
                    password.focus_on_mount(focus_next.get_value());
                    view!{ <form class="vk-account-form" method="post" novalidate on:submit=move |ev|{ev.prevent_default();complete();}>
                        <TextField id="recovery-password" name="password" label="Mật khẩu mới" kind=TextKind::Password
                            autocomplete="new-password" reveal_password=true required=true variant=FieldVariant::Underline
                            help="Dùng từ 15 đến 128 ký tự." leading=IconName::LockOutline input_ref=password.node value=empty_value()
                            on_input=password.edit_error(error, secret_error) error=field_error(password, error, secret_error)/>
                        <p>"Sau khi đặt lại, bạn cần đăng nhập lại trên các thiết bị."</p>
                        <div class="vk-account-actions">
                            <Button id="recovery-complete" kind=ButtonKind::Submit variant=ButtonVariant::Filled leading=IconName::Lock pending_in_leading=true state=commit_state>"Đặt lại mật khẩu"</Button>
                        </div>
                    </form> }.into_any()
                }
                Step::Uncertain => view! {
                    <div class="vk-account-form">
                        <p role="status">"Chưa xác nhận được việc đặt lại mật khẩu. Hãy kiểm tra kết quả."</p>
                        <div class="vk-account-actions">
                            <Button id="recovery-status" variant=ButtonVariant::Filled state=check_state on_press=check>"Kiểm tra kết quả"</Button>
                        </div>
                    </div>
                }.into_any(),
                Step::Closed => view! {
                    <div class="vk-account-actions">
                        <Button id="recovery-restart" variant=ButtonVariant::Tonal on_press=move |_| reset()>"Bắt đầu lại"</Button>
                    </div>
                }.into_any(),
                Step::Done=>view!{ <p id="recovery-done" role="status">"Đã đặt lại mật khẩu. Bạn có thể đăng nhập bằng mật khẩu mới."</p> }.into_any(),
            }}
            {move || error.get().map(|e| {
                let field = step.with(|step| step.has_field_error(&e));
                view! { <p class=if field { "vk-ui-visually-hidden" } else { "vk-account-error" } role="alert">
                    {action_error(Operation::CompleteRecovery, &e)}
                </p> }
            })}
            <Button id="recovery-back" variant=ButtonVariant::Text leading=IconName::Login
                attr:class="justify-self-center" on_press=move |_| switch.run(Mode::Login)>"Quay về đăng nhập"</Button>
        </div>
    }
}
