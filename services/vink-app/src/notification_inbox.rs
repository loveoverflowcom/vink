//! The Gateway's client of the Notification Service inbox socket (#348, T-07 CHOICE-21 A):
//! HTTP/1.1 on `VINK_NOTIFICATIONS_INBOX_SOCKET`, served by `VINK_NOTIFICATIONS_SERVER_UID`.
//! Before sending anything the client checks the OS user serving the socket, so a socket planted
//! by another user is never trusted; the service in turn answers only the App's user. The
//! recipient in every path is the principal the Gateway resolved from the session (K5): no client
//! input ever names it.
//!
//! The App keeps its own representation of the wire types (`contracts/rpc/v1` of the service) and
//! never imports the service crate. Every failure that is not a contract answer (refused
//! connection, wrong server user, timeout, non-contract status or body) is
//! [`InboxFailure::Unavailable`], which the Gateway reports as `503 dependency_unavailable`, never
//! as an empty inbox or a zero count (P-04B).

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

use axum::body::Bytes;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::{BodyExt, Full, Limited};
use hyper_util::rt::TokioIo;
use prost::Message;
use serde::Deserialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::net::UnixStream;
use uuid::Uuid;

mod proto;
use proto::common_pb;
pub(crate) use proto::inbox_pb;
pub(crate) mod web_push;

pub use crate::config::RpcCodec;
use crate::config::parse_rpc_codec;
use crate::domain::ids::PrincipalId;
use crate::notification_transport::MAX_SOCKET_PATH;

/// A page of 50 comment groups with their contributions is ~150 KiB.
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
/// One call; the service's own deadline is 5 s.
pub const CALL_TIMEOUT: Duration = Duration::from_millis(2500);

pub type InboxFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, InboxFailure>> + Send + 'a>>;

/// Where the Gateway reads inboxes, from the server's environment. Both variables or neither.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxTransport {
    pub socket: PathBuf,
    pub server_uid: u32,
    pub codec: RpcCodec,
}

impl InboxTransport {
    /// `Ok(None)` when neither variable is set: inbox routes answer `503 dependency_unavailable`.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let value = |key: &str| get(key).filter(|v| !v.trim().is_empty());
        let codec = parse_rpc_codec(
            "VINK_NOTIFICATIONS_RPC_CODEC",
            value("VINK_NOTIFICATIONS_RPC_CODEC").as_deref(),
        )?;
        match (
            value("VINK_NOTIFICATIONS_INBOX_SOCKET"),
            value("VINK_NOTIFICATIONS_SERVER_UID"),
        ) {
            (None, _) => Ok(None),
            (Some(_), None) => Err(
                "VINK_NOTIFICATIONS_SERVER_UID: required with VINK_NOTIFICATIONS_INBOX_SOCKET (user id that must serve the socket)"
                    .into(),
            ),
            (Some(socket), Some(_)) if socket.len() > MAX_SOCKET_PATH => Err(format!(
                "VINK_NOTIFICATIONS_INBOX_SOCKET: longer than {MAX_SOCKET_PATH} bytes, the Unix socket path limit"
            )),
            (Some(socket), Some(uid)) => match uid.trim().parse::<u32>() {
                Ok(server_uid) => Ok(Some(Self {
                    socket: PathBuf::from(socket),
                    server_uid,
                    codec,
                })),
                Err(_) => Err("VINK_NOTIFICATIONS_SERVER_UID: expected a numeric user id".into()),
            },
        }
    }
}

/// Why an inbox call did not succeed. Only the first is an outage; the rest are contract answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxFailure {
    Unavailable,
    /// `422 invalid_snapshot`: unknown or future snapshot for this inbox.
    InvalidSnapshot,
    /// `422 invalid_cursor`.
    InvalidCursor,
    /// `422 invalid_group_version`: the group never had that version.
    InvalidVersion,
    /// `422 idempotency_key_reused`.
    KeyReused,
    /// `404 not_found`: no such live group in this inbox.
    NotFound,
}

/// The service's badge count (unfiltered: an upper bound of what the Gateway may show).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WireCount {
    pub status: String,
    pub unseen_group_count: i64,
    pub as_of_snapshot: String,
    pub max_staleness_seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WireContribution {
    pub comment_id: Uuid,
    pub actor_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WireContributions {
    pub newest: Vec<WireContribution>,
    pub total: i64,
}

/// One inbox group as the service stores it: identifiers and versions only (Thin Pointer).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WireGroup {
    pub group_id: Uuid,
    pub event_type: String,
    pub target: Value,
    pub group_version: i64,
    pub signal_version: i64,
    pub unread: bool,
    pub unseen: bool,
    pub actor_count: i32,
    pub item_count: i32,
    pub actors_preview: Vec<Uuid>,
    #[serde(default)]
    pub contributions: Option<WireContributions>,
    pub action_required: bool,
    pub publication_epoch: Option<i64>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub last_signal_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WirePage {
    pub inbox_snapshot: String,
    pub seen_snapshot: String,
    pub groups: Vec<WireGroup>,
    pub next_cursor: Option<String>,
}

/// The three idempotent ACK commands, with snapshot numbers already authenticated by the Gateway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxCommand {
    Seen {
        up_to: i64,
    },
    Read {
        group_id: Uuid,
        observed_version: i64,
    },
    MarkAllRead {
        up_to: i64,
    },
}

