//! Re-authentication (#747 Q14). The App refuses a sensitive operation with
//! `403 reauthentication_required` when the session signed in more than five minutes ago. The
//! dialog runs the same two-factor sign-in; once the App issued the fresh session, the operation
//! the person already confirmed is sent again once. Dismissing the dialog drops it.

use leptos::prelude::*;
use vink_ui::{
    Button, ButtonVariant, Dialog, DialogRole, DismissPolicy, DismissReason, FieldVariant,
};

use crate::session::AdminSession;
use crate::sign_in::TwoStepSignIn;

#[derive(Clone, Copy)]
pub struct Reauth {
    session: AdminSession,
    open: RwSignal<bool>,
    in_flight: RwSignal<bool>,
    retry: StoredValue<Option<(String, Callback<()>)>>,
}

impl Reauth {
    pub fn provide() -> Self {
        let reauth = Self {
            session: AdminSession::get(),
            open: RwSignal::new(false),
            in_flight: RwSignal::new(false),
            retry: StoredValue::new(None),
        };
        provide_context(reauth);
        reauth
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    /// Opens the dialog; `retry` runs once after a successful sign-in.
    pub fn request(self, retry: Option<Callback<()>>) {
        if self.open.get_untracked() {
            return;
        }
        self.retry.set_value(self.session.principal().zip(retry));
        self.open.set(true);
    }

    pub(crate) fn close(self) {
        self.retry.set_value(None);
        self.in_flight.set(false);
        self.open.set(false);
    }
}

/// Mounted once in the shell.
#[component]
pub fn ReauthDialog() -> impl IntoView {
    let reauth = Reauth::get();
    let session = AdminSession::get();
    let done = move |_| {
        let retry = reauth.retry.write_value().take();
        reauth.close();
        if let Some((principal, retry)) = retry
            && session.principal().as_deref() == Some(&principal)
        {
            retry.run(());
        }
    };
    view! {
        <Dialog
            id="reauth-dialog"
            open=reauth.open
            role=DialogRole::Dialog
            title=Signal::stored("Xác thực lại".to_string())
            context=Signal::stored(
                "Thao tác này cần đăng nhập trong 5 phút gần nhất. Nhập lại mật khẩu và mã email; phiên quản trị sẽ được cấp mới.".to_string(),
            )
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=reauth.in_flight
            on_dismiss=move |_: DismissReason| reauth.close()
            actions=move || view! {
                <Button id="reauth-cancel" variant=ButtonVariant::Text
                    state=Signal::derive(move || if reauth.in_flight.get() {
                        vink_ui::ActionState::Disabled { reason: None }
                    } else { vink_ui::ActionState::Enabled })
                    on_press=move |_| reauth.close()>"Hủy"</Button>
            }
        >
            {move || reauth.open.get().then(|| view! {
                <TwoStepSignIn id="reauth" submit_label="Gửi mã" in_flight=reauth.in_flight
                    field_variant=FieldVariant::Underline on_signed_in=done />
            })}
        </Dialog>
    }
}
