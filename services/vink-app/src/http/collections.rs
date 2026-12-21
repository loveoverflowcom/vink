use std::{future::Future, net::SocketAddr, pin::Pin, sync::Arc};

use axum::{
    Router,
    extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, RawQuery, State},
    http::{HeaderMap, HeaderValue, Request, StatusCode, header, request::Parts},
    routing::{get, post},
};
use tower_http::set_header::SetResponseHeaderLayer;
use uuid::Uuid;

use super::auth::staff::StaffAdmin;
use super::proto::{ReadingContextAnswer, vink::staff::moderation::v1 as staff_pb};
use super::wire::{
    FromProto, ToProto, WireBody, WireBodyRejection, Wired, required, required_uuid,
};
use super::{
    Actor, ApiError, AppState, PrivateSession, contract::collections as wire, drafts::decode,
};
use crate::{
    application::collections::{
        CollectionError, CollectionRepository, Command, CommitIdentity, MetadataVerdict,
        PublicScope, WriteAuthority, metadata,
    },
    domain::{
        collections::Error,
        ids::{CollectionId, PrincipalId, WorkId},
    },
    identity::{
        CommitCredential, IdentityResolver, StaffCredential, StaffPresented, presented_credential,
        presented_staff_credential,
    },
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/me/collections", get(owner_list).post(create))
        .route("/me/collections/{collection_id}", get(owner_detail))
        .route("/me/collections/{collection_id}/commands", post(change))
        .route("/collections/{collection_id}", get(public_detail))
        .route("/authors/{handle}/collections", get(author_list))
        .route("/works/{work_id}/collections", get(related))
        .route(
            "/works/{work_id}/collections/{collection_id}/context",
            get(context),
        )
        .route_layer(axum::middleware::from_fn(super::wire::negotiate))
        .layer(DefaultBodyLimit::max(104 * 1024))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

pub(super) fn staff_routes() -> Router<AppState> {
    Router::new()
        .route("/moderation/collection-metadata", get(pending))
        .route("/moderation/collection-metadata/decisions", post(decide))
        .layer(DefaultBodyLimit::max(104 * 1024))
}

struct CollectionSession {
    resolver: Arc<dyn IdentityResolver>,
    request: Parts,
    peer: Option<SocketAddr>,
    principal: PrincipalId,
}

impl FromRequestParts<AppState> for CollectionSession {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let Actor(actor) = Actor::from_request_parts(parts, state).await?;
        let principal = actor.ok_or(ApiError::Unauthenticated)?;
        if presented_credential(parts).is_none()
            && state.identity.local_discussion_fixture_scope().is_none()
        {
            return Err(ApiError::Unauthenticated);
        }
        check_write_principal(&parts.headers, principal)?;
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0);
        let (mut request, _) = Request::new(()).into_parts();
        request.headers = parts.headers.clone();
        Ok(Self {
            resolver: state.identity.clone(),
            request,
            peer,
            principal,
        })
    }
}

struct StaffCollectionSession {
    resolver: Arc<dyn IdentityResolver>,
    credential: String,
    principal: PrincipalId,
}

impl FromRequestParts<AppState> for StaffCollectionSession {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let StaffAdmin { principal, .. } = StaffAdmin::from_request_parts(parts, state).await?;
        check_write_principal(&parts.headers, principal)?;
        let StaffPresented::Cookie(credential) = presented_staff_credential(parts) else {
            return Err(ApiError::Unauthenticated);
        };
        Ok(Self {
            resolver: state.identity.clone(),
            principal,
            credential: credential.to_owned(),
        })
    }
}

fn check_write_principal(headers: &HeaderMap, principal: PrincipalId) -> Result<(), ApiError> {
    let expected = header_uuid(headers, "x-vink-expected-principal", "expected_principal")?;
    if principal.as_uuid() != expected {
        return Err(ApiError::CollectionForbidden);
    }
    Ok(())
}

impl WriteAuthority for CollectionSession {
    fn principal(&self) -> PrincipalId {
        self.principal
    }

    fn verify(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<CommitIdentity, CollectionError>> + Send + '_>> {
        Box::pin(async move {
            commit_identity(
                self.resolver
                    .verify_for_commit(&self.request, self.peer)
                    .await,
            )
        })
    }
}

