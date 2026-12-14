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
    let edited = RwSignal::new(false);
    let current_address = RwSignal::new(String::new());
    let current_proof = RwSignal::new(RegistrationProof::default());
    session
        .auth
        .update(|gate| gate.forget_hint(Operation::RegistrationChallenge));
    let verifying = RwSignal::new(false);
    let generation = StoredValue::new(0u64);
    let state = session.action(Operation::RegistrationChallenge, now);
    let waiting = session.retry_wait(Operation::RegistrationChallenge, now);
    let in_cooldown = Memo::new(move |_| waiting.with(Option::is_some));
    let send = move |address: String| {
        edited.set(false);
        let address = address.trim().to_owned();
        if !valid_email(&address) {
            error.set(Some(AuthError::InvalidEmail));
            email.focus();
            return;
        }
        let previous_step = generation.get_value();
        let email_revision = email.revision.get_value();
        session.dispatch(
            epoch,
            Command::RequestRegistrationCode(address.clone()),
            move |result| {
                if generation.try_get_value() != Some(previous_step)
                    || email.revision.try_get_value() != Some(email_revision)
                {
                    session
                        .auth
                        .try_update(|gate| gate.forget_hint(Operation::RegistrationChallenge));
                    return;
                }
                match result {
                    Ok(Reply::Challenge(expires)) => {
                        error.set(None);
                        current_address.set(address);
                        current_proof.update(|proof| {
                            proof.revision += 1;
                            proof.expires = Some(expires);
                        });
                        // A resend replaces the proof within the same verification form.
                        if !verifying.get_untracked() {
                            verifying.set(true);
                        }
                    }
                    Err(e) => {
                        if e == AuthError::InvalidEmail && !email.show_error(email_revision) {
                            error.set(None);
                            edited.set(true);
                            return;
                        }
                        if e.uncertain() {
                            // The browser may already have replaced the proof cookie. Keep
                            // the verification form mounted and require another explicit request.
                            current_proof.update(|proof| proof.expires = None);
                        }
                        error.set(Some(e));
                    }
                    _ => {}
                }
            },
        );
    };
    let step = RegistrationStep {
        address: current_address,
        proof: current_proof,
        resend: Callback::new(move |_| send(current_address.get_untracked())),
        change: Callback::new(move |_| {
            generation.update_value(|value| *value += 1);
            current_address.set(String::new());
            current_proof.set(RegistrationProof::default());
            session
                .auth
                .update(|gate| gate.forget_hint(Operation::RegistrationChallenge));
            error.set(None);
            edited.set(false);
            email.focus_on_mount(true);
            verifying.set(false);
        }),
    };
    move || {
        let problem = move || {
            error.get().and_then(|e| {
                if matches!(e, AuthError::RateLimited { retry_after_seconds: Some(_) }) {
                    return in_cooldown.get().then(|| view! {
                        <p class="vk-ui-visually-hidden" role="alert">"Có quá nhiều yêu cầu."</p>
                    }.into_any());
                }
                let field = !verifying.get() && e == AuthError::InvalidEmail;
                Some(view! { <p class=if field { "vk-ui-visually-hidden" } else { "vk-account-error" } role="alert">
                    {action_error(Operation::RegistrationChallenge, &e)}
                </p> }.into_any())
            })
        };
        match verifying.get() {
            true => view! {
                <GuestPassword epoch now focus=true switch mode=Mode::Register registration=step />
                {problem}
            }.into_any(),
            false => view! {
                <AuthHeading title="Tạo tài khoản" />
                <form id="registration-email" class="vk-account-form" method="post" novalidate
                    on:input=move |_| edited.set(false) on:submit=move |ev| {
                    ev.prevent_default(); if let Some(address) = email.read() { send(address); }
                }>
                    <TextField id="registration-address" name="email" label="Email" autocomplete="email"
                        kind=TextKind::Email required=true max_length=254 variant=FieldVariant::Underline
                        input_ref=email.node value=Signal::stored(current_address.get_untracked())
                        on_input=email.edit_error(error, |e| *e == AuthError::InvalidEmail)
                        error=field_error(email, error, |e| *e == AuthError::InvalidEmail) />
                    <EditedNotice edited />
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
                    None => view! { <crate::ui::PendingRead label="Đang tải email đăng nhập…" size=vink_ui::LoadingSize::Md /> }.into_any(),
                    Some(Ok(email)) => view! { <span class="vk-account-setting-value block wrap-anywhere">{email}</span> }.into_any(),
                    Some(Err(_)) => view! { <span role="status">"Chưa tải được email."</span>
                        <Button leading=vink_ui::IconName::Refresh variant=ButtonVariant::Text on_press=move |_| retry.update(|value| *value += 1)>"Thử lại"</Button> }.into_any(),
                }}
                </span>
            </span>
            // A worded status, so the row's end does not repeat Xác thực hai bước's shield icon.
            {move || matches!(value.get(), Some(Ok(_))).then(|| view! {
                <span class="vk-account-setting-badge vk-account-setting-badge--verified flex-none">
                    <Icon name=IconName::Check size=vink_ui::IconSize::Small />"Đã xác minh"
                </span>
            })}
        </div>
    }
}
