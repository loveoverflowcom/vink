//! `GET /staff/moderation/comments/{comment_id}` (#1350): who reads the text of a public or hidden
//! comment, and everything that must look exactly like an ID that never existed.

use std::sync::{Arc, Mutex};

use prost::Message as _;
use tracing::instrument::WithSubscriber as _;
use tracing_subscriber::layer::SubscriberExt as _;
use vink_app::application::moderation::ModerationActionError;
use vink_app::http::proto::vink::staff::{
    common::v1 as staff_common_pb, moderation::v1 as staff_pb,
};
use vink_app::persistence::moderation::comment as staff_comment_store;

use super::*;

// Submitted with decomposed letters; the read must return whatever text was stored, unchanged.
const BODY: &str = "Kho\u{302}\u{309} cuối **rất** đẹp.\n\nMARKER-1350 đọc lại hai lần.";

struct Fixture {
    app: Router,
    vink: Vink<PgStore>,
    owner: Uuid,
    writer: Uuid,
    admin: Uuid,
    moderator: Uuid,
    work: WorkId,
    revision: Uuid,
}

/// The work author, the comment writer, an Admin and a Moderator are four people.
async fn fixture(pool: &PgPool) -> Fixture {
    let app = app(pool).await;
    let vink = seeded(pool).await;
    let owner = dev_seed::SAMPLE_AUTHOR;
    let writer = dev_seed::OTHER_PRINCIPAL;
    let (admin, moderator) = (Uuid::now_v7(), Uuid::now_v7());
    insert_principal(pool, admin, "Quản trị thử").await;
    insert_principal(pool, moderator, "Người duyệt thử").await;
    grant_admin(pool, admin).await;
    appoint(pool, moderator).await;
    let (work, revision) = publish_work(pool, &vink, owner, "Bản công khai").await;
    Fixture {
        app,
        vink,
        owner,
        writer,
        admin,
        moderator,
        work,
        revision,
    }
}

impl Fixture {
    async fn pending_target(&self, target: Option<CommentId>) -> CommentId {
        self.vink
            .submit_comment(
                Some(PrincipalId::from_uuid(self.writer)),
                SubmitComment {
                    work_id: self.work,
                    target,
                    body_format: vink_app::domain::discussion::body::CommentFormat::Markdown,
                    body: BODY.into(),
                    command_key: key(),
                },
            )
            .await
            .unwrap()
            .comment_id
    }

    async fn pending(&self) -> CommentId {
        self.pending_target(None).await
    }

    async fn approved_target(&self, target: Option<CommentId>) -> CommentId {
        let comment = self.pending_target(target).await;
        let (status, _, body) =
            decide_http(&self.app, staff(self.admin), comment, 1, "approve", None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        comment
    }

    async fn approved(&self) -> CommentId {
        self.approved_target(None).await
    }

    async fn hidden(&self) -> CommentId {
        let comment = self.approved().await;
        let (status, body) = self.act(comment, "hide", 2).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        comment
    }

    async fn act(&self, comment: CommentId, action: &str, version: i64) -> (StatusCode, Value) {
        post_moderation(
            &self.app,
            staff(self.admin),
            &format!("comments/{comment}/{action}"),
            json!({"expected_version":version,"reason":"Lý do thử nghiệm"}),
        )
        .await
    }

    async fn read_as(&self, actor: Uuid, comment: impl std::fmt::Display) -> (StatusCode, String) {
        let path = format!("/api/v1/staff/moderation/comments/{comment}");
        let (status, cache, body) = call(&self.app, "GET", &path, Some(actor), None, None).await;
        assert_eq!(cache.as_deref(), Some("no-store"));
        (status, body)
    }

    async fn read_proto_as(
        &self,
        actor: Uuid,
        comment: impl std::fmt::Display,
    ) -> (StatusCode, Vec<u8>) {
        let path = format!("/api/v1/staff/moderation/comments/{comment}");
        let request = Request::builder()
            .method("GET")
            .uri(&path)
            .header(header::ACCEPT, "application/protobuf")
            .header(
                header::COOKIE,
                format!("{STAFF_SESSION_COOKIE}=staff-{actor}"),
            )
            .body(Body::empty())
            .unwrap();
        let response = exchange(&self.app, request).await;
        let status = response.status();
        assert_eq!(
            response
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store"),
            "{path}"
        );
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("application/protobuf"),
            "{path}"
        );
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        (status, bytes)
    }

