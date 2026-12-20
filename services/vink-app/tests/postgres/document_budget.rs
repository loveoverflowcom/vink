//! #229: opt-in measurements, never a production migration or a latency assertion.
//! Reuse SQLx's disposable database, the production application/store/router and CDP harness.
use super::*;
use sqlx::types::Json;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;
use vink_app::domain::document::MAX_DOCUMENT_CHARS;
use vink_app::domain::revision::ContentHash;
use vink_web::public_persistence::Envelope;
use vink_web::public_reads::{PublicKey, Snapshot};

use super::document_corpus as corpus;

fn measured<T>(f: impl FnOnce() -> T) -> (T, f64) {
    let start = Instant::now();
    let value = black_box(f());
    (value, start.elapsed().as_secs_f64() * 1_000.0)
}

fn write_json(dir: &Path, name: &str, value: &Value) {
    std::fs::write(dir.join(name), serde_json::to_vec_pretty(value).unwrap()).unwrap();
}

fn markdown_corpus(shape: &str, size: usize) -> DocumentData {
    DocumentData {
        format: "markdown".into(),
        ..corpus::corpus(shape, size)
    }
}

fn authored(data: &DocumentData) -> TitledDocument {
    TitledDocument::author(Document::parse(data.clone()).unwrap(), None).unwrap()
}

fn pure_measurements(data: &DocumentData) -> Value {
    let parsed = Document::parse(data.clone()).unwrap();
    let canonical = parsed.to_data();
    assert_eq!(
        &canonical, data,
        "the canonical document stores the authored source"
    );
    let content = authored(data);
    let raw_json = serde_json::to_vec(data).unwrap();
    let encoded = serde_json::to_vec(&canonical).unwrap();
    let request = json!({"expected_version":1,"document":data});
    let wire = serde_json::to_vec(&request).unwrap();
    let _: vink_app::http::contract::SaveDraftRequest = serde_json::from_slice(&wire).unwrap();
    let mut times = Vec::new();
    for _ in 0..5 {
        let cloned = data.clone();
        let (_, nfc) = measured(|| data.source.nfc().collect::<String>());
        let (_, validate) = measured(|| Document::parse(cloned).unwrap());
        let (_, hash) = measured(|| ContentHash::of(&content));
        let (_, serialize) = measured(|| serde_json::to_vec(&canonical).unwrap());
        let (web, decode_ms) = measured(|| {
            serde_json::from_slice::<vink_web::contract::DocumentDto>(&encoded).unwrap()
        });
        let (paragraphs, paragraphs_ms) =
            measured(|| vink_web::document::paragraphs(&web.source).len());
        assert_eq!(web.source, data.source);
        times.push(
            json!({"nfc_projection_ms":nfc,"validate_including_nfc_count_ms":validate,
            "hash_ms":hash,"serialize_ms":serialize,"web_decode_ms":decode_ms,
            "reader_paragraphs_ms":paragraphs_ms,"reader_paragraphs":paragraphs}),
        );
    }
    json!({"source_scalars":data.source.chars().count(),
        "nfc_scalars_without_line_breaks":data.source.nfc().filter(|c| *c != '\n').count(),
        "source_utf8_bytes":data.source.len(),
        "lines":data.source.split('\n').count(),
        "raw_document_json_bytes":raw_json.len(),"canonical_document_json_bytes":encoded.len(),
        "save_request_bytes":wire.len(),"content_hash":ContentHash::of(&content).as_str(),
        "samples_ms":times})
}