impl WriteAuthority for StaffCollectionSession {
    fn principal(&self) -> PrincipalId {
        self.principal
    }

    fn verify(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<CommitIdentity, CollectionError>> + Send + '_>> {
        Box::pin(async move {
            let verified = match self.resolver.verify_staff(&self.credential).await {
                StaffCredential::Subject(facts) => CommitCredential::Subject(facts.subject),
                StaffCredential::Rejected => CommitCredential::Rejected,
                StaffCredential::Unavailable => CommitCredential::Unavailable,
            };
            commit_identity(verified)
        })
    }
}

fn commit_identity(verified: CommitCredential) -> Result<CommitIdentity, CollectionError> {
    match verified {
        CommitCredential::Subject(subject) => Ok(CommitIdentity::Native(subject)),
        CommitCredential::Principal(id) => Ok(CommitIdentity::Resolved(id)),
        CommitCredential::Unavailable => Err(crate::application::ports::StoreError::Unavailable(
            "identity could not reverify the collection command".into(),
        )
        .into()),
        CommitCredential::Rejected => Err(CollectionError::Unauthenticated),
    }
}

fn invalid(field: &'static str) -> ApiError {
    ApiError::Validation {
        field,
        message: format!("invalid {field}"),
    }
}

impl From<CollectionError> for ApiError {
    fn from(error: CollectionError) -> Self {
        match error {
            CollectionError::Store(error) => error.into(),
            CollectionError::Unauthenticated => Self::Unauthenticated,
            CollectionError::Forbidden => Self::CollectionForbidden,
            CollectionError::KeyReused => Self::CollectionKeyReused,
            CollectionError::LimitReached => Self::CollectionLimit,
            CollectionError::Invalid(field) => invalid(field),
            CollectionError::InvalidCursor => invalid("cursor"),
            CollectionError::Domain(error) => match error {
                Error::NotFound | Error::WorkUnavailable | Error::ForeignWork => Self::NotFound,
                Error::OrderConflict { current } => Self::CollectionConflict {
                    current,
                    field: "expected_order_version",
                },
                Error::MetadataConflict { current } => Self::CollectionConflict {
                    current,
                    field: "expected_metadata_version",
                },
                Error::InvalidOrder => invalid("work_ids"),
                Error::StaleReview => Self::CollectionReviewStale,
                Error::VersionExhausted | Error::InvalidStoredState => Self::Internal,
            },
        }
    }
}

fn header_uuid(
    headers: &HeaderMap,
    name: &'static str,
    field: &'static str,
) -> Result<Uuid, ApiError> {
    let mut values = headers.get_all(name).iter();
    values
        .next()
        .and_then(|value| value.to_str().ok())
        .and_then(|raw| Uuid::try_parse(raw).ok())
        .filter(|_| values.next().is_none())
        .ok_or_else(|| invalid(field))
}

fn command_key(headers: &HeaderMap) -> Result<Uuid, ApiError> {
    header_uuid(headers, "idempotency-key", "idempotency_key")
}

fn cursor(raw: RawQuery) -> Result<Option<String>, ApiError> {
    let Some(raw) = raw.0.filter(|raw| !raw.is_empty()) else {
        return Ok(None);
    };
    let value = raw
        .strip_prefix("cursor=")
        .filter(|raw| !raw.contains('&'))
        .ok_or_else(|| invalid("query"))?;
    // The adapter checks eligibility before interpreting even a malformed cursor string.
    Ok(Some(decode(value).unwrap_or_default()))
}

fn collection_id(raw: &str) -> Result<CollectionId, ApiError> {
    CollectionId::parse(raw)
        .filter(|id| !id.as_uuid().is_nil())
        .ok_or(ApiError::NotFound)
}

fn work_id(raw: &str) -> Result<WorkId, ApiError> {
    WorkId::parse(raw).ok_or(ApiError::NotFound)
}