    async fn assert_missing(&self, comment: CommentId, why: &str) {
        let unknown = self.read_as(self.admin, Uuid::now_v7()).await;
        assert_eq!(unknown.0, StatusCode::NOT_FOUND);
        assert_eq!(self.read_as(self.admin, comment).await, unknown, "{why}");
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn an_admin_reads_public_and_hidden_text_with_the_version_to_decide_on(pool: PgPool) {
    let f = fixture(&pool).await;
    let comment = f.approved().await;
    let (status, body) = f.read_as(f.admin, comment).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let visible = json(&body);
    let stored: String = sqlx::query_scalar("SELECT body FROM comments WHERE id=$1")
        .bind(comment.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(stored.contains("**rất** đẹp.\n\nMARKER-1350"));
    assert_eq!(visible["body"], stored);
    assert_eq!(visible["body_format"], "markdown");
    assert_eq!(visible["state"], "visible");
    assert_eq!(visible["kind"], "root");
    assert_eq!(visible["version"], 2);
    assert_eq!(visible["work_id"], f.work.to_string());
    assert_eq!(visible["work_title"], "Bản công khai");
    assert_eq!(visible["work_author"]["principal_id"], f.owner.to_string());
    assert_eq!(visible["author"]["principal_id"], f.writer.to_string());

    // The version just read is the one `hide` and then `restore` accept.
    assert_eq!(f.act(comment, "hide", 2).await.0, StatusCode::OK);
    let hidden = json(&f.read_as(f.admin, comment).await.1);
    assert_eq!(
        (&hidden["state"], &hidden["version"], &hidden["body"]),
        (&json!("hidden"), &json!(3), &json!(stored))
    );
    let (first, second) = tokio::join!(f.act(comment, "restore", 3), f.act(comment, "restore", 3));
    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::CONFLICT],
        "{first:?} {second:?}"
    );
    let lost = if first.0 == StatusCode::OK {
        second
    } else {
        first
    };
    assert_eq!(lost.1["error"]["code"], "version_conflict");
    let restored = json(&f.read_as(f.admin, comment).await.1);
    assert_eq!(
        (&restored["state"], &restored["version"]),
        (&json!("visible"), &json!(4))
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn every_ineligible_comment_looks_like_an_unknown_id(pool: PgPool) {
    let f = fixture(&pool).await;
    f.assert_missing(f.pending().await, "pending").await;

    let rejected = f.pending().await;
    let (status, _, body) = decide_http(
        &f.app,
        staff(f.admin),
        rejected,
        1,
        "reject",
        Some("Lý do thử nghiệm"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    f.assert_missing(rejected, "rejected in the queue").await;

    let removed = f.approved().await;
    let (status, _, body) = decide_http(
        &f.app,
        staff(f.admin),
        removed,
        2,
        "remove",
        Some("Lý do thử nghiệm"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    f.assert_missing(removed, "removed by moderation").await;

    let withdrawn = f.hidden().await;
    f.vink
        .remove_own_comment(principal(f.writer), f.work, withdrawn)
        .await
        .unwrap();
    f.assert_missing(withdrawn, "removed by its writer").await;
    let (status, refused) = f.act(withdrawn, "restore", 4).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["error"]["code"], "comment_removed");

    let unknown = f.read_as(f.admin, Uuid::now_v7()).await;
    assert_eq!(unknown.0, StatusCode::NOT_FOUND);
    assert_eq!(
        f.read_as(f.admin, "khong-phai-uuid").await,
        unknown,
        "malformed comment_id"
    );

    // Recusal only applies once the comment itself is eligible; ineligible IDs stay 404.
    grant_admin(&pool, f.writer).await;
    grant_admin(&pool, f.owner).await;
    for related in [f.writer, f.owner] {
        for (ineligible, label) in [
            (rejected, "rejected"),
            (removed, "removed"),
            (withdrawn, "self-removed"),
        ] {
            assert_eq!(
                f.read_as(related, ineligible).await,
                unknown,
                "recused admin must see 404 for {label}"
            );
        }
    }
}

/// The permanent deletion fence alone, before any erasure of the text.
async fn retire(pool: &PgPool, principal: Uuid) {
    sqlx::query(
        "INSERT INTO principal_bindings (authority, subject_id, principal_id)
         VALUES ('fixture', $1::text, $1)",
    )
    .bind(principal)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO account_deletions (account_id, operation_id, accepted_at, principal_id)
         VALUES (gen_random_uuid(), gen_random_uuid(), now(), $1)",
    )
    .bind(principal)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_deleted_writer_ends_the_read(pool: PgPool) {
    let f = fixture(&pool).await;
    let comment = f.hidden().await;
    assert_eq!(f.read_as(f.admin, comment).await.0, StatusCode::OK);
    retire(&pool, f.writer).await;
    f.assert_missing(comment, "deleted writer").await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_deleted_work_author_ends_the_read(pool: PgPool) {
    let f = fixture(&pool).await;
    let comment = f.hidden().await;
    assert_eq!(f.read_as(f.admin, comment).await.0, StatusCode::OK);
    retire(&pool, f.owner).await;
    f.assert_missing(comment, "deleted work author").await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_private_work_ends_the_read(pool: PgPool) {
    let f = fixture(&pool).await;
    let comment = f.hidden().await;
    assert_eq!(f.read_as(f.admin, comment).await.0, StatusCode::OK);
    let generation: i64 =
        sqlx::query_scalar("SELECT generation FROM work_publications WHERE work_id=$1")
            .bind(f.work.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    f.vink
        .set_private(
            Some(PrincipalId::from_uuid(f.owner)),
            f.work,
            &key(),
            generation,
        )
        .await
        .unwrap();
    f.assert_missing(comment, "private work").await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_withdrawn_or_deleted_work_ends_the_read(pool: PgPool) {
    // 1. Moderation withdraws (unpublishes) the work.
    let f = fixture(&pool).await;
    let comment = f.hidden().await;
    assert_eq!(f.read_as(f.admin, comment).await.0, StatusCode::OK);
    let (pr_status, _, pr_body) = call(
        &f.app,
        "GET",
        &format!("/api/v1/staff/moderation/works/{}/post-review", f.work),
        Some(f.admin),
        None,
        None,
    )
    .await;
    assert_eq!(pr_status, StatusCode::OK, "{pr_body}");
    let post_review = json(&pr_body);
    let decision_version = post_review["expected_decision_version"].as_i64().unwrap();
    let (status, body) = post_moderation(
        &f.app,
        staff(f.admin),
        &format!("works/{}/unpublish", f.work),
        json!({
            "expected_revision_id": f.revision.to_string(),
            "expected_decision_version": decision_version,
            "reason": "Thu hồi để kiểm tra #1350"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    f.assert_missing(comment, "work withdrawn by moderation")
        .await;

    // 2. Author deletes a public work (tombstone): public discussion thread remains, but the work
    // is no longer readable so hidden-comment read must return 404.
    let (work2, _) = publish_work(&pool, &f.vink, f.owner, "Bản sắp xóa").await;
    let comment2 = f
        .vink
        .submit_comment(
            Some(PrincipalId::from_uuid(f.writer)),
            SubmitComment {
                work_id: work2,
                target: None,
                body_format: vink_app::domain::discussion::body::CommentFormat::Plain,
                body: BODY.into(),
                command_key: key(),
            },
        )
        .await
        .unwrap()
        .comment_id;
    let (status, _, body) = decide_http(&f.app, staff(f.admin), comment2, 1, "approve", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(f.act(comment2, "hide", 2).await.0, StatusCode::OK);
    assert_eq!(f.read_as(f.admin, comment2).await.0, StatusCode::OK);
    let generation: i64 =
        sqlx::query_scalar("SELECT generation FROM work_publications WHERE work_id=$1")
            .bind(work2.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    f.vink
        .delete_work(
            Some(PrincipalId::from_uuid(f.owner)),
            work2,
            &key(),
            generation,
        )
        .await
        .unwrap();
    f.assert_missing(comment2, "work deleted by author").await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_reply_under_a_hidden_root_matches_public_visibility(pool: PgPool) {
    let f = fixture(&pool).await;
    let root = f.approved().await;
    let reply = f.approved_target(Some(root)).await;

    // Hiding the root turns it into an anchor on the public page; approved replies remain visible.
    assert_eq!(f.act(root, "hide", 2).await.0, StatusCode::OK);
    let public = f
        .vink
        .store()
        .linked_public_comment(f.work, reply)
        .await
        .unwrap();
    assert!(
        public.is_some(),
        "approved reply under hidden root stays publicly visible"
    );

    let (status, body) = f.read_as(f.admin, reply).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let payload = json(&body);
    assert_eq!(payload["kind"], "reply");
    assert_eq!(payload["state"], "visible");
    assert_eq!(payload["version"], 2);

    // Hiding the reply itself removes it from the public page and flips Staff state to hidden.
    assert_eq!(f.act(reply, "hide", 2).await.0, StatusCode::OK);
    let public_after = f
        .vink
        .store()
        .linked_public_comment(f.work, reply)
        .await
        .unwrap();
    assert!(public_after.is_none());

    let (status, body) = f.read_as(f.admin, reply).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let payload = json(&body);
    assert_eq!(payload["kind"], "reply");
    assert_eq!(payload["state"], "hidden");
    assert_eq!(payload["version"], 3);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn protobuf_and_json_match_for_comments_and_refusals(pool: PgPool) {
    let f = fixture(&pool).await;
    let comment = f.hidden().await;

    let (j_status, j_body) = f.read_as(f.admin, comment).await;
    let (p_status, p_bytes) = f.read_proto_as(f.admin, comment).await;
    assert_eq!((j_status, p_status), (StatusCode::OK, StatusCode::OK));
    let j = json(&j_body);
    let pb = staff_pb::StaffComment::decode(p_bytes.as_slice()).unwrap();
    assert_eq!(pb.comment_id, j["comment_id"].as_str().unwrap());
    assert_eq!(pb.work_id, j["work_id"].as_str().unwrap());
    assert_eq!(pb.work_title, j["work_title"].as_str().unwrap());
    assert_eq!(pb.kind, j["kind"].as_str().unwrap());
    assert_eq!(pb.body_format, j["body_format"].as_str().unwrap());
    assert_eq!(pb.body, j["body"].as_str().unwrap());
    assert_eq!(pb.state, j["state"].as_str().unwrap());
    assert_eq!(pb.version, j["version"].as_i64().unwrap());
    assert_eq!(pb.created_at_rfc3339, j["created_at"].as_str().unwrap());
    let pb_author = pb.author.as_ref().unwrap();
    assert_eq!(
        pb_author.principal_id,
        j["author"]["principal_id"].as_str().unwrap()
    );
    assert_eq!(
        pb_author.display_name,
        j["author"]["display_name"].as_str().unwrap()
    );
    assert_eq!(
        pb_author.standing,
        j["author"]["standing"].as_str().unwrap()
    );
    let pb_work_author = pb.work_author.as_ref().unwrap();
    assert_eq!(
        pb_work_author.principal_id,
        j["work_author"]["principal_id"].as_str().unwrap()
    );

    // 404 Protobuf responses are byte-identical across unknown, malformed and ineligible IDs.
    let unknown_pb = f.read_proto_as(f.admin, Uuid::now_v7()).await;
    assert_eq!(unknown_pb.0, StatusCode::NOT_FOUND);
    assert_eq!(
        f.read_proto_as(f.admin, "khong-phai-uuid").await,
        unknown_pb
    );
    assert_eq!(
        f.read_proto_as(f.admin, f.pending().await).await,
        unknown_pb
    );
    let err_404 = staff_common_pb::ErrorEnvelope::decode(unknown_pb.1.as_slice())
        .unwrap()
        .error
        .unwrap();
    assert_eq!(err_404.code, "not_found");

    // 403 recused and 403 staff_ineligible decode to the exact Staff error codes.
    grant_admin(&pool, f.writer).await;
    let (status, bytes) = f.read_proto_as(f.writer, comment).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let recused = staff_common_pb::ErrorEnvelope::decode(bytes.as_slice())
        .unwrap()
        .error
        .unwrap();
    assert_eq!(recused.code, "moderator_recused");

    let (status, bytes) = f.read_proto_as(f.moderator, comment).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let ineligible = staff_common_pb::ErrorEnvelope::decode(bytes.as_slice())
        .unwrap()
        .error
        .unwrap();
    assert_eq!(ineligible.code, "staff_ineligible");
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn lost_seat_or_suspension_inside_snapshot_reports_staff_ineligible(pool: PgPool) {
    let f = fixture(&pool).await;
    let comment = f.hidden().await;

    // Simulates a seat revoked between StaffAdmin admission and read_snapshot.
    assert_eq!(
        staff_comment_store::staff_comment(&pool, PrincipalId::from_uuid(f.moderator), comment)
            .await
            .err(),
        Some(ModerationActionError::Forbidden("staff_ineligible"))
    );

    // Simulates an admin suspended between StaffAdmin admission and read_snapshot.
    sqlx::query(
        "INSERT INTO principal_suspensions (id, principal_id, reason)
         VALUES (gen_random_uuid(), $1, 'test suspension')",
    )
    .bind(f.admin)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        staff_comment_store::staff_comment(&pool, PrincipalId::from_uuid(f.admin), comment)
            .await
            .err(),
        Some(ModerationActionError::Forbidden("staff_ineligible"))
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn only_an_unrelated_admin_reads_and_the_text_stays_out_of_every_other_answer(pool: PgPool) {
    let f = fixture(&pool).await;
    let comment = f.hidden().await;

    // A Moderator without a seat is refused here, and Product has neither the route nor the text.
    let (status, body) = f.read_as(f.moderator, comment).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json(&body)["error"]["code"], "staff_ineligible");
    let product = format!("/api/v1/moderation/comments/{comment}");
    let (status, _, body) = call(&f.app, "GET", &product, Some(f.moderator), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(
        observed_version(&f.app, f.moderator, &format!("comments/{comment}")).await,
        json!({"expected_version":3})
    );

    for path in [
        format!("/api/v1/staff/moderation/comments/{comment}/post-review"),
        format!("/api/v1/staff/moderation/history/comments/{comment}"),
        "/api/v1/staff/moderation/comments".into(),
        "/api/v1/staff/system/audit".into(),
    ] {
        let (status, _, body) = call(&f.app, "GET", &path, Some(f.admin), None, None).await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        assert!(!body.contains("MARKER-1350"), "{path}");
    }

    for related in [f.writer, f.owner] {
        grant_admin(&pool, related).await;
        let (status, body) = f.read_as(related, comment).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(json(&body)["error"]["code"], "moderator_recused");
        assert!(!body.contains("MARKER-1350"));
    }

    // Losing the seat ends the next read of a page that is already open.
    let mut conn = pool.acquire().await.unwrap();
    remove_admin_seat(
        &mut conn,
        "operator-test",
        PrincipalId::from_uuid(f.admin),
        Some("test"),
    )
    .await
    .unwrap();
    let (status, body) = f.read_as(f.admin, comment).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json(&body)["error"]["code"], "staff_ineligible");
    assert!(!body.contains("MARKER-1350"));
}

/// Captures every tracing event and span attribute at DEBUG level while a future runs.
#[derive(Clone, Default)]
struct CapturedLogs(Arc<Mutex<Vec<String>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for CapturedLogs {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        struct Text(String);
        impl tracing::field::Visit for Text {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0.push_str(&format!(" {}={value:?}", field.name()));
            }
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                self.0.push_str(&format!(" {}={value}", field.name()));
            }
        }
        let mut text = Text(format!(
            "{} {}",
            event.metadata().level(),
            event.metadata().target()
        ));
        event.record(&mut text);
        self.0.lock().unwrap().push(text.0);
    }

    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _: &tracing::span::Id,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        struct Text(String);
        impl tracing::field::Visit for Text {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0.push_str(&format!(" {}={value:?}", field.name()));
            }
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                self.0.push_str(&format!(" {}={value}", field.name()));
            }
        }
        let mut text = Text(format!(
            "span {} {}",
            attrs.metadata().level(),
            attrs.metadata().name()
        ));
        attrs.record(&mut text);
        self.0.lock().unwrap().push(text.0);
    }
}

/// AC-05: reading a hidden comment, refusing it, or hitting 500/503 never writes the comment body
/// into DEBUG logs, traces, error envelopes or the Staff audit log.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn comment_text_never_reaches_debug_logs_traces_errors_or_audit(pool: PgPool) {
    let f = fixture(&pool).await;
    let visible = f.approved().await;
    let hidden = f.hidden().await;
    grant_admin(&pool, f.writer).await;

    let captured = CapturedLogs::default();
    let dispatch = tracing::Dispatch::new(
        tracing_subscriber::registry()
            .with(captured.clone())
            .with(tracing_subscriber::filter::LevelFilter::DEBUG),
    );

    async {
        // 1. Success reads (visible and hidden).
        assert_eq!(f.read_as(f.admin, visible).await.0, StatusCode::OK);
        assert_eq!(f.read_as(f.admin, hidden).await.0, StatusCode::OK);

        // 2. Refusals (404 unknown, 404 malformed, 403 recused, 403 staff_ineligible).
        for (actor, target, expected) in [
            (f.admin, Uuid::now_v7().to_string(), StatusCode::NOT_FOUND),
            (f.admin, "khong-phai-uuid".into(), StatusCode::NOT_FOUND),
            (f.writer, hidden.to_string(), StatusCode::FORBIDDEN),
            (f.moderator, hidden.to_string(), StatusCode::FORBIDDEN),
        ] {
            let (status, body) = f.read_as(actor, target).await;
            assert_eq!(status, expected, "{body}");
            assert!(!body.contains("MARKER-1350"), "refusal leaked body: {body}");
        }

        // 3. Server error 500 AFTER the row (including body) is loaded from PostgreSQL.
        sqlx::query("ALTER TABLE comments DROP CONSTRAINT comments_body_format_check")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE comments SET body_format = 'corrupt' WHERE id = $1")
            .bind(hidden.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        let (status, body) = f.read_as(f.admin, hidden).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
        assert_eq!(json(&body)["error"]["code"], "internal");
        assert!(
            !body.contains("MARKER-1350"),
            "500 body leaked text: {body}"
        );

        let (audit_status, _, audit_body) = call(
            &f.app,
            "GET",
            "/api/v1/staff/system/audit",
            Some(f.admin),
            None,
            None,
        )
        .await;
        assert_eq!(audit_status, StatusCode::OK, "{audit_body}");
        assert!(
            !audit_body.contains("MARKER-1350"),
            "audit leaked text: {audit_body}"
        );

        // 4. Server error 503 when PostgreSQL is unavailable (HTTP entrance and store directly).
        pool.close().await;
        let (status, body) = f.read_as(f.admin, visible).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        assert_eq!(json(&body)["error"]["code"], "dependency_unavailable");
        assert!(
            !body.contains("MARKER-1350"),
            "503 body leaked text: {body}"
        );
        assert_eq!(
            staff_comment_store::staff_comment(&pool, PrincipalId::from_uuid(f.admin), visible)
                .await
                .err(),
            Some(ModerationActionError::Unavailable)
        );
    }
    .with_subscriber(dispatch)
    .await;

    let lines = captured.0.lock().unwrap().clone();
    assert!(
        lines.iter().any(|line| line.contains("span DEBUG request")),
        "expected HTTP request trace span to be captured: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("stored data integrity error")
                && line.contains("source=discussion.rs:")),
        "expected 500 integrity error log to be captured: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("postgres unavailable")),
        "expected 503 postgres unavailable log to be captured: {lines:?}"
    );
    for line in &lines {
        assert!(
            !line.contains("MARKER-1350"),
            "comment text leaked into log/trace: {line}"
        );
    }
}