/// The port the Gateway reads inboxes through; tests replace the socket.
pub trait NotificationInbox: Send + Sync {
    fn count(&self, recipient: PrincipalId) -> InboxFuture<'_, WireCount>;
    fn page<'a>(
        &'a self,
        recipient: PrincipalId,
        limit: u8,
        cursor: Option<&'a str>,
    ) -> InboxFuture<'a, WirePage>;
    fn command<'a>(
        &'a self,
        recipient: PrincipalId,
        command_key: &'a str,
        command: &'a InboxCommand,
    ) -> InboxFuture<'a, Value>;
}

/// `s<n>` as the service writes it; `None` for anything else.
pub fn parse_snapshot(token: &str) -> Option<i64> {
    let digits = token.strip_prefix('s')?;
    if digits.is_empty() || digits.len() > 18 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    digits.parse().ok()
}

/// The production inbox: one connection per call, bounded by [`CALL_TIMEOUT`].
#[derive(Debug, Clone)]
pub struct SocketInbox {
    socket: PathBuf,
    server_uid: u32,
    timeout: Duration,
    codec: RpcCodec,
}

impl SocketInbox {
    pub fn new(transport: InboxTransport) -> Self {
        Self {
            socket: transport.socket,
            server_uid: transport.server_uid,
            timeout: CALL_TIMEOUT,
            codec: transport.codec,
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn with_codec(mut self, codec: RpcCodec) -> Self {
        self.codec = codec;
        self
    }

    async fn exchange(
        &self,
        method: Method,
        path: String,
        body: Option<Vec<u8>>,
    ) -> Result<(StatusCode, Option<RpcCodec>, Bytes), InboxFailure> {
        let stream = UnixStream::connect(&self.socket)
            .await
            .map_err(|_| InboxFailure::Unavailable)?;
        match stream.peer_cred() {
            Ok(cred) if cred.uid() == self.server_uid => {}
            _ => {
                tracing::warn!("notification inbox socket is served by an unexpected user");
                return Err(InboxFailure::Unavailable);
            }
        }
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|_| InboxFailure::Unavailable)?;
        let driver = tokio::spawn(connection);
        let (accept, content_type) = match self.codec {
            RpcCodec::Protobuf => (
                "application/protobuf, application/json;q=0.5",
                "application/protobuf",
            ),
            RpcCodec::Json => ("application/json", "application/json"),
        };
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, "notifications")
            .header(header::ACCEPT, accept);
        if body.is_some() {
            request = request.header(header::CONTENT_TYPE, content_type);
        }
        let request = request
            .body(Full::new(Bytes::from(body.unwrap_or_default())))
            .map_err(|_| InboxFailure::Unavailable)?;
        let result = async {
            let response = sender
                .send_request(request)
                .await
                .map_err(|_| InboxFailure::Unavailable)?;
            let status = response.status();
            let media = response_media_type(response.headers());
            let bytes = Limited::new(response.into_body(), MAX_RESPONSE_BYTES)
                .collect()
                .await
                .map_err(|_| InboxFailure::Unavailable)?
                .to_bytes();
            Ok((status, media, bytes))
        }
        .await;
        drop(sender);
        driver.abort();
        result
    }

    async fn call<T: serde::de::DeserializeOwned>(
        &self,
        method: Method,
        path: String,
        body: Option<Vec<u8>>,
        decode_pb: impl FnOnce(&[u8]) -> Option<T>,
    ) -> Result<T, InboxFailure> {
        let (status, media, bytes) =
            tokio::time::timeout(self.timeout, self.exchange(method, path, body))
                .await
                .map_err(|_| InboxFailure::Unavailable)??;
        answer_with_media(status, media, &bytes, decode_pb)
    }
}

fn response_media_type(headers: &HeaderMap) -> Option<RpcCodec> {
    let mut values = headers.get_all(header::CONTENT_TYPE).iter();
    let Some(first) = values.next() else {
        return Some(RpcCodec::Json);
    };
    if values.next().is_some() {
        return None;
    }
    let raw = first.to_str().ok()?;
    let essence = raw.split(';').next().unwrap_or("").trim();
    if essence.eq_ignore_ascii_case("application/protobuf") {
        Some(RpcCodec::Protobuf)
    } else if essence.eq_ignore_ascii_case("application/json") {
        Some(RpcCodec::Json)
    } else {
        None
    }
}

