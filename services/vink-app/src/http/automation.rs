//! The program (bot) branch of the HTTP edge (#1280): who may enter it and what it may reach.
//!
//! [`guard`] wraps the whole router, so it decides before any handler, public route, alias,
//! document renderer or fallback. A request that carries the automation token prefix never
//! continues as a guest or as the owner of a cookie: it is either refused here or continues with
//! an [`AutomationActor`]. Every other request passes through untouched.
//!
//! The policy compares the method and the route template Axum matched, never the raw path. A
//! route that is not in [`ALLOWED`], including one added later, is closed to programs.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, MatchedPath, Request, State};
use axum::http::{Extensions, HeaderValue, Method, header};
use axum::middleware::Next;
use axum::response::Response;

use super::wire::{WireFormat, encode_error, negotiate_accept};
use super::{ApiError, AppState, client_network};
use crate::application::ports::StoreError;
use crate::domain::abuse::{AUTOMATION_REJECTED, AUTOMATION_WRITE, Admission, Network};
use crate::domain::ids::PrincipalId;
use crate::identity::{
    AutomationCredential, AutomationPresented, Resolution, bind, presented_automation_credential,
};

/// The V1 operations of a bot token (`docs/domains/accounts/bot-accounts.md`, section 3). `HEAD`
/// follows `GET`.
const ALLOWED: [(Method, &str); 12] = [
    (Method::GET, "/api/v1/auth/session/account"),
    (Method::GET, "/api/v1/author/works"),
    (Method::GET, "/api/v1/works/{work_id}/publication/state"),
    (Method::GET, "/api/v1/works/{work_id}/publication/review"),
    (Method::POST, "/api/v1/drafts"),
    (Method::GET, "/api/v1/drafts/{work_id}"),
    (Method::PUT, "/api/v1/drafts/{work_id}"),
    (Method::GET, "/api/v1/drafts/{work_id}/tags"),
    (Method::PUT, "/api/v1/drafts/{work_id}/tags"),
    (Method::POST, "/api/v1/works/{work_id}/snapshots"),
    (
        Method::POST,
        "/api/v1/works/{work_id}/publication/request-public",
    ),
    (
        Method::POST,
        "/api/v1/works/{work_id}/publication/set-private",
    ),
];

fn allowed(method: &Method, template: Option<&str>) -> bool {
    let method = if *method == Method::HEAD {
        &Method::GET
    } else {
        method
    };
    template.is_some_and(|template| {
        ALLOWED
            .iter()
            .any(|(allowed, path)| allowed == method && *path == template)
    })
}

/// A bot whose token Identity confirmed for `automation` in this request, bound to an active
/// principal, on an allowed operation. Only [`guard`] can make one.
#[derive(Debug, Clone, Copy)]
pub(super) struct AutomationActor {
    principal: PrincipalId,
    pub(super) expires_at: time::OffsetDateTime,
}

/// The bot acting in this request, if [`guard`] admitted one.
pub(super) fn actor(extensions: &Extensions) -> Option<PrincipalId> {
    extensions.get::<AutomationActor>().map(|bot| bot.principal)
}

pub(super) async fn guard(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let token = match presented_automation_credential(request.headers()) {
        AutomationPresented::None => return next.run(request).await,
        AutomationPresented::Token(token) => Some(token.to_owned()),
        AutomationPresented::Refused => None,
    };
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0);
    let entry = Entry {
        token,
        network: client_network(&state, request.headers(), peer),
        allowed: allowed(
            request.method(),
            request
                .extensions()
                .get::<MatchedPath>()
                .map(MatchedPath::as_str),
        ),
        writes: !request.method().is_safe(),
    };
    let mut response = match entry.admit(&state).await {
        Ok(actor) => {
            request.extensions_mut().insert(actor);
            next.run(request).await
        }
        Err(error) => {
            // The refusal follows `Accept` like the route would; an unusable one reads JSON.
            let format =
                negotiate_accept(request.headers(), WireFormat::Json).unwrap_or(WireFormat::Json);
            encode_error(format, error, true)
        }
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// What [`guard`] read from a request that carries the token prefix.
struct Entry {
    /// `None`: the prefix came in a shape this branch refuses as a whole.
    token: Option<String>,
    network: Option<Network>,
    allowed: bool,
    writes: bool,
}

impl Entry {
    async fn admit(self, state: &AppState) -> Result<AutomationActor, ApiError> {
        if !state.automation_enabled {
            return Err(ApiError::Unauthenticated);
        }
        let Some(token) = &self.token else {
            return Err(self.rejected(state).await);
        };
        // Before Identity: a program that sends its token everywhere costs nothing there, and the
        // answer says nothing about the token.
        if !self.allowed {
            return Err(ApiError::Forbidden);
        }
        let (subject, expires_at) = match state.identity.verify_automation(token).await {
            AutomationCredential::Subject {
                subject,
                expires_at,
            } => (subject, expires_at),
            AutomationCredential::Rejected => return Err(self.rejected(state).await),
            AutomationCredential::Unavailable => return Err(ApiError::DependencyUnavailable),
        };
        let lookup = state.directory.lookup(&subject).await;
        let bot = match bind(subject, lookup) {
            Resolution::Principal(bot) => bot,
            Resolution::Suspended(_) => return Err(ApiError::PrincipalSuspended),
            Resolution::Unavailable => {
                tracing::warn!("principal directory could not decide a bot");
                return Err(ApiError::DependencyUnavailable);
            }
            Resolution::Unbound(_) | Resolution::Anonymous => {
                tracing::warn!("a valid automation token has no bot; run `vink-app bot create`");
                return Err(ApiError::Unauthenticated);
            }
        };
        if self.writes {
            within(state.limiter.admit_principal(&AUTOMATION_WRITE, bot).await)?;
        }
        Ok(AutomationActor {
            principal: bot,
            expires_at,
        })
    }

    /// Counts one refused token of this network. The same `401` whatever was wrong with it, until
    /// the network passes its ceiling. A valid token from that network is never counted or held.
    async fn rejected(&self, state: &AppState) -> ApiError {
        let Some(network) = self.network else {
            tracing::error!("automation request without a peer address; refused");
            return ApiError::DependencyUnavailable;
        };
        within(state.limiter.admit(&AUTOMATION_REJECTED, network).await)
            .err()
            .unwrap_or(ApiError::Unauthenticated)
    }
}

/// An unreachable counter is `503`, so an outage never switches a ceiling off.
fn within(admission: Result<Admission, StoreError>) -> Result<(), ApiError> {
    match admission {
        Ok(Admission::Admitted) => Ok(()),
        Ok(Admission::Refused {
            retry_after_seconds,
        }) => {
            tracing::warn!("automation request refused: ceiling");
            Err(ApiError::RateLimited {
                retry_after_seconds: Some(retry_after_seconds),
            })
        }
        Err(_) => {
            tracing::warn!("automation ceiling cannot be counted");
            Err(ApiError::DependencyUnavailable)
        }
    }
}

#[cfg(test)]
mod tests;
