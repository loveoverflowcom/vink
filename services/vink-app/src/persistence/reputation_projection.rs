//! PostgreSQL adapter of the Ấn projection (#646; contract K4..K7,
//! `migrations/20261209000000_reputation_projection.sql`). Every effect comes from
//! [`crate::domain::reputation::entitlement::apply`]; this module loads as-of facts, writes the
//! returned record, current count and ledger delta, and never decides a rule itself.
//!
//! **Consumer ([`consume_batch`]).** One batch at a time (transaction advisory lock), events in id
//! order, each applied and deleted in the same transaction. For conflicting source transactions
//! id order is commit order (#645), so applying in id order replays a valid serialization.
//! Community events carry the context their transaction read; markers carry the facts as of their
//! transaction. Before changing readability, a marker finishes due maturities with the old facts.
//! Large sets may span passes. A separate bounded sweep also advances actors without events.
//!
//! **Backfill ([`backfill`]).** One REPEATABLE READ snapshot of the sources, taken while producers
//! are active: writes facts, anchors, entitlements and profiles, deletes the events that snapshot
//! already reflects and sets readiness with each calendar's first full period (Q33).
//!
//! **Recipients.** Consumer, backfill, recovery and reconcile take recipients only from
//! `reputation_eligible_recipients` (#1295), so a bot never gains an anchor, an entitlement or a
//! profile. Facts of a bot's work are kept for the Ưng of members who comment under it.
//!
//! **Operator ([`reconcile`], [`correct`]).** Reconcile recounts profiles from entitlements.
//! Correction (Q38) retires entitlements in a scope fixed at apply time and restates their ledger
//! history; source counts never change.
//!
//! **Privacy.** Identifiers, counters and states only. Logs carry counts.

use sqlx::postgres::PgPool;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::discussion::integrity;
use super::postgres::classify;
use crate::application::ports::StoreError;
use crate::domain::reputation::calendar::{
    Calendar, PeriodIndex, first_full_period, is_mature, maturity_threshold, period_of,
};
use crate::domain::reputation::credit::{CreditRecord, CreditState};
use crate::domain::reputation::entitlement::{
    Cause, Component, EntitlementFacts, EntitlementRecord, Periods, apply,
};
use crate::domain::reputation::formula::{ComponentCount, CurrentDelta, FormulaVersion, score_v1};

/// Seed of the advisory lock that serializes consumer batches, backfill and operator commands.
pub(super) const PROJECTION_LOCK: i64 = 6_000_646;
/// Held actors matured per batch by the scan.
const MATURITY_BATCH: i64 = 100;

pub mod recovery;

fn component_of(raw: &str) -> Result<Component, StoreError> {
    match raw {
        "impact" => Ok(Component::Impact),
        "contribution" => Ok(Component::Contribution),
        other => Err(integrity("stored reputation component", other)),
    }
}

async fn lock(tx: &mut Transaction<'_, Postgres>) -> Result<(), StoreError> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(PROJECTION_LOCK)
        .execute(&mut **tx)
        .await
        .map_err(classify)?;
    Ok(())
}

/// Each calendar's first full period, once the backfill committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Readiness {
    pub ready_at: OffsetDateTime,
    pub week_start: PeriodIndex,
    pub month_start: PeriodIndex,
    // Retention is measured by the database clock of the consuming transaction.
    processing_at: OffsetDateTime,
}

async fn readiness(tx: &mut Transaction<'_, Postgres>) -> Result<Option<Readiness>, StoreError> {
    let row: (
        Option<OffsetDateTime>,
        Option<i64>,
        Option<i64>,
        OffsetDateTime,
    ) = sqlx::query_as("SELECT ready_at, week_start, month_start, now() FROM reputation_readiness")
        .fetch_one(&mut **tx)
        .await
        .map_err(classify)?;
    Ok(match row {
        (Some(ready_at), Some(week), Some(month), processing_at) => Some(Readiness {
            ready_at,
            week_start: PeriodIndex::new(week),
            month_start: PeriodIndex::new(month),
            processing_at,
        }),
        (None, None, None, _) => None,
        _ => return Err(integrity("partial reputation readiness", "readiness")),
    })
}

fn periods(at: OffsetDateTime, ready: Readiness) -> Periods {
    Periods {
        week: period_of(Calendar::Week, at),
        month: period_of(Calendar::Month, at),
        week_start: ready.week_start,
        month_start: ready.month_start,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    component: Component,
    actor: Uuid,
    target: Uuid,
}

#[derive(sqlx::FromRow)]
struct EntitlementRow {
    recipient_id: Uuid,
    work_id: Uuid,
    anchor_selected: bool,
    anchor_order: i64,
    effective: bool,
    terminal: bool,
    week_state: String,
    week_pending: Option<i64>,
    week_last: Option<i64>,
    month_state: String,
    month_pending: Option<i64>,
    month_last: Option<i64>,
    week_uncertain: bool,
    month_uncertain: bool,
}

fn credit(code: &str, pending: Option<i64>, last: Option<i64>) -> Result<CreditRecord, StoreError> {
    let state = CreditState::restore(code, pending.map(PeriodIndex::new))
        .ok_or_else(|| integrity("stored reputation credit state", code))?;
    Ok(CreditRecord::restore(state, last.map(PeriodIndex::new)))
}

impl EntitlementRow {
    fn record(&self) -> Result<EntitlementRecord, StoreError> {
        EntitlementRecord::restore(
            self.effective,
            self.terminal,
            credit(&self.week_state, self.week_pending, self.week_last)?,
            credit(&self.month_state, self.month_pending, self.month_last)?,
        )
        .ok_or_else(|| integrity("stored reputation entitlement", self.recipient_id))
    }
}

const ENTITLEMENT_COLUMNS: &str = "recipient_id, work_id, anchor_selected, anchor_order, \
     effective, terminal, week_state, week_pending, week_last, month_state, month_pending, \
     month_last, week_uncertain, month_uncertain";

async fn load(
    tx: &mut Transaction<'_, Postgres>,
    key: Key,
) -> Result<Option<EntitlementRow>, StoreError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {ENTITLEMENT_COLUMNS} FROM reputation_entitlements
          WHERE component = $1 AND actor_id = $2 AND target_id = $3 FOR UPDATE"
    )))
    .bind(key.component.as_str())
    .bind(key.actor)
    .bind(key.target)
    .fetch_optional(&mut **tx)
    .await
    .map_err(classify)
}