/// Maps one service answer: `200` with a well-formed body, or a contract error code.
pub fn answer<T: serde::de::DeserializeOwned>(
    status: StatusCode,
    body: &[u8],
) -> Result<T, InboxFailure> {
    answer_with_media(status, Some(RpcCodec::Json), body, |_| None)
}

pub fn answer_with_media<T: serde::de::DeserializeOwned>(
    status: StatusCode,
    media: Option<RpcCodec>,
    body: &[u8],
    decode_pb: impl FnOnce(&[u8]) -> Option<T>,
) -> Result<T, InboxFailure> {
    let media = media.ok_or(InboxFailure::Unavailable)?;
    if status == StatusCode::OK {
        return match media {
            RpcCodec::Json => serde_json::from_slice(body).map_err(|_| InboxFailure::Unavailable),
            RpcCodec::Protobuf => decode_pb(body).ok_or(InboxFailure::Unavailable),
        };
    }
    let code = match media {
        RpcCodec::Json => serde_json::from_slice::<Value>(body)
            .ok()
            .and_then(|value| value["error"]["code"].as_str().map(str::to_owned)),
        RpcCodec::Protobuf => common_pb::ErrorEnvelope::decode(body)
            .ok()
            .and_then(|env| env.error.map(|e| e.code)),
    };
    let failure = match (status, code.as_deref()) {
        (StatusCode::UNPROCESSABLE_ENTITY, Some("invalid_snapshot")) => {
            InboxFailure::InvalidSnapshot
        }
        (StatusCode::UNPROCESSABLE_ENTITY, Some("invalid_cursor")) => InboxFailure::InvalidCursor,
        (StatusCode::UNPROCESSABLE_ENTITY, Some("invalid_group_version")) => {
            InboxFailure::InvalidVersion
        }
        (StatusCode::UNPROCESSABLE_ENTITY, Some("idempotency_key_reused")) => {
            InboxFailure::KeyReused
        }
        (StatusCode::NOT_FOUND, Some("not_found")) => InboxFailure::NotFound,
        _ => {
            tracing::info!(
                status = status.as_u16(),
                "notification inbox refused the call"
            );
            InboxFailure::Unavailable
        }
    };
    Err(failure)
}

fn parse_rfc3339(raw: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(raw, &Rfc3339).ok()
}

fn target_from_proto(target: inbox_pb::NotificationTarget) -> Option<Value> {
    use inbox_pb::notification_target::Kind;
    Some(match target.kind? {
        Kind::WorkCommentThread(t) => json!({
            "kind": "work_comment_thread",
            "work_id": t.work_id,
            "comment_id": t.comment_id,
            "moderation_version": t.moderation_version,
        }),
        Kind::WorkCommentReply(t) => {
            let reply_context_kind =
                match inbox_pb::ReplyContextKind::try_from(t.reply_context_kind) {
                    Ok(inbox_pb::ReplyContextKind::Root) => "root",
                    Ok(inbox_pb::ReplyContextKind::Reply) => "reply",
                    Ok(inbox_pb::ReplyContextKind::Unspecified) | Err(_) => return None,
                };
            let reply_target_id = match t.reply_target_id {
                Some(id) => Value::String(id),
                None => Value::Null,
            };
            json!({
                "kind": "work_comment_reply",
                "work_id": t.work_id,
                "root_id": t.root_id,
                "reply_context_kind": reply_context_kind,
                "reply_target_id": reply_target_id,
                "comment_id": t.comment_id,
                "moderation_version": t.moderation_version,
            })
        }
        Kind::WorkEndorsement(t) => json!({
            "kind": "work_endorsement",
            "work_id": t.work_id,
            "revision_id": t.revision_id,
        }),
        Kind::WorkCommentEndorsement(t) => json!({
            "kind": "work_comment_endorsement",
            "work_id": t.work_id,
            "comment_id": t.comment_id,
        }),
        Kind::WorkModerationDecision(t) => json!({
            "kind": "work_moderation_decision",
            "work_id": t.work_id,
            "revision_id": t.revision_id,
            "decision_version": t.decision_version,
        }),
        Kind::CommentModerationDecision(t) => json!({
            "kind": "comment_moderation_decision",
            "work_id": t.work_id,
            "comment_id": t.comment_id,
            "moderation_version": t.moderation_version,
        }),
    })
}

fn count_from_proto(bytes: &[u8]) -> Option<WireCount> {
    let pb = inbox_pb::CountResponse::decode(bytes).ok()?;
    Some(WireCount {
        status: pb.status,
        unseen_group_count: pb.unseen_group_count,
        as_of_snapshot: pb.as_of_snapshot,
        max_staleness_seconds: pb.max_staleness_seconds,
    })
}

