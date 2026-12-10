//! PUB-SUBMITTED-READ-01 (#1001) on real PostgreSQL: the author reads back exactly a revision
//! they submitted for review, from one owner-fenced read snapshot, and every refusal past
//! authentication is the same 404.

use axum::http::StatusCode;
use prost::Message as _;
use serde_json::json;
use uuid::Uuid;

use vink_app::http::proto::publication_pb;
use vink_app::http::wire::MEDIA_TYPE_PROTOBUF;

use super::*;

fn revision_path(work: impl std::fmt::Display, revision: impl std::fmt::Display) -> String {
    format!("/api/v1/works/{work}/revisions/{revision}")
}

async fn generation(app: &Router, work: Uuid) -> i64 {
    let (status, _, body) = call(
        app,
        "GET",
        &format!("/api/v1/works/{work}/publication/state"),
        Some(dev_seed::SAMPLE_AUTHOR),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    json(&body)["generation"].as_i64().unwrap()
}

async fn author_post(app: &Router, path: &str, body: Value) -> (StatusCode, String) {
    let (status, _, body) = call(
        app,
        "POST",
        path,
        Some(dev_seed::SAMPLE_AUTHOR),
        Some(ORIGIN),
        Some(body),
    )
    .await;
    (status, body)
}

async fn read(
    app: &Router,
    actor: Option<Uuid>,
    path: &str,
) -> (StatusCode, Option<String>, String) {
    call(app, "GET", path, actor, None, None).await
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn owner_reads_each_submitted_revision_exactly_and_nothing_else(pool: PgPool) {
    let app = app(&pool).await;
    let author = Some(dev_seed::SAMPLE_AUTHOR);
    let work = dev_seed::SAMPLE_WORK;
    let r1 = dev_seed::SAMPLE_REVISION;

    // The seeded public revision is submitted: same content and tags as the public read, and
    // exactly the six fields of QĐ-06.
    let (status, cache, body) = read(&app, author, &revision_path(work, r1)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    let r1_view = json(&body);
    let mut keys: Vec<_> = r1_view.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "created_at",
            "document",
            "revision_id",
            "tags",
            "title",
            "work_id"
        ]
    );
    let (_, _, public) = read(&app, None, &format!("/api/v1/works/{work}/publication")).await;
    let public = json(&public);
    assert_eq!(r1_view["work_id"], work.to_string());
    assert_eq!(r1_view["revision_id"], r1.to_string());
    for field in ["title", "document", "tags"] {
        assert_eq!(
            r1_view[field], public[field],
            "{field} follows /publication"
        );
    }
    let created_at: time::OffsetDateTime =
        sqlx::query_scalar("SELECT created_at FROM revisions WHERE id = $1")
            .bind(r1)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        time::OffsetDateTime::parse(
            r1_view["created_at"].as_str().unwrap(),
            &time::format_description::well_known::Rfc3339
        )
        .unwrap(),
        created_at
    );

    // A captured snapshot that was never submitted is not readable here.
    let (status, body) = author_post(
        &app,
        &format!("/api/v1/works/{work}/snapshots"),
        json!({"command_key": "snap-1001-r2", "expected_draft_version": 1, "expected_metadata_version": 1}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let r2 = json(&body)["revision_id"].as_str().unwrap().to_string();
    let (status, cache, unsubmitted) = read(&app, author, &revision_path(work, &r2)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{unsubmitted}");
    assert_eq!(cache.as_deref(), Some("no-store"));

    // Submitted (pending, while r1 stays public): readable; later draft edits, a privacy change
    // and the pointer leaving it change nothing.
    let (status, body) = author_post(
        &app,
        &format!("/api/v1/works/{work}/publication/request-public"),
        json!({"command_key": "pub-1001-r2", "revision_id": r2, "expected_generation": generation(&app, work).await}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, r2_before) = read(&app, author, &revision_path(work, &r2)).await;
    assert_eq!(status, StatusCode::OK, "{r2_before}");
    let (status, _, body) = call(
        &app,
        "PUT",
        &format!("/api/v1/drafts/{work}"),
        author,
        Some(ORIGIN),
        Some(json!({
            "expected_version": 1,
            "title": "Bản nháp đã sửa sau khi gửi",
            "document": {"format": "default", "source": "Một dòng mới hoàn toàn.\n"}
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        read(&app, author, &revision_path(work, &r2)).await.2,
        r2_before
    );
    let (status, body) = author_post(
        &app,
        &format!("/api/v1/works/{work}/publication/set-private"),
        json!({"command_key": "private-1001", "expected_generation": generation(&app, work).await}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        read(&app, author, &revision_path(work, &r2)).await.2,
        r2_before
    );
    let (status, _, body) = read(&app, author, &revision_path(work, r1)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "private audience, active lifecycle: {body}"
    );
    assert_eq!(json(&body), r1_view);

    // Both codecs carry the same revision.
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(revision_path(work, &r2))
                .header("x-test-principal", dev_seed::SAMPLE_AUTHOR.to_string())
                .header(header::ACCEPT, MEDIA_TYPE_PROTOBUF)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let pb = publication_pb::SubmittedRevision::decode(bytes).unwrap();
    let r2_json = json(&r2_before);
    assert_eq!(pb.work_id, work.to_string());
    assert_eq!(pb.revision_id, r2);
    assert_eq!(pb.title, r2_json["title"]);
    assert_eq!(pb.created_at_rfc3339, r2_json["created_at"]);
    let document = pb.document.unwrap();
    assert_eq!(document.source, r2_json["document"]["source"]);
    assert_eq!(pb.tags.len(), r2_json["tags"].as_array().unwrap().len());

    // Refusals: 401 without a session; one indistinguishable 404 for everything else.
    let (status, cache, _) = read(&app, None, &revision_path(work, r1)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(cache.as_deref(), Some("no-store"));
    let (status, body) = author_post(&app, "/api/v1/drafts", json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let other_work = json(&body)["work_id"].as_str().unwrap().to_string();
    let title = r1_view["title"].as_str().unwrap();
    for (actor, path) in [
        (Some(dev_seed::OTHER_PRINCIPAL), revision_path(work, r1)),
        (author, revision_path(&other_work, r1)),
        (author, revision_path(work, Uuid::now_v7())),
        (author, revision_path(work, "not-a-revision")),
        (author, revision_path("not-a-work", r1)),
    ] {
        let (status, cache, body) = read(&app, actor, &path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
        assert_eq!(cache.as_deref(), Some("no-store"), "{path}");
        assert_eq!(body, unsubmitted, "{path}: one refusal body");
        assert!(!body.contains(title), "{path}");
    }

    // An inactive lifecycle (author deletion) closes every revision.
    let (status, body) = author_post(
        &app,
        &format!("/api/v1/works/{work}/delete"),
        json!({"command_key": "delete-1001", "expected_generation": generation(&app, work).await}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for revision in [r1.to_string(), r2] {
        let (status, _, body) = read(&app, author, &revision_path(work, &revision)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{revision}");
        assert_eq!(body, unsubmitted);
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_deleted_account_reads_no_submitted_revision(pool: PgPool) {
    let app = app(&pool).await;
    let path = revision_path(dev_seed::SAMPLE_WORK, dev_seed::SAMPLE_REVISION);
    let (status, _, _) = read(&app, Some(dev_seed::SAMPLE_AUTHOR), &path).await;
    assert_eq!(status, StatusCode::OK);
    sqlx::query(
        "INSERT INTO principal_bindings (authority, subject_id, principal_id)
         VALUES ('fixture', 'submitted-revision', $1) ON CONFLICT DO NOTHING",
    )
    .bind(dev_seed::SAMPLE_AUTHOR)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO account_deletions (account_id, operation_id, accepted_at, principal_id)
         VALUES ($1, $2, now(), $3)",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .bind(dev_seed::SAMPLE_AUTHOR)
    .execute(&pool)
    .await
    .unwrap();
    let (status, cache, _) = read(&app, Some(dev_seed::SAMPLE_AUTHOR), &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(cache.as_deref(), Some("no-store"));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_markdown_revision_reads_through_the_stored_content_reader(pool: PgPool) {
    // The format-aware stored reader of `/publication`: a Markdown title is the projection of
    // its first H1, kept as submitted while the draft moves on.
    let vink = seeded(&pool).await;
    let app = app_router(&pool);
    let (status, body) = author_post(&app, "/api/v1/drafts", json!({"format": "markdown"})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let work = WorkId::parse(json(&body)["work_id"].as_str().unwrap()).unwrap();
    let text = "# Mưa trên *Việt* phố\n\nKhổ một,\ndòng hai.\n\n\nKhổ hai.\n";
    vink.save_draft(
        author(),
        SaveDraft {
            work_id: work,
            expected_version: 1,
            title: None,
            document: source("markdown", text),
        },
    )
    .await
    .unwrap();
    let (status, body) = author_post(
        &app,
        &format!("/api/v1/works/{work}/snapshots"),
        json!({"command_key": "snap-1001-md", "expected_draft_version": 2, "expected_metadata_version": 1}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let revision = json(&body)["revision_id"].as_str().unwrap().to_string();
    let (status, body) = author_post(
        &app,
        &format!("/api/v1/works/{work}/publication/request-public"),
        json!({"command_key": "pub-1001-md", "revision_id": revision, "expected_generation": generation(&app, work.as_uuid()).await}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = read(
        &app,
        Some(dev_seed::SAMPLE_AUTHOR),
        &revision_path(work, &revision),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let view = json(&body);
    assert_eq!(view["title"], "Mưa trên Việt phố");
    assert_eq!(
        view["document"],
        json!({"format": "markdown", "source": text})
    );
    assert_eq!(view["tags"], json!([]));
}
