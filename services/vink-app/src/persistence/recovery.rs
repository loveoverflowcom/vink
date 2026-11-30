//! Restore fence for terminal deletions (#691 AC-06), migration `20261216000000`.
//!
//! The App database is open only while `app_recovery_fence` holds a row in state `open` bound to
//! the live cluster history (system identifier, WAL timeline). Point-in-time recovery or a new
//! cluster changes that binding, and App dumps omit the row, so every restored copy starts
//! CLOSED. Serving and background work refuse a closed fence.
//!
//! Reopening needs evidence that no committed deletion is missing from the copy:
//! - `reapplied`: deletion receipts exported from an open App database that already holds every
//!   deletion of the copy, applied here with the production writers;
//! - `physical`: a physical recovery of this same cluster (same system identifier, new timeline)
//!   whose WAL replay end the operator attests with its LSN.
//!
//! Without either, the fence stays closed.

use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres::{classify, integrity};
use super::{PgStore, moderation_write, publication};
use crate::application::ports::StoreError;
use crate::application::social_retirement::{SocialRetirementError, SocialRetirementProgress};
use crate::domain::ids::{PrincipalId, WorkId};
use crate::identity::client::AccountDeletion;

/// The export file format this binary reads and writes.
pub const EXPORT_FORMAT: &str = "vink-app-deletions/v1";

/// Social retirement steps per account before reapply gives up (each step is bounded).
const SOCIAL_STEPS: usize = 10_000;