/// Facts of one entitlement from the as-of tables. `anchor_selected` is the Ưng selection.
async fn facts(
    tx: &mut Transaction<'_, Postgres>,
    key: Key,
    anchor_selected: bool,
) -> Result<(EntitlementFacts, Option<OffsetDateTime>), StoreError> {
    let (selected, valid, public, mature): (i64, i64, bool, Option<OffsetDateTime>) = match key
        .component
    {
        Component::Impact => sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM reputation_anchors a
                 WHERE a.actor_id = $1 AND a.work_id = $2 AND a.selected),
               (SELECT count(*) FROM reputation_anchors a
                  LEFT JOIN reputation_work_facts w ON w.work_id = a.work_id
                 WHERE a.actor_id = $1 AND a.work_id = $2 AND a.selected
                   AND a.revision_id IS DISTINCT FROM w.hidden_revision_id),
               coalesce((SELECT work_public FROM reputation_work_facts WHERE work_id = $2), false),
               (SELECT matured_at FROM reputation_principal_facts WHERE principal_id = $1)",
        )
        .bind(key.actor)
        .bind(key.target)
        .fetch_one(&mut **tx)
        .await
        .map_err(classify)?,
        Component::Contribution => {
            let (public, mature): (bool, Option<OffsetDateTime>) = sqlx::query_as(
                    "SELECT
                   coalesce((SELECT coalesce(w.work_thread_readable, w.work_public) AND c.comment_public
                               FROM reputation_comment_facts c
                               JOIN reputation_work_facts w ON w.work_id = c.work_id
                              WHERE c.comment_id = $2), false),
                   (SELECT matured_at FROM reputation_principal_facts WHERE principal_id = $1)",
                )
                .bind(key.actor)
                .bind(key.target)
                .fetch_one(&mut **tx)
                .await
                .map_err(classify)?;
            let n = i64::from(anchor_selected);
            (n, n, public, mature)
        }
    };
    Ok((
        EntitlementFacts {
            selected_anchors: u32::try_from(selected).unwrap_or(u32::MAX),
            valid_selected_anchors: u32::try_from(valid).unwrap_or(u32::MAX),
            target_public: public,
            actor_mature: mature.is_some(),
        },
        mature,
    ))
}

