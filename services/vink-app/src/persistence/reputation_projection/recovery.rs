//! Operator recovery after a producer interruption. All writes, gap fences and the source
//! checkpoint commit together. A retry after a lost response sees no open gap.
use super::*;
use crate::domain::reputation::calendar::period_start;

#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    NotReady,
    Inactive,
    NoGap,
    DrainBeforeStop,
    Checkpoint {
        epoch: i64,
        missing_from: OffsetDateTime,
        as_of: OffsetDateTime,
        reflected_events: u64,
        current_changes: u64,
        profiles_fixed: usize,
    },
}

pub(super) async fn mark_interval(
    tx: &mut Transaction<'_, Postgres>,
    from: OffsetDateTime,
    through: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<(), StoreError> {
    let mut added = 0;
    for calendar in Calendar::ALL {
        let open = period_of(calendar, now).get();
        added += sqlx::query("INSERT INTO reputation_period_gaps(calendar,period)
                   SELECT $1,n FROM generate_series($2::bigint,$3::bigint) n ON CONFLICT DO NOTHING")
            .bind(calendar.as_str()).bind(period_of(calendar,from).get().max(open-calendar.retained()))
            .bind(period_of(calendar,through).get().min(open))
            .execute(&mut **tx).await.map_err(classify)?.rows_affected();
    }
    if added != 0 {
        sqlx::query("UPDATE reputation_statistics_state SET visibility=visibility+1")
            .execute(&mut **tx)
            .await
            .map_err(classify)?;
    }
    Ok(())
}

/// An observed first ON on a previously absent key has a provable history even inside the
/// withheld interval. Version 2 is the first selection; other real Thấm anchors would make
/// the entitlement's prior effective state ambiguous. Replay its original context and clock
/// before the bulk baseline, so future eligible OFF retains its real debit.
async fn replay_witnessed_starts(
    tx: &mut Transaction<'_, Postgres>,
    ready: Readiness,
    epoch: i64,
) -> Result<u64, StoreError> {
    sqlx::query("DECLARE witnessed_starts NO SCROLL CURSOR FOR
        SELECT * FROM (SELECT DISTINCT ON (ev.kind,ev.actor_id,ev.work_id,ev.comment_id) ev.* FROM reputation_events ev
        JOIN reputation_principal_facts f ON f.principal_id=ev.actor_id AND f.matured_at<=ev.accepted_at
        WHERE ev.activation_epoch=$1 AND ev.selected AND ev.version=2 AND ev.work_public
          AND NOT EXISTS (SELECT FROM account_deletions d WHERE d.principal_id IN (ev.actor_id,ev.recipient_id))
          AND EXISTS (SELECT FROM reputation_eligible_recipients r WHERE r.principal_id=ev.recipient_id)
          AND NOT EXISTS (SELECT FROM reputation_entitlements e WHERE e.actor_id=ev.actor_id AND
              ((ev.kind='tham' AND e.component='impact' AND e.target_id=ev.work_id) OR
               (ev.kind='ung' AND e.component='contribution' AND e.target_id=ev.comment_id)))
          AND EXISTS (SELECT FROM endorsement_receipts r WHERE r.actor_id=ev.actor_id AND r.selected
              AND r.committed_order=ev.accepted_order AND r.committed_version=2 AND r.created_at=ev.accepted_at
              AND ((ev.kind='tham' AND (r.work_id,r.revision_id)=(ev.work_id,ev.revision_id))
                OR (ev.kind='ung' AND r.comment_id=ev.comment_id)))
          AND ((ev.kind='tham' AND ev.revision_id IS DISTINCT FROM ev.hidden_revision_id
              AND EXISTS (SELECT FROM work_endorsements s WHERE (s.actor_id,s.work_id,s.revision_id)=(ev.actor_id,ev.work_id,ev.revision_id)
                           AND s.selected AND s.version=2 AND s.accepted_order>=ev.accepted_order)
              AND NOT EXISTS (SELECT FROM work_endorsements s WHERE (s.actor_id,s.work_id)=(ev.actor_id,ev.work_id)
                           AND s.revision_id<>ev.revision_id AND s.version>1))
            OR (ev.kind='ung' AND ev.comment_public AND EXISTS (SELECT FROM comment_endorsements s
                 WHERE (s.actor_id,s.comment_id)=(ev.actor_id,ev.comment_id) AND s.selected
                   AND s.version=2 AND s.accepted_order>=ev.accepted_order)))
          ORDER BY ev.kind,ev.actor_id,ev.work_id,ev.comment_id,ev.id) first_on ORDER BY id").bind(epoch).execute(&mut **tx).await.map_err(classify)?;
    let mut batch = ProjectionBatch::new(ready);
    let mut replayed = 0;
    loop {
        let events: Vec<EventRow> = sqlx::query_as("FETCH FORWARD 128 FROM witnessed_starts")
            .fetch_all(&mut **tx)
            .await
            .map_err(classify)?;
        if events.is_empty() {
            break;
        }
        for event in events {
            apply_event(tx, &event, &mut batch, None).await?;
            replayed += 1;
        }
    }
    batch.finish(tx).await?;
    Ok(replayed)
}

pub async fn recover(pool: &PgPool, apply: bool) -> Result<Recovery, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    sqlx::raw_sql("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ;
        SET LOCAL lock_timeout='3s'; SET LOCAL transaction_timeout='120s'; SET LOCAL work_mem='8MB'")
        .execute(&mut *tx).await.map_err(classify)?;
    // Fail promptly if another batch owns the snapshot. Never use a snapshot taken before
    // waiting for a worker as the replacement for its committed effects.
    // now() is the start of BEGIN. The first snapshot may be later, even across a calendar
    // boundary. Use one database clock sampled with that snapshot for maturity and coverage.
    let (acquired, at): (bool, OffsetDateTime) =
        sqlx::query_as("SELECT pg_try_advisory_xact_lock($1),clock_timestamp()")
            .bind(PROJECTION_LOCK)
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    if !acquired {
        return Err(StoreError::Unavailable(
            "reputation projection busy; retry".into(),
        ));
    }
    let (active, epoch): (bool, i64) =
        sqlx::query_as("SELECT active,epoch FROM reputation_activation FOR SHARE")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    let Some(ready) = readiness(&mut tx).await? else {
        return Ok(Recovery::NotReady);
    };
    if !active {
        return Ok(Recovery::Inactive);
    }
    let (gap, stopped): (Option<OffsetDateTime>, Option<i64>) = sqlx::query_as(
        "SELECT history_until,stop_epoch FROM reputation_statistics_state FOR UPDATE",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(classify)?;
    let (Some(gap), Some(stopped)) = (gap, stopped) else {
        return Ok(Recovery::NoGap);
    };
    // An older worker may have run after migration. Clear its bot rows before checking
    // maturity debt or pairing entitlements with the member-only recovery source.
    sqlx::query("SELECT purge_bot_reputation()")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    let owed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM reputation_events WHERE activation_epoch<=$1)
        OR EXISTS (SELECT FROM reputation_entitlements e JOIN principals p ON p.id=e.actor_id
            LEFT JOIN reputation_principal_facts f ON f.principal_id=p.id
            WHERE NOT e.effective AND NOT e.terminal AND f.matured_at IS NULL
              AND p.created_at+interval '168 hours' <= $2)",
    )
    .bind(stopped)
    .bind(gap)
    .fetch_one(&mut *tx)
    .await
    .map_err(classify)?;
    if owed {
        return Ok(Recovery::DrainBeforeStop);
    }
    let pending: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT min(accepted_at) FROM reputation_events")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    let legacy = stopped == 0;
    let from = if legacy { gap.min(ready.ready_at) } else { gap };
    let from = pending.map_or(from, |at| at.min(from));
    let ready = Readiness {
        processing_at: at,
        ..ready
    };
    let witnessed = replay_witnessed_starts(&mut tx, ready, epoch).await?;
    let current_changes = witnessed
        + sqlx::query(include_str!("reputation_recover_entitlements.sql"))
            .bind(at)
            .bind(from)
            .bind(period_of(Calendar::Week, at) >= ready.week_start)
            .bind(period_of(Calendar::Month, at) >= ready.month_start)
            .bind(legacy)
            .bind(period_of(Calendar::Week, from) >= ready.week_start)
            .bind(period_of(Calendar::Month, from) >= ready.month_start)
            .execute(&mut *tx)
            .await
            .map_err(classify)?
            .rows_affected();
    // The old anchor orders were used above to detect missing transitions. Advance them only
    // after that comparison. Source rows and correction audit are never modified by recovery.
    for statement in [
        "DELETE FROM reputation_anchors a WHERE NOT EXISTS (SELECT FROM work_endorsements s
            WHERE (s.actor_id,s.work_id,s.revision_id)=(a.actor_id,a.work_id,a.revision_id))",
        "INSERT INTO reputation_anchors AS a SELECT s.actor_id,s.work_id,s.revision_id,s.selected,s.accepted_order
           FROM work_endorsements s JOIN works w ON w.id=s.work_id
           JOIN reputation_eligible_recipients r ON r.principal_id=w.owner_id
           ON CONFLICT(actor_id,work_id,revision_id) DO UPDATE
           SET selected=excluded.selected,accepted_order=excluded.accepted_order WHERE (a.selected,a.accepted_order) IS DISTINCT FROM (excluded.selected,excluded.accepted_order)",
        "INSERT INTO reputation_work_facts AS f
             (work_id, work_public, hidden_revision_id, work_retired, work_thread_readable)
         SELECT work_id,work_public,hidden_revision_id,work_retired,work_thread_readable
           FROM reputation_live_work_facts
         ON CONFLICT(work_id) DO UPDATE SET work_public=excluded.work_public,
           hidden_revision_id=excluded.hidden_revision_id,work_retired=excluded.work_retired,
           work_thread_readable=excluded.work_thread_readable
         WHERE NOT f.work_retired",
        "INSERT INTO reputation_comment_facts AS f SELECT c.id,t.work_id,c.review='approved' AND c.removal IS NULL
           FROM comments c JOIN discussion_threads t ON t.id=c.thread_id WHERE EXISTS(SELECT FROM comment_endorsements s WHERE s.comment_id=c.id)
           ON CONFLICT(comment_id) DO UPDATE SET comment_public=excluded.comment_public WHERE f.comment_public<>excluded.comment_public",
        "DELETE FROM reputation_ledger l USING account_deletions d WHERE d.principal_id=l.recipient_id",
        "DELETE FROM reputation_current_log l USING account_deletions d WHERE d.principal_id=l.recipient_id",
        "DELETE FROM reputation_board_entries e USING account_deletions d WHERE d.principal_id=e.principal_id",
        "DELETE FROM reputation_profiles p USING account_deletions d WHERE d.principal_id=p.principal_id",
    ] {
        sqlx::query(statement).execute(&mut *tx).await.map_err(classify)?;
    }
    sqlx::query("INSERT INTO reputation_principal_facts AS f(principal_id,matured_at,suspended,deleted)
           SELECT p.id,CASE WHEN p.created_at+interval '168 hours'<=$1 THEN p.created_at+interval '168 hours' END,
           EXISTS(SELECT FROM principal_suspensions s WHERE s.principal_id=p.id AND s.lifted_at IS NULL),
           EXISTS(SELECT FROM account_deletions d WHERE d.principal_id=p.id) FROM principals p
           ON CONFLICT(principal_id) DO UPDATE SET matured_at=excluded.matured_at,suspended=excluded.suspended,deleted=f.deleted OR excluded.deleted
           WHERE (f.matured_at,f.suspended,f.deleted) IS DISTINCT FROM (excluded.matured_at,excluded.suspended,f.deleted OR excluded.deleted)")
        .bind(at).execute(&mut *tx).await.map_err(classify)?;
    let mut profiles_fixed = 0;
    recount(&mut tx, true, |_| profiles_fixed += 1).await?;
    // [from, at): a checkpoint exactly at a calendar boundary covers the new period.
    if from < at {
        mark_interval(&mut tx, from, at - time::Duration::microseconds(1), at).await?;
    }
    let reflected_events = sqlx::query("DELETE FROM reputation_events")
        .execute(&mut *tx)
        .await
        .map_err(classify)?
        .rows_affected();
    sqlx::query("INSERT INTO reputation_recoveries(epoch,missing_from,recovered_at,reflected_events) VALUES($1,$2,$3,$4)")
        .bind(epoch).bind(from).bind(at).bind(i64::try_from(reflected_events).map_err(|_|integrity("event count",epoch))?)
        .execute(&mut *tx).await.map_err(classify)?;
    sqlx::query("UPDATE reputation_statistics_state SET history_until=NULL,stop_epoch=NULL,visibility=visibility+1")
        .execute(&mut *tx).await.map_err(classify)?;
    if apply {
        tx.commit().await.map_err(classify)?;
    } else {
        tx.rollback().await.map_err(classify)?;
    }
    Ok(Recovery::Checkpoint {
        epoch,
        missing_from: from,
        as_of: at,
        reflected_events,
        current_changes,
        profiles_fixed,
    })
}

#[derive(Debug)]
pub struct PeriodCoverage {
    pub calendar: Calendar,
    pub period: PeriodIndex,
    pub starts_at: OffsetDateTime,
    pub covered: bool,
}

#[derive(Debug)]
pub struct Coverage {
    pub stopped_since: Option<OffsetDateTime>,
    pub last_checkpoint: Option<(i64, OffsetDateTime, OffsetDateTime)>,
    pub periods: Vec<PeriodCoverage>,
}

/// Operator coverage from one snapshot. A covered period still requires a fresh, authorized
/// generation for reads. Only the retained weeks/months are enumerated.
pub async fn coverage(pool: &PgPool) -> Result<Option<Coverage>, StoreError> {
    let mut tx = pool.begin().await.map_err(classify)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(classify)?;
    let Some(ready) = readiness(&mut tx).await? else {
        return Ok(None);
    };
    let (start, stop): (Option<OffsetDateTime>, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT history_from,history_until FROM reputation_statistics_coverage")
            .fetch_one(&mut *tx)
            .await
            .map_err(classify)?;
    let last_checkpoint=sqlx::query_as(
        "SELECT epoch,missing_from,recovered_at FROM reputation_recoveries ORDER BY epoch DESC LIMIT 1")
        .fetch_optional(&mut *tx).await.map_err(classify)?;
    let mut periods = Vec::new();
    for (cal, initial) in [
        (Calendar::Week, ready.week_start),
        (Calendar::Month, ready.month_start),
    ] {
        let first = start.map_or(initial, |at| first_full_period(cal, at).max(initial));
        let open = period_of(cal, ready.processing_at).get();
        let oldest = open - cal.retained();
        let gaps: Vec<i64> = sqlx::query_scalar(
            "SELECT period FROM reputation_period_gaps
            WHERE calendar=$1 AND period BETWEEN $2 AND $3 ORDER BY period",
        )
        .bind(cal.as_str())
        .bind(oldest)
        .bind(open)
        .fetch_all(&mut *tx)
        .await
        .map_err(classify)?;
        for idx in oldest..=open {
            let period = PeriodIndex::new(idx);
            let complete = period >= first
                && stop.is_none_or(|at| period < period_of(cal, at))
                && gaps.binary_search(&idx).is_err();
            let starts_at = period_start(cal, period).ok_or_else(|| integrity("period", idx))?;
            periods.push(PeriodCoverage {
                calendar: cal,
                period,
                starts_at,
                covered: complete,
            });
        }
    }
    tx.commit().await.map_err(classify)?;
    Ok(Some(Coverage {
        stopped_since: stop,
        last_checkpoint,
        periods,
    }))
}
