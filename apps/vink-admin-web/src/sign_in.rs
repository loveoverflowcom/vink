//! Two-factor sign-in (#747 Q14): the password, then the code Identity mails to the account's
//! verified address. The same form signs in and re-authenticates; either way the App issues a
//! new Staff session and the old one is revoked. Secrets live only in the field until the
//! request that consumes them; the password is cleared once the code step starts.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use vink_ui::{
    ActionState, Button, ButtonKind, ButtonVariant, FieldVariant, IconName, InlineNotice, Stack,
    Text, TextField, TextInput, TextKind, TextTone, Tone, TypeRole,
};

use crate::api::proto::{self, auth, operations};
use crate::api::{self, Failure};
use crate::session::{AdminSession, Answer};
use prost::Message;

#[derive(Serialize)]
struct Password<'a> {
    username: &'a str,
    password: &'a str,
}

#[derive(Serialize)]
struct SecondFactor<'a> {
    code: &'a str,
}

/// `202` answer of the password step: only the code's expiry (the handle is an HttpOnly cookie).
#[derive(Deserialize)]
struct CodeSent {
    expires_at: String,
}

impl proto::Encode for Password<'_> {
    fn encode(&self) -> Vec<u8> {
        auth::LoginRequest {
            username: Some(self.username.into()),
            password: Some(self.password.into()),
        }
        .encode_to_vec()
    }
}

impl proto::Encode for SecondFactor<'_> {
    fn encode(&self) -> Vec<u8> {
        auth::CompleteSignInRequest {
            code: Some(self.code.into()),
        }
        .encode_to_vec()
    }
}