/// Applies one change to one entitlement and writes every effect the pure decision returned.
#[allow(clippy::too_many_arguments)]
async fn change(
    tx: &mut Transaction<'_, Postgres>,
    key: Key,
    recipient: Uuid,
    work: Uuid,
    cause: Cause,
    at: OffsetDateTime,
    batch: &mut ProjectionBatch,
    anchor: Option<(bool, i64)>,
) -> Result<(), StoreError> {
    let ready = batch.ready;
    let row = load(tx, key).await?;
    let record = row.as_ref().map(EntitlementRow::record).transpose()?;
    let record = record.unwrap_or(EntitlementRecord::NEW);
    let (recipient, work) = row
        .as_ref()
        .map_or((recipient, work), |row| (row.recipient_id, row.work_id));
    let (anchor_selected, anchor_order) = match (anchor, &row) {
        (Some(anchor), _) => anchor,
        (None, Some(row)) => (row.anchor_selected, row.anchor_order),
        (None, None) => (false, 1),
    };
    let (facts, matured_at) = facts(tx, key, anchor_selected).await?;
    // A delayed community action or readability marker can cross a threshold already applied
    // by the sweep. No current delta can predate eligibility and no held ON can mint growth.
    let late = matured_at.filter(|threshold| !record.terminal() && *threshold > at);
    let (cause, at) = if let Some(threshold) = late {
        recovery::mark_interval(tx, at, threshold, ready.processing_at).await?;
        let cause = if cause == Cause::Terminal {
            cause
        } else {
            Cause::Maturity
        };
        (cause, threshold)
    } else {
        (cause, at)
    };
    let applied = apply(record, cause, facts, periods(at, ready));
    let week = applied.record.week();
    let month = applied.record.month();
    sqlx::query(
        "INSERT INTO reputation_entitlements
                (component, actor_id, target_id, work_id, recipient_id, anchor_selected,
                 anchor_order, effective, terminal, week_state, week_pending, week_last,
                 month_state, month_pending, month_last)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
         ON CONFLICT (component, actor_id, target_id) DO UPDATE SET
                anchor_selected = EXCLUDED.anchor_selected, anchor_order = EXCLUDED.anchor_order,
                effective = EXCLUDED.effective, terminal = EXCLUDED.terminal,
                week_state = EXCLUDED.week_state, week_pending = EXCLUDED.week_pending,
                week_last = EXCLUDED.week_last, month_state = EXCLUDED.month_state,
                month_pending = EXCLUDED.month_pending, month_last = EXCLUDED.month_last",
    )
    .bind(key.component.as_str())
    .bind(key.actor)
    .bind(key.target)
    .bind(work)
    .bind(recipient)
    .bind(anchor_selected)
    .bind(anchor_order)
    .bind(applied.record.effective())
    .bind(applied.record.terminal())
    .bind(week.state().code())
    .bind(week.state().pending().map(PeriodIndex::get))
    .bind(week.last().map(PeriodIndex::get))
    .bind(month.state().code())
    .bind(month.state().pending().map(PeriodIndex::get))
    .bind(month.last().map(PeriodIndex::get))
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    if late.is_some() && !applied.record.terminal() {
        sqlx::query(
            "UPDATE reputation_entitlements SET
        week_uncertain=week_uncertain OR $4, month_uncertain=month_uncertain OR $5,
        week_state=CASE WHEN $4 THEN 'burned' ELSE week_state END,
        month_state=CASE WHEN $5 THEN 'burned' ELSE month_state END,
        week_pending=CASE WHEN $4 THEN NULL ELSE week_pending END,
        month_pending=CASE WHEN $5 THEN NULL ELSE month_pending END
        WHERE component=$1 AND actor_id=$2 AND target_id=$3 AND NOT terminal",
        )
        .bind(key.component.as_str())
        .bind(key.actor)
        .bind(key.target)
        .bind(
            record.week().state() != CreditState::Burned
                && period_of(Calendar::Week, at) >= ready.week_start,
        )
        .bind(
            record.month().state() != CreditState::Burned
                && period_of(Calendar::Month, at) >= ready.month_start,
        )
        .execute(&mut **tx)
        .await
        .map_err(classify)?;
    }
    batch
        .bump_profile(tx, recipient, key.component, applied.current)
        .await?;
    if applied.current != CurrentDelta::None || applied.week.delta != 0 || applied.month.delta != 0
    {
        batch.invalidate(at, cause);
    }
    // Deletion and correction can purge an earlier row in this same transaction.
    if applied.current != CurrentDelta::None {
        sqlx::query("INSERT INTO reputation_current_log
            (recipient_id, component, actor_id, target_id, delta, accepted_at) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(recipient).bind(key.component.as_str()).bind(key.actor).bind(key.target)
            .bind(i16::try_from(applied.current.get()).map_err(|_| integrity("current delta", key.target))?)
            .bind(at).execute(&mut **tx).await.map_err(classify)?;
    }
    let mut calendars = Vec::with_capacity(2);
    let mut periods = Vec::with_capacity(2);
    let mut deltas = Vec::with_capacity(2);
    for (calendar, step) in [
        (Calendar::Week, applied.week),
        (Calendar::Month, applied.month),
    ] {
        let open = period_of(calendar, ready.processing_at).get();
        let oldest = open - calendar.retained();
        let accepted = period_of(calendar, at);
        let Some(period) = step.period else { continue };
        let unknown_credit = cause == Cause::Community
            && applied.current != CurrentDelta::None
            && row.as_ref().is_some_and(|r| match calendar {
                Calendar::Week => r.week_uncertain,
                Calendar::Month => r.month_uncertain,
            });
        if unknown_credit
            || (accepted < period && (step.delta != 0 || applied.current != CurrentDelta::None))
        {
            // The authority order progressed but its transaction clock crossed a boundary
            // backwards. The core keeps its monotone state for subsequent inputs. There is no
            // provable distribution of this change across the intervening period ends.
            let added = sqlx::query(
                "INSERT INTO reputation_period_gaps(calendar,period)
                SELECT $1,n FROM generate_series($2::bigint,$3::bigint) n ON CONFLICT DO NOTHING",
            )
            .bind(calendar.as_str())
            .bind(accepted.get().max(oldest))
            .bind(period.get().min(open))
            .execute(&mut **tx)
            .await
            .map_err(classify)?
            .rows_affected();
            if added != 0 {
                sqlx::query("UPDATE reputation_statistics_state SET visibility=visibility+1")
                    .execute(&mut **tx)
                    .await
                    .map_err(classify)?;
            }
        } else if accepted == period && period.get() >= oldest && step.delta != 0 {
            calendars.push(calendar.as_str());
            periods.push(period.get());
            deltas.push(
                i16::try_from(step.delta).map_err(|_| integrity("credit delta", step.delta))?,
            );
        }
    }
    if !calendars.is_empty() {
        // At most two independently qualified rows, in week/month order.
        sqlx::query(
            "INSERT INTO reputation_ledger (calendar,period,component,actor_id,target_id,recipient_id,net)
             SELECT c,p,$4,$5,$6,$7,d FROM unnest($1::text[],$2::bigint[],$3::smallint[]) AS v(c,p,d)
             ON CONFLICT (calendar,period,component,actor_id,target_id)
             DO UPDATE SET net=reputation_ledger.net + EXCLUDED.net",
        )
        .bind(calendars).bind(periods).bind(deltas)
        .bind(key.component.as_str()).bind(key.actor).bind(key.target).bind(recipient)
        .execute(&mut **tx).await.map_err(classify)?;
    }
    Ok(())
}

/// Transaction-local effects of ordered transitions. Only a consecutive recipient's
/// current totals are held. The as-of journal, ledger and reducer records stay ordered.
struct ProjectionBatch {
    ready: Readiness,
    profile: Option<PendingProfile>,
    earliest_change: Option<OffsetDateTime>,
    invalidate_open: bool,
    invalidate_all_closed: bool,
}

struct PendingProfile {
    recipient: Uuid,
    impact: ComponentCount,
    contribution: ComponentCount,
}

impl ProjectionBatch {
    fn new(ready: Readiness) -> Self {
        Self {
            ready,
            profile: None,
            earliest_change: None,
            invalidate_open: false,
            invalidate_all_closed: false,
        }
    }

    async fn flush_profile(
        &mut self,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<(), StoreError> {
        if let Some(profile) = self.profile.take() {
            write_profile(tx, profile.recipient, profile.impact, profile.contribution).await?;
        }
        Ok(())
    }

    async fn bump_profile(
        &mut self,
        tx: &mut Transaction<'_, Postgres>,
        recipient: Uuid,
        component: Component,
        delta: CurrentDelta,
    ) -> Result<(), StoreError> {
        if delta == CurrentDelta::None {
            return Ok(());
        }
        // Check every intermediate value, including an ON/OFF pair with zero net delta.
        if self
            .profile
            .as_ref()
            .is_some_and(|p| p.recipient != recipient)
        {
            self.flush_profile(tx).await?;
        }
        let profile = match &mut self.profile {
            Some(active) => active,
            empty @ None => {
                let stored: Option<(i64, i64)> = sqlx::query_as(
                    "SELECT impact, contribution FROM reputation_profiles WHERE principal_id=$1 FOR UPDATE",
                )
                .bind(recipient).fetch_optional(&mut **tx).await.map_err(classify)?;
                let (impact, contribution) = stored.unwrap_or((0, 0));
                let count = |raw| {
                    ComponentCount::from_stored(raw)
                        .map_err(|_| integrity("stored reputation count", raw))
                };
                empty.insert(PendingProfile {
                    recipient,
                    impact: count(impact)?,
                    contribution: count(contribution)?,
                })
            }
        };
        let value = match component {
            Component::Impact => &mut profile.impact,
            Component::Contribution => &mut profile.contribution,
        };
        *value = value
            .apply(delta)
            .map_err(|_| integrity("reputation count out of bounds", recipient))?;
        Ok(())
    }

    fn invalidate(&mut self, at: OffsetDateTime, cause: Cause) {
        self.earliest_change = Some(self.earliest_change.map_or(at, |old| old.min(at)));
        self.invalidate_open |= matches!(cause, Cause::Neutral | Cause::Terminal);
    }

    async fn finish(mut self, tx: &mut Transaction<'_, Postgres>) -> Result<(), StoreError> {
        self.flush_profile(tx).await?;
        // No projection consumer reads period staleness before this boundary. Refresh
        // shares PROJECTION_LOCK. The disjunction over all transitions needs only the
        // minimum accepted clock, independently of the unconditional marker flags.
        if self.earliest_change.is_some() || self.invalidate_all_closed {
            sqlx::query(
                "UPDATE reputation_periods SET stale=true WHERE NOT stale AND
                ((closed_at IS NOT NULL AND (ends_at > $1 OR $3))
                 OR (closed_at IS NULL AND open_snapshot_at IS NOT NULL AND
                     (open_snapshot_at >= $1 OR $2)))",
            )
            .bind(self.earliest_change)
            .bind(self.invalidate_open)
            .bind(self.invalidate_all_closed)
            .execute(&mut **tx)
            .await
            .map_err(classify)?;
        }
        Ok(())
    }
}

async fn write_profile(
    tx: &mut Transaction<'_, Postgres>,
    recipient: Uuid,
    impact: ComponentCount,
    contribution: ComponentCount,
) -> Result<(), StoreError> {
    let score = score_v1(impact, contribution);
    sqlx::query(
        "INSERT INTO reputation_profiles
                (principal_id, impact, contribution, score_micros, formula_version, updated_at)
         VALUES ($1, $2, $3, $4, $5, now())
         ON CONFLICT (principal_id) DO UPDATE SET
                impact = EXCLUDED.impact, contribution = EXCLUDED.contribution,
                score_micros = EXCLUDED.score_micros, formula_version = EXCLUDED.formula_version,
                updated_at = now()",
    )
    .bind(recipient)
    .bind(i64::try_from(impact.get()).unwrap_or(i64::MAX))
    .bind(i64::try_from(contribution.get()).unwrap_or(i64::MAX))
    .bind(score.get())
    .bind(FormulaVersion::CURRENT.get())
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    Ok(())
}

/// Applies maturity to `actor` as of its threshold: held entitlements become current-only.
async fn mature(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    created_at: OffsetDateTime,
    batch: &mut ProjectionBatch,
) -> Result<(), StoreError> {
    let ready = batch.ready;
    let threshold = maturity_threshold(created_at);
    sqlx::query(
        "INSERT INTO reputation_principal_facts (principal_id, matured_at) VALUES ($1, $2)
         ON CONFLICT (principal_id) DO UPDATE SET matured_at = EXCLUDED.matured_at
          WHERE reputation_principal_facts.matured_at IS NULL",
    )
    .bind(actor)
    .bind(threshold)
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    let held: Vec<(String, Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT component, target_id, recipient_id, work_id FROM reputation_entitlements
          WHERE actor_id = $1 AND NOT terminal AND NOT effective
          ORDER BY component, target_id",
    )
    .bind(actor)
    .fetch_all(&mut **tx)
    .await
    .map_err(classify)?;
    for (component, target, recipient, work) in held {
        let key = Key {
            component: component_of(&component)?,
            actor,
            target,
        };
        // As of the threshold, never at processing time (Q42).
        let at = threshold.max(ready.ready_at);
        change(tx, key, recipient, work, Cause::Maturity, at, batch, None).await?;
    }
    Ok(())
}

/// Matures `actor` first when `at` is past its threshold and maturity was not applied yet.
async fn ensure_mature(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    at: OffsetDateTime,
    batch: &mut ProjectionBatch,
) -> Result<(), StoreError> {
    let row: Option<(OffsetDateTime, Option<OffsetDateTime>)> = sqlx::query_as(
        "SELECT p.created_at, f.matured_at FROM principals p
           LEFT JOIN reputation_principal_facts f ON f.principal_id = p.id
          WHERE p.id = $1",
    )
    .bind(actor)
    .fetch_optional(&mut **tx)
    .await
    .map_err(classify)?;
    if let Some((created_at, None)) = row
        && is_mature(created_at, at)
    {
        mature(tx, actor, created_at, batch).await?;
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct EventRow {
    id: i64,
    kind: String,
    accepted_at: OffsetDateTime,
    actor_id: Option<Uuid>,
    recipient_id: Option<Uuid>,
    work_id: Option<Uuid>,
    revision_id: Option<Uuid>,
    comment_id: Option<Uuid>,
    principal_id: Option<Uuid>,
    selected: Option<bool>,
    accepted_order: Option<i64>,
    work_public: Option<bool>,
    work_retired: Option<bool>,
    work_thread_readable: Option<bool>,
    hidden_revision_id: Option<Uuid>,
    comment_public: Option<bool>,
    principal_suspended: Option<bool>,
    principal_deleted: Option<bool>,
}

fn required<T>(value: Option<T>, what: &'static str, event: i64) -> Result<T, StoreError> {
    value.ok_or_else(|| integrity(what, event))
}

async fn set_work_facts(
    tx: &mut Transaction<'_, Postgres>,
    work: Uuid,
    public: bool,
    hidden: Option<Option<Uuid>>,
    retired: Option<bool>,
    thread_readable: Option<bool>,
) -> Result<(), StoreError> {
    // Community events only know work_public. Older markers also lack thread readability.
    // Neither can change the visibility saved by a terminal work marker.
    sqlx::query(
        "INSERT INTO reputation_work_facts AS f
                (work_id, work_public, hidden_revision_id, work_retired, work_thread_readable)
         VALUES ($1, $2 AND NOT $4, $3, $4, $5)
         ON CONFLICT (work_id) DO UPDATE SET
             work_public = EXCLUDED.work_public,
             hidden_revision_id = CASE WHEN $6 THEN EXCLUDED.hidden_revision_id ELSE f.hidden_revision_id END,
             work_retired = EXCLUDED.work_retired,
             work_thread_readable = coalesce(EXCLUDED.work_thread_readable, f.work_thread_readable)
         WHERE NOT f.work_retired
           AND (f.work_public IS DISTINCT FROM EXCLUDED.work_public
                OR ($6 AND f.hidden_revision_id IS DISTINCT FROM EXCLUDED.hidden_revision_id)
                OR EXCLUDED.work_retired
                OR (EXCLUDED.work_thread_readable IS NOT NULL
                    AND f.work_thread_readable IS DISTINCT FROM EXCLUDED.work_thread_readable))",
    )
    .bind(work)
    .bind(public)
    .bind(hidden.flatten())
    .bind(retired.unwrap_or(false))
    .bind(thread_readable)
    .bind(hidden.is_some())
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    Ok(())
}

async fn entitlements_where(
    tx: &mut Transaction<'_, Postgres>,
    condition: &'static str,
    subject: Uuid,
) -> Result<Vec<(Key, Uuid, Uuid)>, StoreError> {
    let rows: Vec<(String, Uuid, Uuid, Uuid, Uuid)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT component, actor_id, target_id, recipient_id, work_id
           FROM reputation_entitlements WHERE NOT terminal AND {condition}
          ORDER BY component, actor_id, target_id"
    )))
    .bind(subject)
    .fetch_all(&mut **tx)
    .await
    .map_err(classify)?;
    rows.into_iter()
        .map(|(component, actor, target, recipient, work)| {
            Ok((
                Key {
                    component: component_of(&component)?,
                    actor,
                    target,
                },
                recipient,
                work,
            ))
        })
        .collect()
}

async fn observe_late(
    tx: &mut Transaction<'_, Postgres>,
    at: OffsetDateTime,
    checkpoint: Option<OffsetDateTime>,
    ready: Readiness,
) -> Result<(), StoreError> {
    if let Some(cut) = checkpoint.filter(|cut| at < *cut) {
        // Accepted before the checkpoint, committed after its snapshot. Keep its source time,
        // even when its allocated sequence id is below another transaction's reflected id.
        recovery::mark_interval(tx, at, cut, ready.processing_at).await?;
    }
    Ok(())
}

/// A large fan-out may span passes. Leave the marker queued until every due actor
/// has seen the old readability. The applied prefix and maturity progress commit together.
async fn before_marker(
    tx: &mut Transaction<'_, Postgres>,
    event: &EventRow,
    batch: &mut ProjectionBatch,
    matured: &mut usize,
    checkpoint: Option<OffsetDateTime>,
) -> Result<bool, StoreError> {
    let ready = batch.ready;
    if !matches!(event.kind.as_str(), "work" | "comment" | "principal") {
        return Ok(true);
    }
    observe_late(tx, event.accepted_at, checkpoint, ready).await?;
    let at = event.accepted_at;
    let available = MATURITY_BATCH.saturating_sub(*matured as i64);
    let due: Vec<(Uuid, OffsetDateTime)> = sqlx::query_as(
            "SELECT DISTINCT p.id, p.created_at FROM reputation_entitlements e
             JOIN principals p ON p.id=e.actor_id
             LEFT JOIN reputation_principal_facts f ON f.principal_id=p.id
             WHERE NOT e.terminal AND NOT e.effective AND f.matured_at IS NULL
               AND p.created_at + interval '168 hours' <= $1 AND
                 (($2='work' AND e.work_id=$3)
                  OR ($2='comment' AND e.component='contribution' AND e.target_id=$4)
                  OR ($2='principal' AND (e.actor_id=$5 OR e.recipient_id=$5))) ORDER BY p.id,p.created_at LIMIT $6",
        )
        .bind(at)
        .bind(&event.kind)
        .bind(event.work_id)
        .bind(event.comment_id)
        .bind(event.principal_id)
        .bind(available+1)
        .fetch_all(&mut **tx)
        .await
        .map_err(classify)?;
    let complete = due.len() <= available as usize;
    for (actor, created_at) in due.into_iter().take(available as usize) {
        mature(tx, actor, created_at, batch).await?;
        *matured += 1;
    }
    Ok(complete)
}

async fn apply_event(
    tx: &mut Transaction<'_, Postgres>,
    event: &EventRow,
    batch: &mut ProjectionBatch,
    checkpoint: Option<OffsetDateTime>,
) -> Result<(), StoreError> {
    let ready = batch.ready;
    let id = event.id;
    let at = event.accepted_at;
    match event.kind.as_str() {
        "tham" | "ung" => {
            let actor = required(event.actor_id, "event actor", id)?;
            let recipient = required(event.recipient_id, "event recipient", id)?;
            // A late source payload cannot recreate a key for an already retired actor or
            // recipient. An event queued by an earlier binary can still name a bot.
            if sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT FROM reputation_principal_facts
                    WHERE principal_id IN ($1,$2) AND deleted)
                 OR NOT EXISTS(SELECT FROM reputation_eligible_recipients WHERE principal_id = $2)",
            )
            .bind(actor)
            .bind(recipient)
            .fetch_one(&mut **tx)
            .await
            .map_err(classify)?
            {
                return Ok(());
            }
            let work = required(event.work_id, "event work", id)?;
            let terminal: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM reputation_work_facts
                                 WHERE work_id = $1 AND work_retired
                                   AND ($2 OR NOT coalesce(work_thread_readable, false)))",
            )
            .bind(work)
            .bind(event.kind == "tham")
            .fetch_one(&mut **tx)
            .await
            .map_err(classify)?;
            if terminal {
                return Ok(());
            }
            let selected = required(event.selected, "event selection", id)?;
            let order = required(event.accepted_order, "event order", id)?;
            let public = required(event.work_public, "event work context", id)?;
            if event.kind == "tham" {
                let revision = required(event.revision_id, "event revision", id)?;
                let stored: Option<i64> = sqlx::query_scalar(
                    "SELECT accepted_order FROM reputation_anchors
                      WHERE actor_id = $1 AND work_id = $2 AND revision_id = $3 FOR UPDATE",
                )
                .bind(actor)
                .bind(work)
                .bind(revision)
                .fetch_optional(&mut **tx)
                .await
                .map_err(classify)?;
                if stored.is_some_and(|stored| stored >= order) {
                    return Ok(()); // Already reflected (backfill or replay).
                }
                observe_late(tx, at, checkpoint, ready).await?;
                ensure_mature(tx, actor, at, batch).await?;
                set_work_facts(tx, work, public, Some(event.hidden_revision_id), None, None)
                    .await?;
                sqlx::query(
                    "INSERT INTO reputation_anchors
                            (actor_id, work_id, revision_id, selected, accepted_order)
                     VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT (actor_id, work_id, revision_id) DO UPDATE SET
                            selected = EXCLUDED.selected, accepted_order = EXCLUDED.accepted_order",
                )
                .bind(actor)
                .bind(work)
                .bind(revision)
                .bind(selected)
                .bind(order)
                .execute(&mut **tx)
                .await
                .map_err(classify)?;
                let key = Key {
                    component: Component::Impact,
                    actor,
                    target: work,
                };
                change(tx, key, recipient, work, Cause::Community, at, batch, None).await
            } else {
                let comment = required(event.comment_id, "event comment", id)?;
                let comment_public = required(event.comment_public, "event comment context", id)?;
                let key = Key {
                    component: Component::Contribution,
                    actor,
                    target: comment,
                };
                if load(tx, key)
                    .await?
                    .is_some_and(|row| row.anchor_order >= order)
                {
                    return Ok(());
                }
                observe_late(tx, at, checkpoint, ready).await?;
                ensure_mature(tx, actor, at, batch).await?;
                set_work_facts(tx, work, public, None, None, None).await?;
                sqlx::query(
                    "INSERT INTO reputation_comment_facts (comment_id, work_id, comment_public)
                     VALUES ($1, $2, $3)
                     ON CONFLICT (comment_id) DO UPDATE SET comment_public = EXCLUDED.comment_public",
                )
                .bind(comment)
                .bind(work)
                .bind(comment_public)
                .execute(&mut **tx)
                .await
                .map_err(classify)?;
                change(
                    tx,
                    key,
                    recipient,
                    work,
                    Cause::Community,
                    at,
                    batch,
                    Some((selected, order)),
                )
                .await
            }
        }
        "work" => {
            let work = required(event.work_id, "marker work", id)?;
            let public = required(event.work_public, "marker work facts", id)?;
            set_work_facts(
                tx,
                work,
                public,
                Some(event.hidden_revision_id),
                event.work_retired,
                event.work_thread_readable,
            )
            .await?;
            let (retired, thread): (bool, bool) = sqlx::query_as(
                "SELECT work_retired, coalesce(work_thread_readable, work_public)
                   FROM reputation_work_facts WHERE work_id = $1",
            )
            .bind(work)
            .fetch_one(&mut **tx)
            .await
            .map_err(classify)?;
            for (key, recipient, work) in entitlements_where(tx, "work_id = $1", work).await? {
                let cause = if retired && (key.component == Component::Impact || !thread) {
                    Cause::Terminal
                } else {
                    Cause::Neutral
                };
                change(tx, key, recipient, work, cause, at, batch, None).await?;
            }
            Ok(())
        }
        "comment" => {
            let work = required(event.work_id, "marker work", id)?;
            let comment = required(event.comment_id, "marker comment", id)?;
            let public = required(event.comment_public, "marker comment facts", id)?;
            sqlx::query(
                "INSERT INTO reputation_comment_facts (comment_id, work_id, comment_public)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (comment_id) DO UPDATE SET comment_public = EXCLUDED.comment_public",
            )
            .bind(comment)
            .bind(work)
            .bind(public)
            .execute(&mut **tx)
            .await
            .map_err(classify)?;
            for (key, recipient, work) in
                entitlements_where(tx, "component = 'contribution' AND target_id = $1", comment)
                    .await?
            {
                change(tx, key, recipient, work, Cause::Neutral, at, batch, None).await?;
            }
            Ok(())
        }
        "principal" => {
            let principal = required(event.principal_id, "marker principal", id)?;
            let suspended = required(event.principal_suspended, "marker standing", id)?;
            let deleted = required(event.principal_deleted, "marker deletion", id)?;
            let (was_deleted, eligible): (bool, bool) = sqlx::query_as(
                "SELECT coalesce((SELECT deleted FROM reputation_principal_facts
                                   WHERE principal_id = $1), false),
                        EXISTS(SELECT FROM reputation_eligible_recipients WHERE principal_id = $1)",
            )
            .bind(principal)
            .fetch_one(&mut **tx)
            .await
            .map_err(classify)?;
            sqlx::query(
                "INSERT INTO reputation_principal_facts (principal_id, suspended, deleted)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (principal_id) DO UPDATE SET suspended = EXCLUDED.suspended,
                        deleted = reputation_principal_facts.deleted OR EXCLUDED.deleted",
            )
            .bind(principal)
            .bind(suspended)
            .bind(deleted)
            .execute(&mut **tx)
            .await
            .map_err(classify)?;
            if deleted && !was_deleted {
                retire_deleted(tx, principal, at, batch).await?;
            }
            // Includes reinstatement of a recipient outside the former reserve.
            batch.invalidate_all_closed |= eligible;
            Ok(())
        }
        other => Err(integrity("unknown reputation event kind", other)),
    }
}