fn page_from_proto(bytes: &[u8]) -> Option<WirePage> {
    let pb = inbox_pb::GroupsResponse::decode(bytes).ok()?;
    let mut groups = Vec::with_capacity(pb.groups.len());
    for g in pb.groups {
        let group_id = Uuid::try_parse(&g.group_id).ok()?;
        let target = target_from_proto(g.target?)?;
        let mut actors_preview = Vec::with_capacity(g.actors_preview.len());
        for a in g.actors_preview {
            actors_preview.push(Uuid::try_parse(&a).ok()?);
        }
        let contributions = match g.contributions {
            Some(c) => {
                let mut newest = Vec::with_capacity(c.newest.len());
                for item in c.newest {
                    newest.push(WireContribution {
                        comment_id: Uuid::try_parse(&item.comment_id).ok()?,
                        actor_id: Uuid::try_parse(&item.actor_id).ok()?,
                    });
                }
                Some(WireContributions {
                    newest,
                    total: c.total,
                })
            }
            None => None,
        };
        groups.push(WireGroup {
            group_id,
            event_type: g.event_type,
            target,
            group_version: g.group_version,
            signal_version: g.signal_version,
            unread: g.unread,
            unseen: g.unseen,
            actor_count: g.actor_count,
            item_count: g.item_count,
            actors_preview,
            contributions,
            action_required: g.action_required,
            publication_epoch: g.publication_epoch,
            created_at: parse_rfc3339(&g.created_at_rfc3339)?,
            last_signal_at: parse_rfc3339(&g.last_signal_at_rfc3339)?,
            expires_at: parse_rfc3339(&g.expires_at_rfc3339)?,
        });
    }
    Some(WirePage {
        inbox_snapshot: pb.inbox_snapshot,
        seen_snapshot: pb.seen_snapshot,
        groups,
        next_cursor: pb.next_cursor,
    })
}

fn inbox_path(recipient: PrincipalId, tail: &str) -> String {
    format!("/v1/inboxes/{}/{tail}", recipient.as_uuid().hyphenated())
}

impl NotificationInbox for SocketInbox {
    fn count(&self, recipient: PrincipalId) -> InboxFuture<'_, WireCount> {
        Box::pin(self.call(
            Method::GET,
            inbox_path(recipient, "count"),
            None,
            count_from_proto,
        ))
    }

    fn page<'a>(
        &'a self,
        recipient: PrincipalId,
        limit: u8,
        cursor: Option<&'a str>,
    ) -> InboxFuture<'a, WirePage> {
        let mut path = inbox_path(recipient, &format!("groups?limit={limit}"));
        if let Some(cursor) = cursor {
            path.push_str("&cursor=");
            path.extend(form_urlencoded::byte_serialize(cursor.as_bytes()));
        }
        Box::pin(self.call(Method::GET, path, None, page_from_proto))
    }

    fn command<'a>(
        &'a self,
        recipient: PrincipalId,
        command_key: &'a str,
        command: &'a InboxCommand,
    ) -> InboxFuture<'a, Value> {
        let (tail, json_body) = match command {
            InboxCommand::Seen { up_to } => (
                "seen",
                json!({ "command_key": command_key, "up_to_snapshot": format!("s{up_to}") }),
            ),
            InboxCommand::Read {
                group_id,
                observed_version,
            } => (
                "read",
                json!({
                    "command_key": command_key,
                    "group_id": group_id,
                    "observed_group_version": observed_version,
                }),
            ),
            InboxCommand::MarkAllRead { up_to } => (
                "mark-all-read",
                json!({ "command_key": command_key, "up_to_snapshot": format!("s{up_to}") }),
            ),
        };
        let path = inbox_path(recipient, tail);
        Box::pin(async move {
            let body = match self.codec {
                RpcCodec::Protobuf => match command {
                    InboxCommand::Seen { up_to } => inbox_pb::SeenRequest {
                        command_key: Some(command_key.to_owned()),
                        up_to_snapshot: Some(format!("s{up_to}")),
                    }
                    .encode_to_vec(),
                    InboxCommand::Read {
                        group_id,
                        observed_version,
                    } => inbox_pb::ReadRequest {
                        command_key: Some(command_key.to_owned()),
                        group_id: Some(group_id.to_string()),
                        observed_group_version: Some(*observed_version),
                    }
                    .encode_to_vec(),
                    InboxCommand::MarkAllRead { up_to } => inbox_pb::MarkAllReadRequest {
                        command_key: Some(command_key.to_owned()),
                        up_to_snapshot: Some(format!("s{up_to}")),
                    }
                    .encode_to_vec(),
                },
                RpcCodec::Json => {
                    serde_json::to_vec(&json_body).map_err(|_| InboxFailure::Unavailable)?
                }
            };
            self.call(Method::POST, path, Some(body), |pb_bytes| match command {
                InboxCommand::Seen { .. } => {
                    let pb = inbox_pb::SeenResponse::decode(pb_bytes).ok()?;
                    Some(json!({ "seen_snapshot": pb.seen_snapshot }))
                }
                InboxCommand::Read { .. } => {
                    let pb = inbox_pb::ReadResponse::decode(pb_bytes).ok()?;
                    let group_id = Uuid::try_parse(&pb.group_id).ok()?;
                    Some(json!({
                        "group_id": group_id,
                        "group_version": pb.group_version,
                        "unread": pb.unread,
                    }))
                }
                InboxCommand::MarkAllRead { .. } => {
                    let pb = inbox_pb::MarkAllReadResponse::decode(pb_bytes).ok()?;
                    Some(json!({
                        "up_to_snapshot": pb.up_to_snapshot,
                        "groups_marked": pb.groups_marked,
                    }))
                }
            })
            .await
        })
    }
}

