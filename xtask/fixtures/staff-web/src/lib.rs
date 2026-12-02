//! Test consumer of the Staff contract. App owns admission and Identity owns the session.
use gloo_net::http::Request;
use leptos::prelude::*;
use serde::Deserialize;
use vink_web_auth::{
    AppScope, AuthConfig, ChannelNamespace, Observation, Projection, SessionOwner, Settlement,
    Standing, browser::TabChannel,
};
use wasm_bindgen::prelude::*;
use web_sys::{RequestCache, RequestCredentials, RequestMode};

const AUTH: AuthConfig = AuthConfig {
    app_scope: AppScope::new("staff-fixture"),
    channel: ChannelNamespace::new("vink-staff-fixture-session"),
};
const SESSION: &str = "/api/v1/staff/auth/session";

#[derive(Clone, PartialEq, Deserialize)]
struct Staff {
    principal_id: String,
    display_name: String,
}

impl Projection for Staff {
    fn principal_id(&self) -> &str {
        &self.principal_id
    }
}

#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Answer {
    Anonymous,
    Ineligible,
    Active { staff: Staff },
}

async fn observe() -> Result<Answer, ()> {
    let response = Request::get(SESSION)
        .mode(RequestMode::SameOrigin)
        .credentials(RequestCredentials::SameOrigin)
        .cache(RequestCache::NoStore)
        .send()
        .await
        .map_err(|_| ())?;
    if response.status() != 200 {
        return Err(());
    }
    response.json().await.map_err(|_| ())
}

#[component]
fn SessionProbe() -> impl IntoView {
    let owner = StoredValue::new(SessionOwner::new(AUTH.app_scope));
    let status = RwSignal::new("checking");
    let completed = RwSignal::new(0u32);
    let name = RwSignal::new(String::new());
    let refresh = move || {
        let ticket = owner.write_value().begin_check();
        leptos::task::spawn_local(async move {
            let reply = observe().await;
            let state = match reply {
                Ok(Answer::Anonymous) => "anonymous",
                Ok(Answer::Ineligible) => "ineligible",
                Ok(Answer::Active { .. }) => "active",
                Err(()) => "unavailable",
            };
            let observation = match reply {
                Ok(Answer::Active { staff }) => Observation::Active(staff),
                Ok(Answer::Anonymous | Answer::Ineligible) => Observation::Anonymous,
                Err(()) => Observation::Unavailable,
            };
            completed.update(|count| *count += 1);
            let mut owner = owner.write_value();
            if owner.settle(ticket, observation) != Settlement::Stale {
                name.set(match (state, owner.standing()) {
                    ("active", Standing::Active(staff)) => staff.display_name.clone(),
                    _ => String::new(),
                });
                status.set(state);
            }
        });
    };
    let channel = StoredValue::new_local(TabChannel::open(AUTH.channel, move || {
        owner.write_value().expect_session_change();
        refresh();
    }));
    refresh();
    let logout = Action::new_local(move |_: &()| async move {
        owner.write_value().expect_session_change();
        let _ = Request::delete(SESSION)
            .mode(RequestMode::SameOrigin)
            .credentials(RequestCredentials::SameOrigin)
            .send()
            .await;
        channel.with_value(|channel| {
            if let Some(channel) = channel {
                channel.announce();
            }
        });
        refresh();
    });
    view! {
        <main class="grid gap-2">
            <h1>"Kiểm chứng phiên nhân sự"</h1>
            <output id="staff-standing" data-state=move || status.get() data-reads=move || completed.get()>{move || name.get()}</output>
            <button id="staff-read" on:click=move |_| refresh()>"Đọc lại phiên"</button>
            <button id="staff-logout" disabled=move || logout.pending().get()
                on:click=move |_| { logout.dispatch(()); }>"Đăng xuất"</button>
        </main>
    }
}

#[wasm_bindgen(start)]
pub fn mount() {
    leptos::mount::mount_to_body(SessionProbe);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_decodes_the_app_owned_session_examples() {
        let active = include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/staff.session.active.json"
        );
        let anonymous = include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/staff.session.anonymous.json"
        );
        let ineligible = include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/staff.session.ineligible.json"
        );
        let Answer::Active { staff } = serde_json::from_str(active).unwrap() else {
            panic!("expected active Staff")
        };
        assert!(!staff.principal_id().is_empty());
        assert!(matches!(
            serde_json::from_str(anonymous),
            Ok(Answer::Anonymous)
        ));
        assert!(matches!(
            serde_json::from_str(ineligible),
            Ok(Answer::Ineligible)
        ));
        assert!(serde_json::from_str::<Answer>(r#"{"state":"active","account":{}}"#).is_err());
    }
}