/// DEL-05 (Q20): the actor's entitlements retire without a debit; Q21: the recipient's
/// projection and ledger are purged and nothing of theirs is counted again.
async fn retire_deleted(
    tx: &mut Transaction<'_, Postgres>,
    principal: Uuid,
    at: OffsetDateTime,
    batch: &mut ProjectionBatch,
) -> Result<(), StoreError> {
    for (key, recipient, work) in entitlements_where(tx, "actor_id = $1", principal).await? {
        change(tx, key, recipient, work, Cause::Terminal, at, batch, None).await?;
    }
    batch.flush_profile(tx).await?;
    for statement in [
        "DELETE FROM reputation_ledger WHERE recipient_id = $1",
        "DELETE FROM reputation_current_log WHERE recipient_id = $1",
        "DELETE FROM reputation_board_entries WHERE principal_id = $1",
    ] {
        sqlx::query(statement)
            .bind(principal)
            .execute(&mut **tx)
            .await
            .map_err(classify)?;
    }
    sqlx::query(
        "UPDATE reputation_entitlements SET terminal = true, effective = false
          WHERE recipient_id = $1",
    )
    .bind(principal)
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    sqlx::query("DELETE FROM reputation_profiles WHERE principal_id = $1")
        .bind(principal)
        .execute(&mut **tx)
        .await
        .map_err(classify)?;
    Ok(())
}

