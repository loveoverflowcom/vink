//! Re-authentication (#747 Q14). The App refuses a sensitive operation with
//! `403 reauthentication_required` when the session signed in more than five minutes ago. The
//! dialog runs the same two-factor sign-in; once the App issued the fresh session, the operation
//! the person already confirmed is sent again once. Dismissing the dialog drops it. The dialog
//! names that operation, or why it asks, and the Admin who signs in (#1353).

use leptos::prelude::*;
use vink_ui::{Dialog, DialogRole, DismissPolicy, DismissReason};

use crate::session::AdminSession;
use crate::sign_in::{InDialog, Step, TwoStepSignIn};

const CONFIRM: &str = "Xác nhận";

#[derive(Clone, Copy)]
pub struct Reauth {
    session: AdminSession,
    open: RwSignal<bool>,
    in_flight: RwSignal<bool>,
    /// The operation that waits, as the person confirmed it; empty when only the sign-in is wanted.
    task: RwSignal<String>,
    /// The button that finishes the sign-in and with it the operation.
    act: RwSignal<&'static str>,
    step: RwSignal<Step>,
    retry: StoredValue<Option<(String, Callback<()>)>>,
}

impl Reauth {
    pub fn provide() -> Self {
        let reauth = Self {
            session: AdminSession::get(),
            open: RwSignal::new(false),
            in_flight: RwSignal::new(false),
            task: RwSignal::new(String::new()),
            act: RwSignal::new(CONFIRM),
            step: RwSignal::new(Step::Password),
            retry: StoredValue::new(None),
        };
        provide_context(reauth);
        reauth
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    /// Opens the dialog only to sign in again.
    pub fn sign_in(self, done: Callback<()>) {
        self.request("", CONFIRM, done);
    }

    /// Opens the dialog for `task`; `retry` runs once after a successful sign-in, on the button
    /// `act`.
    pub fn request(self, task: &str, act: &'static str, retry: Callback<()>) {
        if self.open.get_untracked() {
            return;
        }
        self.session.waiting.set(self.session.principal());
        self.retry
            .set_value(self.session.principal().map(|principal| (principal, retry)));
        self.task.set(task.to_owned());
        self.act.set(act);
        self.step.set(Step::Password);
        self.open.set(true);
    }

    pub(crate) fn close(self) {
        self.session.waiting.set(None);
        self.retry.set_value(None);
        self.in_flight.set(false);
        self.open.set(false);
    }

    pub(crate) fn finish(self) {
        let retry = self.retry.write_value().take();
        self.close();
        if let Some((principal, retry)) = retry
            && self.session.principal().as_deref() == Some(&principal)
        {
            retry.run(());
        }
    }
}

/// Mounted once in the shell.
#[component]
pub fn ReauthDialog() -> impl IntoView {
    let reauth = Reauth::get();
    // Unmount the secret inputs on expiry but keep the confirmed action and its owner.
    let visible = Memo::new(move |_| reauth.open.get() && !reauth.session.expired());
    let done = move |_| reauth.finish();
    view! {
        <Dialog
            id="reauth-dialog"
            open=visible
            role=DialogRole::Dialog
            title=Signal::derive(move || match reauth.step.get() {
                Step::Password => "Xác thực lại",
                Step::Code => "Nhập mã email",
                Step::Expired => "Mã đã hết hạn",
            }.to_owned())
            context=Signal::derive(move || match reauth.step.get() {
                Step::Code => "Mã 6 chữ số đã gửi tới email của bạn.",
                _ if reauth.task.with(String::is_empty) => {
                    "Thao tác nhạy cảm cần bạn xác thực trong 5 phút gần nhất."
                }
                _ => "Để tiếp tục: ",
            }.to_owned())
            context_subject=Signal::derive(move || match reauth.step.get() {
                Step::Code => String::new(),
                _ => reauth.task.get(),
            })
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=reauth.in_flight
            on_dismiss=move |_: DismissReason| reauth.close()
        >
            {move || visible.get().then(|| view! {
                <TwoStepSignIn id="reauth" in_flight=reauth.in_flight on_signed_in=done
                    dialog=InDialog {
                        on_cancel: Callback::new(move |_| reauth.close()),
                        act: reauth.act,
                        step: reauth.step,
                    } />
            })}
        </Dialog>
    }
}
