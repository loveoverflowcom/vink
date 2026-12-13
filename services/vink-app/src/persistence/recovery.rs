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
//!
//! A database that already held data when migration `20261216000000` created the fence starts
//! closed too, with no fence history at all. Its first opening is `live`: the operator (or the
//! release controller migrating the serving database) attests that this is the database in
//! service, not a restored copy. A database with any fence history never accepts that evidence.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use sqlx::{
    PgConnection, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres::{classify, integrity};
use super::{PgStore, moderation_write, publication};
use crate::application::account::AccountDeletion;
use crate::application::ports::StoreError;
use crate::application::social_retirement::{SocialRetirementError, SocialRetirementProgress};
use crate::domain::ids::{PrincipalId, RevisionId, WorkId};
use crate::domain::publication::{DeletionProvenance, IntentGeneration, Lifecycle, PublicPointer};

/// The export file format this binary reads and writes.
pub const EXPORT_FORMAT: &str = "vink-app-deletions/v3";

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
    /// Logical restore or an issuance XID too old to validate safely.
    Unsealed,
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
    pub generation: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountDeletionReceipt {
    pub account_id: Uuid,
    pub operation_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub accepted_at: OffsetDateTime,
}

/// The source's terminal publication projection, independent of which operation retired it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
pub struct WorkRetirement {
    pub work_id: Uuid,
    pub lifecycle: String,
    pub deletion_provenance: Option<String>,
    pub tombstone_revision_id: Option<Uuid>,
    pub tombstone_intent_generation: Option<i64>,
}

impl WorkRetirement {
    fn lifecycle(&self) -> Result<Lifecycle, RecoveryError> {
        Ok(
            match (
                self.lifecycle.as_str(),
                self.deletion_provenance.as_deref(),
                self.tombstone_revision_id,
                self.tombstone_intent_generation
                    .and_then(IntentGeneration::new),
            ) {
                ("removed", None, None, None) => Lifecycle::Removed,
                ("author_deleted", Some("hidden"), None, None) => {
                    Lifecycle::AuthorDeleted(DeletionProvenance::Hidden)
                }
                ("author_deleted", Some("tombstone"), Some(revision), Some(intent_generation)) => {
                    Lifecycle::AuthorDeleted(DeletionProvenance::PublicTombstone(PublicPointer {
                        revision: RevisionId::from_uuid(revision),
                        intent_generation,
                    }))
                }
                _ => {
                    return Err(refused(format!(
                        "invalid terminal publication facts for {}",
                        self.work_id
                    )));
                }
            },
        )
    }
}

async fn work_retirements(conn: &mut PgConnection) -> Result<Vec<WorkRetirement>, StoreError> {
    sqlx::query_as(
        "SELECT work_id, lifecycle, deletion_provenance, tombstone_revision_id,
                 tombstone_intent_generation
           FROM work_publications WHERE lifecycle IN ('author_deleted', 'removed') ORDER BY work_id",
    ).fetch_all(conn).await.map_err(classify)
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
    pub work_retirements: Vec<WorkRetirement>,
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
    sealed: bool,
    #[sqlx(flatten)]
    binding: Binding,
}

async fn row(conn: &mut PgConnection, lock: bool) -> Result<Option<Row>, StoreError> {
    // The full issued xid is dumped as data, but PostgreSQL assigns xmin to the
    // restoring transaction. A physical copy keeps xmin. Require a recent enough
    // issuer that 32-bit xid wraparound cannot make a logically copied row appear valid.
    let read = "SELECT state, evidence, system_identifier, timeline_id,
                xmin::text::numeric = mod(issued_xid::text::numeric, 4294967296)
                    AND pg_snapshot_xmax(pg_current_snapshot())::text::numeric - issued_xid::text::numeric
                        BETWEEN 0 AND 2147483647 AS sealed
           FROM app_recovery_fence";
    let sql = if lock {
        format!("{read} FOR UPDATE")
    } else {
        read.to_string()
    };
    sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .fetch_optional(conn)
        .await
        .map_err(classify)
}