impl proto::Decode for CodeSent {
    fn decode(_: u16, bytes: &[u8]) -> Option<Self> {
        let auth::ChallengeSent { expires_at } = auth::ChallengeSent::decode(bytes).ok()?;
        (!expires_at.is_empty()).then_some(Self { expires_at })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Password,
    Code,
}

/// Six digits, spaces removed, as the App expects.
fn code_digits(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

/// `id` prefixes every field id, so the page form and the re-authentication dialog never clash.
#[component]
pub fn TwoStepSignIn(
    id: &'static str,
    /// Runs after the App issued the new Staff session and the shell applied it.
    #[prop(into)]
    on_signed_in: Callback<()>,
    #[prop(optional, into)] submit_label: Option<String>,
    #[prop(optional)] in_flight: Option<RwSignal<bool>>,
    #[prop(default = FieldVariant::AuthTonal)] field_variant: FieldVariant,
) -> impl IntoView {
    let session = AdminSession::get();
    let step = RwSignal::new(Step::Password);
    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let expires = RwSignal::new(None::<String>);
    let error = RwSignal::new(None::<String>);
    let pending = in_flight.unwrap_or_else(|| RwSignal::new(false));
    let submit_label = submit_label.unwrap_or_else(|| "Tiếp tục".into());
    Effect::new(move |_| {
        let field = if step.get() == Step::Code {
            "code"
        } else {
            "username"
        };
        crate::focus_target(format!("{id}-{field}"));
    });

    let send_password = move || {
        if pending.get_untracked() {
            return;
        }
        let name = username.get_untracked().trim().to_owned();
        let secret = password.get_untracked();
        if name.is_empty() || secret.is_empty() {
            error.set(Some("Nhập tên đăng nhập và mật khẩu.".into()));
            return;
        }
        pending.set(true);
        error.set(None);
        leptos::task::spawn_local(async move {
            let reply = api::request_typed::<_, CodeSent>(
                &operations::STAFF_AUTH_LOGIN,
                Some(&Password {
                    username: &name,
                    password: &secret,
                }),
            )
            .await;
            if step.is_disposed() {
                return;
            }
            pending.set(false);
            match reply {
                Ok(sent) => {
                    password.set(String::new());
                    code.set(String::new());
                    expires.set(Some(sent.expires_at));
                    step.set(Step::Code);
                }
                Err(failure) => error.set(Some(failure.message())),
            }
        });
    };

    let send_code = move || {
        if pending.get_untracked() {
            return;
        }
        let Some(digits) = code_digits(&code.get_untracked()) else {
            error.set(Some("Mã gồm 6 chữ số trong email.".into()));
            return;
        };
        pending.set(true);
        error.set(None);
        let generation = session.generation();
        leptos::task::spawn_local(async move {
            let reply = api::request_typed::<_, Answer>(
                &operations::STAFF_AUTH_COMPLETE,
                Some(&SecondFactor { code: &digits }),
            )
            .await;
            if step.is_disposed() || session.generation() != generation {
                // A response can set a cookie even after the originating form has gone away.
                session.refresh();
                return;
            }
            pending.set(false);
            match reply {
                Ok(answer @ Answer::Active { .. }) => {
                    code.set(String::new());
                    step.set(Step::Password);
                    session.signed_in(answer);
                    on_signed_in.run(());
                }
                Ok(_) => error.set(Some(Failure::Ineligible.message())),
                Err(failure @ (Failure::ChallengeClosed | Failure::Ineligible)) => {
                    // The App cleared the challenge cookie: start again from the password.
                    code.set(String::new());
                    step.set(Step::Password);
                    error.set(Some(failure.message()));
                }
                Err(failure) => error.set(Some(failure.message())),
            }
        });
    };

    let state = Signal::derive(move || {
        if pending.get() {
            ActionState::Pending {
                status: "Đang gửi".into(),
            }
        } else {
            ActionState::Enabled
        }
    });
    let error_view = move || {
        error
            .get()
            .map(|message| view! { <InlineNotice tone=Tone::Error message /> })
    };

    view! {
        <div class="vk-admin-sign-in" data-step=move || match step.get() {
            Step::Password => "password",
            Step::Code => "code",
        }>
            {error_view}
            <Show
                when=move || step.get() == Step::Code
                fallback=move || {
                    let label = submit_label.clone();
                    view! {
                        <form id=format!("{id}-form") novalidate on:submit=move |ev| {
                            ev.prevent_default();
                            send_password();
                        }>
                            <Stack gap=vink_ui::Space::S4>
                                <TextField id=format!("{id}-username") label="Tên đăng nhập" variant=field_variant
                                    value=username autocomplete="username" required=true leading=IconName::Person
                                    on_input=move |input: TextInput| username.set(input.value) />
                                <TextField id=format!("{id}-password") label="Mật khẩu" variant=field_variant
                                    kind=TextKind::Password reveal_password=true value=password
                                    autocomplete="current-password" required=true leading=IconName::Key
                                    on_input=move |input: TextInput| password.set(input.value) />
                                <Button id=format!("{id}-submit") kind=ButtonKind::Submit state=state
                                    variant=ButtonVariant::Filled>{label}</Button>
                            </Stack>
                        </form>
                    }
                }
            >
                <form id=format!("{id}-code-form") novalidate on:submit=move |ev| {
                    ev.prevent_default();
                    send_code();
                }>
                    <Stack gap=vink_ui::Space::S4>
                        <Text role=TypeRole::Body tone=TextTone::Muted>
                            "Mã 6 chữ số đã được gửi tới email đã xác minh của tài khoản. Mã dùng một lần và hết hạn sau 10 phút."
                        </Text>
                        <TextField id=format!("{id}-code") label="Mã email" variant=field_variant
                            value=code autocomplete="one-time-code" required=true max_length=12
                            leading=IconName::Mail
                            on_input=move |input: TextInput| code.set(input.value) />
                        <Stack direction=vink_ui::Direction::Row gap=vink_ui::Space::S2 wrap=true>
                            <Button id=format!("{id}-code-submit") kind=ButtonKind::Submit state=state
                                variant=ButtonVariant::Filled>"Xác nhận"</Button>
                            <Button id=format!("{id}-back") variant=ButtonVariant::Text
                                state=state
                                on_press=move |_| {
                                    code.set(String::new());
                                    error.set(None);
                                    step.set(Step::Password);
                                }>"Nhập lại mật khẩu"</Button>
                        </Stack>
                        <span hidden data-expires=move || expires.get()></span>
                    </Stack>
                </form>
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_six_digits_after_removing_spaces() {
        assert_eq!(code_digits(" 042 917 ").as_deref(), Some("042917"));
        for bad in ["", "04291", "0429170", "04291a", "٠٤٢٩١٧"] {
            assert_eq!(code_digits(bad), None, "{bad:?}");
        }
    }

    /// The password step answers the App-owned challenge shape: only the expiry.
    #[test]
    fn the_code_sent_answer_is_the_app_owned_fixture() {
        let raw = std::fs::read_to_string(format!(
            "{}/../../services/vink-app/contracts/http/v1/fixtures/staff.login.second_factor.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let sent: CodeSent = serde_json::from_str(&raw).unwrap();
        assert_eq!(sent.expires_at, "2026-12-02T09:10:00Z");
    }
}