/// What one consumer pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatchReport {
    pub ready: bool,
    pub events: usize,
    pub matured: usize,
}

/// One consumer pass: matures due actors, applies up to `limit` events in id order and deletes
/// them, all in one transaction.
pub async fn consume_batch(pool: &PgPool, limit: i64) -> Result<BatchReport, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    sqlx::query("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    lock(&mut tx).await?;
    // Hold the epoch stable between reading its stop fence and selecting the rows.
    sqlx::query("SELECT active FROM reputation_activation FOR SHARE")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    let Some(ready) = readiness(&mut tx).await? else {
        tx.commit().await.map_err(classify)?;
        return Ok(BatchReport::default());
    };
    // Do not advance as-of facts through an unwitnessed producer interval. The last
    // complete epoch and maturities up to its stop can still be drained in normal batches.
    let (stop_epoch, stopped, checkpoint): (
        Option<i64>,
        Option<OffsetDateTime>,
        Option<OffsetDateTime>,
    ) = sqlx::query_as(
        "SELECT stop_epoch,history_until,(SELECT max(recovered_at) FROM reputation_recoveries)
                         FROM reputation_statistics_state",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(classify)?;
    let events: Vec<EventRow> = sqlx::query_as(
        "SELECT id, kind, accepted_at, actor_id, recipient_id, work_id, revision_id, comment_id,
                principal_id, selected, accepted_order, work_public, hidden_revision_id,
                comment_public, principal_suspended, principal_deleted, work_retired, work_thread_readable
           FROM reputation_events WHERE ($2::bigint IS NULL OR activation_epoch <= $2) ORDER BY id LIMIT $1 FOR UPDATE",
    )
    .bind(limit)
    .bind(stop_epoch)
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?;
    let earliest: Option<OffsetDateTime> = sqlx::query_scalar(
        "SELECT min(accepted_at) FROM reputation_events
        WHERE $1::bigint IS NULL OR activation_epoch <= $1",
    )
    .bind(stop_epoch)
    .fetch_one(&mut *tx)
    .await
    .map_err(classify)?;
    let horizon = earliest
        .into_iter()
        .chain(stopped)
        .fold(ready.processing_at, OffsetDateTime::min);
    let due: Vec<(Uuid, OffsetDateTime)> = sqlx::query_as(
        "SELECT DISTINCT e.actor_id, p.created_at FROM reputation_entitlements e
           JOIN principals p ON p.id = e.actor_id
           LEFT JOIN reputation_principal_facts f ON f.principal_id = e.actor_id
          WHERE NOT e.terminal AND NOT e.effective AND f.matured_at IS NULL
            AND p.created_at + interval '168 hours' <= $1
          ORDER BY e.actor_id LIMIT $2",
    )
    .bind(horizon)
    .bind(MATURITY_BATCH)
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?;
    let mut batch = ProjectionBatch::new(ready);
    for (actor, created_at) in &due {
        mature(&mut tx, *actor, *created_at, &mut batch).await?;
    }
    let mut ids = Vec::with_capacity(events.len());
    let mut matured = due.len();
    for event in events {
        if !before_marker(&mut tx, &event, &mut batch, &mut matured, checkpoint).await? {
            break;
        }
        apply_event(&mut tx, &event, &mut batch, checkpoint).await?;
        ids.push(event.id);
    }
    batch.finish(&mut tx).await?;
    if !ids.is_empty() {
        sqlx::query("DELETE FROM reputation_events WHERE id = ANY($1)")
            .bind(&ids)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
    }
    tx.commit().await.map_err(classify)?;
    Ok(BatchReport {
        ready: true,
        events: ids.len(),
        matured,
    })
}

/// Why a backfill did not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackfillRefusal {
    /// Producers are off: the snapshot would drift from later changes.
    NotActive,
    AlreadyReady,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackfillReport {
    pub ready_at: OffsetDateTime,
    pub week_start: PeriodIndex,
    pub month_start: PeriodIndex,
    pub entitlements: usize,
    pub effective: usize,
    pub profiles: usize,
    pub reflected_events: u64,
    pub applied: bool,
}

#[derive(sqlx::FromRow)]
struct BackfillRow {
    component: String,
    actor_id: Uuid,
    target_id: Uuid,
    work_id: Uuid,
    recipient_id: Uuid,
    selected: i64,
    valid: i64,
    anchor_order: i64,
    public: bool,
    mature: bool,
    actor_deleted: bool,
    recipient_deleted: bool,
    work_terminal: bool,
}

/// Q18/Q32/Q33: the projection from one consistent snapshot of current facts. `apply = false`
/// computes the same report and rolls back.
pub async fn backfill(
    pool: &PgPool,
    apply_it: bool,
) -> Result<Result<BackfillReport, BackfillRefusal>, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    lock(&mut tx).await?;
    let active: bool = sqlx::query_scalar("SELECT active FROM reputation_activation FOR SHARE")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    if !active {
        return Ok(Err(BackfillRefusal::NotActive));
    }
    if readiness(&mut tx).await?.is_some() {
        return Ok(Err(BackfillRefusal::AlreadyReady));
    }
    let ready_at: OffsetDateTime = sqlx::query_scalar("SELECT now()")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    let ready = Readiness {
        ready_at,
        processing_at: ready_at,
        week_start: first_full_period(Calendar::Week, ready_at),
        month_start: first_full_period(Calendar::Month, ready_at),
    };
    for statement in [
        "INSERT INTO reputation_work_facts
                 (work_id, work_public, hidden_revision_id, work_retired, work_thread_readable)
         SELECT work_id, work_public, hidden_revision_id, work_retired, work_thread_readable
           FROM reputation_live_work_facts",
        "INSERT INTO reputation_comment_facts (comment_id, work_id, comment_public)
         SELECT c.id, t.work_id, c.review = 'approved' AND c.removal IS NULL
           FROM comments c JOIN discussion_threads t ON t.id = c.thread_id
          WHERE EXISTS (SELECT 1 FROM comment_endorsements e WHERE e.comment_id = c.id)",
        "INSERT INTO reputation_anchors (actor_id, work_id, revision_id, selected, accepted_order)
         SELECT e.actor_id, e.work_id, e.revision_id, e.selected, e.accepted_order
           FROM work_endorsements e JOIN works w ON w.id = e.work_id
           JOIN reputation_eligible_recipients r ON r.principal_id = w.owner_id",
    ] {
        sqlx::query(statement)
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
    }
    sqlx::query(
        "INSERT INTO reputation_principal_facts (principal_id, matured_at, suspended, deleted)
         SELECT p.id,
                CASE WHEN p.created_at + interval '168 hours' <= $1
                     THEN p.created_at + interval '168 hours' END,
                EXISTS (SELECT 1 FROM principal_suspensions s
                         WHERE s.principal_id = p.id AND s.lifted_at IS NULL),
                EXISTS (SELECT 1 FROM account_deletions d WHERE d.principal_id = p.id)
           FROM principals p",
    )
    .bind(ready_at)
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    let rows: Vec<BackfillRow> = sqlx::query_as(
        "SELECT 'impact' AS component, e.actor_id, e.work_id AS target_id, e.work_id,
                w.owner_id AS recipient_id,
                count(*) FILTER (WHERE e.selected) AS selected,
                count(*) FILTER (WHERE e.selected
                                   AND e.revision_id IS DISTINCT FROM f.hidden_revision_id) AS valid,
                1::bigint AS anchor_order,
                bool_or(f.work_public) AS public,
                bool_or(pa.matured_at IS NOT NULL) AS mature,
                bool_or(pa.deleted) AS actor_deleted,
                bool_or(pr.deleted) AS recipient_deleted,
                bool_or(f.work_retired) AS work_terminal
           FROM work_endorsements e
           JOIN works w ON w.id = e.work_id
           JOIN reputation_eligible_recipients r ON r.principal_id = w.owner_id
           JOIN reputation_work_facts f ON f.work_id = e.work_id
           JOIN reputation_principal_facts pa ON pa.principal_id = e.actor_id
           JOIN reputation_principal_facts pr ON pr.principal_id = w.owner_id
          GROUP BY e.actor_id, e.work_id, w.owner_id
         UNION ALL
         SELECT 'contribution', e.actor_id, e.comment_id, t.work_id, c.author_id,
                CASE WHEN e.selected THEN 1 ELSE 0 END,
                CASE WHEN e.selected THEN 1 ELSE 0 END,
                e.accepted_order,
                coalesce(f.work_thread_readable, false) AND cf.comment_public,
                pa.matured_at IS NOT NULL, pa.deleted, pr.deleted,
                coalesce(f.work_retired AND NOT f.work_thread_readable, false)
           FROM comment_endorsements e
           JOIN comments c ON c.id = e.comment_id
           JOIN reputation_eligible_recipients r ON r.principal_id = c.author_id
           JOIN discussion_threads t ON t.id = c.thread_id
           JOIN reputation_comment_facts cf ON cf.comment_id = e.comment_id
           LEFT JOIN reputation_work_facts f ON f.work_id = t.work_id
           JOIN reputation_principal_facts pa ON pa.principal_id = e.actor_id
           JOIN reputation_principal_facts pr ON pr.principal_id = c.author_id",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?;
    let mut counts: std::collections::BTreeMap<Uuid, (u64, u64)> = Default::default();
    let mut entitlements = 0;
    let mut effective_total = 0;
    for row in rows {
        if row.recipient_deleted {
            continue;
        }
        let component = component_of(&row.component)?;
        let facts = EntitlementFacts {
            selected_anchors: u32::try_from(row.selected).unwrap_or(u32::MAX),
            valid_selected_anchors: u32::try_from(row.valid).unwrap_or(u32::MAX),
            target_public: row.public,
            actor_mature: row.mature,
        };
        let terminal = row.actor_deleted || row.work_terminal;
        let effective = !terminal && facts.effective();
        let anchor_selected = component == Component::Contribution && row.selected > 0;
        sqlx::query(
            "INSERT INTO reputation_entitlements
                    (component, actor_id, target_id, work_id, recipient_id, anchor_selected,
                     anchor_order, effective, terminal, week_state, month_state)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'unstarted', 'unstarted')",
        )
        .bind(component.as_str())
        .bind(row.actor_id)
        .bind(row.target_id)
        .bind(row.work_id)
        .bind(row.recipient_id)
        .bind(anchor_selected)
        .bind(row.anchor_order.max(1))
        .bind(effective)
        .bind(terminal)
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
        entitlements += 1;
        if effective {
            effective_total += 1;
            let entry = counts.entry(row.recipient_id).or_default();
            match component {
                Component::Impact => entry.0 += 1,
                Component::Contribution => entry.1 += 1,
            }
        }
    }
    for (recipient, (impact, contribution)) in &counts {
        let impact = ComponentCount::new(*impact)
            .map_err(|_| integrity("backfill impact out of bounds", recipient))?;
        let contribution = ComponentCount::new(*contribution)
            .map_err(|_| integrity("backfill contribution out of bounds", recipient))?;
        write_profile(&mut tx, *recipient, impact, contribution).await?;
    }
    let reflected = sqlx::query("DELETE FROM reputation_events")
        .execute(&mut *tx)
        .await
        .map_err(classify)?
        .rows_affected();
    sqlx::query("UPDATE reputation_readiness SET ready_at = $1, week_start = $2, month_start = $3")
        .bind(ready.ready_at)
        .bind(ready.week_start.get())
        .bind(ready.month_start.get())
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    let report = BackfillReport {
        ready_at,
        week_start: ready.week_start,
        month_start: ready.month_start,
        entitlements,
        effective: effective_total,
        profiles: counts.len(),
        reflected_events: reflected,
        applied: apply_it,
    };
    if apply_it {
        tx.commit().await.map_err(classify)?;
    } else {
        tx.rollback().await.map_err(classify)?;
    }
    Ok(Ok(report))
}

