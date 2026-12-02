//! Re-authentication (#747 Q14). The App refuses a sensitive operation with
//! `403 reauthentication_required` when the session signed in more than five minutes ago. The
//! dialog runs the same two-factor sign-in; once the App issued the fresh session, the operation
//! the person already confirmed is sent again once. Dismissing the dialog drops it.

use leptos::prelude::*;
use vink_ui::{Button, ButtonVariant, Dialog, DialogRole, DismissPolicy, DismissReason};

use crate::sign_in::TwoStepSignIn;

#[derive(Clone, Copy)]
pub struct Reauth {
    open: RwSignal<bool>,
    retry: StoredValue<Option<Callback<()>>>,
}

impl Reauth {
    pub fn provide() -> Self {
        let reauth = Self {
            open: RwSignal::new(false),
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
        self.retry.set_value(retry);
        self.open.set(true);
    }

    fn close(self) {
        self.retry.set_value(None);
        self.open.set(false);
    }
}

/// Mounted once in the shell.
#[component]
pub fn ReauthDialog() -> impl IntoView {
    let reauth = Reauth::get();
    let done = move |_| {
        let retry = reauth.retry.get_value();
        reauth.close();
        if let Some(retry) = retry {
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
            on_dismiss=move |_: DismissReason| reauth.close()
            actions=move || view! {
                <Button id="reauth-cancel" variant=ButtonVariant::Text
                    on_press=move |_| reauth.close()>"Hủy"</Button>
            }
        >
            {move || reauth.open.get().then(|| view! {
                <TwoStepSignIn id="reauth" submit_label="Gửi mã" on_signed_in=done />
            })}
        </Dialog>
    }
}
