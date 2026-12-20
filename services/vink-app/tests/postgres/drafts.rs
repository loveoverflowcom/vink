use super::*;
use prost::Message as _;
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;
use vink_app::application::drafts::SearchDrafts;
use vink_app::domain::document::Title;
use vink_app::domain::draft_query::{DraftQueryError, name_key, search_key};
use vink_app::http::proto::{common_pb, writing_pb};
use vink_app::http::wire::MEDIA_TYPE_PROTOBUF;

fn title_key(title: &str) -> String {
    name_key(&Title::parse(title).unwrap(), None)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn protobuf_draft_saves_once_and_reloads_exact_source(pool: PgPool) {
    let app = app(&pool).await;
    let path = format!("/api/v1/drafts/{}", dev_seed::SAMPLE_WORK);
    let owner = dev_seed::SAMPLE_AUTHOR.to_string();
    let first = "Mưa đến bên hiên\nChư\u{0303} còn trên lá\n\nGió qua vườn";
    let second = "Đêm qua bến vắng\nNươ\u{0301}c trôi\n\nTrăng về";
    let save = |source: &str| {
        let request = Request::put(path.as_str())
            .header("x-test-principal", owner.as_str())
            .header(header::ORIGIN, ORIGIN)
            .header(header::ACCEPT, MEDIA_TYPE_PROTOBUF)
            .header(header::CONTENT_TYPE, MEDIA_TYPE_PROTOBUF)
            .body(Body::from(
                writing_pb::SaveDraftRequest {
                    expected_version: Some(1),
                    title: None,
                    document: Some(writing_pb::Document {
                        format: "markdown".into(),
                        source: source.into(),
                    }),
                }
                .encode_to_vec(),
            ))
            .unwrap();
        exchange(&app, request)
    };
    let (left, right) = tokio::join!(save(first), save(second));
    let (winner, accepted, refused) = if left.status() == StatusCode::OK {
        (first, left, right)
    } else {
        (second, right, left)
    };
    assert_eq!(accepted.status(), StatusCode::OK);
    assert_eq!(refused.status(), StatusCode::CONFLICT);
    for response in [&accepted, &refused] {
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            MEDIA_TYPE_PROTOBUF
        );
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }
    let bytes = accepted.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(writing_pb::SavedDraft::decode(bytes).unwrap().version, 2);
    let bytes = refused.into_body().collect().await.unwrap().to_bytes();
    let error = common_pb::ErrorEnvelope::decode(bytes)
        .unwrap()
        .error
        .unwrap();
    assert_eq!(error.code, "version_conflict");
    assert_eq!(error.current_version, Some(2));

    let reloaded = exchange(
        &app,
        Request::get(path.as_str())
            .header("x-test-principal", owner.as_str())
            .header(header::ACCEPT, MEDIA_TYPE_PROTOBUF)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(reloaded.status(), StatusCode::OK);
    assert_eq!(
        reloaded.headers()[header::CONTENT_TYPE],
        MEDIA_TYPE_PROTOBUF
    );
    let bytes = reloaded.into_body().collect().await.unwrap().to_bytes();
    let draft = writing_pb::Draft::decode(bytes).unwrap();
    assert_eq!(draft.version, 2);
    assert_eq!(draft.document.unwrap().source, winner);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn draft_unicode18_migration_rekeys_existing_drafts_without_changing_content(pool: PgPool) {
    let app = app(&pool).await;
    let work = dev_seed::SAMPLE_WORK;
    let owner = Some(dev_seed::SAMPLE_AUTHOR);
    let down =
        include_str!("../../migrations-rollback/20261227000000_draft_key_unicode18.down.sql");
    let up = include_str!("../../migrations/20261227000000_draft_key_unicode18.sql");
    sqlx::raw_sql(down).execute(&pool).await.unwrap();
    sqlx::query("UPDATE working_drafts SET title = $1 WHERE work_id = $2")
        .bind("  Đường \u{a7dd} về  ")
        .bind(work)
        .execute(&pool)
        .await
        .unwrap();
    let row = || {
        sqlx::query_as::<_, (String, Value)>(
            "SELECT desk_title_key, to_jsonb(d) - 'desk_title_key'
             FROM working_drafts d WHERE work_id = $1",
        )
        .bind(work)
        .fetch_one(&pool)
    };
    let (old_key, authored) = row().await.unwrap();
    assert_eq!(old_key, "duong \u{a7dd} ve");

    sqlx::raw_sql(up).execute(&pool).await.unwrap();
    assert_eq!(
        row().await.unwrap(),
        ("duong \u{277} ve".into(), authored.clone())
    );

    for query in ["%EA%9F%9D", "%C9%B7"] {
        let (status, _, body) = call(
            &app,
            "GET",
            &format!("/api/v1/drafts?q={query}"),
            owner,
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let page: vink_web::contract::DraftList = serde_json::from_str(&body).unwrap();
        assert_eq!(page.drafts.len(), 1);
        assert_eq!(page.drafts[0].work_id, work.to_string());
    }

    sqlx::raw_sql(down).execute(&pool).await.unwrap();
    assert_eq!(row().await.unwrap(), (old_key, authored));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn draft_unicode_tables_match_pinned_rust_and_postgres(pool: PgPool) {
    // Every scalar affected by NFD, mark stripping, per-character lowercase or whitespace.
    // This catches a Unicode-table/toolchain/DB upgrade changing comparison semantics.
    let inputs: Vec<String> = (1..=0x10ffff)
        .filter_map(char::from_u32)
        .filter_map(|c| {
            let raw = c.to_string();
            (search_key(&raw) != raw).then_some(raw)
        })
        .collect();
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT value, vink_desk_key(value) FROM unnest($1::text[]) value")
            .bind(&inputs)
            .fetch_all(&pool)
            .await
            .unwrap();
    let differences: Vec<_> = rows
        .into_iter()
        .filter(|(raw, key)| search_key(raw) != *key)
        .collect();
    assert!(
        differences.is_empty(),
        "Unicode normalization drift (first 12): {:?}",
        &differences[..differences.len().min(12)]
    );
}

async fn corpus(pool: &PgPool, count: i64, owner: Uuid, prefix: &str) {
    sqlx::query("INSERT INTO works(id, owner_id) SELECT md5($1 || n)::uuid, $2 FROM generate_series(1,$3::bigint) n")
        .bind(prefix).bind(owner).bind(count).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO working_drafts(work_id, version, title, document, updated_at)
        SELECT md5($1 || n)::uuid, 1,
          CASE WHEN n = 1 THEN 'Bản cũ duy nhất' WHEN n % 11 = 0 THEN ''
               WHEN n % 7 = 0 THEN 'ĐƯỜNG   VỀ' WHEN n % 3 = 0 THEN 'đường về'
               ELSE 'Trang ' || lpad(n::text, 5, '0') END,
          '{\"format\":\"default\",\"source\":\"PRIVATE-MANUSCRIPT-SENTINEL\"}'::jsonb,
          '2026-01-01'::timestamptz + (n / 3) * interval '1 second'
        FROM generate_series(1,$2::bigint) n",
    )
    .bind(prefix)
    .bind(count)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn draft_paging_searches_all_owned_titles_with_exact_order_and_ties(pool: PgPool) {
    let vink = seeded(&pool).await;
    corpus(&pool, 175, dev_seed::SAMPLE_AUTHOR, "draft-owner-").await;
    corpus(&pool, 30, dev_seed::OTHER_PRINCIPAL, "draft-other-").await;
    let legacy = vink.list_drafts(author()).await.unwrap();
    assert_eq!(legacy.len(), 100);
    assert!(!legacy.iter().any(|d| d.title.as_str() == "Bản cũ duy nhất"));
    let found = vink
        .search_drafts(
            author(),
            SearchDrafts {
                query: Some("ban cu duy nhat".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(found.drafts.len(), 1);
    assert_eq!(found.drafts[0].title.as_str(), "Bản cũ duy nhất");
    assert!(found.next_cursor.is_none());
    // #1106: the display name is the title, else the stored label, else "Bản nháp mới".
    let rows: Vec<(Uuid, String, time::OffsetDateTime)> = sqlx::query_as(
        "SELECT d.work_id, CASE WHEN d.title <> '' THEN d.title
                                WHEN coalesce(d.label, '') <> '' THEN d.label
                                ELSE 'Bản nháp mới' END,
                d.updated_at
           FROM working_drafts d JOIN works w ON w.id=d.work_id WHERE w.owner_id=$1",
    )
    .bind(dev_seed::SAMPLE_AUTHOR)
    .fetch_all(&pool)
    .await
    .unwrap();
    for sort in ["recent", "title"] {
        for query in ["", "  ĐƯỜNG\u{a0}về ", "ban nhap moi", "KHÔNG CÓ", "%_"] {
            let mut expected: Vec<_> = rows
                .iter()
                .filter(|(_, display, _)| {
                    vink_web::search::search_key(display)
                        .contains(&vink_web::search::search_key(query))
                })
                .collect();
            expected.sort_by(|a, b| {
                if sort == "recent" {
                    b.2.cmp(&a.2).then(a.0.cmp(&b.0))
                } else {
                    vink_web::search::search_key(&a.1)
                        .cmp(&vink_web::search::search_key(&b.1))
                        .then(a.0.cmp(&b.0))
                }
            });
            let mut seen = Vec::new();
            let mut cursor = None;
            loop {
                let page = vink
                    .search_drafts(
                        author(),
                        SearchDrafts {
                            query: Some(query.into()),
                            sort: Some(sort.into()),
                            limit: Some("7".into()),
                            cursor,
                            ..Default::default()
                        },
                    )
                    .await
                    .unwrap();
                assert!(page.drafts.len() <= 7);
                assert!(!page.drafts.is_empty() || page.next_cursor.is_none());
                seen.extend(page.drafts.into_iter().map(|d| d.work_id.as_uuid()));
                cursor = page.next_cursor;
                if cursor.is_none() {
                    break;
                }
                assert!(seen.len() <= rows.len());
            }
            assert_eq!(
                seen,
                expected.iter().map(|r| r.0).collect::<Vec<_>>(),
                "{sort}/{query}"
            );
            assert_eq!(seen.iter().collect::<HashSet<_>>().len(), seen.len());
        }
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn live_draft_moves_require_a_fresh_head_in_both_orders(pool: PgPool) {
    let vink = seeded(&pool).await;
    corpus(&pool, 175, dev_seed::SAMPLE_AUTHOR, "moving-draft-").await;
    for sort in ["recent", "title"] {
        let request = SearchDrafts {
            sort: Some(sort.into()),
            limit: Some("7".into()),
            ..Default::default()
        };
        let head = vink.search_drafts(author(), request.clone()).await.unwrap();
        let second = vink
            .search_drafts(
                author(),
                SearchDrafts {
                    cursor: head.next_cursor.clone(),
                    ..request.clone()
                },
            )
            .await
            .unwrap();
        let moved = second.drafts.last().unwrap().work_id;
        // A writer on another connection moves a not-yet-seen item before the cursor.
        sqlx::query("UPDATE working_drafts SET title='000 moved before cursor', updated_at=clock_timestamp(), version=version+1 WHERE work_id=$1")
            .bind(moved.as_uuid()).execute(&pool).await.unwrap();
        let continuation = vink
            .search_drafts(
                author(),
                SearchDrafts {
                    cursor: head.next_cursor,
                    ..request.clone()
                },
            )
            .await
            .unwrap();
        assert!(!continuation.drafts.iter().any(|d| d.work_id == moved));
        let restarted = vink.search_drafts(author(), request).await.unwrap();
        assert!(restarted.drafts.iter().any(|d| d.work_id == moved));
        assert_ne!(restarted.next_cursor, continuation.next_cursor);
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn draft_cursor_never_supplies_authority_and_http_preserves_legacy_privacy(pool: PgPool) {
    let app = app(&pool).await;
    corpus(&pool, 175, dev_seed::SAMPLE_AUTHOR, "http-draft-").await;
    let author = Some(dev_seed::SAMPLE_AUTHOR);
    let (status, cache, body) = call(&app, "GET", "/api/v1/drafts", author, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    let old: vink_web::contract::DraftList = serde_json::from_str(&body).unwrap();
    assert_eq!(old.drafts.len(), 100);
    assert!(!body.contains("document") && !body.contains("PRIVATE-MANUSCRIPT"));
    let cursor = json(&body)["next_cursor"].as_str().unwrap().to_string();
    for (path, actor, field, code) in [
        (
            format!("/api/v1/drafts?cursor={cursor}"),
            Some(dev_seed::OTHER_PRINCIPAL),
            "cursor",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            format!("/api/v1/drafts?cursor={cursor}"),
            None,
            "",
            StatusCode::UNAUTHORIZED,
        ),
        (
            format!("/api/v1/drafts?sort=title&cursor={cursor}"),
            author,
            "cursor",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            format!("/api/v1/drafts?q=missing&cursor={cursor}"),
            author,
            "cursor",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            format!("/api/v1/drafts?limit=10&cursor={cursor}"),
            author,
            "cursor",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/api/v1/drafts?owner_id=someone".into(),
            author,
            "query",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/api/v1/drafts?q=%ff".into(),
            author,
            "query",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/api/v1/drafts?q=%00".into(),
            author,
            "q",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/api/v1/drafts?q=a&q=b".into(),
            author,
            "query",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/api/v1/drafts?limit=101".into(),
            author,
            "limit",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "/api/v1/drafts?cursor=01".into(),
            author,
            "cursor",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, cache, body) = call(&app, "GET", &path, actor, None, None).await;
        assert_eq!(status, code, "{path}: {body}");
        assert_eq!(cache.as_deref(), Some("no-store"));
        if !field.is_empty() {
            assert_eq!(json(&body)["error"]["field"], field);
        }
        assert!(!body.contains(&cursor));
    }
    let (_, cache, body) = call(
        &app,
        "GET",
        "/api/v1/drafts",
        Some(dev_seed::OTHER_PRINCIPAL),
        None,
        None,
    )
    .await;
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(json(&body)["drafts"], json!([]));
    assert!(json(&body).get("next_cursor").is_none());
    let (status, cache, body) = call(&app, "GET", "/desk", author, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert!(!body.contains("Bản cũ duy nhất") && !body.contains("PRIVATE-MANUSCRIPT"));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn draft_keys_match_web_oracle_and_backfill_or_change_atomically(pool: PgPool) {
    let vink = seeded(&pool).await;
    let alphabet =
        "aăâbcdđeêghiklmnoôơpqrstuưvxyáàảãạấầẩẫậắằẳẵặéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ";
    let mut texts = vec![
        String::new(),
        "A_%—B".into(),
        "ΟΣ İ ß ẞ".into(),
        "a\u{345}\u{1ab0}z".into(),
        "\t \n\u{a0}\u{2003}đường\u{202f}về  ".into(),
    ];
    for c in alphabet.chars() {
        for s in [c.to_string(), c.to_uppercase().collect::<String>()] {
            texts.push(s.nfd().collect());
            texts.push(s);
        }
    }
    for text in texts {
        let key: String = sqlx::query_scalar("SELECT vink_desk_key($1)")
            .bind(&text)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(key, vink_web::search::search_key(&text), "{text:?}");
        assert_eq!(key, search_key(&text));
    }
    // Recheck the original migration against an already populated corpus.
    sqlx::raw_sql(include_str!(
        "../../migrations-rollback/20261227000000_draft_key_unicode18.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(
        "ALTER TABLE working_drafts DROP COLUMN desk_title_key; DROP FUNCTION vink_desk_key(text)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations/20261120000000_draft_search.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let loaded = vink.load_draft(author(), sample_work()).await.unwrap();
    let backfilled: String =
        sqlx::query_scalar("SELECT desk_title_key FROM working_drafts WHERE work_id=$1")
            .bind(sample_work().as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(backfilled, title_key(loaded.content.title().as_str()));
    let saved = vink
        .save_draft(
            author(),
            save(
                sample_work(),
                loaded.version.get(),
                "ĐƯỜNG  mới",
                doc(&[&["riêng"]]),
            ),
        )
        .await
        .unwrap();
    let key: String =
        sqlx::query_scalar("SELECT desk_title_key FROM working_drafts WHERE work_id=$1")
            .bind(sample_work().as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(key, title_key("ĐƯỜNG  mới"));
    assert!(
        vink.save_draft(
            author(),
            save(sample_work(), loaded.version.get(), "STALE", doc(&[]))
        )
        .await
        .is_err()
    );
    let newest = vink
        .search_drafts(
            author(),
            SearchDrafts {
                limit: Some("1".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(newest.drafts[0].version, saved.version);
    assert_eq!(newest.drafts[0].title.as_str(), "ĐƯỜNG  mới");
    sqlx::query("UPDATE working_drafts SET title=$2 WHERE work_id=$1")
        .bind(sample_work().as_uuid())
        .bind(" \u{a0}\u{2003} ")
        .execute(&pool)
        .await
        .unwrap();
    let blank = vink
        .search_drafts(
            author(),
            SearchDrafts {
                query: Some("chua dat ten".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(
        blank
            .drafts
            .iter()
            .any(|draft| draft.work_id == sample_work() && draft.title.is_empty())
    );
    let bad = vink
        .search_drafts(
            None,
            SearchDrafts {
                limit: Some("0".into()),
                ..Default::default()
            },
        )
        .await;
    assert_eq!(bad, Err(DraftError::Unauthenticated));
    assert_eq!(
        vink.search_drafts(
            author(),
            SearchDrafts {
                limit: Some("0".into()),
                ..Default::default()
            }
        )
        .await,
        Err(DraftError::Query(DraftQueryError::Limit))
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn draft_query_and_cursor_do_not_enter_debug_request_traces(pool: PgPool) {
    use tracing::instrument::WithSubscriber;
    let app = app(&pool).await;
    let (buffer, subscriber) = super::test_trace();
    let _ = call(
        &app,
        "GET",
        "/api/v1/drafts?q=PRIVATE-QUERY-SENTINEL&cursor=PRIVATE-CURSOR-SENTINEL",
        Some(dev_seed::SAMPLE_AUTHOR),
        None,
        None,
    )
    .with_subscriber(subscriber)
    .await;
    let logs = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();
    assert!(
        logs.contains("/api/v1/drafts"),
        "trace was actually captured"
    );
    assert!(!logs.contains("PRIVATE-QUERY") && !logs.contains("PRIVATE-CURSOR"));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "measurement; run explicitly with --ignored --nocapture"]
async fn draft_query_plans(pool: PgPool) {
    seeded(&pool).await;
    corpus(&pool, 20_000, dev_seed::SAMPLE_AUTHOR, "large-owner-").await;
    corpus(&pool, 150, dev_seed::OTHER_PRINCIPAL, "small-owner-").await;
    // One large neighbouring owner makes isolation/skew observable in the actual plans.
    let neighbour = Uuid::from_u128(123);
    sqlx::query("INSERT INTO principals(id,display_name) VALUES ($1,'Neighbour')")
        .bind(neighbour)
        .execute(&pool)
        .await
        .unwrap();
    corpus(&pool, 80_000, neighbour, "neighbour-").await;
    sqlx::raw_sql("ANALYZE works; ANALYZE working_drafts;")
        .execute(&pool)
        .await
        .unwrap();
    let version: String = sqlx::query_scalar("SELECT version()")
        .fetch_one(&pool)
        .await
        .unwrap();
    println!(
        "{version}\nCORPUS: 150 / 20,001 / 80,000 drafts, 3 owners, equal timestamps and folded titles; page=24 (+1)."
    );
    for (label, owner) in [
        ("small", dev_seed::OTHER_PRINCIPAL),
        ("large", dev_seed::SAMPLE_AUTHOR),
    ] {
        for (sort, sql) in [
            ("recent", vink_app::persistence::DRAFT_RECENT_SQL),
            ("title", vink_app::persistence::DRAFT_TITLE_SQL),
        ] {
            for q in ["", "ban cu duy nhat", "duong ve", "missing"] {
                let statement = format!("EXPLAIN (ANALYZE, BUFFERS, COSTS OFF) {sql}");
                let query =
                    sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(statement.as_str()))
                        .bind(owner)
                        .bind(q);
                let query = if sort == "recent" {
                    query.bind(None::<time::OffsetDateTime>)
                } else {
                    query.bind(None::<String>)
                };
                let plan = query
                    .bind(None::<Uuid>)
                    .bind(25_i64)
                    .fetch_all(&pool)
                    .await
                    .unwrap();
                println!("\nPLAN {label} {sort} q={q:?}\n{}", plan.join("\n"));
            }
        }
    }
    // Bounded experiment for CHOICE-02: compute the SAME key at read time versus the
    // generated key. Only static SQL fragments are substituted; all input is still bound.
    let computed = vink_app::persistence::DRAFT_TITLE_SQL.replace(
        "d.desk_title_key",
        "vink_desk_key(CASE WHEN d.title = '' THEN 'Chưa đặt tên' ELSE d.title END)",
    );
    let statement = format!("EXPLAIN (ANALYZE, BUFFERS, COSTS OFF) {computed}");
    let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(statement))
        .bind(dev_seed::SAMPLE_AUTHOR)
        .bind("")
        .bind(None::<String>)
        .bind(None::<Uuid>)
        .bind(25_i64)
        .fetch_all(&pool)
        .await
        .unwrap();
    println!(
        "\nPLAN large title computed-key candidate\n{}",
        plan.join("\n")
    );
    for (sort, sql) in [
        ("recent", vink_app::persistence::DRAFT_RECENT_SQL),
        ("title", vink_app::persistence::DRAFT_TITLE_SQL),
    ] {
        let statement = format!("EXPLAIN (ANALYZE, BUFFERS, COSTS OFF) {sql}");
        let query = sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(statement))
            .bind(dev_seed::SAMPLE_AUTHOR)
            .bind("");
        let query = if sort == "recent" {
            query.bind(time::macros::datetime!(2026-01-01 00:55:33 UTC))
        } else {
            query.bind("trang 10000")
        };
        let plan = query
            .bind(Uuid::nil())
            .bind(25_i64)
            .fetch_all(&pool)
            .await
            .unwrap();
        println!("\nPLAN large {sort} middle cursor\n{}", plan.join("\n"));
    }
}

/// #1106: the label is written in the same CAS as title and document, names an untitled draft in
/// search/sort/cursor without reading manuscripts, and rows written under r2 keep reading.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn draft_labels_are_stored_with_each_version_and_r2_titles_still_read(pool: PgPool) {
    let vink = seeded(&pool).await;
    let created = crate::create_test_draft(&vink, author()).await.unwrap();
    let stored = |work: WorkId| {
        let pool = pool.clone();
        async move {
            sqlx::query_as::<_, (String, Option<String>, String)>(
                "SELECT title, label, desk_title_key FROM working_drafts WHERE work_id = $1",
            )
            .bind(work.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(
        stored(created.work_id).await,
        (String::new(), Some("Mưa".into()), "mua".into())
    );

    let poem = "Mẹ về. Căn nhà lại sáng.\n\n# Chương 1\n";
    let saved = vink
        .save_draft(
            author(),
            SaveDraft {
                work_id: created.work_id,
                expected_version: 1,
                title: None,
                document: source("markdown", poem),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        stored(created.work_id).await,
        (String::new(), Some("Mẹ về.".into()), "me ve.".into())
    );
    // A stale save writes nothing, label included.
    assert!(
        vink.save_draft(
            author(),
            SaveDraft {
                work_id: created.work_id,
                expected_version: 1,
                title: None,
                document: source("markdown", "Khác."),
            },
        )
        .await
        .is_err()
    );
    assert_eq!(stored(created.work_id).await.1.as_deref(), Some("Mẹ về."));

    for (query, sort) in [("me ve", "recent"), ("MẸ VỀ.", "title")] {
        let page = vink
            .search_drafts(
                author(),
                SearchDrafts {
                    query: Some(query.into()),
                    sort: Some(sort.into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        let found: Vec<_> = page.drafts.iter().map(|d| d.work_id).collect();
        assert_eq!(found, [created.work_id], "{query} {sort}");
        assert_eq!(page.drafts[0].label.as_ref().unwrap().as_str(), "Mẹ về.");
    }
    let works = vink
        .search_author_works(
            author(),
            SearchDrafts {
                query: Some("me ve".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(works.works.len(), 1);
    assert_eq!(works.works[0].label.as_ref().unwrap().as_str(), "Mẹ về.");
    // Other owners never see the label through search.
    let other_page = vink
        .search_drafts(
            other(),
            SearchDrafts {
                query: Some("me ve".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(other_page.drafts.is_empty());

    // A row written under r2: the late H1 was its title. It reads unchanged, with an unknown
    // label; the next save applies the leading-H1 rule without touching the source.
    let late = "Lời mở.\n\n> # Tên cũ\n";
    sqlx::query(
        "UPDATE working_drafts SET title = 'Tên cũ', label = NULL,
                document = jsonb_build_object('format', 'markdown', 'source', $2::text)
          WHERE work_id = $1",
    )
    .bind(created.work_id.as_uuid())
    .bind(late)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        stored(created.work_id).await,
        ("Tên cũ".into(), None, "ten cu".into())
    );
    let loaded = vink.load_draft(author(), created.work_id).await.unwrap();
    assert_eq!(loaded.content.title().as_str(), "Tên cũ");
    vink.save_draft(
        author(),
        SaveDraft {
            work_id: created.work_id,
            expected_version: saved.version.get(),
            title: None,
            document: source("markdown", late),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        stored(created.work_id).await,
        (String::new(), Some("Lời mở.".into()), "loi mo.".into())
    );
    // An untitled row with an unknown label sorts and searches as "Bản nháp mới".
    sqlx::query("UPDATE working_drafts SET label = NULL WHERE work_id = $1")
        .bind(created.work_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(stored(created.work_id).await.2, "ban nhap moi");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn first_write_and_rename_are_atomic_private_and_retry_safe(pool: PgPool) {
    let router = app(&pool).await;
    let owner = Some(dev_seed::SAMPLE_AUTHOR);
    let other = Some(dev_seed::OTHER_PRINCIPAL);
    let id = Uuid::now_v7();
    let input = |text: &str| json!({"work_id":id,"document":source("markdown", text)});
    let path = format!("/api/v1/drafts/{id}");
    let counts = || async {
        sqlx::query_as::<_, (i64,i64,i64)>("SELECT (SELECT count(*) FROM works WHERE id=$1), (SELECT count(*) FROM working_drafts WHERE work_id=$1), (SELECT count(*) FROM revisions WHERE work_id=$1)")
            .bind(id).fetch_one(&pool).await.unwrap()
    };
    for bad in [
        json!({}),
        input(""),
        input(" \t\n"),
        input("#  \n"),
        input("\u{200b}"),
    ] {
        let (s, _, b) = call(
            &router,
            "POST",
            "/api/v1/drafts",
            owner,
            Some(ORIGIN),
            Some(bad),
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
        assert!(json(&b)["error"]["field"].is_string());
        assert_eq!(counts().await, (0, 0, 0));
    }
    let create = |actor, text| {
        call(
            &router,
            "POST",
            "/api/v1/drafts",
            actor,
            Some(ORIGIN),
            Some(input(text)),
        )
    };
    let (a, b) = tokio::join!(create(owner, "# Mưa"), create(owner, "# Mưa"));
    assert_eq!(a.0, StatusCode::CREATED, "{}", a.2);
    assert_eq!(a, b);
    assert_eq!(counts().await, (1, 1, 0));
    assert_eq!(create(other, "# Mưa").await.0, StatusCode::NOT_FOUND);
    assert_eq!(create(owner, "Khác").await.0, StatusCode::NOT_FOUND);
    let load = || call(&router, "GET", &path, owner, None, None);
    let save = |text| {
        call(
            &router,
            "PUT",
            &path,
            owner,
            Some(ORIGIN),
            Some(json!({"expected_version":1,"document":source("markdown",text)})),
        )
    };
    for bad in ["", "   ", "#  \n", "\u{200b}"] {
        let (s, _, b) = save(bad).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{b}");
        assert_eq!(json(&b)["error"]["field"], "document");
        assert_eq!(load().await.2, a.2);
    }
    let text = "# Mùa gió\n\nBên hiên\nMột cánh chim";
    let saved = save(text).await;
    assert_eq!(saved.0, StatusCode::OK, "{}", saved.2);
    assert_eq!(json(&saved.2)["version"], 2);
    assert_eq!(create(owner, "# Mưa").await.0, StatusCode::NOT_FOUND);
    let detail = json(&load().await.2);
    let list = json(
        &call(
            &router,
            "GET",
            "/api/v1/author/works?tab=drafts",
            owner,
            None,
            None,
        )
        .await
        .2,
    );
    let row = list["works"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["work_id"] == id.to_string())
        .unwrap();
    assert_eq!(detail["title"], "Mùa gió");
    assert_eq!(detail["document"]["source"], text);
    assert_eq!(row["title"], detail["title"]);
    assert_eq!(row["draft_version"], detail["version"]);
    assert_eq!(counts().await, (1, 1, 0));
    assert_eq!(
        call(&router, "GET", &path, other, None, None).await.0,
        StatusCode::NOT_FOUND
    );
    let delete_path = format!("/api/v1/works/{id}/delete");
    let delete = |actor, version| {
        call(
            &router,
            "POST",
            &delete_path,
            actor,
            Some(ORIGIN),
            Some(json!({
                "command_key":"draft-only-delete","expected_generation":row["publication"]["generation"],"draft_version":version
            })),
        )
    };
    assert!(!delete(other, 2).await.0.is_success());
    assert!(!delete(owner, 1).await.0.is_success());
    assert_eq!(load().await.0, StatusCode::OK);
    let result = delete(owner, 2).await;
    assert_eq!(result.0, StatusCode::OK, "{}", result.2);
    assert_eq!(json(&delete(owner, 2).await.2)["replayed"], true);
    assert_eq!(load().await.0, StatusCode::NOT_FOUND);
    assert_eq!(create(owner, text).await.0, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn draft_only_deletion_never_retires_a_public_work(pool: PgPool) {
    let router = app(&pool).await;
    let id = dev_seed::SAMPLE_WORK;
    let owner = Some(dev_seed::SAMPLE_AUTHOR);
    let state = json(
        &call(
            &router,
            "GET",
            &format!("/api/v1/works/{id}/publication/state"),
            owner,
            None,
            None,
        )
        .await
        .2,
    );
    let generation = state["generation"].as_i64().unwrap();
    let (status, _, body) = call(
        &router,
        "POST",
        &format!("/api/v1/works/{id}/delete"),
        owner,
        Some(ORIGIN),
        Some(json!({
            "command_key":"never-retire-public","expected_generation":generation,"draft_version":1
        })),
    )
    .await;
    assert!(!status.is_success(), "{body}");
    assert!(
        Vink::new(PgStore::new(pool))
            .publication(sample_work())
            .await
            .is_ok()
    );
}