/// The physical identity of a database. Different after any restore that could predate a commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
pub struct Binding {
    pub system_identifier: i64,
    pub timeline_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fence {
    Open { evidence: String },
    Closed(Closed),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closed {
    /// No row: a restored dump, or an explicit `recovery close`.
    Missing,
    /// Receipts were reapplied here; `recovery open reapplied` is still owed.
    Reapplied,
    /// The row was opened on another timeline or cluster.
    Moved { recorded: Binding, current: Binding },
}

impl Fence {
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Open { .. })
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Open { .. } => "open",
            Self::Closed(_) => "closed",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecoveryError {
    #[error("{0}")]
    Refused(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<SocialRetirementError> for RecoveryError {
    fn from(error: SocialRetirementError) -> Self {
        match error {
            SocialRetirementError::Store(error) => Self::Store(error),
            other => Self::Refused(format!("account deletion: {other}")),
        }
    }
}

fn refused(message: impl Into<String>) -> RecoveryError {
    RecoveryError::Refused(message.into())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkDeletion {
    pub work_id: Uuid,
    pub actor_id: Uuid,
    pub command_key: String,
    /// Hex SHA-256 of the original request payload, so a retried request still replays.
    pub payload_digest: String,
    pub outcome: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountDeletionReceipt {
    pub account_id: Uuid,
    pub operation_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub accepted_at: OffsetDateTime,
}

/// Every terminal deletion an open App database holds, with where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletionExport {
    pub format: String,
    pub source: Binding,
    pub source_lsn: String,
    #[serde(with = "time::serde::rfc3339")]
    pub exported_at: OffsetDateTime,
    pub work_deletions: Vec<WorkDeletion>,
    pub account_deletions: Vec<AccountDeletionReceipt>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReapplyReport {
    pub works_applied: usize,
    pub works_present: usize,
    /// The work did not exist in this copy: nothing of it can be served.
    pub works_absent: usize,
    pub accounts_applied: usize,
    pub accounts_present: usize,
}

async fn binding(conn: &mut PgConnection) -> Result<Binding, StoreError> {
    sqlx::query_as("SELECT system_identifier, timeline_id FROM app_recovery_binding")
        .fetch_one(conn)
        .await
        .map_err(classify)
}

#[derive(sqlx::FromRow)]
struct Row {
    state: String,
    evidence: String,
    #[sqlx(flatten)]
    binding: Binding,
}

async fn row(conn: &mut PgConnection, lock: bool) -> Result<Option<Row>, StoreError> {
    let sql = if lock {
        "SELECT state, evidence, system_identifier, timeline_id
           FROM app_recovery_fence FOR UPDATE"
    } else {
        "SELECT state, evidence, system_identifier, timeline_id
           FROM app_recovery_fence"
    };
    sqlx::query_as(sql)
        .fetch_optional(conn)
        .await
        .map_err(classify)
}

fn evaluate(row: Option<Row>, current: Binding) -> Fence {
    match row {
        None => Fence::Closed(Closed::Missing),
        Some(row) if row.binding != current => Fence::Closed(Closed::Moved {
            recorded: row.binding,
            current,
        }),
        Some(row) if row.state == "open" => Fence::Open {
            evidence: row.evidence,
        },
        Some(_) => Fence::Closed(Closed::Reapplied),
    }
}

async fn read_fence(conn: &mut PgConnection, lock: bool) -> Result<(Fence, Binding), StoreError> {
    let current = binding(conn).await?;
    Ok((evaluate(row(conn, lock).await?, current), current))
}

/// The fence as the live database sees it now.
pub async fn fence(pool: &PgPool) -> Result<Fence, StoreError> {
    let mut conn = pool.acquire().await.map_err(classify)?;
    Ok(read_fence(&mut conn, false).await?.0)
}

/// One fence check. `Ok(true)`: open, or a schema that is not current yet (readiness reports
/// its pending or diverged history; it has no fence to read). `Ok(false)`: the database did not
/// answer. `Err`: closed or unreadable on a current schema; the caller must not serve or work.
pub async fn check_open(pool: &PgPool, process: &str) -> Result<bool, String> {
    let Ok(schema) = super::schema_state(pool).await else {
        return Ok(false);
    };
    if schema != super::SchemaState::Current {
        return Ok(true);
    }
    match fence(pool).await {
        Ok(state) if state.is_open() => Ok(true),
        Ok(state) => Err(format!(
            "{process}: the recovery fence is closed ({state:?}); see `vink-app recovery status`"
        )),
        Err(StoreError::Unavailable(_)) => Ok(false),
        Err(error) => Err(format!(
            "{process}: cannot read the recovery fence: {error}"
        )),
    }
}

/// Startup gate of `vink-app serve`: wait up to 30 s for the database, then refuse to start
/// unchecked or on a closed fence.
pub async fn require_open(pool: &PgPool, process: &str) -> Result<(), String> {
    for _ in 0..30 {
        if check_open(pool, process).await? {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    if check_open(pool, process).await? {
        return Ok(());
    }
    Err(format!(
        "{process}: cannot check the recovery fence: the database does not answer"
    ))
}

async fn audit(
    conn: &mut PgConnection,
    action: &str,
    evidence: Option<&str>,
    note: &str,
    detail: &serde_json::Value,
    at: Binding,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO app_recovery_fence_changes
             (action, evidence, note, detail, system_identifier, timeline_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(action)
    .bind(evidence)
    .bind(note)
    .bind(detail)
    .bind(at.system_identifier)
    .bind(at.timeline_id)
    .execute(conn)
    .await
    .map_err(classify)?;
    Ok(())
}

fn check_note(note: &str) -> Result<(), RecoveryError> {
    if note.trim().is_empty() || note.chars().count() > 500 {
        return Err(refused("note must have 1–500 characters"));
    }
    Ok(())
}

/// Closes the fence (before a restore over a running cluster, or to stop serving a suspect copy).
pub async fn close(pool: &PgPool, note: &str) -> Result<bool, RecoveryError> {
    check_note(note)?;
    let mut tx = pool.begin().await.map_err(classify)?;
    let current = binding(&mut tx).await?;
    let removed = sqlx::query("DELETE FROM app_recovery_fence")
        .execute(&mut *tx)
        .await
        .map_err(classify)?
        .rows_affected();
    audit(
        &mut tx,
        "closed",
        None,
        note,
        &serde_json::json!({}),
        current,
    )
    .await?;
    tx.commit().await.map_err(classify)?;
    Ok(removed > 0)
}

/// Exports every deletion receipt of an OPEN database. A closed copy is never a source: it may
/// itself be the restored database the receipts are meant for.
pub async fn export(pool: &PgPool) -> Result<DeletionExport, RecoveryError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    let (fence, source) = read_fence(&mut tx, false).await?;
    if !fence.is_open() {
        return Err(refused(
            "the recovery fence of this database is closed; export only from an open App database",
        ));
    }
    let (source_lsn, exported_at): (String, OffsetDateTime) =
        sqlx::query_as("SELECT pg_current_wal_lsn()::text, transaction_timestamp()")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    let rows: Vec<(Uuid, Uuid, String, Vec<u8>, String)> = sqlx::query_as(
        "SELECT work_id, actor_id, command_key, payload_digest, outcome
           FROM work_publication_command_receipts
          WHERE operation = 'delete'
          ORDER BY work_id",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?;
    let accounts: Vec<(Uuid, Uuid, OffsetDateTime)> = sqlx::query_as(
        "SELECT account_id, operation_id, accepted_at FROM account_deletions ORDER BY account_id",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(DeletionExport {
        format: EXPORT_FORMAT.into(),
        source,
        source_lsn,
        exported_at,
        work_deletions: rows
            .into_iter()
            .map(
                |(work_id, actor_id, command_key, digest, outcome)| WorkDeletion {
                    work_id,
                    actor_id,
                    command_key,
                    payload_digest: hex(&digest),
                    outcome,
                },
            )
            .collect(),
        account_deletions: accounts
            .into_iter()
            .map(
                |(account_id, operation_id, accepted_at)| AccountDeletionReceipt {
                    account_id,
                    operation_id,
                    accepted_at,
                },
            )
            .collect(),
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// Applies an export to a CLOSED copy with the production writers, then records the pending
/// evidence. Refuses a source that lacks any deletion this copy already has (older or diverged).
pub async fn reapply(
    store: &PgStore,
    export: &DeletionExport,
    note: &str,
) -> Result<ReapplyReport, RecoveryError> {
    check_note(note)?;
    if export.format != EXPORT_FORMAT {
        return Err(refused(format!(
            "unknown export format {:?}",
            export.format
        )));
    }
    let pool = store.pool();
    let mut conn = pool.acquire().await.map_err(classify)?;
    let (fence, current) = read_fence(&mut conn, false).await?;
    if fence.is_open() {
        return Err(refused(
            "the recovery fence is open: this database is live and has nothing to reapply",
        ));
    }
    let mut digests = Vec::with_capacity(export.work_deletions.len());
    for deletion in &export.work_deletions {
        if deletion.outcome != "deleted" || deletion.command_key.is_empty() {
            return Err(refused(format!(
                "malformed work deletion {}",
                deletion.work_id
            )));
        }
        digests.push(
            unhex(&deletion.payload_digest)
                .ok_or_else(|| refused(format!("malformed digest for {}", deletion.work_id)))?,
        );
    }

    // The source must already hold every deletion of this copy.
    let local_works: Vec<Uuid> = sqlx::query_scalar(
        "SELECT work_id FROM work_publication_command_receipts WHERE operation = 'delete'",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(classify)?;
    if let Some(missing) = local_works
        .iter()
        .find(|work| !export.work_deletions.iter().any(|d| d.work_id == **work))
    {
        return Err(refused(format!(
            "the export lacks the deletion of work {missing} that this copy holds: the source is older or diverged"
        )));
    }
    let local_accounts: Vec<Uuid> =
        sqlx::query_scalar("SELECT operation_id FROM account_deletions")
            .fetch_all(&mut *conn)
            .await
            .map_err(classify)?;
    if let Some(missing) = local_accounts.iter().find(|operation| {
        !export
            .account_deletions
            .iter()
            .any(|a| a.operation_id == **operation)
    }) {
        return Err(refused(format!(
            "the export lacks account deletion {missing} that this copy holds: the source is older or diverged"
        )));
    }
    drop(conn);

    let mut report = ReapplyReport::default();
    for (deletion, digest) in export.work_deletions.iter().zip(&digests) {
        match reapply_work(pool, deletion, digest).await? {
            WorkReapply::Applied => report.works_applied += 1,
            WorkReapply::Present => report.works_present += 1,
            WorkReapply::Absent => report.works_absent += 1,
        }
    }
    for receipt in &export.account_deletions {
        let operation = AccountDeletion {
            account_id: receipt.account_id,
            operation_id: receipt.operation_id,
            accepted_at: receipt.accepted_at,
        };
        if local_accounts.contains(&receipt.operation_id) {
            report.accounts_present += 1;
        } else {
            report.accounts_applied += 1;
        }
        let social = store.apply_account_deletion(operation).await?;
        store.purge_account_deletion(operation).await?;
        if let Some(social) = social {
            let mut steps = 0;
            while store.step_social_retirement(social).await? != SocialRetirementProgress::Complete
            {
                steps += 1;
                if steps >= SOCIAL_STEPS {
                    return Err(refused(format!(
                        "account deletion {} did not finish its social retirement",
                        receipt.operation_id
                    )));
                }
            }
        }
    }

    let detail = serde_json::json!({
        "source": export.source,
        "source_lsn": export.source_lsn,
        "exported_at": export.exported_at.format(&time::format_description::well_known::Rfc3339)
            .map_err(|e| integrity("export timestamp", e))?,
        "works_applied": report.works_applied,
        "works_present": report.works_present,
        "works_absent": report.works_absent,
        "accounts_applied": report.accounts_applied,
        "accounts_present": report.accounts_present,
    });
    let mut tx = pool.begin().await.map_err(classify)?;
    let (fence, now) = read_fence(&mut tx, true).await?;
    if now != current || fence.is_open() {
        return Err(refused(
            "the database changed while receipts were reapplied",
        ));
    }
    sqlx::query(
        "INSERT INTO app_recovery_fence
             (singleton, state, system_identifier, timeline_id, evidence, detail)
         VALUES (true, 'reapplied', $1, $2, 'reapplied', $3)
         ON CONFLICT (singleton) DO UPDATE SET
             state = 'reapplied', system_identifier = EXCLUDED.system_identifier,
             timeline_id = EXCLUDED.timeline_id,
             evidence = 'reapplied', detail = EXCLUDED.detail, changed_at = clock_timestamp()",
    )
    .bind(current.system_identifier)
    .bind(current.timeline_id)
    .bind(&detail)
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    audit(
        &mut tx,
        "reapplied",
        Some("reapplied"),
        note,
        &detail,
        current,
    )
    .await?;
    tx.commit().await.map_err(classify)?;
    Ok(report)
}

enum WorkReapply {
    Applied,
    Present,
    Absent,
}

/// The same terminal writer as the author's command, under the same work lock. The original
/// command already passed authority and standing; the receipt replays it after restore.
async fn reapply_work(
    pool: &PgPool,
    deletion: &WorkDeletion,
    digest: &[u8],
) -> Result<WorkReapply, RecoveryError> {
    let work = WorkId::from_uuid(deletion.work_id);
    let actor = PrincipalId::from_uuid(deletion.actor_id);
    let mut tx = pool.begin().await.map_err(classify)?;
    let Some(owner) = moderation_write::lock_work(&mut tx, work).await? else {
        return Ok(WorkReapply::Absent);
    };
    if owner != actor {
        return Err(refused(format!(
            "work {} belongs to another principal in this copy",
            deletion.work_id
        )));
    }
    let receipt: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT payload_digest FROM work_publication_command_receipts
          WHERE actor_id = $1 AND work_id = $2 AND operation = 'delete' AND command_key = $3",
    )
    .bind(deletion.actor_id)
    .bind(deletion.work_id)
    .bind(&deletion.command_key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(classify)?;
    match receipt {
        Some(stored) if stored == digest => return Ok(WorkReapply::Present),
        Some(_) => {
            return Err(refused(format!(
                "work {} has a different delete receipt under the same key",
                deletion.work_id
            )));
        }
        None => {}
    }
    publication::retire_owned_work(&mut tx, owner, work).await?;
    let generation: i64 =
        sqlx::query_scalar("SELECT generation FROM work_publications WHERE work_id = $1")
            .bind(deletion.work_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    sqlx::query(
        "INSERT INTO work_publication_command_receipts
             (actor_id, work_id, operation, command_key, payload_digest, outcome, generation)
         VALUES ($1, $2, 'delete', $3, $4, 'deleted', $5)",
    )
    .bind(deletion.actor_id)
    .bind(deletion.work_id)
    .bind(&deletion.command_key)
    .bind(digest)
    .bind(generation)
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(WorkReapply::Applied)
}

/// The evidence an operator gives to reopen a closed fence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evidence {
    /// `recovery reapply` completed on this database.
    Reapplied,
    /// Physical recovery of this database; WAL replay ended at this LSN.
    Physical { end_lsn: String },
}

pub async fn open(pool: &PgPool, evidence: Evidence, note: &str) -> Result<(), RecoveryError> {
    check_note(note)?;
    let mut tx = pool.begin().await.map_err(classify)?;
    let current = binding(&mut tx).await?;
    let row = row(&mut tx, true).await?;
    let (label, detail) = match (&evidence, row) {
        (_, Some(row)) if row.state == "open" && row.binding == current => {
            return Err(refused("the recovery fence is already open"));
        }
        (Evidence::Reapplied, Some(row)) if row.state == "reapplied" && row.binding == current => {
            ("reapplied", serde_json::json!({}))
        }
        (Evidence::Reapplied, _) => {
            return Err(refused(
                "no completed `recovery reapply` on this database; run it from an open source first",
            ));
        }
        (Evidence::Physical { end_lsn }, Some(row))
            if row.state == "open"
                && row.binding.system_identifier == current.system_identifier
                && row.binding.timeline_id != current.timeline_id =>
        {
            let reached: bool =
                sqlx::query_scalar("SELECT $1::text::pg_lsn <= pg_current_wal_lsn()")
                    .bind(end_lsn)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|_| refused(format!("{end_lsn:?} is not an LSN")))?;
            if !reached {
                return Err(refused(format!(
                    "{end_lsn} is beyond this database's WAL position"
                )));
            }
            (
                "physical",
                serde_json::json!({ "end_lsn": end_lsn, "previous_timeline": row.binding.timeline_id }),
            )
        }
        (Evidence::Physical { .. }, _) => {
            return Err(refused(
                "physical evidence needs the fence row of this same cluster on an earlier timeline",
            ));
        }
    };
    sqlx::query(
        "INSERT INTO app_recovery_fence
             (singleton, state, system_identifier, timeline_id, evidence, detail)
         VALUES (true, 'open', $1, $2, $3, $4)
         ON CONFLICT (singleton) DO UPDATE SET
             state = 'open', system_identifier = EXCLUDED.system_identifier,
             timeline_id = EXCLUDED.timeline_id,
             evidence = EXCLUDED.evidence, detail = EXCLUDED.detail, changed_at = clock_timestamp()",
    )
    .bind(current.system_identifier)
    .bind(current.timeline_id)
    .bind(label)
    .bind(&detail)
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    audit(&mut tx, "opened", Some(label), note, &detail, current).await?;
    tx.commit().await.map_err(classify)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Binding = Binding {
        system_identifier: 7,
        timeline_id: 1,
    };

    fn row(state: &str, binding: Binding) -> Option<Row> {
        Some(Row {
            state: state.into(),
            evidence: if state == "open" {
                "migration"
            } else {
                "reapplied"
            }
            .into(),
            binding,
        })
    }

    #[test]
    fn only_an_open_row_bound_to_the_live_database_opens_the_fence() {
        assert!(evaluate(row("open", B), B).is_open());
        assert_eq!(evaluate(None, B), Fence::Closed(Closed::Missing));
        assert_eq!(
            evaluate(row("reapplied", B), B),
            Fence::Closed(Closed::Reapplied)
        );
        for moved in [
            Binding {
                timeline_id: 2,
                ..B
            },
            Binding {
                system_identifier: 8,
                ..B
            },
        ] {
            assert!(
                matches!(
                    evaluate(row("open", B), moved),
                    Fence::Closed(Closed::Moved { .. })
                ),
                "{moved:?}"
            );
        }
    }

    #[test]
    fn digests_round_trip_and_reject_malformed_text() {
        let digest: Vec<u8> = (0..32).collect();
        assert_eq!(unhex(&hex(&digest)), Some(digest));
        assert_eq!(unhex("00"), None);
        assert_eq!(unhex(&"zz".repeat(32)), None);
    }
}
