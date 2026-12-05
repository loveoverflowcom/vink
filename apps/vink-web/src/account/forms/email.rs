use super::*;

#[component]
pub(super) fn RegistrationForm(
    epoch: u64,
    now: ReadSignal<Millis>,
    focus: bool,
    switch: Callback<Mode>,
) -> impl IntoView {
    let session = Session::current();
    let email = InputValue::new();
    email.focus_on_mount(focus);
    let error = RwSignal::new(None);
    let issued = RwSignal::new(None::<(String, Millis)>);
    let state = session.action(Operation::RegistrationChallenge, now);
    let send = move |address: String| {
        let address = address.trim().to_owned();
        if address.is_empty() {
            error.set(Some(AuthError::InvalidEmail));
            email.focus();
            return;
        }
        let previous_step = issued.get_untracked();
        session.dispatch(
            epoch,
            Command::RequestRegistrationCode(address.clone()),
            move |result| {
                if issued.try_get_untracked() != Some(previous_step) {
                    return;
                }
                match result {
                    Ok(Reply::Challenge(expires)) => {
                        error.set(None);
                        issued.set(Some((address, expires)));
                    }
                    Err(e) => {
                        if e.uncertain() {
                            issued.set(None);
                        }
                        error.set(Some(e));
                    }
                    _ => {}
                }
            },
        );
    };
    move || {
        let problem = move || {
            error.get().map(|e| {
                let field = issued.with(Option::is_none) && e == AuthError::InvalidEmail;
                view! { <p class=if field { "vk-ui-visually-hidden" } else { "vk-account-error" } role="alert">
                    {action_error(Operation::RegistrationChallenge, &e)}
                </p> }
            })
        };
        match issued.get() {
            Some(proof) => view! {
                <GuestPassword epoch now focus=true switch mode=Mode::Register registration=proof.clone() />
                {problem}
                <div class="vk-account-actions">
                    <Button id="registration-resend" variant=ButtonVariant::Text
                        leading=IconName::Mail pending_in_leading=true state=state
                        on_press=move |_| send(proof.0.clone())>"Gửi lại mã"</Button>
                    <Button id="registration-back" variant=ButtonVariant::Text
                        on_press=move |_| { issued.set(None); error.set(None); email.focus_on_mount(true); }>"Dùng email khác"</Button>
                </div>
            }.into_any(),
            None => view! {
                <AuthHeading title="Tạo tài khoản" />
                <form id="registration-email" class="vk-account-form" method="post" novalidate on:submit=move |ev| {
                    ev.prevent_default(); if let Some(address) = email.read() { send(address); }
                }>
                    <TextField id="registration-address" name="email" label="Email" autocomplete="email"
                        kind=TextKind::Email required=true max_length=254 variant=FieldVariant::AuthTonal
                        input_ref=email.node value=empty_value() on_input=email.edit() error=field_error(error, |e| *e == AuthError::InvalidEmail) />
                    {problem}
                    <div class="vk-account-actions">
                        <Button id="registration-send" variant=ButtonVariant::Filled kind=ButtonKind::Submit
                            leading=IconName::Mail pending_in_leading=true state=state>"Gửi mã xác minh"</Button>
                    </div>
                    <AuthAccountSwitch to_login=true switch />
                </form>
            }.into_any(),
        }
    }
}

#[component]
pub(in crate::account) fn EmailSettings() -> impl IntoView {
    let session = Session::current();
    let value = RwSignal::new(None::<Result<String, AuthError>>);
    let retry = RwSignal::new(0u64);
    // The row stays mounted as the Auth gate and the private profile scope settle.
    let access = Memo::new(move |_| {
        let scope = session.profile_scope.get()?;
        session
            .auth
            .with(|gate| (!gate.needs_check()).then_some((scope, gate.epoch())))
    });
    Effect::new(move |_| {
        let attempt = retry.get();
        let key = access.get();
        value.set(None);
        if let Some((scope, epoch)) = key {
            session.verified_email(
                scope,
                epoch,
                move || retry.try_get_untracked() == Some(attempt),
                move |answer| value.set(Some(answer.map(|status| status.verified_email))),
            );
        }
    });
    view! {
        <div id="account-email" class="vk-account-setting-row">
            <Icon name=IconName::Mail size=vink_ui::IconSize::Small />
            <span class="vk-account-setting-label min-w-0">"Email đăng nhập"
                <span class="vk-account-email-value block">
                {move || match value.get() {
                    None => view! { <crate::ui::PendingRead label="Đang tải email đăng nhập…" size=vink_ui::IndicatorSize::Small /> }.into_any(),
                    Some(Ok(email)) => view! { <span class="vk-account-setting-value block wrap-anywhere">{email}</span><span class="vk-ui-visually-hidden">"Đã xác minh"</span> }.into_any(),
                    Some(Err(_)) => view! { <span role="status">"Chưa tải được email."</span>
                        <Button leading=vink_ui::IconName::Refresh variant=ButtonVariant::Text on_press=move |_| retry.update(|value| *value += 1)>"Thử lại"</Button> }.into_any(),
                }}
                </span>
            </span>
            {move || matches!(value.get(), Some(Ok(_))).then(|| view! { <Icon name=IconName::VerifiedUser size=vink_ui::IconSize::Small /> })}
        </div>
    }
}