fn evaluate(row: Option<Row>, current: Binding) -> Fence {
    match row {
        None => Fence::Closed(Closed::Missing),
        Some(row) if !row.sealed => Fence::Closed(Closed::Unsealed),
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

/// Use the same connection for the history, binding and fence checks.
async fn schema_and_fence(conn: &mut PgConnection) -> Result<Option<Fence>, StoreError> {
    if vink_store_postgres::schema_state_on(conn, &super::MIGRATOR)
        .await
        .map_err(classify)?
        != super::SchemaState::Current
    {
        return Ok(None);
    }
    read_fence(conn, false).await.map(|(fence, _)| Some(fence))
}

/// Keeps runtime data access closed on every new or reused connection.
/// Readiness and the worker's supervisor use an unguarded pool for diagnostics only.
pub fn serving_pool(
    database_url: &str,
    require_restricted_role: bool,
) -> Result<PgPool, sqlx::Error> {
    let settings = vink_store_postgres::PoolSettings::serving("vink-app");
    let connection: PgConnectOptions = database_url.parse()?;
    Ok(PgPoolOptions::new()
        .max_connections(settings.max_connections)
        .acquire_timeout(settings.acquire_timeout)
        .after_connect(move |conn, _| Box::pin(authorize_connection(conn, require_restricted_role)))
        .before_acquire(move |conn, _| {
            Box::pin(async move {
                authorize_connection(conn, require_restricted_role).await?;
                Ok(true)
            })
        })
        .connect_lazy_with(connection.application_name(settings.application_name)))
}

async fn authorize_connection(
    conn: &mut PgConnection,
    require_restricted_role: bool,
) -> Result<(), sqlx::Error> {
    if require_restricted_role && vink_store_postgres::role_is_privileged_on(conn).await? {
        return Err(sqlx::Error::Protocol(
            "serving requires a restricted database role".into(),
        ));
    }
    if schema_and_fence(conn)
        .await
        .map_err(|error| sqlx::Error::Protocol(error.to_string()))?
        .is_some_and(|fence| fence.is_open())
    {
        Ok(())
    } else {
        Err(sqlx::Error::Protocol(
            "serving requires a current schema and an open recovery fence".into(),
        ))
    }
}

/// Missing or noncurrent databases may expose diagnostics. Only an explicitly open
/// fence permits business connections, which are checked by the serving pool.
pub async fn check_open(pool: &PgPool, process: &str) -> Result<bool, String> {
    let Ok(mut conn) = pool.acquire().await else {
        return Ok(false);
    };
    match schema_and_fence(&mut conn).await {
        Ok(Some(state)) if state.is_open() => Ok(true),
        Ok(Some(state)) => Err(format!(
            "{process}: the recovery fence is closed ({state:?}); see `vink-app recovery status`"
        )),
        Ok(None) => Ok(false),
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
        if diagnostic_startup(pool, process).await? {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    if diagnostic_startup(pool, process).await? {
        return Ok(());
    }
    Err(format!(
        "{process}: cannot check the recovery fence: the database does not answer"
    ))
}

// A responding noncurrent schema can report readiness over HTTP, with a guarded data pool.
async fn diagnostic_startup(pool: &PgPool, process: &str) -> Result<bool, String> {
    if matches!(super::schema_state(pool).await, Ok(schema) if schema != super::SchemaState::Current)
    {
        return Ok(true);
    }
    check_open(pool, process).await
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

// A restore operator cannot open or close while another is applying a batch.
async fn lock_recovery(conn: &mut PgConnection) -> Result<(), StoreError> {
    sqlx::query("SELECT pg_advisory_xact_lock(691, 20261216)")
        .execute(conn)
        .await
        .map_err(classify)?;
    Ok(())
}

async fn require_current(conn: &mut PgConnection) -> Result<(), RecoveryError> {
    if vink_store_postgres::schema_state_on(conn, &super::MIGRATOR)
        .await
        .map_err(classify)?
        != super::SchemaState::Current
    {
        return Err(refused(
            "the recovery command requires a current App schema",
        ));
    }
    Ok(())
}

/// Closes the fence (before a restore over a running cluster, or to stop serving a suspect copy).
pub async fn close(pool: &PgPool, note: &str) -> Result<bool, RecoveryError> {
    check_note(note)?;
    let mut tx = pool.begin().await.map_err(classify)?;
    lock_recovery(&mut tx).await?;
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
    require_current(&mut tx).await?;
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
    let rows: Vec<(Uuid, Uuid, String, Vec<u8>, String, i64)> = sqlx::query_as(
        "SELECT work_id, actor_id, command_key, payload_digest, outcome, generation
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
    let work_retirements = work_retirements(&mut tx).await?;
    tx.commit().await.map_err(classify)?;
    Ok(DeletionExport {
        format: EXPORT_FORMAT.into(),
        source,
        source_lsn,
        exported_at,
        work_deletions: rows
            .into_iter()
            .map(
                |(work_id, actor_id, command_key, digest, outcome, generation)| WorkDeletion {
                    work_id,
                    actor_id,
                    command_key,
                    payload_digest: hex(&digest),
                    outcome,
                    generation,
                },
            )
            .collect(),
        work_retirements,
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
    let mut guard = pool.begin().await.map_err(classify)?;
    lock_recovery(&mut guard).await?;
    require_current(&mut guard).await?;
    let (fence, current) = read_fence(&mut guard, false).await?;
    if fence.is_open() {
        return Err(refused(
            "the recovery fence is open: this database is live and has nothing to reapply",
        ));
    }
    let mut digests = Vec::with_capacity(export.work_deletions.len());
    for deletion in &export.work_deletions {
        if deletion.outcome != "deleted"
            || deletion.command_key.is_empty()
            || deletion.generation < 1
        {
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

    // Match complete receipt identities. Sharing a WorkId or operation ID alone
    // cannot distinguish a stale or different source.
    let exported_works: HashSet<_> = export
        .work_deletions
        .iter()
        .zip(&digests)
        .map(|(d, digest)| {
            (
                d.work_id,
                d.actor_id,
                d.command_key.as_str(),
                digest.as_slice(),
                d.outcome.as_str(),
                d.generation,
            )
        })
        .collect();
    let local_works: Vec<(Uuid, Uuid, String, Vec<u8>, String, i64)> = sqlx::query_as(
        "SELECT work_id, actor_id, command_key, payload_digest, outcome, generation
           FROM work_publication_command_receipts WHERE operation = 'delete'",
    )
    .fetch_all(&mut *guard)
    .await
    .map_err(classify)?;
    if let Some((work, ..)) =
        local_works
            .iter()
            .find(|(work, actor, key, digest, outcome, generation)| {
                !exported_works.contains(&(
                    *work,
                    *actor,
                    key.as_str(),
                    digest.as_slice(),
                    outcome.as_str(),
                    *generation,
                ))
            })
    {
        return Err(refused(format!(
            "the export lacks the deletion of work {work} that this copy holds: the source is older or diverged"
        )));
    }
    let exported_accounts: HashSet<_> = export
        .account_deletions
        .iter()
        .map(|a| (a.account_id, a.operation_id, a.accepted_at))
        .collect();
    let local_accounts: HashSet<(Uuid, Uuid, OffsetDateTime)> =
        sqlx::query_as("SELECT account_id, operation_id, accepted_at FROM account_deletions")
            .fetch_all(&mut *guard)
            .await
            .map_err(classify)?
            .into_iter()
            .collect();
    if let Some((_, operation, _)) = local_accounts.difference(&exported_accounts).next() {
        return Err(refused(format!(
            "the export lacks account deletion {operation} that this copy holds: the source is older or diverged"
        )));
    }

    let terminal: HashMap<_, _> = export
        .work_retirements
        .iter()
        .map(|facts| Ok((WorkId::from_uuid(facts.work_id), facts.lifecycle()?)))
        .collect::<Result<_, RecoveryError>>()?;
    if terminal.len() != export.work_retirements.len() {
        return Err(refused("duplicate terminal work in the export"));
    }
    for local in work_retirements(&mut guard).await? {
        if terminal.get(&WorkId::from_uuid(local.work_id)) != Some(&local.lifecycle()?) {
            return Err(refused(format!(
                "the source disagrees with terminal work {}",
                local.work_id
            )));
        }
    }
    let legacy: Vec<_> = terminal
        .iter()
        .filter_map(|(work, lifecycle)| {
            (*lifecycle == Lifecycle::Removed).then_some(work.as_uuid())
        })
        .collect();
    let missing_legacy: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM works w WHERE w.id = ANY($1)
           AND NOT EXISTS (SELECT 1 FROM work_publications p WHERE p.work_id = w.id AND p.lifecycle = 'removed'))",
    ).bind(legacy).fetch_one(&mut *guard).await.map_err(classify)?;
    if missing_legacy {
        return Err(refused(
            "this restore cannot reconstruct a legacy Removed publication",
        ));
    }

    // A failed attempt must leave no prior completion marker that could reopen
    // the copy. This deletion commits independently of the serialized batch.
    sqlx::query("DELETE FROM app_recovery_fence WHERE state = 'reapplied'")
        .execute(pool)
        .await
        .map_err(classify)?;

    let mut report = ReapplyReport::default();
    for (deletion, digest) in export.work_deletions.iter().zip(&digests) {
        let work = WorkId::from_uuid(deletion.work_id);
        let Some(expected @ Lifecycle::AuthorDeleted(_)) = terminal.get(&work).copied() else {
            return Err(refused(format!(
                "no author retirement in the source for {work}"
            )));
        };
        match reapply_work(pool, deletion, digest, expected).await? {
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
        if local_accounts.contains(&(
            receipt.account_id,
            receipt.operation_id,
            receipt.accepted_at,
        )) {
            report.accounts_present += 1;
        } else {
            report.accounts_applied += 1;
        }
        let social = store
            .apply_account_deletion_with_retirements(operation, Some(&terminal))
            .await?;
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

    let local_work_ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM works WHERE id = ANY($1)")
        .bind(
            terminal
                .keys()
                .map(|work| work.as_uuid())
                .collect::<Vec<_>>(),
        )
        .fetch_all(&mut *guard)
        .await
        .map_err(classify)?;
    let applied: HashMap<_, _> = work_retirements(&mut guard)
        .await?
        .into_iter()
        .map(|facts| Ok((WorkId::from_uuid(facts.work_id), facts.lifecycle()?)))
        .collect::<Result<_, RecoveryError>>()?;
    for id in local_work_ids {
        let work = WorkId::from_uuid(id);
        if applied.get(&work) != terminal.get(&work) {
            return Err(refused(format!(
                "work {work} has not reached its source's terminal state"
            )));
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
    let (fence, now) = read_fence(&mut guard, true).await?;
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
             timeline_id = EXCLUDED.timeline_id, issued_xid = EXCLUDED.issued_xid,
             evidence = 'reapplied', detail = EXCLUDED.detail, changed_at = clock_timestamp()",
    )
    .bind(current.system_identifier)
    .bind(current.timeline_id)
    .bind(&detail)
    .execute(&mut *guard)
    .await
    .map_err(classify)?;
    audit(
        &mut guard,
        "reapplied",
        Some("reapplied"),
        note,
        &detail,
        current,
    )
    .await?;
    guard.commit().await.map_err(classify)?;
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
    expected: Lifecycle,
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
    publication::retire_owned_work(&mut tx, owner, work, Some(expected)).await?;
    sqlx::query(
        "INSERT INTO work_publication_command_receipts
             (actor_id, work_id, operation, command_key, payload_digest, outcome, generation)
         VALUES ($1, $2, 'delete', $3, $4, 'deleted', $5)",
    )
    .bind(deletion.actor_id)
    .bind(deletion.work_id)
    .bind(&deletion.command_key)
    .bind(digest)
    .bind(deletion.generation)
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
    lock_recovery(&mut tx).await?;
    require_current(&mut tx).await?;
    let current = binding(&mut tx).await?;
    let row = row(&mut tx, true).await?;
    let (label, detail) = match (&evidence, row) {
        (_, Some(row)) if row.sealed && row.state == "open" && row.binding == current => {
            return Err(refused("the recovery fence is already open"));
        }
        (Evidence::Reapplied, Some(row))
            if row.sealed && row.state == "reapplied" && row.binding == current =>
        {
            ("reapplied", serde_json::json!({}))
        }
        (Evidence::Reapplied, _) => {
            return Err(refused(
                "no completed `recovery reapply` on this database; run it from an open source first",
            ));
        }
        (Evidence::Physical { end_lsn }, Some(row))
            if row.sealed
                && row.state == "open"
                && row.binding.system_identifier == current.system_identifier
                && row.binding.timeline_id != current.timeline_id =>
        {
            let (reached, replay_lsn): (bool, Option<String>) = sqlx::query_as(
                "SELECT coalesce($1::text::pg_lsn > '0/0'::pg_lsn
                      AND $1::text::pg_lsn <= pg_last_wal_replay_lsn()
                      AND NOT pg_is_in_recovery(), false),
                        pg_last_wal_replay_lsn()::text",
            )
            .bind(end_lsn)
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
            if !reached {
                return Err(refused(format!(
                    "the recorded WAL replay position does not cover the required LSN {end_lsn}"
                )));
            }
            (
                "physical",
                serde_json::json!({
                    "required_lsn": end_lsn,
                    "replay_lsn": replay_lsn,
                    "previous_timeline": row.binding.timeline_id
                }),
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
             timeline_id = EXCLUDED.timeline_id, issued_xid = EXCLUDED.issued_xid,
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

/// First opening of the database in service after the fence migration left it closed because
/// it already held data. Refused once the database has any fence history: every restored copy
/// of an opened database carries that history and needs `reapplied` or `physical` evidence.
/// Returns `false` when the fence is already open here, so a release can repeat it.
pub async fn open_live(pool: &PgPool, note: &str) -> Result<bool, RecoveryError> {
    check_note(note)?;
    let mut tx = pool.begin().await.map_err(classify)?;
    lock_recovery(&mut tx).await?;
    require_current(&mut tx).await?;
    let current = binding(&mut tx).await?;
    match row(&mut tx, true).await? {
        Some(row) if row.sealed && row.state == "open" && row.binding == current => {
            return Ok(false);
        }
        Some(_) => {
            return Err(refused(
                "live evidence only opens a database whose fence was never issued; use `reapplied` or `physical`",
            ));
        }
        None => {}
    }
    let history: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM app_recovery_fence_changes)")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    if history {
        return Err(refused(
            "this database has fence history, so it may be a restored copy; use `reapplied` or `physical`",
        ));
    }
    let detail: serde_json::Value = sqlx::query_scalar(
        "SELECT jsonb_build_object('database', current_database(), 'wal_lsn', pg_current_wal_lsn()::text)",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(classify)?;
    sqlx::query(
        "INSERT INTO app_recovery_fence (state, system_identifier, timeline_id, evidence, detail)
         VALUES ('open', $1, $2, 'live', $3)",
    )
    .bind(current.system_identifier)
    .bind(current.timeline_id)
    .bind(&detail)
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    audit(&mut tx, "opened", Some("live"), note, &detail, current).await?;
    tx.commit().await.map_err(classify)?;
    Ok(true)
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
            sealed: true,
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
