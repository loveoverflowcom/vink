//! Consumer bindings of the Product auth operations (Epic #884 PR 03). The browser auth client
//! (`vink-web-auth`) still speaks JSON during the rollback window; these mappings pin the Web's
//! reading of the provider's Protobuf fixtures so the switch (#892) starts from a tested binding.

use super::auth_pb;
use crate::contract::{
    ChallengeSent, CompleteSignInRequest, CurrentAccount, ModeratorCapabilities,
    PasswordCredentials, ProvisionPrincipalRequest, ProvisionedPrincipal, Registration,
    SessionState, SessionStateKind, StartSignInRequest,
};

type Refusal = &'static str;

impl From<auth_pb::CurrentAccount> for CurrentAccount {
    fn from(pb: auth_pb::CurrentAccount) -> Self {
        Self {
            moderation: pb.moderation.map(|m| ModeratorCapabilities {
                works: m.works,
                comments: m.comments,
            }),
            principal_id: pb.principal_id,
            display_name: pb.display_name,
            avatar: pb.avatar.map(Into::into),
            notification_scope: pb.notification_scope,
        }
    }
}

impl TryFrom<auth_pb::SessionState> for SessionState {
    type Error = Refusal;
    fn try_from(pb: auth_pb::SessionState) -> Result<Self, Refusal> {
        let state = match auth_pb::SessionStateKind::try_from(pb.state) {
            Ok(auth_pb::SessionStateKind::Anonymous) => SessionStateKind::Anonymous,
            Ok(auth_pb::SessionStateKind::NeedsPrincipal) => SessionStateKind::NeedsPrincipal,
            Ok(auth_pb::SessionStateKind::Suspended) => SessionStateKind::Suspended,
            Ok(auth_pb::SessionStateKind::Active) => SessionStateKind::Active,
            _ => return Err("unknown or unspecified session state"),
        };
        Ok(Self {
            state,
            principal_id: pb.principal_id,
            account: pb.account.map(Into::into),
        })
    }
}

impl From<auth_pb::ChallengeSent> for ChallengeSent {
    fn from(pb: auth_pb::ChallengeSent) -> Self {
        Self {
            expires_at: pb.expires_at_rfc3339,
        }
    }
}

impl From<auth_pb::ProvisionedPrincipal> for ProvisionedPrincipal {
    fn from(pb: auth_pb::ProvisionedPrincipal) -> Self {
        Self {
            principal_id: pb.principal_id,
            created: pb.created,
        }
    }
}

impl From<&StartSignInRequest> for auth_pb::EmailChallengeRequest {
    fn from(request: &StartSignInRequest) -> Self {
        Self {
            email: Some(request.email.clone()),
        }
    }
}

impl From<&CompleteSignInRequest> for auth_pb::CompleteSignInRequest {
    fn from(request: &CompleteSignInRequest) -> Self {
        Self {
            code: Some(request.code.clone()),
        }
    }
}

impl From<&PasswordCredentials> for auth_pb::LoginRequest {
    fn from(credentials: &PasswordCredentials) -> Self {
        Self {
            username: Some(credentials.username.clone()),
            password: Some(credentials.password.clone()),
        }
    }
}

impl From<&Registration> for auth_pb::RegisterRequest {
    fn from(registration: &Registration) -> Self {
        Self {
            email: Some(registration.email.clone()),
            code: Some(registration.code.clone()),
            username: Some(registration.credentials.username.clone()),
            password: Some(registration.credentials.password.clone()),
        }
    }
}

impl From<&ProvisionPrincipalRequest> for auth_pb::ProvisionPrincipalRequest {
    fn from(request: &ProvisionPrincipalRequest) -> Self {
        Self {
            pen_name: Some(request.pen_name.clone()),
        }
    }
}
