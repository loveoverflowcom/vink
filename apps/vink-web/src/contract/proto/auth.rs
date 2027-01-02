//! Product auth mappings from the provider's generated schema into Web-owned DTOs.

use crate::contract::wire::WireDecode;

use super::auth_pb;
use crate::contract::{
    ChallengeSent, CompleteSignInRequest, CurrentAccount, GoogleSignInStartRequest,
    GoogleSignInStarted, ModeratorCapabilities, PasswordCredentials, ProvisionPrincipalRequest,
    ProvisionedPrincipal, Registration, RegistrationRequired, RegistrationVerified, SessionState,
    SessionStateKind, StartSignInRequest, VerifyRegistrationCodeRequest,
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
            web_push_available: pb.web_push_available,
            account_kind: (!pb.account_kind.is_empty()).then_some(pb.account_kind),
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
            registration_required: pb.registration_required.map(|req| RegistrationRequired {
                expires_at: req.expires_at_rfc3339,
                masked_email: req.masked_email,
            }),
            google_available: pb.google_available,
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

impl From<auth_pb::RegistrationVerified> for RegistrationVerified {
    fn from(pb: auth_pb::RegistrationVerified) -> Self {
        Self {
            expires_at: pb.expires_at_rfc3339,
            masked_email: pb.masked_email,
        }
    }
}

impl From<&VerifyRegistrationCodeRequest> for auth_pb::VerifyRegistrationCodeRequest {
    fn from(request: &VerifyRegistrationCodeRequest) -> Self {
        Self {
            code: Some(request.code.clone()),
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

impl From<&GoogleSignInStartRequest> for auth_pb::GoogleSignInStartRequest {
    fn from(request: &GoogleSignInStartRequest) -> Self {
        Self {
            next: request.next.clone(),
        }
    }
}

impl From<auth_pb::GoogleSignInStarted> for GoogleSignInStarted {
    fn from(pb: auth_pb::GoogleSignInStarted) -> Self {
        Self {
            authorize_url: pb.authorize_url,
        }
    }
}

impl WireDecode for GoogleSignInStarted {
    type Proto = auth_pb::GoogleSignInStarted;
}

impl From<&PasswordCredentials> for auth_pb::LoginRequest {
    fn from(credentials: &PasswordCredentials) -> Self {
        Self {
            username: credentials.username.clone(),
            password: Some(credentials.password.clone()),
            email: credentials.email.clone(),
        }
    }
}

impl From<&Registration> for auth_pb::RegisterRequest {
    fn from(registration: &Registration) -> Self {
        Self {
            email: registration.email.clone(),
            code: registration.code.clone(),
            username: None,
            password: Some(registration.password.clone()),
        }
    }
}

#[cfg(any(test, feature = "browser"))]
impl From<&crate::contract::DeletionProof> for auth_pb::AccountDeletionConfirmRequest {
    fn from(proof: &crate::contract::DeletionProof) -> Self {
        use crate::contract::DeletionMethod;
        use auth_pb::account_deletion_confirm_request::Method;
        let operation_id = Some(proof.operation_id.clone());
        let method = match &proof.method {
            DeletionMethod::Password {
                email,
                username,
                password,
            } => Method::Password(auth_pb::AccountDeletionPasswordProof {
                operation_id,
                username: username.clone(),
                password: Some(password.clone()),
                email: email.clone(),
            }),
            DeletionMethod::EmailCode { challenge_id, code } => {
                Method::EmailCode(auth_pb::AccountDeletionEmailCodeProof {
                    operation_id,
                    challenge_id: Some(challenge_id.clone()),
                    code: Some(code.clone()),
                })
            }
        };
        Self {
            method: Some(method),
        }
    }
}

impl TryFrom<auth_pb::AccountDeletionReceipt> for crate::contract::DeletionReceipt {
    type Error = Refusal;
    fn try_from(receipt: auth_pb::AccountDeletionReceipt) -> Result<Self, Refusal> {
        use crate::contract::DeletionStage;
        let state = match auth_pb::AccountDeletionStage::try_from(receipt.state) {
            Ok(auth_pb::AccountDeletionStage::Accepted) => DeletionStage::Accepted,
            Ok(auth_pb::AccountDeletionStage::Deleted) => DeletionStage::Deleted,
            _ => return Err("unknown or unspecified account deletion stage"),
        };
        Ok(Self { state })
    }
}

impl WireDecode for crate::contract::DeletionReceipt {
    type Proto = auth_pb::AccountDeletionReceipt;

    fn matches_status(&self, status: u16) -> bool {
        use crate::contract::DeletionStage;
        match self.state {
            DeletionStage::Accepted => status == 202,
            DeletionStage::Deleted => status == 200,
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

impl WireDecode for SessionState {
    type Proto = auth_pb::SessionState;
}

impl From<super::common_pb::Empty> for () {
    fn from(_: super::common_pb::Empty) -> Self {}
}

impl WireDecode for () {
    type Proto = super::common_pb::Empty;
}

#[cfg(feature = "browser")]
mod browser {
    use super::*;
    use crate::contract::wire::WireEncode;
    use crate::contract::{
        DeletionChallenge, DeletionProof, DeletionStatus, RecoveryChallenge, RecoveryProof,
        RecoveryReceipt, RecoveryStart, VerifiedEmail,
    };

    macro_rules! request {
        ($dto:ty, $proto:ident) => {
            impl WireEncode for $dto {
                type Proto = auth_pb::$proto;

                fn to_proto(&self) -> Self::Proto {
                    self.into()
                }
            }
        };
    }

    request!(StartSignInRequest, EmailChallengeRequest);
    request!(VerifyRegistrationCodeRequest, VerifyRegistrationCodeRequest);
    request!(CompleteSignInRequest, CompleteSignInRequest);
    request!(GoogleSignInStartRequest, GoogleSignInStartRequest);
    request!(PasswordCredentials, LoginRequest);
    request!(Registration, RegisterRequest);
    request!(ProvisionPrincipalRequest, ProvisionPrincipalRequest);
    request!(RecoveryStart, PasswordResetStartRequest);
    request!(RecoveryProof, PasswordResetCompleteRequest);
    request!(DeletionProof, AccountDeletionConfirmRequest);
    request!(DeletionStatus, AccountDeletionStatusRequest);

    impl From<&RecoveryStart> for auth_pb::PasswordResetStartRequest {
        fn from(request: &RecoveryStart) -> Self {
            Self {
                email: Some(request.email.clone()),
                previous_request_id: request.previous_request_id.clone(),
            }
        }
    }

    impl From<&RecoveryProof> for auth_pb::PasswordResetCompleteRequest {
        fn from(proof: &RecoveryProof) -> Self {
            Self {
                request_id: Some(proof.request_id.clone()),
                operation_id: Some(proof.operation_id.clone()),
                code: Some(proof.code.clone()),
                password: Some(proof.password.clone()),
            }
        }
    }

    impl From<&DeletionStatus> for auth_pb::AccountDeletionStatusRequest {
        fn from(status: &DeletionStatus) -> Self {
            Self {
                operation_id: Some(status.operation_id.clone()),
            }
        }
    }

    impl WireDecode for CurrentAccount {
        type Proto = auth_pb::CurrentAccount;
    }

    impl WireDecode for ChallengeSent {
        type Proto = auth_pb::ChallengeSent;
    }

    impl WireDecode for RegistrationVerified {
        type Proto = auth_pb::RegistrationVerified;
    }

    impl WireDecode for ProvisionedPrincipal {
        type Proto = auth_pb::ProvisionedPrincipal;
    }

    impl From<auth_pb::VerifiedEmail> for VerifiedEmail {
        fn from(email: auth_pb::VerifiedEmail) -> Self {
            Self {
                principal_id: email.principal_id,
                verified_email: email.verified_email,
            }
        }
    }

    impl WireDecode for VerifiedEmail {
        type Proto = auth_pb::VerifiedEmail;
    }

    impl From<auth_pb::PasswordResetPending> for RecoveryChallenge {
        fn from(challenge: auth_pb::PasswordResetPending) -> Self {
            Self {
                request_id: challenge.request_id,
                expires_at: challenge.expires_at_rfc3339,
            }
        }
    }

    impl WireDecode for RecoveryChallenge {
        type Proto = auth_pb::PasswordResetPending;
    }

    impl From<auth_pb::PasswordResetStatus> for RecoveryReceipt {
        fn from(status: auth_pb::PasswordResetStatus) -> Self {
            Self {
                completed: status.completed,
            }
        }
    }

    impl WireDecode for RecoveryReceipt {
        type Proto = auth_pb::PasswordResetStatus;
    }

    impl From<auth_pb::AccountDeletionChallenge> for DeletionChallenge {
        fn from(challenge: auth_pb::AccountDeletionChallenge) -> Self {
            Self {
                challenge_id: challenge.challenge_id,
            }
        }
    }

    impl WireDecode for DeletionChallenge {
        type Proto = auth_pb::AccountDeletionChallenge;
    }
}
