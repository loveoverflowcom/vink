use super::follow::get_with_headers;
use super::*;
use time::OffsetDateTime;
use vink_app::domain::reputation::calendar::{Calendar, period_of};
use vink_app::persistence::{reputation, reputation_statistics::refresh};

pub(super) fn public_router(pool: &PgPool, enabled: bool) -> Router {
    router(
        AppState::new(
            Vink::new(PgStore::new(pool.clone())),
            Arc::new(HeaderIdentity),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_reputation_reads(enabled),
    )
}

pub(super) async fn read(
    app: &Router,
    path: &str,
    actor: Option<Uuid>,
    status: StatusCode,
) -> Value {
    let (actual, cc, etag, body) =
        get_with_headers(app, path, actor, &[("if-none-match", "*")]).await;
    assert_eq!(actual, status, "{path}: {body}");
    assert_eq!(cc.as_deref(), Some("no-store"));
    assert_eq!(etag, None);
    json(&body)
}

pub(super) async fn authors(pool: &PgPool, count: i32) {
    // Keep binding and profile provisioning together before setting the real rollout ready.
    sqlx::query(
        "INSERT INTO principals(id,display_name) SELECT lpad(to_hex(n),32,'0')::uuid,'Tác giả '||n
        FROM generate_series(1,$1) n",
    )
    .bind(count)
    .execute(pool)
    .await
    .unwrap();
    sqlx::raw_sql("INSERT INTO principal_bindings(authority,subject_id,principal_id)
        SELECT 'fixture',id::text,id FROM principals p WHERE NOT EXISTS(SELECT FROM principal_bindings b WHERE b.principal_id=p.id);
        INSERT INTO author_handle_names(handle,principal_id)
        SELECT 'test-'||replace(p.id::text,'-',''),p.id FROM principals p WHERE NOT EXISTS(SELECT FROM author_profiles a WHERE a.principal_id=p.id);
        INSERT INTO author_profiles(principal_id,current_handle)
        SELECT n.principal_id,n.handle FROM author_handle_names n WHERE NOT EXISTS(SELECT FROM author_profiles a WHERE a.principal_id=n.principal_id);
        UPDATE author_handle_rollout SET ready=true;").execute(pool).await.unwrap();
}

pub(super) fn fixture_handle(n: u128) -> String {
    format!("test-{n:032x}")
}
pub(super) async fn project(pool: &PgPool, count: i32) {
    sqlx::query("INSERT INTO reputation_profiles(principal_id,impact,contribution,score_micros,formula_version)
        SELECT lpad(to_hex(n),32,'0')::uuid,1,0,1009539383,1 FROM generate_series(1,$1) n")
        .bind(count).execute(pool).await.unwrap();
}
pub(super) async fn historical(pool: &PgPool) -> (i64, i64) {
    let now = OffsetDateTime::now_utc();
    let week = period_of(Calendar::Week, now).get();
    let month = period_of(Calendar::Month, now).get();
    sqlx::query("UPDATE reputation_readiness SET ready_at=now()-interval '100 days',week_start=$1,month_start=$2")
        .bind(week-3).bind(month-1).execute(pool).await.unwrap();
    (week, month)
}

#[sqlx::test(migrations = "./migrations")]
async fn snapshot_debt_producer_interruption_and_independent_recovery(pool: PgPool) {
    authors(&pool, 4).await;
    project(&pool, 3).await;
    reputation::set_activation(&pool, true, "start")
        .await
        .unwrap();
    let (week, _) = historical(&pool).await;
    refresh(&pool, true).await.unwrap();
    let app = public_router(&pool, true);
    let first = read(&app, &format!("{WEEK}?limit=1"), None, StatusCode::OK).await;
    let first = first["next_cursor"].as_str().unwrap();
    let continuation = format!("{WEEK}?cursor={first}");
    let score = format!("/api/v1/reputation/authors/{}", fixture_handle(1));
    // A late held entitlement appears after the snapshot. Its actor has crossed maturity.
    sqlx::query("UPDATE principals SET created_at=now()-interval '8 days' WHERE id=$1")
        .bind(Uuid::from_u128(4))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO reputation_entitlements(component,actor_id,target_id,work_id,recipient_id,effective,terminal,week_state,month_state)
        VALUES('impact',$1,$2,$2,$3,false,false,'unseen','unseen')").bind(Uuid::from_u128(4)).bind(Uuid::now_v7()).bind(Uuid::from_u128(1)).execute(&pool).await.unwrap();
    for path in [WEEK, &continuation, &score] {
        assert_eq!(
            read(&app, path, None, StatusCode::SERVICE_UNAVAILABLE).await,
            json!({"state":"unavailable"})
        );
    }
    vink_worker::reputation_worker::ReputationWorker::pass(&pool, 5)
        .await
        .unwrap();
    read(&app, &score, None, StatusCode::OK).await;
    let old = read(&app, &format!("{WEEK}?limit=1"), None, StatusCode::OK).await;
    reputation::set_activation(&pool, false, "stop source")
        .await
        .unwrap();
    reputation::set_activation(&pool, true, "restart source")
        .await
        .unwrap();
    for path in [WEEK, &continuation] {
        assert_eq!(
            read(&app, path, None, StatusCode::CONFLICT).await,
            json!({"state":"incomplete"})
        );
    }
    assert_eq!(
        read(&app, &score, None, StatusCode::SERVICE_UNAVAILABLE).await,
        json!({"state":"unavailable"})
    );
    let kept:bool=sqlx::query_scalar("SELECT EXISTS(SELECT FROM reputation_board_generations WHERE calendar='week' AND period=$1 AND board='rating' AND generation=$2)")
        .bind(week).bind(old["generation"].as_i64().unwrap()).fetch_one(&pool).await.unwrap();
    assert!(kept);
    let recovery = vink_app::persistence::reputation_projection::recovery::recover(&pool, true)
        .await
        .unwrap();
    assert!(matches!(
        recovery,
        vink_app::persistence::reputation_projection::recovery::Recovery::Checkpoint { .. }
    ));
    refresh(&pool, true).await.unwrap();
    assert_eq!(
        read(&app, &continuation, None, StatusCode::CONFLICT).await,
        json!({"state":"incomplete"})
    );
    read(
        &app,
        &format!("{WEEK}?period={}", week - 2),
        None,
        StatusCode::OK,
    )
    .await;
}

#[sqlx::test(migrations = "./migrations")]
async fn exposure_and_production_keep_existing_read_and_authority_contracts(pool: PgPool) {
    dev_seed::apply(&pool).await.unwrap();
    authors(&pool, 3).await;
    let off = public_router(&pool, false);
    let on = public_router(&pool, true);
    let saved = "/api/v1/me/saved-works";
    let item = format!("{saved}/{}", dev_seed::SAMPLE_WORK);
    let req = Request::put(format!("{item}?expected_generation=1"))
        .header(header::ORIGIN, ORIGIN)
        .header("x-test-principal", dev_seed::OTHER_PRINCIPAL.to_string())
        .header(
            "x-vink-expected-principal",
            dev_seed::OTHER_PRINCIPAL.to_string(),
        )
        .body(Body::empty())
        .unwrap();
    let ack = exchange(&off, req).await;
    assert!(ack.status().is_success());
    let handles = format!("/api/v1/authors/{}", fixture_handle(1));
    let summary = format!("/api/v1/works/{}/endorsements", dev_seed::SAMPLE_WORK);
    let cases = [
        ("/api/v1/works", None, StatusCode::OK),
        (&summary, None, StatusCode::OK),
        (&handles, None, StatusCode::OK),
        (saved, None, StatusCode::UNAUTHORIZED),
        (saved, Some(dev_seed::OTHER_PRINCIPAL), StatusCode::OK),
        (
            "/api/v1/moderation/works/queue",
            Some(dev_seed::OTHER_PRINCIPAL),
            StatusCode::FORBIDDEN,
        ),
    ];
    let mut before = Vec::new();
    for (path, id, status) in cases {
        let got = get_with_headers(&off, path, id, &[]).await;
        assert_eq!(got.0, status, "{path}: {}", got.3);
        before.push(got);
    }
    reputation::set_activation(&pool, true, "isolation")
        .await
        .unwrap();
    historical(&pool).await;
    project(&pool, 3).await;
    refresh(&pool, true).await.unwrap();
    read(&on, WEEK, None, StatusCode::OK).await;
    for ((path, id, _), expected) in cases.into_iter().zip(before) {
        assert_eq!(
            get_with_headers(&on, path, id, &[]).await,
            expected,
            "{path}"
        );
    }
}

const WEEK: &str = "/api/v1/reputation/boards/rating/week";
const MONTH: &str = "/api/v1/reputation/boards/rating/month";
#[sqlx::test(migrations = "./migrations")]
async fn profile_board_privacy_status_pagination_and_visibility(pool: PgPool) {
    let app = public_router(&pool, true);
    authors(&pool, 155).await;
    let score = format!("/api/v1/reputation/authors/{}", fixture_handle(1));
    let off = public_router(&pool, false);
    assert_eq!(
        read(&off, &score, None, StatusCode::SERVICE_UNAVAILABLE).await,
        json!({"state":"disabled"})
    );
    reputation::set_activation(&pool, true, "648 fixture")
        .await
        .unwrap();
    assert_eq!(
        read(&app, &score, None, StatusCode::SERVICE_UNAVAILABLE).await,
        json!({"state":"unavailable"})
    );
    let (week, _) = historical(&pool).await;
    let baseline = read(&app, &score, None, StatusCode::OK).await;
    let mut expected = json(include_str!(
        "../../contracts/http/v1/fixtures/reputation-score.json"
    ));
    for timestamp in [&expected["as_of"], &baseline["as_of"]] {
        OffsetDateTime::parse(
            timestamp.as_str().unwrap(),
            &time::format_description::well_known::Rfc3339,
        )
        .unwrap();
    }
    expected["as_of"] = baseline["as_of"].clone();
    assert_eq!(baseline, expected);
    project(&pool, 155).await;
    assert_eq!(
        read(&app, &score, None, StatusCode::OK).await["score"],
        1010
    );
    refresh(&pool, true).await.unwrap();
    let first = read(&app, WEEK, None, StatusCode::OK).await;
    let member = Some(Uuid::from_u128(155));
    assert_eq!(read(&app, WEEK, member, StatusCode::OK).await, first);
    assert_eq!(
        read(&app, &score, member, StatusCode::OK).await,
        read(&app, &score, None, StatusCode::OK).await
    );
    // The profile counts the author on the same visible board its link opens.
    for (n, rank) in [
        (1, json!({"state":"ranked","position":1})),
        (100, json!({"state":"ranked","position":100})),
        (101, json!({"state":"unranked"})),
    ] {
        let path = format!("/api/v1/reputation/authors/{}", fixture_handle(n));
        assert_eq!(
            read(&app, &path, None, StatusCode::OK).await["rating_rank"],
            rank
        );
    }
    let one = read(&app, &format!("{WEEK}?limit=1"), None, StatusCode::OK).await;
    let mut expected = json(include_str!(
        "../../contracts/http/v1/fixtures/reputation-rating.json"
    ));
    for key in [
        "snapshot",
        "period",
        "as_of",
        "next_cursor",
        "period_ends_at",
    ] {
        expected[key] = one[key].clone();
    }
    assert_eq!(one, expected);
    let entries = first["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 20);
    assert_eq!(
        entries[0],
        json!({"handle":fixture_handle(1),"pen_name":"Tác giả 1","score":1010})
    );
    let cursor = first["next_cursor"].as_str().unwrap();
    let next = format!("{WEEK}?limit=100&cursor={cursor}");
    let rest = read(&app, &next, None, StatusCode::OK).await;
    let entries = rest["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 80);
    assert_eq!(entries[79]["handle"], fixture_handle(100));
    assert!(rest["next_cursor"].is_null());
    for suffix in [
        "limit=101",
        "limit=0",
        "limit=-1",
        "limit=2&limit=3",
        "unknown=x",
    ] {
        assert_eq!(
            read(
                &app,
                &format!("{WEEK}?{suffix}"),
                None,
                StatusCode::BAD_REQUEST
            )
            .await,
            json!({"state":"invalid_query"})
        );
    }
    assert_eq!(
        read(
            &app,
            &format!("{MONTH}?cursor={cursor}"),
            None,
            StatusCode::CONFLICT
        )
        .await,
        json!({"state":"stale_cursor"})
    );
    assert_eq!(
        read(
            &app,
            &format!("{WEEK}?period={}", week - 53),
            None,
            StatusCode::GONE
        )
        .await,
        json!({"state":"expired"})
    );
    assert_eq!(
        read(
            &app,
            &format!("{WEEK}?period={}", week - 4),
            None,
            StatusCode::CONFLICT
        )
        .await,
        json!({"state":"incomplete"})
    );
    let prior = format!("{WEEK}?period={}", week - 2);
    assert_eq!(
        read(&app, &prior, None, StatusCode::OK).await["entries"][0]["handle"],
        fixture_handle(1)
    );
    sqlx::query("INSERT INTO principal_suspensions(id,principal_id,reason) VALUES(gen_random_uuid(),$1,'fixture')").bind(Uuid::from_u128(1)).execute(&pool).await.unwrap();
    assert_eq!(
        read(&app, &score, member, StatusCode::FORBIDDEN).await,
        json!({"state":"forbidden"})
    );
    for path in [&next, &prior] {
        assert_eq!(
            read(&app, path, None, StatusCode::SERVICE_UNAVAILABLE).await,
            json!({"state":"unavailable"})
        );
    }
    vink_worker::reputation_worker::ReputationWorker::pass(&pool, 50)
        .await
        .unwrap();
    assert_eq!(
        read(&app, &next, None, StatusCode::CONFLICT).await,
        json!({"state":"incomplete"})
    );
    let second = format!("/api/v1/reputation/authors/{}", fixture_handle(2));
    assert_eq!(
        read(&app, &second, None, StatusCode::OK).await["rating_rank"],
        json!({"state":"unavailable"})
    );
    refresh(&pool, true).await.unwrap();
    assert_eq!(
        read(&app, &second, None, StatusCode::OK).await["rating_rank"],
        json!({"state":"ranked","position":1})
    );
    assert_eq!(
        read(&app, &next, None, StatusCode::CONFLICT).await,
        json!({"state":"stale_cursor"})
    );
    for path in [WEEK, &prior] {
        assert_eq!(
            read(&app, path, member, StatusCode::OK).await["entries"][0]["handle"],
            fixture_handle(2)
        );
    }
    sqlx::query(
        "INSERT INTO account_deletions(account_id,operation_id,accepted_at,principal_id)
         VALUES(gen_random_uuid(),gen_random_uuid(),now(),$1)",
    )
    .bind(Uuid::from_u128(2))
    .execute(&pool)
    .await
    .unwrap();
    let deleted = format!("/api/v1/reputation/authors/{}", fixture_handle(2));
    assert_eq!(
        read(&app, &deleted, None, StatusCode::GONE).await,
        json!({"state":"deleted"})
    );
    sqlx::query("UPDATE author_profiles SET current_handle=NULL WHERE principal_id=$1")
        .bind(Uuid::from_u128(3))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        read(
            &app,
            &format!("/api/v1/reputation/authors/{}", fixture_handle(3)),
            None,
            StatusCode::GONE
        )
        .await,
        json!({"state":"deleted"})
    );
    assert_eq!(
        read(&app, &prior, None, StatusCode::SERVICE_UNAVAILABLE).await,
        json!({"state":"unavailable"})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn growth_contract_both_calendars(pool: PgPool) {
    authors(&pool, 5).await;
    reputation::set_activation(&pool, true, "fixture")
        .await
        .unwrap();
    let (week, month) = historical(&pool).await;
    for (cal, period) in [("week", week), ("month", month)] {
        sqlx::query("INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
            SELECT $1,$2,'impact',lpad(to_hex(n),32,'0')::uuid,gen_random_uuid(),$3,1 FROM generate_series(1,3) n")
            .bind(cal).bind(period).bind(Uuid::from_u128(5)).execute(&pool).await.unwrap();
    }
    refresh(&pool, true).await.unwrap();
    let app = public_router(&pool, true);
    for cal in ["week", "month"] {
        let page = read(
            &app,
            &format!("/api/v1/reputation/boards/growth/{cal}"),
            None,
            StatusCode::OK,
        )
        .await;
        let mut fixture = json(include_str!(
            "../../contracts/http/v1/fixtures/reputation-growth.json"
        ));
        for key in ["snapshot", "calendar", "period", "as_of", "period_ends_at"] {
            fixture[key] = page[key].clone();
        }
        assert_eq!(page, fixture);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn growth_score_follows_its_generation_outside_rating_reserve(pool: PgPool) {
    authors(&pool, 152).await;
    reputation::set_activation(&pool, true, "678 snapshot")
        .await
        .unwrap();
    let (week, _) = historical(&pool).await;
    project(&pool, 152).await;
    for period in [week, week - 2] {
        sqlx::query("INSERT INTO reputation_ledger(calendar,period,component,actor_id,target_id,recipient_id,net)
            SELECT 'week',$1,'impact',lpad(to_hex(actor),32,'0')::uuid,gen_random_uuid(),lpad(to_hex(recipient),32,'0')::uuid,1
            FROM generate_series(151,152) recipient CROSS JOIN generate_series(1,3) actor")
            .bind(period).execute(&pool).await.unwrap();
    }
    refresh(&pool, true).await.unwrap();
    let app = public_router(&pool, true);
    let path = "/api/v1/reputation/boards/growth/week";
    let first = read(&app, &format!("{path}?limit=1"), None, StatusCode::OK).await;
    assert_eq!(first["entries"][0]["handle"], fixture_handle(151));
    let next = format!("{path}?cursor={}", first["next_cursor"].as_str().unwrap());
    let outside: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM reputation_board_entries
        WHERE calendar='week' AND period=$1 AND board='rating' AND principal_id=$2)",
    )
    .bind(week)
    .bind(Uuid::from_u128(152))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(outside);
    // A later ordinary projection write does not replace the published generation.
    sqlx::query(
        "UPDATE reputation_profiles SET impact=0,score_micros=1000000000 WHERE principal_id=$1",
    )
    .bind(Uuid::from_u128(152))
    .execute(&pool)
    .await
    .unwrap();
    let second = read(&app, &next, None, StatusCode::OK).await;
    assert_eq!(second["snapshot"], first["snapshot"]);
    assert_eq!(second["entries"][0]["handle"], fixture_handle(152));
    assert_eq!(second["entries"][0]["score"], 1010);
    // Simulate the NULL left by an additive migration, including in a later page.
    sqlx::query(
        "UPDATE reputation_board_entries SET rating_micros=NULL WHERE calendar='week'
        AND period=$1 AND board='growth' AND principal_id=$2",
    )
    .bind(week)
    .bind(Uuid::from_u128(152))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        read(
            &app,
            &format!("{path}?limit=1"),
            None,
            StatusCode::SERVICE_UNAVAILABLE
        )
        .await,
        json!({"state":"unavailable"})
    );
    refresh(&pool, true).await.unwrap();
    assert_eq!(
        read(&app, &next, None, StatusCode::CONFLICT).await,
        json!({"state":"stale_cursor"})
    );
    let current = read(&app, path, None, StatusCode::OK).await;
    assert_eq!(current["entries"][1]["score"], 1000);
    let closed = read(
        &app,
        &format!("{path}?period={}", week - 2),
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(closed["entries"][1]["growth_tenths"], 72);
    assert!(closed["entries"][1].get("score").is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn protobuf_reputation_score_board_and_withheld(pool: PgPool) {
    use prost::Message;
    use vink_app::http::proto::reputation_pb;

    authors(&pool, 4).await;
    project(&pool, 3).await;
    let off = public_router(&pool, false);

    // Withheld/unavailable non-200 returns Protobuf Withheld (`no-store`).
    let (s_off, h_off, b_off) = send_raw_request(
        &off,
        "GET",
        WEEK,
        None,
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_off, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(h_off[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(h_off[header::CACHE_CONTROL], "no-store");
    let withheld = reputation_pb::Withheld::decode(b_off.as_slice()).unwrap();
    assert!(!withheld.state.is_empty());

    // Activate & refresh snapshot, then read score and paginated board in Protobuf.
    reputation::set_activation(&pool, true, "pb-start")
        .await
        .unwrap();
    historical(&pool).await;
    refresh(&pool, true).await.unwrap();
    let app = public_router(&pool, true);

    let score_path = format!("/api/v1/reputation/authors/{}", fixture_handle(1));
    let (s_score, h_score, b_score) = send_raw_request(
        &app,
        "GET",
        &score_path,
        None,
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_score, StatusCode::OK);
    assert_eq!(h_score[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(h_score[header::CACHE_CONTROL], "no-store");
    let score = reputation_pb::CurrentScore::decode(b_score.as_slice()).unwrap();
    assert_eq!(score.state, "ready");
    assert_eq!(score.score, 1010);

    let (s_p1, h_p1, b_p1) = send_raw_request(
        &app,
        "GET",
        &format!("{WEEK}?limit=1"),
        None,
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_p1, StatusCode::OK);
    assert_eq!(h_p1[header::CONTENT_TYPE], "application/protobuf");
    assert_eq!(h_p1[header::CACHE_CONTROL], "no-store");
    let p1 = reputation_pb::BoardPage::decode(b_p1.as_slice()).unwrap();
    assert_eq!(p1.entries.len(), 1);
    let cursor = p1.next_cursor.expect("board page 1 has next_cursor");

    let (s_p2, _, b_p2) = send_raw_request(
        &app,
        "GET",
        &format!("{WEEK}?limit=1&cursor={cursor}"),
        None,
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(s_p2, StatusCode::OK);
    let p2 = reputation_pb::BoardPage::decode(b_p2.as_slice()).unwrap();
    assert_eq!(p2.snapshot, p1.snapshot);
    assert_eq!(p2.entries.len(), 1);
    assert_ne!(p2.entries[0].handle, p1.entries[0].handle);
}