async fn wal_position(pool: &PgPool) -> String {
    sqlx::query_scalar("SELECT pg_current_wal_insert_lsn()::text")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn wal_since(pool: &PgPool, start: &str) -> i64 {
    sqlx::query_scalar("SELECT pg_wal_lsn_diff(pg_current_wal_insert_lsn(), $1::pg_lsn)::bigint")
        .bind(start)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn assert_sample_transition(before: &DocumentData, submitted: &DocumentData, changed: bool) {
    assert_eq!(
        before != submitted,
        changed,
        "mislabeled content transition"
    );
}

// Restore outside every timed/WAL window. Repeating the same edited payload otherwise turns
// samples 2..5 into content no-ops, even though the optimistic version still advances.
async fn app_save_samples(
    pool: &PgPool,
    vink: &Vink<PgStore>,
    work: WorkId,
    mut version: i64,
    baseline: &DocumentData,
) -> (Vec<f64>, Vec<Value>, i64) {
    let size = baseline.source.nfc().filter(|c| *c != '\n').count();
    let before_hash = ContentHash::of(&authored(baseline));
    let mut reads = Vec::new();
    let mut saves = Vec::new();
    for (kind, at) in [
        ("noop", None),
        ("begin", Some(0)),
        ("middle", Some(size / 2)),
        ("end", Some(size - 1)),
    ] {
        let mut edited = baseline.clone();
        if let Some(at) = at {
            corpus::edit(&mut edited, at);
        }
        let after_hash = ContentHash::of(&authored(&edited));
        for sample in 0..5 {
            let restored = vink
                .save_draft(author(), save(work, version, "", baseline.clone()))
                .await
                .unwrap();
            version = restored.version.get();
            let start = Instant::now();
            let loaded = vink.load_draft(author(), work).await.unwrap();
            reads.push(start.elapsed().as_secs_f64() * 1000.);
            assert_eq!(loaded.version.get(), version);
            assert_eq!(loaded.content.document().to_data(), *baseline);
            assert_sample_transition(&loaded.content.document().to_data(), &edited, at.is_some());
            // Client-side input cloning, reset and verification are outside app/commit timing.
            let input = save(work, version, "", edited.clone());
            let wal = wal_position(pool).await;
            let start = Instant::now();
            let saved = vink.save_draft(author(), input).await.unwrap();
            let elapsed = start.elapsed().as_secs_f64() * 1000.;
            let wal_bytes = wal_since(pool, &wal).await;
            assert_eq!(saved.version.get(), version + 1);
            version = saved.version.get();
            let durable = vink.load_draft(author(), work).await.unwrap();
            assert_eq!(durable.version.get(), version);
            assert_eq!(durable.content.title(), authored(&edited).title());
            assert_eq!(durable.content.document().to_data(), edited);
            saves.push(
                json!({"kind":kind,"sample":sample,"ms":elapsed,"wal_bytes":wal_bytes,
                "before_content_hash":before_hash.as_str(),"after_content_hash":after_hash.as_str(),
                "durable_exact_match":true}),
            );
        }
    }
    (reads, saves, version)
}

#[test]
#[should_panic(expected = "mislabeled content transition")]
fn long_document_sample_rejects_repeated_edit_labeled_as_change() {
    let mut edited = markdown_corpus("poem_tabs", 30_000);
    corpus::edit(&mut edited, 15_000);
    assert_sample_transition(&edited, &edited, true);
}

#[test]
#[should_panic(expected = "mislabeled content transition")]
fn long_document_sample_rejects_change_labeled_as_noop() {
    let baseline = markdown_corpus("poem_tabs", 30_000);
    let mut edited = baseline.clone();
    corpus::edit(&mut edited, 15_000);
    assert_sample_transition(&baseline, &edited, false);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn long_document_samples_are_independent_durable_transitions(pool: PgPool) {
    let vink = seeded(&pool).await;
    for shape in ["poem_tabs", "tiny_blocks"] {
        let draft = crate::create_test_draft(&vink, author()).await.unwrap();
        let baseline = Document::parse(markdown_corpus(shape, 30_000))
            .unwrap()
            .to_data();
        let (reads, saves, version) =
            app_save_samples(&pool, &vink, draft.work_id, 1, &baseline).await;
        assert_eq!(reads.len(), 20);
        assert_eq!(saves.len(), 20);
        assert_eq!(version, 41); // one unmeasured reset + one measured save per sample
        for sample in saves {
            assert_eq!(
                sample["before_content_hash"] == sample["after_content_hash"],
                sample["kind"] == "noop"
            );
            assert_eq!(sample["durable_exact_match"], true);
        }
    }
}

async fn relations(pool: &PgPool) -> Value {
    // Heap excludes TOAST and all indexes. Table includes TOAST; total includes every index.
    let rows: Vec<(String, i64, i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT c.relname, pg_relation_size(c.oid),
                CASE WHEN c.reltoastrelid=0 THEN 0 ELSE pg_total_relation_size(c.reltoastrelid) END,
                pg_indexes_size(c.oid), pg_total_relation_size(c.oid),
                COALESCE(s.n_dead_tup,0)
           FROM pg_class c LEFT JOIN pg_stat_user_tables s ON s.relid=c.oid
          WHERE c.oid IN ('working_drafts'::regclass,'revisions'::regclass) ORDER BY c.relname",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    json!(rows.into_iter().map(|(table,heap,toast,index,total,dead)|
        json!({"table":table,"heap_bytes":heap,"toast_total_bytes":toast,"main_index_bytes":index,
            "total_bytes":total,"estimated_dead_tuples":dead})).collect::<Vec<_>>())
}

async fn plan(pool: &PgPool, work: WorkId, document: &DocumentData) -> Value {
    let read: Json<Value> = sqlx::query_scalar(
        "EXPLAIN (ANALYZE, BUFFERS, WAL, FORMAT JSON)
         SELECT d.work_id,d.version,d.title,d.document,d.updated_at FROM working_drafts d
         JOIN works w ON w.id=d.work_id WHERE d.work_id=$1 AND w.owner_id=$2",
    )
    .bind(work.as_uuid())
    .bind(dev_seed::SAMPLE_AUTHOR)
    .fetch_one(pool)
    .await
    .unwrap();
    // Diagnostic statement matches save_draft's conditional UPDATE; rollback prevents a probe
    // from changing the version. App timings below include the standing fence and COMMIT too.
    let mut tx = pool.begin().await.unwrap();
    let update: Json<Value> = sqlx::query_scalar(
        "EXPLAIN (ANALYZE, BUFFERS, WAL, FORMAT JSON)
         UPDATE working_drafts d SET title=$4, document=$5, version=d.version+1,updated_at=now()
         FROM works w WHERE w.id=d.work_id AND d.work_id=$1 AND w.owner_id=$2 AND d.version=$3
         RETURNING d.version,d.updated_at",
    )
    .bind(work.as_uuid())
    .bind(dev_seed::SAMPLE_AUTHOR)
    .bind(2i64)
    .bind("[Mẫu #229]")
    .bind(Json(document))
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    tx.rollback().await.unwrap();
    json!({"read":read.0,"update_rolled_back":update.0})
}

async fn compression_probe(pool: &PgPool, fixtures: &[(String, DocumentData)]) -> Value {
    let mut results = Vec::new();
    for (method, alter) in [
        (
            "default",
            "ALTER TABLE budget_toast_probe ALTER COLUMN document SET COMPRESSION default",
        ),
        (
            "pglz",
            "ALTER TABLE budget_toast_probe ALTER COLUMN document SET COMPRESSION pglz",
        ),
        (
            "lz4",
            "ALTER TABLE budget_toast_probe ALTER COLUMN document SET COMPRESSION lz4",
        ),
    ] {
        // Fresh, identically ordered data for every method. This is an SQL compression probe,
        // separate from the production PgStore path, on a table in SQLx's scratch database.
        sqlx::query("DROP TABLE IF EXISTS budget_toast_probe")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "CREATE TABLE budget_toast_probe (id int PRIMARY KEY, document jsonb NOT NULL)",
        )
        .execute(pool)
        .await
        .unwrap();
        if let Err(e) = sqlx::query(alter).execute(pool).await {
            assert_eq!(method, "lz4", "unexpected compression failure: {e}");
            let unsupported = e.as_database_error().is_some_and(|e| {
                e.code().as_deref() == Some("0A000") && e.message().contains("lz4")
            });
            assert!(
                unsupported,
                "LZ4 failed for a reason other than unsupported build: {e}"
            );
            results.push(json!({"method":method,"status":"UNSUPPORTED"}));
            continue;
        }
        let mut samples = Vec::new();
        for (id, (name, data)) in fixtures.iter().enumerate() {
            let wal = wal_position(pool).await;
            let start = Instant::now();
            sqlx::query("INSERT INTO budget_toast_probe VALUES ($1,$2)")
                .bind(id as i32)
                .bind(Json(data))
                .execute(pool)
                .await
                .unwrap();
            let insert_ms = start.elapsed().as_secs_f64() * 1000.;
            let insert_wal = wal_since(pool, &wal).await;
            let mut reads = Vec::new();
            let mut updates = Vec::new();
            let mut update_wal = Vec::new();
            for iteration in 0..5 {
                let start = Instant::now();
                let read: Json<DocumentData> =
                    sqlx::query_scalar("SELECT document FROM budget_toast_probe WHERE id=$1")
                        .bind(id as i32)
                        .fetch_one(pool)
                        .await
                        .unwrap();
                reads.push(start.elapsed().as_secs_f64() * 1000.);
                assert_eq!(&read.0, data);
                let mut changed = data.clone();
                corpus::edit(&mut changed, iteration);
                let wal = wal_position(pool).await;
                let start = Instant::now();
                sqlx::query("UPDATE budget_toast_probe SET document=$2 WHERE id=$1")
                    .bind(id as i32)
                    .bind(Json(&changed))
                    .execute(pool)
                    .await
                    .unwrap();
                updates.push(start.elapsed().as_secs_f64() * 1000.);
                update_wal.push(wal_since(pool, &wal).await);
                // Restore using a client value, so each timed update starts from identical bytes.
                sqlx::query("UPDATE budget_toast_probe SET document=$2 WHERE id=$1")
                    .bind(id as i32)
                    .bind(Json(data))
                    .execute(pool)
                    .await
                    .unwrap();
            }
            let stored: (i32,Option<String>) = sqlx::query_as(
                "SELECT pg_column_size(document),pg_column_compression(document) FROM budget_toast_probe WHERE id=$1")
                .bind(id as i32).fetch_one(pool).await.unwrap();
            samples.push(
                json!({"case":name,"column_bytes":stored.0,"actual_compression":stored.1,
                "insert_ms":insert_ms,"insert_wal_bytes":insert_wal,"read_ms":reads,
                "update_ms":updates,"update_wal_bytes":update_wal}),
            );
        }
        let size: (i64,i64,i64,i64) = sqlx::query_as(
            "SELECT pg_relation_size(oid),pg_total_relation_size(reltoastrelid),pg_indexes_size(oid),pg_total_relation_size(oid)
             FROM pg_class WHERE oid='budget_toast_probe'::regclass").fetch_one(pool).await.unwrap();
        results.push(json!({"method":method,"status":"PASS","samples":samples,
            "heap_bytes":size.0,"toast_total_bytes":size.1,"main_index_bytes":size.2,"total_bytes":size.3}));
    }
    // ALTER only changes the policy; existing TOAST chunks retain their old compression.
    sqlx::query("DROP TABLE budget_toast_probe")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "CREATE TABLE budget_toast_probe (id int PRIMARY KEY,document jsonb COMPRESSION pglz)",
    )
    .execute(pool)
    .await
    .unwrap();
    let data = markdown_corpus("ascii_repeat", 200_000);
    sqlx::query("INSERT INTO budget_toast_probe VALUES (1,$1)")
        .bind(Json(&data))
        .execute(pool)
        .await
        .unwrap();
    if sqlx::query("ALTER TABLE budget_toast_probe ALTER COLUMN document SET COMPRESSION lz4")
        .execute(pool)
        .await
        .is_ok()
    {
        sqlx::query("INSERT INTO budget_toast_probe VALUES (2,$1)")
            .bind(Json(&data))
            .execute(pool)
            .await
            .unwrap();
        let rows: Vec<(i32, Option<String>)> = sqlx::query_as(
            "SELECT id,pg_column_compression(document) FROM budget_toast_probe ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(rows[0].1.as_deref(), Some("pglz"));
        assert_eq!(rows[1].1.as_deref(), Some("lz4"));
        results.push(json!({"existing_vs_new_after_alter":rows}));
    }
    json!(results)
}

/// Not ignored: durable scalar boundaries and conflicts after the scoped #273 transport fix.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn long_document_http_boundaries_preserve_durable_text_and_conflicts(pool: PgPool) {
    let app = app(&pool).await;
    let path = format!("/api/v1/drafts/{}", dev_seed::SAMPLE_WORK);
    let actor = Some(dev_seed::SAMPLE_AUTHOR);
    let mut version = 1;
    for size in [
        MAX_DOCUMENT_CHARS - 1,
        MAX_DOCUMENT_CHARS,
        MAX_DOCUMENT_CHARS + 1,
    ] {
        let input = json!({"expected_version":version,"document":markdown_corpus("vi_nfd",size)});
        let (status, _, body) = call(&app, "PUT", &path, actor, Some(ORIGIN), Some(input)).await;
        if size > MAX_DOCUMENT_CHARS {
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(json(&body)["error"]["field"], "document");
        } else {
            assert_eq!(status, StatusCode::OK);
            version += 1;
        }
        let (_, _, loaded) = call(&app, "GET", &path, actor, None, None).await;
        assert_eq!(json(&loaded)["version"], version);
        let doc: DocumentData = serde_json::from_value(json(&loaded)["document"].clone()).unwrap();
        let scalars = doc.source.nfc().filter(|c| *c != '\n').count();
        assert_eq!(scalars, size.min(MAX_DOCUMENT_CHARS));
    }
    let tiny = markdown_corpus("tiny_blocks", MAX_DOCUMENT_CHARS);
    let (status, _, _) = call(
        &app,
        "PUT",
        &path,
        actor,
        Some(ORIGIN),
        Some(json!({
            "expected_version":version,"document":tiny
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    version += 1;
    let (_, _, before) = call(&app, "GET", &path, actor, None, None).await;
    assert_eq!(json(&before)["version"], version);
    assert_eq!(
        json(&before)["document"],
        serde_json::to_value(tiny).unwrap()
    );
    for (expected, document, status) in [
        (1, markdown_corpus("emoji", 200_000), StatusCode::CONFLICT),
        (
            1,
            markdown_corpus("tiny_blocks", 200_000),
            StatusCode::CONFLICT,
        ),
        (
            // Line breaks are not counted as characters but are bytes: over the source byte cap
            // the domain refuses the save inside the 8 MiB transport budget.
            version,
            DocumentData {
                format: "markdown".into(),
                source: format!(
                    "a{}",
                    "\n".repeat(vink_app::domain::document::MAX_SOURCE_BYTES)
                ),
            },
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (actual, _, _) = call(
            &app,
            "PUT",
            &path,
            actor,
            Some(ORIGIN),
            Some(json!({
            "expected_version":expected,"document":document})),
        )
        .await;
        assert_eq!(actual, status);
        let (_, _, after) = call(&app, "GET", &path, actor, None, None).await;
        assert_eq!(json(&before), json(&after));
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "opt-in benchmark: set VINK_DOCUMENT_BUDGET_OUTPUT and run with --include-ignored"]
async fn long_document_budget(pool: PgPool) {
    let out = PathBuf::from(
        std::env::var("VINK_DOCUMENT_BUDGET_OUTPUT").expect("output directory required"),
    );
    assert!(
        out.is_absolute(),
        "output must be an absolute path outside target"
    );
    std::fs::create_dir_all(&out).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let source = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&root)
        .output()
        .unwrap();
    let environment: (String,String,String)=sqlx::query_as(
        "SELECT version(),current_setting('default_toast_compression'),current_setting('shared_buffers')")
        .fetch_one(&pool).await.unwrap();
    let vink = seeded(&pool).await;
    let app = app(&pool).await;
    let mut cases = Vec::new();
    let mut fixtures = Vec::new();
    let mut browser = Vec::new();
    for size in [30_000, 100_000, 200_000] {
        for shape in corpus::SHAPES {
            let name = format!("{shape}-{size}");
            println!("budget {name}");
            let raw = markdown_corpus(shape, size);
            let doc = Document::parse(raw.clone()).unwrap().to_data();
            let title = format!("[Mẫu #229] {name}");
            let pure = pure_measurements(&raw);
            let draft = crate::create_test_draft(&vink, author()).await.unwrap();
            let work = draft.work_id;
            let wal = wal_position(&pool).await;
            let start = Instant::now();
            vink.save_draft(author(), save(work, 1, "", raw.clone()))
                .await
                .unwrap();
            let initial_save_ms = start.elapsed().as_secs_f64() * 1000.;
            let initial_wal = wal_since(&pool, &wal).await;
            let plans = plan(&pool, work, &doc).await;
            let (reads, saves, mut version) = app_save_samples(&pool, &vink, work, 2, &doc).await;
            // Restore original corpus, then measure immutable snapshot history using the actual
            // capture use case (including metadata binding and receipts), not a fake INSERT loop.
            // Include the H1 in the same source budget as the body.
            let publish = markdown_corpus(shape, size - 64);
            vink.save_draft(author(), save(work, version, &title, publish.clone()))
                .await
                .unwrap();
            version += 1;
            let mut histories = Vec::new();
            let history_limit = if size == 200_000 && ["vi_nfc", "tiny_blocks"].contains(&shape) {
                100
            } else {
                1
            };
            let mut first_revision = None;
            for n in 1..=history_limit {
                if n > 1 {
                    vink.save_draft(
                        author(),
                        save(
                            work,
                            version,
                            &format!("{title} revision {n}"),
                            publish.clone(),
                        ),
                    )
                    .await
                    .unwrap();
                    version += 1;
                }
                let wal = wal_position(&pool).await;
                let start = Instant::now();
                let capture = vink
                    .capture_snapshot(author(), work, &format!("budget-{n:08}"), version, 1)
                    .await
                    .unwrap();
                let capture_ms = start.elapsed().as_secs_f64() * 1000.;
                let capture_wal = wal_since(&pool, &wal).await;
                first_revision.get_or_insert(capture.revision_id);
                if [1, 10, 100].contains(&n) {
                    let mut owner_reads = Vec::new();
                    for _ in 0..5 {
                        let start = Instant::now();
                        black_box(
                            vink.load_author_publication_state(author(), work)
                                .await
                                .unwrap(),
                        );
                        owner_reads.push(start.elapsed().as_secs_f64() * 1000.);
                    }
                    let stored: (i64,i64)=sqlx::query_as("SELECT count(*),sum(pg_column_size(document))::bigint FROM revisions WHERE work_id=$1")
                        .bind(work.as_uuid()).fetch_one(&pool).await.unwrap();
                    sqlx::query("SELECT pg_stat_force_next_flush()")
                        .execute(&pool)
                        .await
                        .unwrap();
                    sqlx::query("SELECT pg_stat_clear_snapshot()")
                        .execute(&pool)
                        .await
                        .unwrap();
                    histories.push(json!({"revision_count":stored.0,"revision_document_column_bytes":stored.1,
                        "capture_ms":capture_ms,"capture_wal_bytes":capture_wal,"owner_state_read_ms":owner_reads,
                        "cumulative_relations":relations(&pool).await}));
                }
            }
            // Test-only public fixture, like dev_seed. No evaluator or production publication
            // policy is enabled. The revision was captured by the production owner above.
            let revision = first_revision.unwrap();
            sqlx::query("INSERT INTO publications(work_id,revision_id,generation,published_at) VALUES($1,$2,1,now())")
                .bind(work.as_uuid()).bind(revision.as_uuid()).execute(&pool).await.unwrap();
            let path = format!("/api/v1/works/{work}/publication");
            let start = Instant::now();
            let (status, _, public) = call(&app, "GET", &path, None, None, None).await;
            assert_eq!(status, StatusCode::OK);
            let public_ms = start.elapsed().as_secs_f64() * 1000.;
            let publication: vink_web::contract::Publication =
                serde_json::from_str(&public).unwrap();
            let reader_path =
                vink_public_url::Page::Work.href(&work.to_string(), Some(&publication.title));
            let envelope = Envelope::from_origin(
                PublicKey::Reader(work.to_string()),
                &Snapshot::Publication(publication),
                ORIGIN.into(),
                10_000,
            )
            .unwrap();
            let envelope_bytes = serde_json::to_vec(&envelope).unwrap().len();
            assert_eq!(
                envelope.encode().is_some(),
                envelope_bytes <= vink_web::public_persistence::MAX_RECORD_BYTES
            );
            let start = Instant::now();
            let (status, _, html) = call(&app, "GET", &reader_path, None, None, None).await;
            assert_eq!(status, StatusCode::OK);
            let ssr_ms = start.elapsed().as_secs_f64() * 1000.;
            let (_, _, ack) = call(
                &app,
                "PUT",
                &format!("/api/v1/drafts/{work}"),
                Some(dev_seed::SAMPLE_AUTHOR),
                Some(ORIGIN),
                Some(json!({"expected_version":1,"document":raw})),
            )
            .await;
            cases.push(json!({"case":name,"pure":pure,"initial_app_save_ms":initial_save_ms,"initial_wal_bytes":initial_wal,
                "app_load_ms":reads,"app_saves":saves,"explain":plans,"histories":histories,
                "publication_json_bytes":public.len(),"publication_router_ms":public_ms,"ssr_html_bytes":html.len(),
                "ssr_router_ms":ssr_ms,"cache_envelope_bytes":envelope_bytes,"cache_record_accepted":envelope.encode().is_some(),
                "stale_http_result":json(&ack)["error"]["code"]}));
            browser.push(json!({"case":name,"work_id":work.to_string(),"reader_path":reader_path,"document":doc}));
            fixtures.push((name, Document::parse(raw).unwrap().to_data()));
            // Write partial evidence after every case so an interrupted browser does not erase PG evidence.
            write_json(
                &out,
                "postgres.json",
                &json!({"source_sha":String::from_utf8_lossy(&source.stdout).trim(),
                "seed":corpus::SEED,"build_profile":"dev","samples":5,"environment":environment,
                "measurement_version":2,
                "save_boundary":"App validation + PgStore commit; input clone, baseline reset and exact readback excluded",
                "cache_state":"warm process/PG; baseline reset before every sample, no OS cache eviction",
                "cases":cases}),
            );
        }
    }
    write_json(
        &out,
        "compression.json",
        &compression_probe(&pool, &fixtures).await,
    );
    write_json(&out, "fixtures.json", &json!(browser));
    run_budget_browser(vink, root, out).await;
}

async fn run_budget_browser(vink: Vink<PgStore>, root: PathBuf, out: PathBuf) {
    if let Ok(chrome) = std::env::var("VINK_CHROME") {
        struct BudgetIdentity;
        impl IdentityResolver for BudgetIdentity {
            fn resolve<'a>(
                &'a self,
                _parts: &'a Parts,
                _peer: Option<SocketAddr>,
            ) -> ResolveFuture<'a> {
                Box::pin(std::future::ready(Resolution::Principal(author().unwrap())))
            }
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let origin = format!("http://{address}");
        let server_app = router(AppState::new(
            vink,
            Arc::new(BudgetIdentity),
            &origin,
            &root.join("target/site"),
        ));
        // SQLx tests use a current-thread runtime. Use a bounded multithread executor like the
        // App, so a large owner-state decode cannot block all unrelated HTTP requests in the
        // test harness merely because they share its one executor thread.
        let server_runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let task = server_runtime.spawn(async move {
            axum::serve(
                listener,
                server_app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .unwrap()
        });
        let state = out.join("browser-state.json");
        let result = tokio::task::spawn_blocking(move || {
            std::process::Command::new("node")
                .current_dir(root)
                .args([
                    "apps/vink-web/e2e/browser-smoke.mjs",
                    "--phase",
                    "document-budget",
                    "--base",
                    &origin,
                    "--chrome",
                    &chrome,
                    "--state",
                    state.to_str().unwrap(),
                ])
                .status()
                .unwrap()
        })
        .await
        .unwrap();
        task.abort();
        server_runtime.shutdown_background();
        assert!(
            result.success(),
            "browser benchmark failed; raw PG evidence retained"
        );
    } else {
        write_json(
            &out,
            "browser.json",
            &json!({"status":"NOT_RUN","reason":"set VINK_CHROME and build target/site first"}),
        );
    }
}

/// Reuses the existing document-budget browser phase without rerunning the #229 storage benchmark.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "opt-in browser: build site, VINK_CHROME, VINK_DOCUMENT_BUDGET_OUTPUT"]
async fn draft_http_budget_browser(pool: PgPool) {
    assert!(std::env::var("VINK_CHROME").is_ok(), "VINK_CHROME required");
    let out = PathBuf::from(
        std::env::var("VINK_DOCUMENT_BUDGET_OUTPUT").expect("output directory required"),
    );
    assert!(out.is_absolute());
    std::fs::create_dir_all(&out).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let vink = seeded(&pool).await;
    let mut fixtures = Vec::new();
    for (shape, size) in [
        ("vi_nfd", 30_000),
        ("poem_tabs", 200_000),
        ("tiny_blocks", 200_000),
    ] {
        let document = Document::parse(markdown_corpus(shape, size - 64))
            .unwrap()
            .to_data();
        let draft = crate::create_test_draft(&vink, author()).await.unwrap();
        let title = format!("[Mẫu #273] {shape}");
        let input = save(draft.work_id, 1, &title, document);
        let document = input.document.clone();
        vink.save_draft(author(), input).await.unwrap();
        let captured = vink
            .capture_snapshot(author(), draft.work_id, "budget-browser", 2, 1)
            .await
            .unwrap();
        // Same scratch-only public fixture as the #229 benchmark; no moderation policy enabled.
        sqlx::query("INSERT INTO publications(work_id,revision_id,generation,published_at) VALUES($1,$2,1,now())")
            .bind(draft.work_id.as_uuid()).bind(captured.revision_id.as_uuid()).execute(&pool).await.unwrap();
        fixtures.push(json!({"case":format!("{shape}-{size}"),"work_id":draft.work_id.to_string(),"document":document}));
    }
    write_json(&out, "fixtures.json", &json!(fixtures));
    run_budget_browser(vink, root, out).await;
}

/// #274: release guest Reader benchmark + native reading checks on representative & 200k corpus.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
#[ignore = "opt-in #274 release benchmark: build web --release, set VINK_CHROME and VINK_READER_BUDGET_OUTPUT"]
async fn reader_long_document_budget(pool: PgPool) {
    let allow_dev = std::env::var("VINK_ALLOW_DEV_BUDGET").as_deref() == Ok("1");
    assert!(
        !cfg!(debug_assertions) || allow_dev,
        "reader_long_document_budget requires --release (or explicit VINK_ALLOW_DEV_BUDGET=1)"
    );
    let build_profile = if cfg!(debug_assertions) {
        "dev"
    } else {
        "release"
    };
    let chrome = std::env::var("VINK_CHROME").expect("VINK_CHROME required");
    let out = PathBuf::from(
        std::env::var("VINK_READER_BUDGET_OUTPUT").expect("VINK_READER_BUDGET_OUTPUT required"),
    );
    assert!(out.is_absolute(), "output must be an absolute path");
    std::fs::create_dir_all(&out).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let wasm_path = root.join("target/site/pkg/vink_bg.wasm");
    assert!(
        wasm_path.is_file(),
        "missing built site bundle at {}; run `cargo xtask build web --release` first",
        wasm_path.display()
    );

    let vink = seeded(&pool).await;
    let app = app(&pool).await;

    let mut specs: Vec<(String, String, String, DocumentData)> = Vec::new();
    for (category, name) in [
        ("ordinary", "ordinary_poem"),
        ("ordinary", "ordinary_essay"),
        ("ordinary", "ordinary_long_story"),
        ("ordinary", "ordinary_markdown"),
        ("probe", "boundary_probe"),
    ] {
        let (title, doc) = corpus::ordinary_fixture(name);
        specs.push((category.into(), name.into(), title, doc));
    }
    for (shape, size) in [
        ("poem_tabs", 200_000),
        ("vi_nfd", 200_000),
        ("emoji", 200_000),
        ("escaping", 200_000),
        ("tiny_blocks", 50_000),
        ("tiny_blocks", 200_000),
    ] {
        let name = format!("{shape}-{size}");
        let title = format!("[Mẫu #274] {name}");
        let doc = corpus::corpus(shape, size - 64);
        specs.push(("stress".into(), name, title, doc));
    }

    let mut fixtures = Vec::new();
    for (idx, (category, name, title, raw)) in specs.into_iter().enumerate() {
        let work = crate::create_test_draft(&vink, author())
            .await
            .unwrap()
            .work_id;
        let header = if raw.format == "markdown" { "" } else { &title };
        let save_input = save(work, 1, header, raw);
        let doc = save_input.document.clone();
        vink.save_draft(author(), save_input).await.unwrap();
        let captured = vink
            .capture_snapshot(author(), work, &format!("reader-274-{idx:02}"), 2, 1)
            .await
            .unwrap();
        // Deterministic descending publication timestamps so all fixtures appear on `/` Explore.
        sqlx::query(
            "INSERT INTO publications(work_id, revision_id, generation, published_at)
             VALUES($1, $2, 1, now() - ($3 * interval '1 second'))",
        )
        .bind(work.as_uuid())
        .bind(captured.revision_id.as_uuid())
        .bind((idx as i32) + 1)
        .execute(&pool)
        .await
        .unwrap();

        // Measure pure in-process SSR handler time (5 samples) and verify conditional read ETag/304.
        let reader_api = format!("/api/v1/works/{work}/reader");
        let api_resp = exchange(&app, Request::get(&reader_api).body(Body::empty()).unwrap()).await;
        assert_eq!(
            api_resp.status(),
            StatusCode::OK,
            "{name}: reader API status"
        );
        let etag = api_resp
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .expect("published reader API ETag")
            .to_owned();
        let api_body_bytes = api_resp.into_body().collect().await.unwrap().to_bytes();
        let req_304 = Request::builder()
            .method("GET")
            .uri(&reader_api)
            .header(header::IF_NONE_MATCH, &etag)
            .body(Body::empty())
            .unwrap();
        let resp_304 = exchange(&app, req_304).await;
        assert_eq!(
            resp_304.status(),
            StatusCode::NOT_MODIFIED,
            "{name}: conditional read 304"
        );

        let projection: serde_json::Value = serde_json::from_slice(&api_body_bytes).unwrap();
        let ssr_path = vink_public_url::Page::Work.href(
            &work.to_string(),
            Some(projection["title"].as_str().unwrap()),
        );
        let mut ssr_samples_ms = Vec::with_capacity(5);
        let mut ssr_html_bytes = 0usize;
        for _ in 0..5 {
            let start = Instant::now();
            let (status, cache_control, html) =
                call(&app, "GET", &ssr_path, None, None, None).await;
            let elapsed = start.elapsed().as_secs_f64() * 1_000.0;
            assert_eq!(status, StatusCode::OK, "{name}: SSR status");
            assert_eq!(
                cache_control.as_deref(),
                Some("no-store"),
                "{name}: SSR Cache-Control no-store"
            );
            ssr_html_bytes = html.len();
            ssr_samples_ms.push(elapsed);
        }
        let expected_blocks = if doc.format == "default" {
            vink_web::document::paragraphs(&doc.source).len()
        } else {
            0
        };
        fixtures.push(json!({
            "case": name,
            "category": category,
            "work_id": work.to_string(),
            "reader_path": ssr_path,
            "revision_id": captured.revision_id.to_string(),
            "title": title,
            "document": doc,
            "expected_blocks": expected_blocks,
            "reader_api_bytes": api_body_bytes.len(),
            "reader_api_etag": etag,
            "in_process_ssr_ms": ssr_samples_ms,
            "in_process_ssr_html_bytes": ssr_html_bytes,
        }));
    }
    write_json(&out, "fixtures.json", &json!(fixtures));

    struct AnonymousIdentity;
    impl IdentityResolver for AnonymousIdentity {
        fn resolve<'a>(
            &'a self,
            _parts: &'a Parts,
            _peer: Option<SocketAddr>,
        ) -> ResolveFuture<'a> {
            Box::pin(std::future::ready(Resolution::Anonymous))
        }
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let origin = format!("http://{address}");
    let server_app = router(AppState::new(
        vink,
        Arc::new(AnonymousIdentity),
        &origin,
        &root.join("target/site"),
    ));
    let server_runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let task = server_runtime.spawn(async move {
        axum::serve(
            listener,
            server_app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap()
    });
    let state = out.join("browser-state.json");
    let result = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .current_dir(root)
            .args([
                "apps/vink-web/e2e/browser-smoke.mjs",
                "--phase",
                "reader-document-budget",
                "--build-profile",
                build_profile,
                "--base",
                &origin,
                "--chrome",
                &chrome,
                "--state",
                state.to_str().unwrap(),
            ])
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    task.abort();
    server_runtime.shutdown_background();
    assert!(
        result.success(),
        "reader-document-budget browser phase failed"
    );
}
