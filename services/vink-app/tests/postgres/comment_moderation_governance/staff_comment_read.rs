//! `GET /staff/moderation/comments/{comment_id}` (#1350): who reads the text of a public or hidden
//! comment, and everything that must look exactly like an ID that never existed.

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
    let (work, _) = publish_work(pool, &vink, owner, "Bản công khai").await;
    Fixture {
        app,
        vink,
        owner,
        writer,
        admin,
        moderator,
        work,
    }
}

impl Fixture {
    async fn pending(&self) -> CommentId {
        self.vink
            .submit_comment(
                Some(PrincipalId::from_uuid(self.writer)),
                SubmitComment {
                    work_id: self.work,
                    target: None,
                    body_format: vink_app::domain::discussion::body::CommentFormat::Markdown,
                    body: BODY.into(),
                    command_key: key(),
                },
            )
            .await
            .unwrap()
            .comment_id
    }

    async fn approved(&self) -> CommentId {
        let comment = self.pending().await;
        let (status, _, body) =
            decide_http(&self.app, staff(self.admin), comment, 1, "approve", None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        comment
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

    let (status, body) = f.read_as(f.admin, "khong-phai-uuid").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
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
