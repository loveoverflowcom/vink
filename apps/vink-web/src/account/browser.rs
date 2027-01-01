use std::cell::RefCell;

use leptos::{prelude::*, task::spawn_local};
use vink_web_auth::browser::{self as auth, TabChannel};

use super::{Command, Reply, Session, flow::Operation};
use crate::api::auth as api;
use crate::contract::SessionStateKind as Kind;
use crate::session::{AUTH, AuthError, Millis, Observation, SessionOwner, Standing};

thread_local! {
    // The sender is also the receiver; BroadcastChannel excludes the source object, not all
    // objects in the source tab. Creating a second channel would echo into this tab.
    static BROADCAST: RefCell<Option<TabChannel>> = const { RefCell::new(None) };
}

pub(super) fn now() -> Millis {
    js_sys::Date::now() as Millis
}

pub(super) fn watch(session: Session) {
    // Several focus notifications can share the same check. A real blur in
    // between can hide a cookie change even when no tab message was delivered.
    let left_during_check = StoredValue::new(false);
    let blur = window_event_listener(leptos::ev::blur, move |_| {
        left_during_check.set_value(session.checking.get_untracked());
    });
    let focus = window_event_listener(leptos::ev::focus, move |_| {
        let crossed = left_during_check.get_value();
        left_during_check.set_value(false);
        if crossed || !session.checking.get_untracked() {
            if crossed {
                auth::discard_preflight();
            }
            check(session, true);
        }
    });
    on_cleanup(move || {
        focus.remove();
        blur.remove();
    });
    // Business requests report only authority refusals (401, suspension, disabled account).
    let feedback = auth::on_session_refusal(move || {
        auth::discard_preflight();
        session.owner.update(SessionOwner::recheck_appearance);
        session.auth.update(|gate| gate.require_check());
        refresh(session);
    });
    on_cleanup(move || drop(feedback));
    let heard = move || {
        auth::discard_preflight();
        session.auth.update(|gate| gate.invalidate(true));
        session.note_cookie_change();
        refresh(session);
    };
    if let Some(channel) = TabChannel::open(AUTH.channel, heard) {
        BROADCAST.with_borrow_mut(|value| *value = Some(channel));
        on_cleanup(|| {
            BROADCAST.with_borrow_mut(|value| {
                value.take();
            })
        });
    }
    Effect::new(move |_| {
        use crate::profile_return::fence_saved_returns;
        fence_saved_returns(session.profile_scope.get());
    });
    Effect::new(move |_| refresh(session));
}

fn announce() {
    BROADCAST.with_borrow(|broadcast| {
        if let Some(channel) = broadcast {
            channel.announce();
        }
    });
}

pub(super) fn read_safe_next() -> Option<String> {
    crate::routes::me_next(&window().location().search().ok()?)
}

/// The callback hint still in the address bar. Read from the window and not from the router:
/// `strip_google_query` replaces the history entry behind the router's back, so its query map
/// keeps the old value and would reopen a finished attempt when the guest form remounts.
pub(super) fn google_hint() -> Option<super::flow::GoogleHint> {
    let search = window().location().search().ok()?;
    super::flow::GoogleHint::parse(&crate::routes::single_query_param(&search, "google")?)
}

pub(super) fn navigate_google(url: &str) -> bool {
    let Some(valid) = super::flow::valid_google_authorize_url(url) else {
        return false;
    };
    window().location().assign(valid).is_ok()
}

pub(crate) fn strip_google_query() {
    let location = window().location();
    let (Ok(pathname), Ok(search), Ok(hash)) =
        (location.pathname(), location.search(), location.hash())
    else {
        return;
    };
    let Ok(params) = web_sys::UrlSearchParams::new_with_str(&search) else {
        return;
    };
    if !params.has("google") {
        return;
    }
    params.delete("google");
    let rest = params.to_string().as_string().unwrap_or_default();
    let url = if rest.is_empty() {
        format!("{pathname}{hash}")
    } else {
        format!("{pathname}?{rest}{hash}")
    };
    if let Ok(history) = window().history() {
        let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&url));
    }
}

pub(super) fn refresh(session: Session) {
    check(session, false);
}

