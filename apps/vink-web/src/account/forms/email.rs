use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Email,
    Verify,
    Account,
}

#[derive(Clone, Copy, Default)]
struct ChallengeState {
    revision: u64,
    expires: Option<Millis>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReverifyState {
    Prompt,
    EnterCode {
        expires: Option<Millis>,
        revision: u64,
    },
}

#[component]
pub(super) fn RegistrationForm(
    epoch: u64,
    now: ReadSignal<Millis>,
    focus: bool,
    switch: Callback<Mode>,
    initial_stage3: Option<VerifiedRegistrationSeed>,
    note: RwSignal<Option<AuthNote>>,
) -> impl IntoView {
    let session = Session::current();
    let is_reader = use_context::<ReaderPresentation>().is_some();
    let initial_email = initial_stage3
        .as_ref()
        .map(|s| s.email.clone())
        .unwrap_or_default();
    let initial_masked = initial_stage3
        .as_ref()
        .map(|s| s.masked_email.clone())
        .unwrap_or_default();
    let from_sign_in = StoredValue::new(initial_stage3.is_some());
    let initial_stage = if initial_stage3.is_some() {
        Stage::Account
    } else {
        Stage::Email
    };

    let stage = RwSignal::new(initial_stage);
    let current_address = RwSignal::new(initial_email);
    let masked_address = RwSignal::new(initial_masked);
    let challenge = RwSignal::new(ChallengeState::default());
    let generation = StoredValue::new(0u64);

    // Stage 1 inputs & state
    let email_input = InputValue::new();
    let focus_email = RwSignal::new(focus && initial_stage == Stage::Email);
    Effect::new(move |_| {
        if stage.get() == Stage::Email
            && focus_email.get()
            && let Some(node) = email_input.node.get()
        {
            #[cfg(feature = "browser")]
            if node.is_connected() {
                focus_email.set(false);
                let _ = node.focus();
            }
            #[cfg(not(feature = "browser"))]
            {
                let _ = node;
                focus_email.set(false);
            }
        }
    });
    let stage1_error = RwSignal::new(None::<AuthError>);
    let stage1_edited = RwSignal::new(false);

    session
        .auth
        .update(|gate| gate.forget_hint(Operation::RegistrationChallenge));

    let send_stage1 = move |address: String| {
        stage1_edited.set(false);
        let address = address.trim().to_owned();
        if !valid_email(&address) {
            stage1_error.set(Some(AuthError::InvalidEmail));
            email_input.focus();
            return;
        }
        let previous_step = generation.get_value();
        let email_revision = email_input.revision.get_value();
        session.dispatch(
            epoch,
            Command::RequestRegistrationCode(address.clone()),
            move |result| {
                if generation.try_get_value() != Some(previous_step)
                    || email_input.revision.try_get_value() != Some(email_revision)
                {
                    session
                        .auth
                        .try_update(|gate| gate.forget_hint(Operation::RegistrationChallenge));
                    return;
                }
                match result {
                    Ok(Reply::Challenge(expires)) => {
                        email_input.reset();
                        stage1_error.set(None);
                        current_address.set(address);
                        challenge.update(|state| {
                            state.revision += 1;
                            state.expires = Some(expires);
                        });
                        stage.set(Stage::Verify);
                    }
                    Err(e) => {
                        if e == AuthError::InvalidEmail && !email_input.show_error(email_revision) {
                            stage1_error.set(None);
                            stage1_edited.set(true);
                            return;
                        }
                        if e.uncertain() {
                            challenge.update(|state| state.expires = None);
                        }
                        stage1_error.set(Some(e));
                    }
                    _ => {}
                }
            },
        );
    };

    let back_to_email = Callback::new(move |()| {
        generation.update_value(|value| *value += 1);
        from_sign_in.set_value(false);
        email_input.clear();
        current_address.set(String::new());
        masked_address.set(String::new());
        challenge.set(ChallengeState::default());
        session
            .auth
            .update(|gate| gate.forget_hint(Operation::RegistrationChallenge));
        stage1_error.set(None);
        stage1_edited.set(false);
        focus_email.set(true);
        stage.set(Stage::Email);
    });

    let on_verified = Callback::new(move |(masked, _expires): (String, Millis)| {
        masked_address.set(masked);
        challenge.set(ChallengeState::default());
        stage.set(Stage::Account);
    });

    let send_state = session.action(Operation::RegistrationChallenge, now);
    let waiting = session.retry_wait(Operation::RegistrationChallenge, now);
    let in_cooldown = Memo::new(move |_| waiting.with(Option::is_some));

    move || match stage.get() {
        Stage::Email => {
            let problem = move || {
                stage1_error.get().and_then(|e| {
                    if matches!(
                        e,
                        AuthError::RateLimited {
                            retry_after_seconds: Some(_)
                        }
                    ) {
                        return in_cooldown.get().then(|| {
                            view! {
                                <p class="vk-ui-visually-hidden" role="alert">"Có quá nhiều yêu cầu."</p>
                            }
                            .into_any()
                        });
                    }
                    let field = e == AuthError::InvalidEmail;
                    Some(
                        view! {
                            <p class=if field { "vk-ui-visually-hidden" } else { "vk-account-error" } role="alert">
                                {action_error(Operation::RegistrationChallenge, &e)}
                            </p>
                        }
                        .into_any(),
                    )
                })
            };
            view! {
                <AuthHeading title="Tạo tài khoản" step=(1, 3) />
                {(!is_reader).then(|| view! { <AuthNoteView note now /> })}
                <form id="registration-email" class="vk-account-form" method="post" novalidate
                    on:input=move |_| stage1_edited.set(false)
                    on:submit=move |ev| {
                        ev.prevent_default();
                        note.set(None);
                        if let Some(address) = email_input.read() {
                            send_stage1(address);
                        }
                    }>
                    <TextField id="registration-address" name="email" label="Email" autocomplete="email"
                        kind=TextKind::Email required=true max_length=254 variant=FieldVariant::Underline
                        input_ref=email_input.node value=Signal::stored(current_address.get_untracked())
                        on_input=email_input.edit_error(stage1_error, |e| *e == AuthError::InvalidEmail)
                        error=field_error(email_input, stage1_error, |e| *e == AuthError::InvalidEmail) />
                    <EditedNotice edited=stage1_edited />
                    {problem}
                    <div class="vk-account-actions">
                        <Button id="registration-send" variant=ButtonVariant::Filled kind=ButtonKind::Submit
                            state=send_state>"Gửi mã xác minh"</Button>
                    </div>
                    <Show when=move || !is_reader && session.google_available()>
                        <AuthDivider />
                        <div id="auth-alternatives" class="vk-auth-alternatives" role="group" aria-label="Cách đăng nhập khác">
                            <GoogleSignInButton epoch now note />
                        </div>
                    </Show>
                    <AuthAccountSwitch to_login=true switch />
                </form>
            }
            .into_any()
        }
        Stage::Verify => view! {
            <RegistrationVerifyStage
                epoch
                now
                address=current_address
                challenge
                switch
                on_verified
                on_change_email=back_to_email
            />
        }
        .into_any(),
        Stage::Account => view! {
            <RegistrationAccountStage
                epoch
                now
                address=current_address
                masked_address
                switch
                on_change_email=back_to_email
                from_sign_in=from_sign_in.get_value()
            />
        }
        .into_any(),
    }
}

/// A verified mailbox may already be registered, including by another tab during setup.
#[component]
fn ExistingAccountActions(switch: Callback<Mode>) -> impl IntoView {
    Effect::new(move |_| self::focus("registration-existing-login"));
    view! {
        <p id="registration-already-registered" role="status">
            {AuthError::EmailAlreadyRegistered.message()}
        </p>
        <div class="vk-account-actions gap-vk-2">
            <Button id="registration-existing-login" variant=ButtonVariant::Filled
                on_press=move |_| switch.run(Mode::Login)>"Đăng nhập"</Button>
            <Button id="registration-use-email-code" variant=ButtonVariant::Tonal leading=IconName::Mail
                on_press=move |_| switch.run(Mode::Email)>"Dùng mã email"</Button>
        </div>
    }
}

/// Stage 2: verify the 6-digit email OTP, consume it immediately, and transition to Stage 3
/// (or guide to sign-in if the proven mailbox already belongs to an account).
#[component]
fn RegistrationVerifyStage(
    epoch: u64,
    now: ReadSignal<Millis>,
    address: RwSignal<String>,
    challenge: RwSignal<ChallengeState>,
    switch: Callback<Mode>,
    on_verified: Callback<(String, Millis)>,
    on_change_email: Callback<()>,
) -> impl IntoView {
    let session = Session::current();
    let digits = InputValue::new();
    digits.focus_on_mount(true);
    let error = RwSignal::new(None::<AuthError>);
    let resend_error = RwSignal::new(None::<AuthError>);
    let edited = RwSignal::new(false);
    let already_registered = RwSignal::new(false);

    let verify_state = session.action(Operation::RegistrationVerify, now);
    let resend_state = session.action(Operation::RegistrationChallenge, now);
    let waiting = session.retry_wait(Operation::RegistrationChallenge, now);
    let closed = move || challenge.with(|state| state.expires.is_none());

    Effect::new(move |previous: Option<Option<u64>>| {
        let issued = challenge.with(|state| state.expires.map(|_| state.revision));
        if previous.is_some_and(|before| before != issued) {
            digits.clear();
            edited.set(false);
            if issued.is_some() {
                digits.focus();
                error.set(None);
                resend_error.set(None);
                already_registered.set(false);
            }
        }
        issued
    });

    let resend = move |_| {
        resend_error.set(None);
        let email = address.get_untracked();
        session.dispatch(
            epoch,
            Command::RequestRegistrationCode(email),
            move |outcome| {
                if challenge.try_get_untracked().is_none() {
                    return;
                }
                match outcome {
                    Ok(Reply::Challenge(expires)) => {
                        error.set(None);
                        resend_error.set(None);
                        challenge.update(|state| {
                            state.revision += 1;
                            state.expires = Some(expires);
                        });
                    }
                    Err(failure) => {
                        if failure.uncertain() {
                            challenge.update(|state| state.expires = None);
                            digits.clear();
                        }
                        resend_error.set(Some(failure));
                    }
                    _ => {}
                }
            },
        );
    };

    let code_problem = field_error(digits, error, code_error);

    view! {
        <AuthHeading title="Xác minh email" step=(2, 3) />
        <form id="registration-verify" class="vk-account-form" method="post" novalidate
            on:input=move |_| edited.set(false)
            on:submit=move |event| {
                event.prevent_default();
                if already_registered.get_untracked() {
                    return;
                }
                edited.set(false);
                if closed() {
                    self::focus("registration-resend");
                    return;
                }
                error.set(None);
                resend_error.set(None);
                let Some(code) = code_value(digits, error) else {
                    if !digits.composing.get_untracked() {
                        digits.focus();
                    }
                    return;
                };
                let code_revision = digits.revision.get_value();
                session.dispatch(epoch, Command::VerifyRegistrationCode(code), move |outcome| {
                    if error.try_get_untracked().is_none() {
                        return;
                    }
                    match outcome {
                        Ok(Reply::RegistrationVerified {
                            expires,
                            masked_email,
                        }) => {
                            digits.clear();
                            error.set(None);
                            on_verified.run((masked_email, expires));
                        }
                        Err(AuthError::EmailAlreadyRegistered) => {
                            digits.clear();
                            challenge.update(|state| state.expires = None);
                            error.set(Some(AuthError::EmailAlreadyRegistered));
                            already_registered.set(true);
                        }
                        Err(failure) => {
                            if failure == AuthError::ChallengeClosed {
                                challenge.update(|state| state.expires = None);
                                digits.clear();
                                self::focus("registration-resend");
                            }
                            if !code_error(&failure) || digits.show_error(code_revision) {
                                error.set(Some(failure));
                            } else {
                                error.set(None);
                                edited.set(true);
                            }
                        }
                        _ => {}
                    }
                });
            }>
            <div class="vk-code-context">
                <span role="status" class="wrap-anywhere"><strong>{address}</strong></span>
                <Button id="registration-back" variant=ButtonVariant::Tonal
                    leading=IconName::EditOutline accessible_label="Đổi email".to_owned()
                    state=Signal::derive(move || {
                        // Verification can still install a session cookie. Wait for its outcome
                        // so a successful proof goes through the Stage 3 revocation path.
                        if session.auth.with(|gate| gate.active() == Some(Operation::RegistrationVerify)) {
                            ActionState::Disabled { reason: None }
                        } else {
                            ActionState::Enabled
                        }
                    })
                    on_press=move |_| on_change_email.run(())>"Đổi"</Button>
            </div>
            {move || if already_registered.get() {
                view! { <ExistingAccountActions switch /> }.into_any()
            } else {
                view! {
                    <OtpField id="registration-code" label="Mã xác minh" input_ref=digits.node
                        mode=Signal::derive(move || if closed() { FieldMode::ReadOnly } else { FieldMode::Editable })
                        on_input=digits.otp(error)
                        error=Signal::derive(move || {
                            if error.get() == Some(AuthError::ChallengeClosed) {
                                Some(action_error(Operation::RegistrationVerify, &AuthError::ChallengeClosed))
                            } else {
                                code_problem.get()
                            }
                        }) />
                    <div class="vk-code-context">
                        <span class="vk-code-expiry">{move || challenge.get().expires.map(instant)}</span>
                        <Button id="registration-resend" variant=ButtonVariant::Tonal
                            leading=IconName::Mail
                            state=Signal::derive(move || match (resend_state.get(), waiting.get()) {
                                (ActionState::Disabled { .. }, Some(_)) => ActionState::Disabled { reason: None },
                                (state, _) => state,
                            })
                            on_press=resend>
                            {move || match waiting.get() {
                                Some(seconds) => format!("Gửi lại ({seconds}s)"),
                                None if closed() => "Lấy mã mới".to_owned(),
                                None => "Gửi lại mã".to_owned(),
                            }}
                        </Button>
                    </div>
                    <EditedNotice edited />
                    <FormError error operation=Operation::RegistrationVerify password_fields=true
                        waiting=session.retry_wait(Operation::RegistrationVerify, now) />
                    <FormError error=resend_error operation=Operation::RegistrationChallenge
                        waiting=waiting />
                    <div class="vk-account-actions">
                        <Button id="registration-verify-submit" variant=ButtonVariant::Filled kind=ButtonKind::Submit
                            state=Signal::derive(move || if !closed() {
                                verify_state.get()
                            } else {
                                ActionState::Disabled { reason: None }
                            })>"Xác minh"</Button>
                    </div>
                    <AuthAccountSwitch to_login=true switch />
                }.into_any()
            }}
        </form>
    }
}

/// Stage 3: set password under the 30-minute fixed registration session.
/// If the registration session expires before submission, re-verification runs in place below
/// the password field while keeping the typed value in memory (never written to storage/URL/log),
/// then returns focus to `[ Tạo tài khoản ]` without auto-submitting.
#[component]
fn RegistrationAccountStage(
    epoch: u64,
    now: ReadSignal<Millis>,
    address: RwSignal<String>,
    masked_address: RwSignal<String>,
    from_sign_in: bool,
    switch: Callback<Mode>,
    on_change_email: Callback<()>,
) -> impl IntoView {
    let session = Session::current();
    let password = InputValue::new();
    let reverify_code = InputValue::new();
    password.focus_on_mount(true);

    let error = RwSignal::new(None::<AuthError>);
    let edited = RwSignal::new(false);
    let result = RwSignal::new(GuestResult::Ready);

    // Inline re-verification state when the 30-minute registration session expires.
    let reverify = RwSignal::new(None::<ReverifyState>);
    let reverify_error = RwSignal::new(None::<AuthError>);
    let reverified_notice = RwSignal::new(false);
    let already_registered = RwSignal::new(false);
    let password_error = field_error(password, error, secret_error);

    let show_existing_account = move || {
        password.clear();
        reverify_code.clear();
        already_registered.set(true);
    };

    // Move focus after reactive DOM updates (e.g. when inline re-verify mounts or
    // when `#password-register-submit` becomes re-enabled after re-verification).
    Effect::new(move |_| match reverify.get() {
        Some(ReverifyState::Prompt) => self::focus("registration-reverify-send"),
        Some(ReverifyState::EnterCode {
            expires: Some(_), ..
        }) => {
            if reverify_code.node.get().is_some() {
                reverify_code.focus();
            } else {
                self::focus("registration-reverify-code");
            }
        }
        Some(ReverifyState::EnterCode { expires: None, .. }) => {
            self::focus("registration-reverify-resend");
        }
        None => {
            if reverified_notice.get() {
                self::focus("password-register-submit");
            }
        }
    });

    let revoke_failed = RwSignal::new(false);
    let revoke_state = session.action(Operation::RegistrationRevoke, now);
    let change_email = move |_| {
        revoke_failed.set(false);
        session.dispatch(epoch, Command::RevokeRegistrationSession, move |outcome| {
            if revoke_failed.try_get_untracked().is_none() {
                return;
            }
            if matches!(outcome, Ok(Reply::Done)) {
                password.clear();
                reverify_code.clear();
                on_change_email.run(());
            } else {
                revoke_failed.set(true);
                self::focus("registration-back");
            }
        });
    };
    let submit_state = session.action(Operation::PasswordRegister, now);
    let reverify_send_state = session.action(Operation::RegistrationChallenge, now);
    let reverify_verify_state = session.action(Operation::RegistrationVerify, now);
    let resend_waiting = session.retry_wait(Operation::RegistrationChallenge, now);

    let can_submit = move || {
        result.get() == GuestResult::Ready && reverify.get().is_none() && !already_registered.get()
    };

    let send_reverify = move || {
        reverify_error.set(None);
        let email = address.get_untracked();
        session.dispatch(
            epoch,
            Command::RequestRegistrationCode(email),
            move |outcome| {
                if reverify.try_get_untracked().is_none() {
                    return;
                }
                match outcome {
                    Ok(Reply::Challenge(expires)) => {
                        reverify_code.clear();
                        reverify_error.set(None);
                        let next_rev = match reverify.get_untracked() {
                            Some(ReverifyState::EnterCode { revision, .. }) => revision + 1,
                            _ => 1,
                        };
                        reverify.set(Some(ReverifyState::EnterCode {
                            expires: Some(expires),
                            revision: next_rev,
                        }));
                    }
                    Err(failure) => {
                        if failure.uncertain() {
                            reverify_code.clear();
                            reverify.set(Some(ReverifyState::Prompt));
                        }
                        reverify_error.set(Some(failure));
                    }
                    _ => {}
                }
            },
        );
    };

    let submit_reverify = move || {
        if !matches!(
            reverify.get_untracked(),
            Some(ReverifyState::EnterCode {
                expires: Some(_),
                ..
            })
        ) {
            self::focus("registration-reverify-resend");
            return;
        }
        reverify_error.set(None);
        let Some(code) = code_value(reverify_code, reverify_error) else {
            if !reverify_code.composing.get_untracked() {
                reverify_code.focus();
            }
            return;
        };
        let revision = reverify_code.revision.get_value();
        session.dispatch(
            epoch,
            Command::VerifyRegistrationCode(code),
            move |outcome| {
                if reverify.try_get_untracked().is_none() {
                    return;
                }
                match outcome {
                    Ok(Reply::RegistrationVerified { masked_email, .. }) => {
                        reverify_code.clear();
                        masked_address.set(masked_email);
                        reverify_error.set(None);
                        error.set(None);
                        reverified_notice.set(true);
                        // Clearing `reverify` re-enables `#password-register-submit`; the Effect above
                        // returns focus to it without auto-submitting account creation.
                        reverify.set(None);
                    }
                    Err(AuthError::EmailAlreadyRegistered) => show_existing_account(),
                    Err(failure) => {
                        if failure == AuthError::ChallengeClosed {
                            reverify_code.clear();
                            reverify.update(|state| {
                                if let Some(ReverifyState::EnterCode { expires, .. }) = state {
                                    *expires = None;
                                }
                            });
                        }
                        if !code_error(&failure) || reverify_code.show_error(revision) {
                            reverify_error.set(Some(failure));
                        } else {
                            edited.set(true);
                        }
                    }
                    _ => {}
                }
            },
        );
    };

    view! {
        <AuthHeading title="Tạo mật khẩu" step=(3, 3) />
        <form id="password-register" class="vk-account-form" method="post" novalidate
            on:input=move |_| {
                edited.set(false);
                reverified_notice.set(false);
            }
            on:submit=move |event| {
                event.prevent_default();
                if result.get_untracked() != GuestResult::Ready || already_registered.get_untracked() {
                    return;
                }
                if let Some(step) = reverify.get_untracked() {
                    match step {
                        ReverifyState::Prompt => self::focus("registration-reverify-send"),
                        ReverifyState::EnterCode { expires: None, .. } => self::focus("registration-reverify-resend"),
                        ReverifyState::EnterCode { .. } => reverify_code.focus(),
                    }
                    return;
                }
                revoke_failed.set(false);
                edited.set(false);
                reverified_notice.set(false);
                error.set(None);
                let Some(secret) = password.read() else { return; };
                let no_secret = secret.is_empty();
                password.missing.set(no_secret);
                if no_secret {
                    password.focus();
                    return;
                }
                if let Err(problem) = validate_new_password_length(&secret) {
                    password.focus();
                    error.set(Some(problem));
                    return;
                }
                let password_revision = password.revision.get_value();
                session.dispatch(
                    epoch,
                    Command::Register(crate::contract::Registration {
                        email: Some(address.get_untracked()),
                        code: None,
                        password: secret,
                    }),
                    move |outcome| {
                        if result.try_get_untracked().is_none() {
                            return;
                        }
                        let next = match outcome {
                            Ok(_) | Err(AuthError::AlreadySignedIn) => {
                                password.clear();
                                reverify_code.clear();
                                GuestResult::CheckSession
                            }
                            Err(error_value) if error_value.uncertain() => {
                                password.clear();
                                GuestResult::Uncertain
                            }
                            Err(AuthError::RegistrationSessionExpired) => {
                                // Keep password intact in the open DOM input; open inline
                                // re-verification right inside Stage 3.
                                reverify_error.set(None);
                                error.set(None);
                                reverify.set(Some(ReverifyState::Prompt));
                                GuestResult::Ready
                            }
                            Err(AuthError::EmailAlreadyRegistered) => {
                                show_existing_account();
                                GuestResult::Ready
                            }
                            Err(error_value) => {
                                let current = if secret_error(&error_value) {
                                    password.show_error(password_revision)
                                } else {
                                    true
                                };
                                if current {
                                    error.set(Some(error_value));
                                } else {
                                    edited.set(true);
                                }
                                GuestResult::Ready
                            }
                        };
                        if next != GuestResult::Ready {
                            error.set(None);
                        }
                        result.set(next);
                    },
                );
            }>
            <div class="vk-code-row">
                <span role="status" class="wrap-anywhere"><strong>{address}</strong></span>
                <Button id="registration-back" variant=ButtonVariant::Text
                    accessible_label="Đổi email".to_owned()
                    state=Signal::derive(move || match revoke_state.get() {
                        ActionState::Disabled { .. } => ActionState::Disabled { reason: None },
                        state => state,
                    })
                    on_press=change_email>"Đổi"</Button>
            </div>
            {move || revoke_failed.get().then(|| view! {
                <p id="registration-revoke-error" class="vk-account-error" role="alert">
                    "Chưa thể hủy phiên xác minh. Hãy chọn Đổi để thử lại."
                </p>
            })}
            <Show when=move || !already_registered.get()
                fallback=move || view! { <ExistingAccountActions switch /> }>
                {from_sign_in.then(|| view! {
                    <p id="registration-from-sign-in" class="m-0 text-vk-label text-vk-on-surface-variant">
                        "Email này chưa có tài khoản Vink. Đặt mật khẩu để tạo tài khoản."
                    </p>
                })}
                <input
                    type="email"
                    name="email"
                    autocomplete="username"
                    value=move || address.get()
                    readonly
                    tabindex="-1"
                    aria-hidden="true"
                    class="vk-ui-visually-hidden"
                />
                <TextField
                    id="password-register-password"
                    name="password"
                    label="Mật khẩu"
                    kind=TextKind::Password
                    autocomplete="new-password"
                    variant=FieldVariant::Underline
                    reveal_password=true
                    leading=IconName::LockOutline
                    required=true
                    help="Dùng từ 10 đến 128 ký tự, có thể viết tiếng Việt.".to_owned()
                    input_ref=password.node
                    value=empty_value()
                    on_input=password.edit_error(error, secret_error)
                    error=Signal::derive(move || {
                        if password.missing.get() {
                            Some("Hãy nhập mật khẩu.".to_owned())
                        } else {
                            password_error.get()
                        }
                    })
                />
                {move || reverify.get().map(|reverify_step| {
                    let reverify_code_problem = field_error(reverify_code, reverify_error, code_error);
                    view! {
                        <section id="registration-reverify" class="vk-registration-reverify" aria-labelledby="registration-reverify-title">
                            <h3 id="registration-reverify-title" class="vk-registration-reverify__title">"Xác minh lại email"</h3>
                            <p class="vk-registration-reverify__lead" role="status">
                                {AuthError::RegistrationSessionExpired.message()}
                            </p>
                            <p class="vk-registration-reverify__email"><strong>{masked_address}</strong></p>
                            {match reverify_step {
                                ReverifyState::Prompt => view! {
                                    <FormError error=reverify_error operation=Operation::RegistrationChallenge
                                        waiting=resend_waiting />
                                    <div class="vk-account-actions">
                                        <Button id="registration-reverify-send" variant=ButtonVariant::Tonal
                                            leading=IconName::Mail
                                            state=reverify_send_state
                                            on_press=move |_| send_reverify()>"Gửi mã mới"</Button>
                                    </div>
                                }.into_any(),
                                ReverifyState::EnterCode { expires, .. } => {
                                    let closed = expires.is_none();
                                    view! {
                                        <div on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                                            if ev.key() == "Enter"
                                                && !ev.default_prevented()
                                                && !ev.is_composing()
                                                && ev.key_code() != 229
                                                && !reverify_code.composing.get_untracked()
                                            {
                                                ev.prevent_default();
                                                submit_reverify();
                                            }
                                        }>
                                            <OtpField id="registration-reverify-code" label="Mã xác minh"
                                                input_ref=reverify_code.node
                                                mode=Signal::derive(move || if closed { FieldMode::ReadOnly } else { FieldMode::Editable })
                                                on_input=reverify_code.otp(reverify_error)
                                                error=Signal::derive(move || {
                                                    if reverify_error.get() == Some(AuthError::ChallengeClosed) {
                                                        Some(action_error(Operation::RegistrationVerify, &AuthError::ChallengeClosed))
                                                    } else {
                                                        reverify_code_problem.get()
                                                    }
                                                }) />
                                        </div>
                                        <div class="vk-code-row">
                                            <span>{expires.map(instant)}</span>
                                            <Button id="registration-reverify-resend" variant=ButtonVariant::Text
                                                leading=IconName::Mail
                                                state=Signal::derive(move || match (reverify_send_state.get(), resend_waiting.get()) {
                                                    (ActionState::Disabled { .. }, Some(_)) => ActionState::Disabled { reason: None },
                                                    (state, _) => state,
                                                })
                                                on_press=move |_| send_reverify()>
                                                {move || match resend_waiting.get() {
                                                    Some(seconds) => format!("Gửi lại ({seconds}s)"),
                                                    None if closed => "Lấy mã mới".to_owned(),
                                                    None => "Gửi lại mã".to_owned(),
                                                }}
                                            </Button>
                                        </div>
                                        <FormError error=reverify_error operation=Operation::RegistrationVerify
                                            password_fields=true waiting=session.retry_wait(Operation::RegistrationVerify, now) />
                                        <div class="vk-account-actions">
                                            <Button id="registration-reverify-submit" variant=ButtonVariant::Tonal
                                                leading=IconName::Check
                                                state=Signal::derive(move || if !closed {
                                                    reverify_verify_state.get()
                                                } else {
                                                    ActionState::Disabled { reason: None }
                                                })
                                                on_press=move |_| submit_reverify()>"Xác minh"</Button>
                                        </div>
                                    }.into_any()
                                }
                            }}
                        </section>
                    }
                })}
                {move || reverified_notice.get().then(|| view! {
                    <p id="registration-reverified" role="status">
                        "Đã xác minh lại email. Hãy bấm Tạo tài khoản để hoàn tất."
                    </p>
                })}
                <FormError error operation=Operation::PasswordRegister password_fields=true
                    waiting=session.retry_wait(Operation::PasswordRegister, now) />
                {move || match result.get() {
                    GuestResult::Ready => ().into_any(),
                    GuestResult::CheckSession => view! {
                        <p role="status">"Hãy kiểm tra phiên đăng nhập để tiếp tục."</p>
                    }.into_any(),
                    GuestResult::Uncertain => view! {
                        <p class="vk-account-error" role="alert">
                            "Chưa xác nhận được việc tạo tài khoản. Tài khoản có thể đã được tạo. Hãy kiểm tra phiên hoặc thử đăng nhập bằng email của bạn."
                        </p>
                    }.into_any(),
                }}
                <div class="vk-account-actions gap-vk-2">
                    <Button id="password-register-submit" variant=ButtonVariant::Filled kind=ButtonKind::Submit
                        state=Signal::derive(move || if can_submit() {
                            submit_state.get()
                        } else if result.get() == GuestResult::Ready {
                            ActionState::Disabled { reason: None }
                        } else {
                            ActionState::disabled("Hãy kiểm tra phiên đăng nhập để tiếp tục.")
                        })>"Tạo tài khoản"</Button>
                    {move || (result.get() != GuestResult::Ready).then(|| view! {
                        <Button id="password-check-session" variant=ButtonVariant::Tonal
                            state=Signal::derive(move || session.check_action())
                            on_press=move |_| session.refresh()>"Kiểm tra phiên"</Button>
                    })}
                </div>
                <EditedNotice edited />
                {move || (result.get() == GuestResult::Uncertain).then(|| view! {
                    <Button id="registration-use-email-code" variant=ButtonVariant::Text leading=IconName::Mail
                        on_press=move |_| switch.run(Mode::Email)>"Đăng nhập bằng mã email"</Button>
                })}
                <AuthAccountSwitch to_login=true switch />
            </Show>
        </form>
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