/// One recipient whose stored projection differs from its entitlements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    pub recipient: Uuid,
    pub stored: (i64, i64, i64),
    pub expected: (i64, i64, i64),
}

/// Expected (impact, contribution) and the stored (impact, contribution, score) of a recipient.
type RecountRow = (Uuid, i64, i64, Option<i64>, Option<i64>, Option<i64>);

/// Recounts the profile of every eligible recipient from the effective entitlements; `fix`
/// rewrites the drifted rows.
pub async fn reconcile(pool: &PgPool, fix: bool) -> Result<Vec<Drift>, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    lock(&mut tx).await?;
    let mut drift = Vec::new();
    recount(&mut tx, fix, |row| drift.push(row)).await?;
    if fix && !drift.is_empty() {
        sqlx::query("UPDATE reputation_statistics_state SET visibility = visibility + 1")
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
    }
    tx.commit().await.map_err(classify)?;
    Ok(drift)
}

async fn recount(
    tx: &mut Transaction<'_, Postgres>,
    fix: bool,
    mut record: impl FnMut(Drift),
) -> Result<(), StoreError> {
    sqlx::query(
        "DECLARE reputation_recount NO SCROLL CURSOR FOR WITH expected AS (
             SELECT recipient_id AS principal_id,
                    count(*) FILTER (WHERE component = 'impact' AND effective) AS impact,
                    count(*) FILTER (WHERE component = 'contribution' AND effective) AS contribution
               FROM reputation_entitlements WHERE NOT terminal GROUP BY recipient_id
         )
         SELECT coalesce(x.principal_id, p.principal_id), coalesce(x.impact, 0),
                coalesce(x.contribution, 0), p.impact, p.contribution, p.score_micros
           FROM expected x FULL JOIN reputation_profiles p ON p.principal_id = x.principal_id
           JOIN reputation_eligible_recipients r
             ON r.principal_id = coalesce(x.principal_id, p.principal_id)",
    )
    .execute(&mut **tx)
    .await
    .map_err(classify)?;
    loop {
        let rows: Vec<RecountRow> = sqlx::query_as("FETCH FORWARD 256 FROM reputation_recount")
            .fetch_all(&mut **tx)
            .await
            .map_err(classify)?;
        if rows.is_empty() {
            break;
        }
        for (recipient, impact, contribution, stored_i, stored_c, stored_score) in rows {
            let count = |raw: i64| {
                ComponentCount::from_stored(raw).map_err(|_| integrity("recount bounds", raw))
            };
            let (i, c) = (count(impact)?, count(contribution)?);
            let score = score_v1(i, c).get();
            let stored = (
                stored_i.unwrap_or(0),
                stored_c.unwrap_or(0),
                stored_score.unwrap_or(score_v1(ComponentCount::ZERO, ComponentCount::ZERO).get()),
            );
            let expected = (impact, contribution, score);
            if stored != expected {
                if fix {
                    write_profile(tx, recipient, i, c).await?;
                }
                record(Drift {
                    recipient,
                    stored,
                    expected,
                });
            }
        }
    }
    Ok(())
}