/// A negotiated command body: malformed JSON keeps its historical `body` refusal; a Protobuf
/// refusal names the missing field.
fn wire_body<T>(payload: Result<WireBody<T>, WireBodyRejection>) -> Result<T, ApiError> {
    match payload {
        Ok(WireBody(value)) => Ok(value),
        Err(WireBodyRejection::Json(_)) => Err(invalid("body")),
        Err(WireBodyRejection::Api(error)) => Err(error),
    }
}

async fn create(
    State(app): State<AppState>,
    session: CollectionSession,
    headers: HeaderMap,
    payload: Result<WireBody<wire::MetadataInput>, WireBodyRejection>,
) -> Result<(StatusCode, Wired<wire::CommandReceipt>), ApiError> {
    let command = Command::Create(wire_body(payload)?.validate()?);
    let receipt = app
        .vink
        .change_collection(&session, command_key(&headers)?, command)
        .await?;
    Ok((StatusCode::CREATED, Wired(receipt.into())))
}

async fn change(
    State(app): State<AppState>,
    session: CollectionSession,
    Path(raw): Path<String>,
    headers: HeaderMap,
    payload: Result<WireBody<wire::CommandRequest>, WireBodyRejection>,
) -> Result<Wired<wire::CommandReceipt>, ApiError> {
    use wire::CommandRequest as Input;
    let id = collection_id(&raw)?;
    let command = match wire_body(payload)? {
        Input::Edit {
            expected_metadata_version,
            name,
            description,
        } => Command::Edit(id, expected_metadata_version, metadata(name, description)?),
        Input::Delete => Command::Delete(id),
        Input::Add { work_id } => Command::Add(id, WorkId::from_uuid(work_id)),
        Input::Remove { work_id } => Command::Remove(id, WorkId::from_uuid(work_id)),
        Input::Reorder {
            expected_order_version,
            work_ids,
        } => Command::Reorder(
            id,
            expected_order_version,
            work_ids.into_iter().map(WorkId::from_uuid).collect(),
        ),
        Input::RequestPublic {
            expected_metadata_version,
        } => Command::RequestPublic(id, expected_metadata_version),
        Input::MakePrivate => Command::MakePrivate(id),
    };
    Ok(Wired(
        app.vink
            .change_collection(&session, command_key(&headers)?, command)
            .await?
            .into(),
    ))
}

pub(super) fn check_read_principal(
    headers: &HeaderMap,
    actor: PrincipalId,
) -> Result<(), ApiError> {
    let name = "x-vink-expected-principal";
    if headers.contains_key(name)
        && header_uuid(headers, name, "expected_principal")? != actor.as_uuid()
    {
        return Err(ApiError::CollectionForbidden);
    }
    Ok(())
}

async fn owner_list(
    State(app): State<AppState>,
    session: PrivateSession,
    headers: HeaderMap,
    raw: RawQuery,
) -> Result<Wired<wire::Page<wire::OwnerListing>>, ApiError> {
    check_read_principal(&headers, session.actor)?;
    Ok(Wired(
        app.vink
            .store()
            .owner_collections(session.actor, session.digest, cursor(raw)?.as_deref())
            .await?
            .into(),
    ))
}

async fn owner_detail(
    State(app): State<AppState>,
    Actor(actor): Actor,
    headers: HeaderMap,
    Path(raw): Path<String>,
) -> Result<Wired<wire::OwnerCollection>, ApiError> {
    let actor = actor.ok_or(ApiError::Unauthenticated)?;
    check_read_principal(&headers, actor)?;
    Ok(Wired(
        app.vink
            .store()
            .owner_collection(actor, collection_id(&raw)?)
            .await?
            .into(),
    ))
}

async fn public_detail(
    State(app): State<AppState>,
    Path(id): Path<String>,
    raw: RawQuery,
) -> Result<Wired<wire::PublicCollection>, ApiError> {
    Ok(Wired(
        app.vink
            .store()
            .public_collection(collection_id(&id)?, cursor(raw)?.as_deref())
            .await?
            .into(),
    ))
}

async fn author_list(
    State(app): State<AppState>,
    Path(handle): Path<String>,
    raw: RawQuery,
) -> Result<Wired<wire::Page<wire::PublicListing>>, ApiError> {
    Ok(Wired(
        app.vink
            .store()
            .public_collections(PublicScope::Author(&handle), cursor(raw)?.as_deref())
            .await?
            .into(),
    ))
}