#[cfg(test)]
mod tests {

    mod web_push_contract {
        use super::super::proto::{common_pb as common, inbox_pb as pb};
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../vink-notifications/contracts/rpc/v1/tests/web_push.rs"
        ));
    }

    use super::*;

    fn lookup(pairs: &[(&str, &str)]) -> Result<Option<InboxTransport>, String> {
        InboxTransport::from_lookup(|key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_string())
        })
    }

    #[test]
    fn the_inbox_transport_needs_a_socket_and_its_server_user() {
        assert_eq!(lookup(&[]), Ok(None));
        // The relay's own server-uid variable alone never configures the Gateway.
        assert_eq!(
            lookup(&[("VINK_NOTIFICATIONS_SERVER_UID", "501")]),
            Ok(None)
        );
        assert!(lookup(&[("VINK_NOTIFICATIONS_INBOX_SOCKET", "/run/n/inbox.sock")]).is_err());
        assert!(
            lookup(&[
                ("VINK_NOTIFICATIONS_INBOX_SOCKET", "/run/n/inbox.sock"),
                ("VINK_NOTIFICATIONS_SERVER_UID", "abc"),
            ])
            .is_err()
        );
        assert_eq!(
            lookup(&[
                ("VINK_NOTIFICATIONS_INBOX_SOCKET", "/run/n/inbox.sock"),
                ("VINK_NOTIFICATIONS_SERVER_UID", "501"),
            ]),
            Ok(Some(InboxTransport {
                socket: PathBuf::from("/run/n/inbox.sock"),
                server_uid: 501,
                codec: RpcCodec::Protobuf,
            }))
        );
        assert_eq!(
            lookup(&[
                ("VINK_NOTIFICATIONS_INBOX_SOCKET", "/run/n/inbox.sock"),
                ("VINK_NOTIFICATIONS_SERVER_UID", "501"),
                ("VINK_NOTIFICATIONS_RPC_CODEC", "json"),
            ]),
            Ok(Some(InboxTransport {
                socket: PathBuf::from("/run/n/inbox.sock"),
                server_uid: 501,
                codec: RpcCodec::Json,
            }))
        );
        assert!(lookup(&[("VINK_NOTIFICATIONS_RPC_CODEC", "xml")]).is_err());
    }

    #[test]
    fn snapshots_are_the_service_spelling_only() {
        assert_eq!(parse_snapshot("s0"), Some(0));
        assert_eq!(parse_snapshot("s42"), Some(42));
        for bad in [
            "",
            "s",
            "42",
            "s-1",
            "s01",
            "s4 2",
            "S4",
            "s1234567890123456789",
        ] {
            assert_eq!(parse_snapshot(bad), None, "{bad}");
        }
    }

    #[test]
    fn provider_response_fixtures_use_the_gateway_decoders() {
        macro_rules! fixture {
            ($name:literal) => {
                include_bytes!(concat!(
                    "../../vink-notifications/contracts/rpc/v1/fixtures/",
                    $name,
                    ".json"
                ))
            };
        }
        let count: WireCount = answer(StatusCode::OK, fixture!("count.response")).unwrap();
        assert_eq!(
            (
                count.status.as_str(),
                count.unseen_group_count,
                parse_snapshot(&count.as_of_snapshot)
            ),
            ("fresh", 0, Some(0))
        );
        let groups: WirePage = answer(StatusCode::OK, fixture!("groups.response")).unwrap();
        assert!(groups.groups.is_empty() && groups.next_cursor.is_none());
        let groups: WirePage =
            answer(StatusCode::OK, fixture!("groups.populated.response")).unwrap();
        assert_eq!(groups.groups.len(), 1);
        let group = &groups.groups[0];
        assert_eq!(group.event_type, "comment.root.approved");
        assert_eq!(group.publication_epoch, Some(1));
        assert_eq!(group.contributions.as_ref().unwrap().newest.len(), 1);
        for (bytes, field, expected) in [
            (
                fixture!("seen.response").as_slice(),
                "seen_snapshot",
                json!("s1"),
            ),
            (fixture!("read.response").as_slice(), "unread", json!(false)),
            (
                fixture!("mark_all_read.response").as_slice(),
                "groups_marked",
                json!(0),
            ),
        ] {
            let value: Value = answer(StatusCode::OK, bytes).unwrap();
            assert_eq!(value[field], expected);
        }
        for (status, bytes, error) in [
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                fixture!("error.invalid_snapshot").as_slice(),
                InboxFailure::InvalidSnapshot,
            ),
            (
                StatusCode::NOT_FOUND,
                fixture!("error.not_found").as_slice(),
                InboxFailure::NotFound,
            ),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                fixture!("error.recovering").as_slice(),
                InboxFailure::Unavailable,
            ),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                fixture!("error.invalid_cursor").as_slice(),
                InboxFailure::InvalidCursor,
            ),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                fixture!("error.invalid_group_version").as_slice(),
                InboxFailure::InvalidVersion,
            ),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                fixture!("error.idempotency_key_reused").as_slice(),
                InboxFailure::KeyReused,
            ),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                fixture!("error.dependency_unavailable").as_slice(),
                InboxFailure::Unavailable,
            ),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                fixture!("error.deadline_exceeded").as_slice(),
                InboxFailure::Unavailable,
            ),
            (
                StatusCode::NOT_FOUND,
                fixture!("error.unknown_route").as_slice(),
                InboxFailure::Unavailable,
            ),
            (
                StatusCode::BAD_REQUEST,
                fixture!("error.invalid_request").as_slice(),
                InboxFailure::Unavailable,
            ),
            (
                StatusCode::UNAUTHORIZED,
                fixture!("error.caller_unauthenticated").as_slice(),
                InboxFailure::Unavailable,
            ),
        ] {
            assert_eq!(answer::<Value>(status, bytes), Err(error));
        }
    }

    #[test]
    fn contract_errors_are_told_apart_from_an_outage() {
        let error = |status: StatusCode, code: &str| {
            answer::<Value>(
                status,
                json!({"error": {"code": code, "message": "x"}})
                    .to_string()
                    .as_bytes(),
            )
            .unwrap_err()
        };
        assert_eq!(
            error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_snapshot"),
            InboxFailure::InvalidSnapshot
        );
        assert_eq!(
            error(StatusCode::UNPROCESSABLE_ENTITY, "idempotency_key_reused"),
            InboxFailure::KeyReused
        );
        assert_eq!(
            error(StatusCode::NOT_FOUND, "not_found"),
            InboxFailure::NotFound
        );
        // A socket of the other scope, a refused caller, a database outage or a malformed 200 are
        // all outages: never an empty inbox.
        for (status, code) in [
            (StatusCode::NOT_FOUND, "unknown_route"),
            (StatusCode::UNAUTHORIZED, "caller_unauthenticated"),
            (StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable"),
            (StatusCode::UNPROCESSABLE_ENTITY, "something_new"),
        ] {
            assert_eq!(error(status, code), InboxFailure::Unavailable, "{code}");
        }
        assert_eq!(
            answer::<WireCount>(StatusCode::OK, b"{\"groups\":[]}").unwrap_err(),
            InboxFailure::Unavailable
        );
    }

    #[tokio::test]
    async fn calls_cross_a_real_socket_and_a_foreign_server_user_is_never_trusted() {
        use std::os::unix::fs::MetadataExt;

        let dir = std::env::temp_dir().join(format!("vink-ni-{}", Uuid::now_v7().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("b.sock");
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        async fn fixture_command(name: &str, body: Bytes) -> axum::Json<Value> {
            let directory = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../vink-notifications/contracts/rpc/v1/fixtures"
            );
            let fixture = |kind| -> Value {
                let path = format!("{directory}/{name}.{kind}.json");
                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
            };
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                fixture("request")
            );
            axum::Json(fixture("response"))
        }
        let router = axum::Router::new()
            .route(
                "/v1/inboxes/{recipient}/count",
                axum::routing::get(
                    |axum::extract::Path(recipient): axum::extract::Path<String>| async move {
                        axum::Json(json!({
                            "status": "fresh",
                            "unseen_group_count": if recipient.ends_with('b') { 2 } else { 0 },
                            "as_of_snapshot": "s7",
                            "max_staleness_seconds": 60,
                        }))
                    },
                ),
            )
            .route(
                "/v1/inboxes/{recipient}/seen",
                axum::routing::post(|body: Bytes| fixture_command("seen", body)),
            )
            .route(
                "/v1/inboxes/{recipient}/read",
                axum::routing::post(|body: Bytes| fixture_command("read", body)),
            )
            .route(
                "/v1/inboxes/{recipient}/mark-all-read",
                axum::routing::post(|body: Bytes| fixture_command("mark_all_read", body)),
            );
        let server = tokio::spawn(async move { axum::serve(listener, router).await });
        let owner = std::fs::metadata(&path).unwrap().uid();
        let inbox = SocketInbox::new(InboxTransport {
            socket: path.clone(),
            server_uid: owner,
            codec: RpcCodec::Json,
        });
        let recipient = PrincipalId::parse("22222222-2222-4222-8222-22222222222b").unwrap();
        let count = inbox.count(recipient).await.unwrap();
        assert_eq!(count.unseen_group_count, 2);
        assert_eq!(parse_snapshot(&count.as_of_snapshot), Some(7));
        let seen = inbox
            .command(recipient, "fixture-seen", &InboxCommand::Seen { up_to: 1 })
            .await
            .unwrap();
        assert_eq!(seen["seen_snapshot"], "s1");
        let group_id = "55555555-5555-4555-8555-555555555555".parse().unwrap();
        let read = inbox
            .command(
                recipient,
                "fixture-read",
                &InboxCommand::Read {
                    group_id,
                    observed_version: 1,
                },
            )
            .await
            .unwrap();
        assert_eq!(read["unread"], false);
        let all = inbox
            .command(
                recipient,
                "fixture-mark-all",
                &InboxCommand::MarkAllRead { up_to: 1 },
            )
            .await
            .unwrap();
        assert_eq!(all["groups_marked"], 0);
        let impostor = SocketInbox::new(InboxTransport {
            socket: path.clone(),
            server_uid: owner.wrapping_add(1),
            codec: RpcCodec::Protobuf,
        });
        assert_eq!(
            impostor.count(recipient).await.unwrap_err(),
            InboxFailure::Unavailable
        );
        server.abort();
        std::fs::remove_dir_all(&dir).unwrap();
        let gone = SocketInbox::new(InboxTransport {
            socket: path,
            server_uid: owner,
            codec: RpcCodec::Protobuf,
        });
        assert_eq!(
            gone.count(recipient).await.unwrap_err(),
            InboxFailure::Unavailable
        );
    }

    #[test]
    fn pb_inbox_fixtures_decode_including_nullable_reply_target_id() {
        macro_rules! pb_fixture {
            ($name:literal) => {
                include_bytes!(concat!(
                    "../../vink-notifications/contracts/rpc/v1/fixtures/",
                    $name,
                    ".pb"
                ))
            };
        }

        let count: WireCount = answer_with_media(
            StatusCode::OK,
            Some(RpcCodec::Protobuf),
            pb_fixture!("count.response"),
            count_from_proto,
        )
        .unwrap();
        assert_eq!(count.status, "fresh");

        let groups: WirePage = answer_with_media(
            StatusCode::OK,
            Some(RpcCodec::Protobuf),
            pb_fixture!("groups.populated.response"),
            page_from_proto,
        )
        .unwrap();
        assert_eq!(groups.groups.len(), 1);
        assert_eq!(groups.groups[0].event_type, "comment.root.approved");

        let seen = inbox_pb::SeenResponse::decode(pb_fixture!("seen.response").as_slice()).unwrap();
        assert_eq!(seen.seen_snapshot, "s1");

        let read = inbox_pb::ReadResponse::decode(pb_fixture!("read.response").as_slice()).unwrap();
        assert!(!read.unread);

        let mar =
            inbox_pb::MarkAllReadResponse::decode(pb_fixture!("mark_all_read.response").as_slice())
                .unwrap();
        assert_eq!(mar.groups_marked, 0);

        // WorkCommentReply with reply_target_id: None preserves explicit JSON null for InboxTarget::parse
        let page_pb = inbox_pb::GroupsResponse {
            inbox_snapshot: "s2".into(),
            seen_snapshot: "s1".into(),
            groups: vec![inbox_pb::GroupView {
                group_id: "55555555-5555-4555-8555-555555555555".into(),
                event_type: "comment.reply.approved".into(),
                target: Some(inbox_pb::NotificationTarget {
                    kind: Some(inbox_pb::notification_target::Kind::WorkCommentReply(
                        inbox_pb::WorkCommentReplyTarget {
                            work_id: "33333333-3333-4333-8333-333333333333".into(),
                            root_id: "44444444-4444-4444-8444-444444444444".into(),
                            reply_context_kind: inbox_pb::ReplyContextKind::Root as i32,
                            reply_target_id: None,
                            comment_id: "66666666-6666-4666-8666-666666666666".into(),
                            moderation_version: 2,
                        },
                    )),
                }),
                group_version: 1,
                signal_version: 1,
                unread: true,
                unseen: true,
                actor_count: 1,
                item_count: 1,
                actors_preview: vec!["11111111-1111-4111-8111-111111111111".into()],
                contributions: None,
                action_required: false,
                publication_epoch: Some(1),
                created_at_rfc3339: "2026-11-21T00:00:00Z".into(),
                last_signal_at_rfc3339: "2026-11-21T00:00:00Z".into(),
                expires_at_rfc3339: "2027-05-20T00:00:00Z".into(),
            }],
            next_cursor: None,
        };
        let page = page_from_proto(&page_pb.encode_to_vec()).unwrap();
        assert_eq!(page.groups[0].target["reply_target_id"], Value::Null);
    }

    #[tokio::test]
    async fn protobuf_inbox_calls_cross_a_real_socket_and_map_pb_errors() {
        use axum::response::IntoResponse;
        use std::os::unix::fs::MetadataExt;

        let dir =
            std::env::temp_dir().join(format!("vni-{}", &Uuid::now_v7().simple().to_string()[..8]));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("b.sock");
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let owner = std::fs::metadata(&path).unwrap().uid();

        let router = axum::Router::new()
            .route(
                "/v1/inboxes/{recipient}/count",
                axum::routing::get(|headers: HeaderMap| async move {
                    assert_eq!(
                        headers.get(header::ACCEPT).unwrap(),
                        "application/protobuf, application/json;q=0.5"
                    );
                    (
                        [(header::CONTENT_TYPE, "application/protobuf")],
                        include_bytes!(
                            "../../vink-notifications/contracts/rpc/v1/fixtures/count.response.pb"
                        )
                        .to_vec(),
                    )
                }),
            )
            .route(
                "/v1/inboxes/{recipient}/groups",
                axum::routing::get(|headers: HeaderMap| async move {
                    assert_eq!(
                        headers.get(header::ACCEPT).unwrap(),
                        "application/protobuf, application/json;q=0.5"
                    );
                    (
                        [(header::CONTENT_TYPE, "application/protobuf")],
                        include_bytes!(
                            "../../vink-notifications/contracts/rpc/v1/fixtures/groups.populated.response.pb"
                        )
                        .to_vec(),
                    )
                }),
            )
            .route(
                "/v1/inboxes/{recipient}/seen",
                axum::routing::post(|headers: HeaderMap, body: Bytes| async move {
                    assert_eq!(headers.get(header::CONTENT_TYPE).unwrap(), "application/protobuf");
                    assert_eq!(
                        headers.get(header::ACCEPT).unwrap(),
                        "application/protobuf, application/json;q=0.5"
                    );
                    let req = inbox_pb::SeenRequest::decode(body).unwrap();
                    assert_eq!(req.up_to_snapshot.as_deref(), Some("s1"));
                    (
                        [(header::CONTENT_TYPE, "application/protobuf")],
                        include_bytes!(
                            "../../vink-notifications/contracts/rpc/v1/fixtures/seen.response.pb"
                        )
                        .to_vec(),
                    )
                }),
            )
            .route(
                "/v1/inboxes/{recipient}/read",
                axum::routing::post(|_body: Bytes| async move {
                    (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        [(header::CONTENT_TYPE, "application/protobuf")],
                        include_bytes!(
                            "../../vink-notifications/contracts/rpc/v1/fixtures/error.invalid_group_version.pb"
                        )
                        .to_vec(),
                    )
                        .into_response()
                }),
            );
        let server = tokio::spawn(async move { axum::serve(listener, router).await });

        let inbox = SocketInbox::new(InboxTransport {
            socket: path.clone(),
            server_uid: owner,
            codec: RpcCodec::Protobuf,
        });
        let recipient = PrincipalId::parse("22222222-2222-4222-8222-22222222222b").unwrap();
        let count = inbox.count(recipient).await.unwrap();
        assert_eq!(count.status, "fresh");
        let page = inbox.page(recipient, 20, None).await.unwrap();
        assert_eq!(page.groups.len(), 1);
        let seen = inbox
            .command(recipient, "cmd-1", &InboxCommand::Seen { up_to: 1 })
            .await
            .unwrap();
        assert_eq!(seen["seen_snapshot"], "s1");

        let err = inbox
            .command(
                recipient,
                "cmd-2",
                &InboxCommand::Read {
                    group_id: "55555555-5555-4555-8555-555555555555".parse().unwrap(),
                    observed_version: 99,
                },
            )
            .await
            .unwrap_err();
        assert_eq!(err, InboxFailure::InvalidVersion);

        server.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
