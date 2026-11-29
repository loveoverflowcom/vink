//! Compare ordered single-event commits with a whole batch on the same scratch fixture.
use super::*;

const TABLES: &[&str] = &[
    "reputation_profiles",
    "reputation_current_log",
    "reputation_ledger",
    "reputation_entitlements",
    "reputation_anchors",
    "reputation_principal_facts",
    "reputation_work_facts",
    "reputation_comment_facts",
    "reputation_period_gaps",
    "reputation_events",
    "reputation_statistics_state",
    "reputation_periods",
];

async fn snapshot(pool: &PgPool) -> Vec<Value> {
    let mut result = Vec::new();
    for &table in TABLES {
        // Journal sequence gaps are permitted after rollback. Its relative order and every
        // accepted timestamp matter. Profile updated_at is the committing transaction's clock.
        let (row, order) = match table {
            "reputation_current_log" => ("to_jsonb(t)-'id'", "id"),
            "reputation_profiles" => ("to_jsonb(t)-'updated_at'", "principal_id"),
            _ => ("to_jsonb(t)", "to_jsonb(t)"),
        };
        let stmt = format!(
            "SELECT coalesce(jsonb_agg({row} ORDER BY {order}),'[]'::jsonb) FROM {table} t"
        );
        result.push(
            sqlx::query_scalar(sqlx::AssertSqlSafe(stmt))
                .fetch_one(pool)
                .await
                .unwrap(),
        );
    }
    result
}

#[sqlx::test(migrations = "./migrations")]
async fn batch_matches_single_events_and_retries_after_ack_failure(pool: PgPool) {
    let app = setup(&pool, 2).await;
    for actor in [reader_id(1), reader_id(2)] {
        age(&pool, actor).await;
    }
    ready(&pool).await;
    super::super::reputation_http::historical(&pool).await;
    // Both open snapshots predate all source events. The later Neutral marker must still
    // invalidate both; closed periods ending strictly before the first change stay clean.
    sqlx::raw_sql("INSERT INTO reputation_periods(calendar,period,starts_at,ends_at,closed_at,open_snapshot_at)
        SELECT c, n, now()-interval '3 days',
            CASE n WHEN -1 THEN now()-interval '1 day' ELSE now()+interval '1 day' END,
            CASE WHEN n<>1 THEN now() END, CASE WHEN n=1 THEN now()-interval '1 day' END
        FROM unnest(array['week','month']) c CROSS JOIN generate_series(-1,1) n")
        .execute(&pool).await.unwrap();
    set(&app, reader_id(1), 1, true).await;
    set(&app, reader_id(2), 1, true).await;
    // Switch recipient and component inside the batch, then return to the original recipient.
    sqlx::query(
        "INSERT INTO reputation_events(kind,activation_epoch,accepted_at,actor_id,
        recipient_id,work_id,comment_id,selected,version,accepted_order,work_public,comment_public)
        VALUES('ung',1,now()-interval '1 minute',$1,$2,$3,$4,true,2,2,true,true)",
    )
    .bind(reader_id(1))
    .bind(reader_id(2))
    .bind(dev_seed::SAMPLE_WORK)
    .bind(Uuid::new_v4())
    .execute(&pool)
    .await
    .unwrap();
    set(&app, reader_id(1), 2, false).await;
    sqlx::query("DELETE FROM publications WHERE work_id=$1")
        .bind(dev_seed::SAMPLE_WORK)
        .execute(&pool)
        .await
        .unwrap();
    // The middle event carries the earliest clock. Equality excludes a closed end;
    // one microsecond later includes it, independently of the Neutral open-snapshot flag.
    sqlx::query(
        "UPDATE reputation_periods SET ends_at=first.at +
        CASE period WHEN 0 THEN interval '1 microsecond' ELSE interval '0' END
        FROM (SELECT min(accepted_at) AS at FROM reputation_events) first
        WHERE closed_at IS NOT NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    // Save the pristine rows and immutable source queue in this SQLx-owned database only.
    for &table in TABLES {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE TABLE fixture_{table} AS TABLE {table}"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    let initial = snapshot(&pool).await;
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM reputation_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(events >= 4);
    for _ in 0..events {
        assert_eq!(projection::consume_batch(&pool, 1).await.unwrap().events, 1);
    }
    let expected = snapshot(&pool).await;
    let flags: Vec<(String, i64, bool)> = sqlx::query_as(
        "SELECT calendar,period,stale FROM reputation_periods ORDER BY calendar,period",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(flags.len(), 6);
    for (_, n, stale) in flags {
        assert_eq!(stale, n >= 0);
    }
    assert_eq!(profile(&pool, owner(&pool).await).await.unwrap().0, 0);
    assert_eq!(profile(&pool, reader_id(2)).await.unwrap().1, 0);
    assert_eq!(expected[1].as_array().unwrap().len(), 6);
    for &table in TABLES {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table};
            INSERT INTO {table} OVERRIDING SYSTEM VALUE SELECT * FROM fixture_{table}"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    // Fail on ACK after deferred writes. No partial state may escape the transaction.
    sqlx::raw_sql(
        "CREATE FUNCTION fixture_refuse_ack() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN RAISE EXCEPTION 'fixture ACK failure'; END $$;
        CREATE TRIGGER fixture_refuse_ack BEFORE DELETE ON reputation_events
        FOR EACH STATEMENT EXECUTE FUNCTION fixture_refuse_ack()",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(projection::consume_batch(&pool, 64).await.is_err());
    assert_eq!(snapshot(&pool).await, initial);
    sqlx::query("DROP TRIGGER fixture_refuse_ack ON reputation_events")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        projection::consume_batch(&pool, 64).await.unwrap().events as i64,
        events
    );
    assert_eq!(snapshot(&pool).await, expected);
    assert_eq!(
        projection::consume_batch(&pool, 64).await.unwrap().events,
        0
    );
    assert_eq!(snapshot(&pool).await, expected);
}

#[sqlx::test(migrations = "./migrations")]
async fn pending_profile_is_purged_before_ack_of_deletion(pool: PgPool) {
    let app = setup(&pool, 1).await;
    age(&pool, reader_id(1)).await;
    ready(&pool).await;
    let recipient = owner(&pool).await;
    set(&app, reader_id(1), 1, true).await;
    sqlx::query(
        "INSERT INTO reputation_events(kind,activation_epoch,accepted_at,principal_id,
        principal_suspended,principal_deleted) VALUES('principal',1,now(),$1,false,true)",
    )
    .bind(recipient)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        projection::consume_batch(&pool, 64).await.unwrap().events,
        2
    );
    assert_eq!(profile(&pool, recipient).await, None);
    let remaining: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM reputation_current_log WHERE recipient_id=$1)
        OR EXISTS(SELECT FROM reputation_ledger WHERE recipient_id=$1)",
    )
    .bind(recipient)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!remaining);
}