fn check(session: Session, background: bool) {
    let Some(ticket) = session.owner.try_update(SessionOwner::begin_check) else {
        return;
    };
    session.checking.set(true);
    session.background.set(background);
    spawn_local(async move {
        // A stronger signal can replace a queued read before transport starts.
        if session
            .owner
            .try_with_untracked(|owner| owner.is_latest(ticket))
            != Some(true)
        {
            return;
        }
        // One GET normally settles facts and account together; see `api::observe`.
        let (observation, google_available): (Observation, bool) = api::observe().await;
        let confirmed = observation != Observation::Unavailable;
        let settled = session
            .owner
            .try_update(|owner| {
                if !owner.is_latest(ticket) {
                    return None;
                }
                let before = owner.standing().clone();
                owner.settle(ticket, observation);
                Some((
                    before != *owner.standing(),
                    matches!(owner.standing(), Standing::Anonymous),
                    matches!(before, Standing::Unknown | Standing::Unavailable)
                        && matches!(
                            owner.standing(),
                            Standing::Active(_) | Standing::NeedsPrincipal
                        ),
                ))
            })
            .flatten();
        if let Some((changed, is_anonymous, signed_in_on_load)) = settled {
            // The full-page callback sets the cookie outside dispatch(). Only the first
            // confirmed session can prompt peers to re-read it. No identity crosses tabs.
            if signed_in_on_load
                && window().location().pathname().as_deref() == Ok(crate::routes::ME_PATH)
                && google_hint() == Some(super::flow::GoogleHint::Ok)
            {
                announce();
            }
            session
                .google_available
                .set(google_available && is_anonymous);
            session.auth.update(|gate| {
                if changed {
                    gate.invalidate(false);
                }
                if confirmed {
                    gate.checked();
                }
            });
            session.checking.set(false);
        }
    });
}

fn challenge_expiry(response: crate::contract::ChallengeSent) -> Result<Reply, AuthError> {
    vink_intl::timestamp_millis(&response.expires_at)
        .map(Reply::Challenge)
        .ok_or(AuthError::Unexpected { status: 202 })
}

fn accepted_session(state: crate::contract::SessionState) -> Result<Reply, AuthError> {
    if let Some(req) = state.registration_required {
        let expires = vink_intl::timestamp_millis(&req.expires_at)
            .ok_or(AuthError::Unexpected { status: 200 })?;
        return Ok(Reply::RegistrationRequired {
            expires,
            masked_email: req.masked_email,
        });
    }
    match (state.state, state.principal_id) {
        (Kind::Active, Some(_)) | (Kind::NeedsPrincipal, None) => Ok(Reply::Done),
        _ => Err(AuthError::Unexpected { status: 200 }),
    }
}

async fn send(command: Command) -> Result<Reply, AuthError> {
    match command {
        Command::Login(input) => accepted_session(api::login(&input).await?),
        Command::Register(input) => accepted_session(api::register_password(input).await?),
        Command::GoogleStart(next) => api::google_start(next)
            .await
            .map(|started| Reply::GoogleStarted(started.authorize_url)),
        Command::GoogleLinkComplete(code) => {
            accepted_session(api::google_link_complete(code).await?)
        }
        Command::GoogleCancel => api::google_cancel().await.map(|()| Reply::Done),
        Command::RequestEmailCode(email) => {
            challenge_expiry(api::request_sign_in_code(email).await?)
        }
        Command::EmailCode(code) => accepted_session(api::complete_sign_in(code).await?),
        Command::RequestRegistrationCode(email) => {
            challenge_expiry(api::registration_code(email).await?)
        }
        Command::VerifyRegistrationCode(code) => {
            let verified = api::verify_registration_code(code).await?;
            let expires = vink_intl::timestamp_millis(&verified.expires_at)
                .ok_or(AuthError::Unexpected { status: 200 })?;
            Ok(Reply::RegistrationVerified {
                expires,
                masked_email: verified.masked_email,
            })
        }
        Command::RevokeRegistrationSession => api::revoke_registration_session()
            .await
            .map(|()| Reply::Done),
        Command::PenName(name) => api::provision_principal(name).await.map(|_| Reply::Done),
        Command::RequestRecovery(email, previous) => {
            let sent = api::start_recovery(email, previous).await?;
            let expires = vink_intl::timestamp_millis(&sent.expires_at)
                .ok_or(AuthError::Unexpected { status: 202 })?;
            Ok(Reply::RecoveryChallenge(sent.request_id, expires))
        }
        Command::CompleteRecovery(proof) => {
            api::complete_recovery(proof).await?;
            Ok(Reply::Done)
        }
        Command::RecoveryStatus(request, operation) => api::recovery_status(&request, &operation)
            .await
            .map(|receipt| Reply::RecoveryReceipt(receipt.completed)),
        Command::StartDeletion(email) => {
            let sent = api::start_deletion(email).await?;
            Ok(Reply::DeletionChallenge(sent.challenge_id))
        }
        Command::ConfirmDeletion(proof) => {
            let result = api::confirm_deletion(proof).await?;
            Ok(Reply::Deletion(result.state))
        }
        Command::DeletionStatus(id) => {
            let result = api::deletion_status(id).await?;
            Ok(Reply::Deletion(result.state))
        }
        Command::SignOut => api::sign_out().await.map(|()| Reply::Done),
    }
}

