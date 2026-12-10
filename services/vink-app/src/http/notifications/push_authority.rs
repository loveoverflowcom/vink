//! Local peer-authenticated check of the current session and the exact Notification signal.

use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use uuid::Uuid;

use super::{AppState, GroupKind, InboxTarget, PrincipalId, ReplyContext};
use crate::domain::principal::{Standing, SubjectKey};
use crate::persistence::PgStore;

const MAX_REQUEST: u32 = 4096;
const ALLOWED: u8 = 1;
const SIGNAL_DENIED: u8 = 2;
const BINDING_DENIED: u8 = 3;
const UNAVAILABLE: u8 = 4;

#[derive(Deserialize)]
struct Check {
    recipient: Uuid,
    session_fence: String,
    event_type: String,
    target: Value,
    semantic: String,
    source_order: i64,
    publication_epoch: Option<i64>,
}

struct Fence {
    session: Uuid,
    standing: i64,
    expires: i64,
}

fn fence(value: &str) -> Option<Fence> {
    let (session, tail) = value.split_once('.')?;
    let (standing, expires) = tail.split_once('.')?;
    Some(Fence {
        session: Uuid::try_parse(session).ok()?,
        standing: standing.parse().ok()?,
        expires: expires.parse().ok()?,
    })
}

async fn authorize(state: &AppState, request: Check) -> Result<u8, ()> {
    let Some(fence) = fence(&request.session_fence) else {
        return Ok(BINDING_DENIED);
    };
    if fence.expires <= time::OffsetDateTime::now_utc().unix_timestamp() {
        return Ok(BINDING_DENIED);
    }
    let viewer = PrincipalId::from_uuid(request.recipient);
    if !state.push_admits(viewer) {
        return Ok(BINDING_DENIED);
    }
    let client = state.sign_in.as_ref().ok_or(())?;
    let Some(subject) = client
        .product_session_subject(fence.session)
        .await
        .map_err(|_| ())?
    else {
        return Ok(BINDING_DENIED);
    };
    let key = SubjectKey::new("vink-identity", &subject.to_string()).ok_or(())?;
    let principal = state.directory.lookup(&key).await.map_err(|_| ())?;
    if !principal
        .is_some_and(|bound| bound.principal == viewer && bound.standing == Standing::Active)
    {
        return Ok(BINDING_DENIED);
    }
    let store = state.vink.store();
    if store
        .notification_push_standing(viewer)
        .await
        .map_err(|_| ())?
        != Some(fence.standing)
    {
        return Ok(BINDING_DENIED);
    }
    let signal_allowed = current_signal(store, viewer, &request)
        .await
        .map_err(|_| ())?;
    Ok(if signal_allowed {
        ALLOWED
    } else {
        SIGNAL_DENIED
    })
}

async fn current_signal(
    store: &PgStore,
    viewer: PrincipalId,
    signal: &Check,
) -> Result<bool, crate::application::ports::StoreError> {
    let Some(target) = InboxTarget::parse(&signal.target) else {
        return Ok(false);
    };
    match (GroupKind::from_code(&signal.event_type), target) {
        (
            Some(GroupKind::WorkDecision),
            InboxTarget::WorkDecision {
                work,
                revision,
                decision_version,
            },
        ) => {
            if decision_version != signal.source_order {
                return Ok(false);
            }
            Ok(store
                .work_decision_detail(viewer, work, revision, decision_version)
                .await?
                .is_some_and(|decision| decision.outcome == signal.semantic))
        }
        (
            Some(GroupKind::CommentAdverse),
            InboxTarget::CommentDecision {
                work,
                comment,
                moderation_version,
            },
        ) => {
            if moderation_version != signal.source_order {
                return Ok(false);
            }
            Ok(store
                .comment_decision_detail(viewer, comment, moderation_version)
                .await?
                .is_some_and(|decision| {
                    decision.work == work && decision.outcome == signal.semantic
                }))
        }
        (
            Some(GroupKind::RootApproved),
            InboxTarget::CommentThread {
                work,
                comment,
                moderation_version,
            },
        )
        | (
            Some(GroupKind::ReplyApproved),
            InboxTarget::CommentReply {
                work,
                comment,
                moderation_version,
                ..
            },
        ) => {
            if moderation_version != signal.source_order || signal.semantic != "approved" {
                return Ok(false);
            }
            let (root, direct) = match target {
                InboxTarget::CommentReply {
                    root,
                    context: ReplyContext::Reply(parent),
                    ..
                } => (Some(root), Some(parent)),
                InboxTarget::CommentReply { root, .. } => (Some(root), None),
                _ => (None, None),
            };
            let mut comments = vec![comment];
            comments.extend(root);
            comments.extend(direct);
            let (facts, _) = store
                .notification_facts(viewer, &[work], &comments, &[], &[], &[])
                .await?;
            let Some(work_facts) = facts.works.get(&work) else {
                return Ok(false);
            };
            let readable = work_facts
                .readable
                .as_ref()
                .is_some_and(|read| Some(read.epoch) == signal.publication_epoch);
            let approved = facts.comments.get(&comment).is_some_and(|fact| {
                fact.work == work
                    && fact.public
                    && fact.author != viewer
                    && fact.moderation_version == moderation_version
            });
            let named = if let Some(root) = root {
                std::iter::once(root)
                    .chain(direct)
                    .filter_map(|id| facts.comments.get(&id))
                    .any(|fact| fact.work == work && fact.author == viewer)
            } else {
                work_facts.owner == viewer
            };
            Ok(readable && approved && named)
        }
        _ => Ok(false),
    }
}

async fn answer(mut stream: UnixStream, state: &AppState) -> std::io::Result<()> {
    let length = stream.read_u32().await?;
    if length == 0 || length > MAX_REQUEST {
        return Ok(());
    }
    let mut bytes = vec![0; length as usize];
    stream.read_exact(&mut bytes).await?;
    let status = match serde_json::from_slice(&bytes) {
        Ok(request) => authorize(state, request).await.unwrap_or(UNAVAILABLE),
        Err(_) => SIGNAL_DENIED,
    };
    stream.write_u8(status).await
}

pub struct PushAuthorityServer {
    task: tokio::task::JoinHandle<()>,
    path: PathBuf,
    device: u64,
    inode: u64,
}

impl Drop for PushAuthorityServer {
    fn drop(&mut self) {
        self.task.abort();
        if std::fs::symlink_metadata(&self.path).is_ok_and(|metadata| {
            metadata.dev() == self.device
                && metadata.ino() == self.inode
                && metadata.file_type().is_socket()
        }) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

pub fn start_push_authority(
    state: AppState,
    path: PathBuf,
    caller_uid: u32,
) -> std::io::Result<PushAuthorityServer> {
    let parent = path
        .parent()
        .and_then(|p| std::fs::symlink_metadata(p).ok());
    if !path.is_absolute() || !parent.is_some_and(|dir| dir.is_dir() && dir.mode() & 0o077 == 0) {
        return Err(std::io::Error::other(
            "push authority requires a private Unix socket directory",
        ));
    }
    let listener = UnixListener::bind(&path)?;
    let metadata = std::fs::symlink_metadata(&path)?;
    if let Err(error) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)) {
        let _ = std::fs::remove_file(&path);
        return Err(error);
    }
    let task = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            if stream
                .peer_cred()
                .is_ok_and(|peer| peer.uid() == caller_uid)
            {
                let _ = tokio::time::timeout(Duration::from_secs(3), answer(stream, &state)).await;
            }
        }
    });
    Ok(PushAuthorityServer {
        task,
        path,
        device: metadata.dev(),
        inode: metadata.ino(),
    })
}