/// Q38 correction scope, fixed at apply time (never a ban on future interactions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrectionScope {
    Entitlement {
        component: Component,
        actor: Uuid,
        target: Uuid,
    },
    Pair {
        actor: Uuid,
        recipient: Uuid,
    },
}

impl CorrectionScope {
    /// `impact:<actor>:<work>`, `contribution:<actor>:<comment>` or `pair:<actor>:<recipient>`.
    pub fn parse(raw: &str) -> Option<Self> {
        let mut parts = raw.split(':');
        let (kind, a, b) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let (a, b) = (Uuid::parse_str(a).ok()?, Uuid::parse_str(b).ok()?);
        match kind {
            "impact" => Some(Self::Entitlement {
                component: Component::Impact,
                actor: a,
                target: b,
            }),
            "contribution" => Some(Self::Entitlement {
                component: Component::Contribution,
                actor: a,
                target: b,
            }),
            "pair" => Some(Self::Pair {
                actor: a,
                recipient: b,
            }),
            _ => None,
        }
    }

    pub fn code(self) -> String {
        match self {
            Self::Entitlement {
                component,
                actor,
                target,
            } => format!("{}:{actor}:{target}", component.as_str()),
            Self::Pair { actor, recipient } => format!("pair:{actor}:{recipient}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CorrectionOutcome {
    NotReady,
    RecoveryRequired,
    Planned {
        entitlements: usize,
        ledger_rows: i64,
    },
    Applied {
        entitlements: usize,
        ledger_rows: i64,
    },
    AlreadyApplied,
    KeyReused,
}

/// `vink-app reputation correct dry-run|apply`: retires the entitlements in scope (current
/// rating) and deletes their ledger rows (history), audited and idempotent per key.
pub async fn correct(
    pool: &PgPool,
    key: &str,
    scope: CorrectionScope,
    note: &str,
    apply_it: bool,
) -> Result<CorrectionOutcome, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    lock(&mut tx).await?;
    let Some(ready) = readiness(&mut tx).await? else {
        return Ok(CorrectionOutcome::NotReady);
    };
    let code = scope.code();
    let existing: Option<String> =
        sqlx::query_scalar("SELECT scope FROM reputation_corrections WHERE idempotency_key = $1")
            .bind(key)
            .fetch_optional(&mut *tx)
            .await
            .map_err(classify)?;
    if let Some(existing) = existing {
        // Dropping a SQLx transaction only queues rollback. Release the
        // projection lock before a caller can immediately try to refresh.
        tx.rollback().await.map_err(classify)?;
        return Ok(if existing == code {
            CorrectionOutcome::AlreadyApplied
        } else {
            CorrectionOutcome::KeyReused
        });
    }
    sqlx::query("SELECT active FROM reputation_activation FOR SHARE")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    if sqlx::query_scalar::<_, bool>(
        "SELECT history_until IS NOT NULL FROM reputation_statistics_state",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(classify)?
    {
        return Ok(CorrectionOutcome::RecoveryRequired);
    }
    let targets: Vec<(String, Uuid, Uuid, Uuid, Uuid, bool)> = match scope {
        CorrectionScope::Entitlement {
            component,
            actor,
            target,
        } => sqlx::query_as(
            "SELECT component, actor_id, target_id, recipient_id, work_id, terminal
               FROM reputation_entitlements
              WHERE component = $1 AND actor_id = $2 AND target_id = $3",
        )
        .bind(component.as_str())
        .bind(actor)
        .bind(target),
        CorrectionScope::Pair { actor, recipient } => sqlx::query_as(
            "SELECT component, actor_id, target_id, recipient_id, work_id, terminal
               FROM reputation_entitlements
              WHERE actor_id = $1 AND recipient_id = $2
              ORDER BY component, target_id",
        )
        .bind(actor)
        .bind(recipient),
    }
    .fetch_all(&mut *tx)
    .await
    .map_err(classify)?;
    let mut ledger_rows = 0i64;
    let mut keys = Vec::with_capacity(targets.len());
    for (component, actor, target, recipient, work, terminal) in &targets {
        let rows: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM reputation_ledger
              WHERE component = $1 AND actor_id = $2 AND target_id = $3",
        )
        .bind(component)
        .bind(actor)
        .bind(target)
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
        if *terminal && rows == 0 {
            let has_history: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT FROM reputation_current_log
                    WHERE component=$1 AND actor_id=$2 AND target_id=$3)",
            )
            .bind(component)
            .bind(actor)
            .bind(target)
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
            if !has_history {
                continue;
            }
        }
        ledger_rows += rows;
        keys.push((
            Key {
                component: component_of(component)?,
                actor: *actor,
                target: *target,
            },
            *recipient,
            *work,
        ));
    }
    if !apply_it {
        tx.rollback().await.map_err(classify)?;
        return Ok(CorrectionOutcome::Planned {
            entitlements: keys.len(),
            ledger_rows,
        });
    }
    let now: OffsetDateTime = sqlx::query_scalar("SELECT now()")
        .fetch_one(&mut *tx)
        .await
        .map_err(classify)?;
    let mut batch = ProjectionBatch::new(ready);
    for (key, recipient, work) in &keys {
        change(
            &mut tx,
            *key,
            *recipient,
            *work,
            Cause::Terminal,
            now,
            &mut batch,
            None,
        )
        .await?;
        // Restate history: the corrected entitlement never counted, in any retained period.
        for statement in [
            "DELETE FROM reputation_ledger WHERE component = $1 AND actor_id = $2 AND target_id = $3",
            "DELETE FROM reputation_current_log
              WHERE component = $1 AND actor_id = $2 AND target_id = $3",
        ] {
            sqlx::query(statement)
                .bind(key.component.as_str())
                .bind(key.actor)
                .bind(key.target)
                .execute(&mut *tx)
                .await
                .map_err(classify)?;
        }
    }
    batch.invalidate_all_closed = true;
    batch.finish(&mut tx).await?;
    sqlx::query(
        "INSERT INTO reputation_corrections (idempotency_key, scope, note, entitlements, ledger_rows)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(key)
    .bind(&code)
    .bind(note)
    .bind(i32::try_from(keys.len()).unwrap_or(i32::MAX))
    .bind(i32::try_from(ledger_rows).unwrap_or(i32::MAX))
    .execute(&mut *tx)
    .await
    .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(CorrectionOutcome::Applied {
        entitlements: keys.len(),
        ledger_rows,
    })
}

/// Readiness for reads and status, outside any batch.
pub async fn current_readiness(pool: &PgPool) -> Result<Option<Readiness>, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    let interrupted: bool =
        sqlx::query_scalar("SELECT history_until IS NOT NULL FROM reputation_statistics_state")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    let ready = if interrupted {
        None
    } else {
        readiness(&mut tx).await?
    };
    tx.commit().await.map_err(classify)?;
    Ok(ready)
}