async fn related(
    State(app): State<AppState>,
    Path(work): Path<String>,
    raw: RawQuery,
) -> Result<Wired<wire::Page<wire::PublicListing>>, ApiError> {
    Ok(Wired(
        app.vink
            .store()
            .public_collections(PublicScope::Work(work_id(&work)?), cursor(raw)?.as_deref())
            .await?
            .into(),
    ))
}

async fn context(
    State(app): State<AppState>,
    Path((work, collection)): Path<(String, String)>,
) -> Result<Wired<ReadingContextAnswer>, ApiError> {
    let Ok(collection) = collection_id(&collection) else {
        return Ok(Wired(ReadingContextAnswer(None)));
    };
    Ok(Wired(ReadingContextAnswer(
        app.vink
            .store()
            .collection_context(collection, work_id(&work)?)
            .await?
            .map(Into::into),
    )))
}

async fn pending(
    State(app): State<AppState>,
    StaffAdmin {
        principal: actor, ..
    }: StaffAdmin,
    headers: HeaderMap,
) -> Result<Wired<Vec<wire::PendingMetadata>>, ApiError> {
    check_read_principal(&headers, actor)?;
    Ok(Wired(
        app.vink
            .store()
            .pending_collection_metadata(actor)
            .await?
            .into_iter()
            .map(Into::into)
            .collect(),
    ))
}

async fn decide(
    State(app): State<AppState>,
    session: StaffCollectionSession,
    payload: Result<WireBody<wire::MetadataDecision>, WireBodyRejection>,
) -> Result<StatusCode, ApiError> {
    let decision = wire_body(payload)?;
    let verdict = match decision.verdict {
        wire::Verdict::Approve => MetadataVerdict::Approve,
        wire::Verdict::Reject => MetadataVerdict::Reject,
    };
    app.vink
        .store()
        .decide_collection_metadata(&session, decision.binding.binding()?, verdict)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

impl FromProto for wire::MetadataDecision {
    type Proto = staff_pb::DecideCollectionMetadata;

    fn from_proto(value: Self::Proto) -> Result<Self, ApiError> {
        let verdict = match staff_pb::MetadataVerdict::try_from(value.verdict) {
            Ok(staff_pb::MetadataVerdict::Approve) => wire::Verdict::Approve,
            Ok(staff_pb::MetadataVerdict::Reject) => wire::Verdict::Reject,
            _ => return Err(invalid("verdict")),
        };
        let binding = required(value.binding, "binding")?;
        Ok(Self {
            binding: wire::MetadataBinding {
                collection_id: required_uuid(binding.collection_id, "collection_id")?,
                metadata_version: required(binding.metadata_version, "metadata_version")?,
                review_generation: required(binding.review_generation, "review_generation")?,
                evaluation_id: required_uuid(binding.evaluation_id, "evaluation_id")?,
                metadata_digest: required(binding.metadata_digest, "metadata_digest")?,
                policy_version: required(binding.policy_version, "policy_version")?,
            },
            verdict,
        })
    }
}

impl ToProto for Vec<wire::PendingMetadata> {
    type Proto = staff_pb::PendingCollectionMetadata;

    fn to_proto(&self) -> Self::Proto {
        staff_pb::PendingCollectionMetadata {
            items: self
                .iter()
                .map(|item| staff_pb::CollectionMetadataReview {
                    binding: Some(staff_pb::CollectionMetadataBinding {
                        collection_id: Some(item.binding.collection_id.to_string()),
                        metadata_version: Some(item.binding.metadata_version),
                        review_generation: Some(item.binding.review_generation),
                        evaluation_id: Some(item.binding.evaluation_id.to_string()),
                        metadata_digest: Some(item.binding.metadata_digest.clone()),
                        policy_version: Some(item.binding.policy_version),
                    }),
                    metadata: Some(staff_pb::ProposedCollectionMetadata {
                        name: item.metadata.name.clone(),
                        description: item.metadata.description.clone(),
                    }),
                })
                .collect(),
        }
    }
}