pub(super) fn dispatch(
    session: Session,
    epoch: u64,
    command: Command,
    started: impl FnOnce(),
    complete: impl FnOnce(Result<Reply, AuthError>) + 'static,
) {
    let operation = command.operation();
    let allowed = session.standing.with_untracked(|standing| match operation {
        Operation::PasswordLogin
        | Operation::PasswordRegister
        | Operation::GoogleStart
        | Operation::GoogleLinkComplete
        | Operation::GoogleCancel
        | Operation::RegistrationChallenge
        | Operation::RegistrationVerify
        | Operation::RegistrationRevoke
        | Operation::EmailChallenge
        | Operation::RecoveryChallenge
        | Operation::CompleteRecovery
        | Operation::RecoveryStatus
        | Operation::EmailCode => matches!(standing, Standing::Anonymous),
        Operation::PenName => matches!(standing, Standing::NeedsPrincipal),
        Operation::DeletionChallenge | Operation::ConfirmDeletion | Operation::DeletionStatus => {
            !matches!(standing, Standing::Unknown | Standing::Unavailable)
        }
        Operation::SignOut => matches!(
            standing,
            Standing::NeedsPrincipal | Standing::Active(_) | Standing::Suspended
        ),
    });
    if !allowed || session.checking.get_untracked() {
        return;
    }
    let Some(ticket) = session
        .auth
        .try_update(|gate| gate.begin(operation, epoch, now()))
        .flatten()
    else {
        return;
    };
    // Only admitted writes may leave a recovery handle with their page.
    started();
    spawn_local(async move {
        let outcome = send(command).await;
        let error = outcome.as_ref().err().cloned();
        // When email-code sign-in discovers a brand-new mailbox in native mode, no login session
        // was issued: the browser stays Anonymous and transitions straight into Stage 3 setup.
        let needs_registration = matches!(outcome, Ok(Reply::RegistrationRequired { .. }));
        let reread = !needs_registration && operation.reread_session(error.as_ref());
        let changed_cookie = !needs_registration
            && operation.changes_session()
            && error.as_ref().is_none_or(AuthError::uncertain);
        let revoked = outcome.is_ok()
            && matches!(
                operation,
                Operation::SignOut | Operation::ConfirmDeletion | Operation::DeletionStatus
            );
        let owns = session.auth.with_untracked(|gate| gate.owns(ticket));
        session.auth.update(|gate| {
            if reread && (operation != Operation::SignOut || revoked) {
                gate.require_check();
            }
            gate.finish(ticket, error.as_ref(), now());
        });
        if owns {
            complete(outcome);
        }
        if revoked && owns {
            // An exact 204 confirms revocation. Still read the actual cookie afterwards:
            // another tab may also have a response on its way.
            session.google_available.set(false);
            session.owner.update(|owner| {
                let ticket = owner.begin_check();
                owner.settle(ticket, Observation::Anonymous);
            });
            session.auth.update(|gate| gate.invalidate(false));
        }
        if changed_cookie {
            if operation != Operation::SignOut || revoked {
                session.note_cookie_change();
            }
            announce();
        }
        if reread {
            if matches!(
                error,
                Some(
                    AuthError::Unauthenticated | AuthError::AccountDisabled | AuthError::Suspended
                )
            ) || (operation == Operation::SignOut && changed_cookie && !revoked)
            {
                session.owner.update(SessionOwner::recheck_appearance);
            }
            refresh(session);
        }
    });
}

pub(super) fn verified_email(
    session: Session,
    scope: String,
    epoch: u64,
    live: impl Fn() -> bool + 'static,
    complete: impl FnOnce(Result<crate::contract::VerifiedEmail, AuthError>) + 'static,
) {
    let owns = move || {
        session
            .auth
            .with_untracked(|gate| gate.epoch() == epoch && !gate.needs_check())
            && session.profile_scope.try_get_untracked().flatten().as_ref() == Some(&scope)
    };
    let Some(principal) = session.principal.get_untracked().filter(|_| owns()) else {
        return;
    };
    leptos::task::spawn_local_scoped_with_cancellation(async move {
        let outcome = api::verified_email().await.and_then(|status| {
            if status.principal_id == principal {
                Ok(status)
            } else {
                Err(AuthError::Unauthenticated)
            }
        });
        if !owns()
            || !live()
            || session
                .principal
                .with_untracked(|id| id.as_ref() != Some(&principal))
        {
            return;
        }
        let reread = matches!(
            outcome,
            Err(AuthError::Unauthenticated | AuthError::Suspended | AuthError::AccountDisabled)
        );
        complete(outcome);
        if reread {
            session.auth.update(|gate| gate.invalidate(true));
            refresh(session);
        }
    });
}
