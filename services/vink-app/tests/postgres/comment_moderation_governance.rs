//! Comment moderation governance integration and concurrency tests (`ADM-01`, `ADM-03`, `O-03`,
//! `MOD-09`..`MOD-15`). Exercises HTTP routes, `PgStore`, migration upgrade/backout, SQL schema
//! constraints and deterministic lock-order / revocation barrier tests against real PostgreSQL.

use vink_app::domain::moderation::authority::ReviewActor;

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::migrate::Migrator;
use time::{Duration as TimeDuration, OffsetDateTime};
use vink_app::application::discussion::{
    DiscussionError, ModerateComment, ModerationAction, OwnCommentsQuery, OwnStatus,
};
use vink_app::application::post_review::{
    RequestReview, ReviewAuthority, ReviewResult, ReviewWrite,
};
use vink_app::domain::discussion::admission::PostReviewFinding;
use vink_app::domain::discussion::lifecycle::{ModerationVersion, Review};
use vink_app::domain::discussion::moderation::GrantNote;
use vink_app::domain::discussion::outbox::{Completion, OutboxPolicy};
use vink_app::domain::discussion::post_review::CONSUMER as POST_REVIEW_CONSUMER;

use vink_app::domain::moderation::authority::{GrantScope, GrantSpec, Grantee, ReviewCapability};
use vink_app::persistence::MIGRATOR;
use vink_app::persistence::moderation::{
    add_admin_seat, create_moderation_grant, remove_admin_seat, set_group_membership,
};
use vink_app::persistence::outbox as queue;
use vink_app::persistence::post_review::OperatorPostReview;
use vink_worker::evaluation_worker::EvaluationWorker;

use super::*;

const COMMENT_GOVERNANCE_MIGRATION: i64 = 20_261_119_000_000;

/// A grant inserted after the directory locks must not become an unfenced fallback. Revoke it
/// while the decision waits: either the decision refuses, or it must wait and observe revocation.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_new_grant_cannot_bypass_the_in_flight_authority_fence(pool: PgPool) {
    let vink = Arc::new(seeded(&pool).await);
    let admin = Uuid::now_v7();
    let reviewer = Uuid::now_v7();
    insert_principal(&pool, admin, "Admin").await;
    insert_principal(&pool, reviewer, "Reviewer").await;
    grant_admin(&pool, admin).await;
    let expires_at: OffsetDateTime =
        sqlx::query_scalar("SELECT clock_timestamp() + interval '10 seconds'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let spec = GrantSpec {
        grantee: Grantee::Principal(PrincipalId::from_uuid(reviewer)),
        capability: ReviewCapability::Moderator,
        scope: GrantScope::Global,
        expires_at: Some(expires_at),
    };
    create_moderation_grant(
        &pool,
        PrincipalId::from_uuid(admin),
        spec,
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    let comment = post(&vink, other(), None, "A grant changes while waiting").await;
    let mut pauser = pool.begin().await.unwrap();
    let pauser_pid = backend_pid(&mut pauser).await;
    sqlx::query("SELECT id FROM comments WHERE id = $1 FOR UPDATE")
        .bind(comment.as_uuid())
        .execute(&mut *pauser)
        .await
        .unwrap();
    let mut deciding = {
        let vink = Arc::clone(&vink);
        tokio::spawn(async move {
            decide(
                &vink,
                principal(reviewer),
                comment,
                1,
                ModerationAction::Approve,
            )
            .await
        })
    };
    wait_blocked_by(&pool, pauser_pid).await;
    let new_grant = legacy_grant(&pool, reviewer, "comments", None, false).await;
    let mut revoking = pool.begin().await.unwrap();
    let revoke_pid = backend_pid(&mut revoking).await;
    sqlx::query("SELECT id FROM moderation_grants WHERE id = $1 FOR UPDATE")
        .bind(new_grant)
        .execute(&mut *revoking)
        .await
        .unwrap();
    sqlx::query("UPDATE moderation_grants SET revoked = true, revoked_at = now() WHERE id = $1")
        .bind(new_grant)
        .execute(&mut *revoking)
        .await
        .unwrap();
    // The original, locked grant admits the target before waiting, then expires. A grant
    // inserted meanwhile must not be used as an unlocked fallback, even if its revocation
    // only becomes visible after the decision has resumed.
    sqlx::query(
        "SELECT pg_sleep(GREATEST(EXTRACT(EPOCH FROM ($1::timestamptz - clock_timestamp())), 0)::double precision + 0.02)",
    )
    .bind(expires_at)
    .execute(&pool)
    .await
    .unwrap();
    pauser.rollback().await.unwrap();
    let result = tokio::select! {
        result = &mut deciding => {
            revoking.commit().await.unwrap();
            result.unwrap()
        },
        () = wait_blocked_by(&pool, revoke_pid) => {
            revoking.commit().await.unwrap();
            deciding.await.unwrap()
        },
    };
    assert_eq!(result, Err(DiscussionError::NotModerator));
    assert_eq!(review_of(&pool, comment).await, ("pending".into(), 1));
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM comment_moderation_decisions WHERE comment_id = $1",
    )
    .bind(comment.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audits, 0);
}

async fn insert_principal(pool: &PgPool, id: Uuid, name: &str) {
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, $2)")
        .bind(id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
}

async fn grant_admin(pool: &PgPool, id: Uuid) {
    let mut conn = pool.acquire().await.unwrap();
    add_admin_seat(
        &mut conn,
        "operator-test",
        PrincipalId::from_uuid(id),
        Some("test"),
    )
    .await
    .unwrap();
}

async fn post_on(
    vink: &Vink<PgStore>,
    actor_id: Uuid,
    work_id: WorkId,
    target: Option<CommentId>,
    body: &str,
) -> CommentId {
    let outcome = vink
        .submit_comment(
            Some(PrincipalId::from_uuid(actor_id)),
            SubmitComment {
                work_id,
                target,
                body_format: Default::default(),
                body: body.into(),
                command_key: key(),
            },
        )
        .await
        .unwrap();
    assert_eq!(outcome.status, OwnStatus::Pending);
    outcome.comment_id
}

async fn publish_work(
    pool: &PgPool,
    vink: &Vink<PgStore>,
    owner_id: Uuid,
    title: &str,
) -> (WorkId, Uuid) {
    let draft = crate::create_test_draft(vink, Some(PrincipalId::from_uuid(owner_id)))
        .await
        .unwrap();
    vink.save_draft(
        Some(PrincipalId::from_uuid(owner_id)),
        save(draft.work_id, 1, title, doc(&[&["Khổ thơ mở đầu."]])),
    )
    .await
    .unwrap();
    let snap = vink
        .capture_snapshot(
            Some(PrincipalId::from_uuid(owner_id)),
            draft.work_id,
            &key(),
            2,
            1,
        )
        .await
        .unwrap();
    vink.request_public(
        Some(PrincipalId::from_uuid(owner_id)),
        draft.work_id,
        &key(),
        snap.revision_id,
        1,
    )
    .await
    .unwrap();
    sqlx::query("UPDATE work_evaluation_jobs SET scenario = 'approve' WHERE work_id = $1")
        .bind(draft.work_id.as_uuid())
        .execute(pool)
        .await
        .unwrap();
    assert!(
        EvaluationWorker::run_once(pool, "test-worker")
            .await
            .unwrap()
    );
    (draft.work_id, snap.revision_id.as_uuid())
}

async fn legacy_grant(
    pool: &PgPool,
    actor: Uuid,
    capability: &str,
    work: Option<Uuid>,
    group: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO moderation_grants(id,grantee_kind,grantee_id,capability,scope_kind,scope_work_id,origin)
        VALUES($1,$2,$3,$4,$5,$6,'admin')").bind(id).bind(if group {"group"} else {"principal"})
        .bind(actor).bind(capability).bind(if work.is_some() {"work"} else {"global"}).bind(work)
        .execute(pool).await.unwrap();
    id
}

async fn revoke_grant_http(app: &Router, admin_id: Uuid, grant_id: Uuid) {
    let (status, _, body) = call(
        app,
        "POST",
        &format!("/api/v1/staff/moderation/grants/{grant_id}/revoke"),
        Some(admin_id),
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "revoke grant failed: {body}"
    );
}

async fn create_group_http(app: &Router, admin_id: Uuid, name: &str) -> Uuid {
    let (status, _, body) = call(
        app,
        "POST",
        "/api/v1/staff/moderation/groups",
        Some(admin_id),
        Some(ORIGIN),
        Some(json!({ "name": name })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create group failed: {body}");
    Uuid::parse_str(json(&body)["group_id"].as_str().unwrap()).unwrap()
}

async fn add_member_http(app: &Router, admin_id: Uuid, group_id: Uuid, member_id: Uuid) {
    let (status, _, body) = call(
        app,
        "POST",
        &format!("/api/v1/staff/moderation/groups/{group_id}/members"),
        Some(admin_id),
        Some(ORIGIN),
        Some(json!({ "principal_id": member_id.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "add member failed: {body}");
}

fn community(actor: Uuid) -> ReviewActor {
    ReviewActor::Moderator(PrincipalId::from_uuid(actor))
}

fn staff(actor: Uuid) -> ReviewActor {
    ReviewActor::Admin(PrincipalId::from_uuid(actor))
}

async fn get_queue_http(
    app: &Router,
    reviewer: ReviewActor,
    cursor: Option<&str>,
    limit: Option<u32>,
) -> (StatusCode, Option<String>, Value) {
    let actor_id = reviewer.principal().as_uuid();
    let surface = match reviewer {
        ReviewActor::Admin(_) => "/api/v1/staff",
        ReviewActor::Moderator(_) => "/api/v1",
    };
    let mut path = format!("{surface}/moderation/comments");
    let mut params = Vec::new();
    if let Some(c) = cursor {
        params.push(format!("cursor={c}"));
    }
    if let Some(l) = limit {
        params.push(format!("limit={l}"));
    }
    if !params.is_empty() {
        path.push('?');
        path.push_str(&params.join("&"));
    }
    let (status, cache, body) = call(app, "GET", &path, Some(actor_id), None, None).await;
    (status, cache, json(&body))
}

async fn decide_http(
    app: &Router,
    reviewer: ReviewActor,
    comment_id: CommentId,
    expected_version: i64,
    action: &str,
    reason: Option<&str>,
) -> (StatusCode, Option<String>, Value) {
    let actor_id = reviewer.principal().as_uuid();
    let surface = match reviewer {
        ReviewActor::Admin(_) => "/api/v1/staff",
        ReviewActor::Moderator(_) => "/api/v1",
    };
    let mut payload = json!({
        "expected_version": expected_version,
        "action": action,
    });
    if let Some(r) = reason {
        payload["reason"] = json!(r);
    }
    let (status, cache, body) = call(
        app,
        "POST",
        &format!("{surface}/moderation/comments/{comment_id}/decisions"),
        Some(actor_id),
        Some(ORIGIN),
        Some(payload),
    )
    .await;
    (status, cache, json(&body))
}

async fn decision_provenance(
    pool: &PgPool,
    comment_id: CommentId,
    version: i64,
) -> (String, Option<Uuid>, Option<Uuid>, Uuid, Option<String>) {
    sqlx::query_as(
        "SELECT authority_kind, grant_id, governance_grant_id, moderator_id, reason
           FROM comment_moderation_decisions
          WHERE comment_id = $1 AND version = $2",
    )
    .bind(comment_id.as_uuid())
    .bind(version)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Old grants are kept for provenance, including a complete pair of independent global grants.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn product_queues_and_writes_require_an_explicit_appointment(pool: PgPool) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let admin = Uuid::now_v7();
    insert_principal(&pool, admin, "Admin").await;
    grant_admin(&pool, admin).await;
    let group = create_group_http(&app, admin, "Nhóm cũ").await;
    let target = post(&vink, other(), None, "Một nhận xét").await;
    let open = format!(
        "/api/v1/moderation/works/{}/revisions/{}/cases",
        dev_seed::SAMPLE_WORK,
        dev_seed::SAMPLE_REVISION
    );
    for kind in ["admin", "inherited", "pair", "group", "work"] {
        let actor = if kind == "admin" {
            admin
        } else {
            let id = Uuid::now_v7();
            insert_principal(&pool, id, kind).await;
            id
        };
        match kind {
            "inherited" => {
                sqlx::query("INSERT INTO discussion_moderator_grants(id,principal_id,note) VALUES(gen_random_uuid(),$1,'legacy')").bind(actor).execute(&pool).await.unwrap();
            }
            "pair" => {
                for cap in ["works", "comments"] {
                    legacy_grant(&pool, actor, cap, None, false).await;
                }
            }
            "group" => {
                add_member_http(&app, admin, group, actor).await;
                legacy_grant(&pool, group, "comments", None, true).await;
            }
            "work" => {
                legacy_grant(&pool, actor, "works", Some(dev_seed::SAMPLE_WORK), false).await;
            }
            _ => {}
        }
        assert_eq!(
            get_queue_http(&app, community(actor), None, None).await.0,
            StatusCode::FORBIDDEN,
            "{kind}"
        );
        assert_eq!(
            decide_http(&app, community(actor), target, 1, "approve", None)
                .await
                .0,
            StatusCode::FORBIDDEN,
            "{kind}"
        );
        assert_eq!(
            call(
                &app,
                "GET",
                "/api/v1/moderation/works/queue",
                Some(actor),
                None,
                None
            )
            .await
            .0,
            StatusCode::FORBIDDEN,
            "{kind}"
        );
        assert_eq!(
            call(&app, "POST", &open, Some(actor), Some(ORIGIN), None)
                .await
                .0,
            StatusCode::FORBIDDEN,
            "{kind}"
        );
    }
    assert_eq!(review_of(&pool, target).await, ("pending".into(), 1));
    let mut decisions = Vec::new();
    for name in ["Moderator một", "Moderator hai"] {
        let actor = Uuid::now_v7();
        insert_principal(&pool, actor, name).await;
        let grant = appoint(&pool, actor).await;
        let comment = post(&vink, other(), None, name).await;
        assert_eq!(
            get_queue_http(&app, community(actor), None, None).await.0,
            StatusCode::OK
        );
        assert_eq!(
            call(
                &app,
                "GET",
                "/api/v1/moderation/works/queue",
                Some(actor),
                None,
                None
            )
            .await
            .0,
            StatusCode::OK
        );
        assert_eq!(
            decide_http(&app, community(actor), comment, 1, "approve", None)
                .await
                .0,
            StatusCode::OK
        );
        decisions.push((actor, grant, comment));
    }
    for (actor, grant, comment) in decisions {
        revoke_grant_http(&app, admin, grant).await;
        assert_eq!(
            decision_provenance(&pool, comment, 2).await,
            ("governance_grant".into(), None, Some(grant), actor, None)
        );
        assert_eq!(
            get_queue_http(&app, community(actor), None, None).await.0,
            StatusCode::FORBIDDEN
        );
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn admin_and_governance_moderators_recuse_from_own_comments_and_works(pool: PgPool) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let admin_id = Uuid::now_v7();
    let author_mod_id = Uuid::now_v7();
    let peer_id = Uuid::now_v7();
    for (id, name) in [
        (admin_id, "Admin kiêm tác giả"),
        (author_mod_id, "Moderator kiêm tác giả"),
        (peer_id, "Duyệt viên độc lập"),
    ] {
        insert_principal(&pool, id, name).await;
    }
    grant_admin(&pool, admin_id).await;
    appoint(&pool, author_mod_id).await;

    let (w_admin, _) = publish_work(&pool, &vink, admin_id, "Tác phẩm của Admin").await;
    let (moderated_author_work, _) =
        publish_work(&pool, &vink, author_mod_id, "Tác phẩm của Moderator").await;

    let admins_comment_on_sample = post(&vink, principal(admin_id), None, "Admin tự viết").await;
    let reader_on_admins_work = post_on(
        &vink,
        dev_seed::OTHER_PRINCIPAL,
        w_admin,
        None,
        "Độc giả ở bài Admin",
    )
    .await;
    let moderator_comment = post(&vink, principal(author_mod_id), None, "Moderator tự viết").await;
    let reader_on_moderator_work = post_on(
        &vink,
        dev_seed::OTHER_PRINCIPAL,
        moderated_author_work,
        None,
        "Độc giả ở bài Moderator",
    )
    .await;
    let neutral_comment = post(&vink, other(), None, "Bình luận trung lập").await;

    // Admin sees only moderator_comment, reader_on_moderator_work and neutral_comment (total = 3).
    let (st, _, q_admin) = get_queue_http(&app, staff(admin_id), None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(q_admin["pending_total"], 3);
    let admin_ids: Vec<&str> = q_admin["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["comment_id"].as_str().unwrap())
        .collect();
    assert!(!admin_ids.contains(&admins_comment_on_sample.to_string().as_str()));
    assert!(!admin_ids.contains(&reader_on_admins_work.to_string().as_str()));

    for mine in [admins_comment_on_sample, reader_on_admins_work] {
        let (st, _, body) = decide_http(&app, staff(admin_id), mine, 1, "approve", None).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "admin recuse on {mine}: {body}");
        assert_eq!(body["error"]["code"], "moderator_recused");
    }

    // Appointed moderator sees only admins_comment_on_sample, reader_on_admins_work, neutral (total = 3).
    let (st, _, moderator_queue) = get_queue_http(&app, community(author_mod_id), None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(moderator_queue["pending_total"], 3);
    for mine in [moderator_comment, reader_on_moderator_work] {
        let (st, _, body) =
            decide_http(&app, community(author_mod_id), mine, 1, "approve", None).await;
        assert_eq!(
            st,
            StatusCode::FORBIDDEN,
            "moderator recuse on {mine}: {body}"
        );
        assert_eq!(body["error"]["code"], "moderator_recused");
    }

    // The independent peer acquires both permissions only after explicit appointment.
    assert_eq!(
        get_queue_http(&app, community(peer_id), None, None).await.0,
        StatusCode::FORBIDDEN
    );
    appoint(&pool, peer_id).await;
    let (st, _, q_peer) = get_queue_http(&app, community(peer_id), None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(q_peer["pending_total"], 5);
    for c in [
        admins_comment_on_sample,
        reader_on_admins_work,
        moderator_comment,
        reader_on_moderator_work,
        neutral_comment,
    ] {
        let (st, _, _) = decide_http(&app, community(peer_id), c, 1, "approve", None).await;
        assert_eq!(st, StatusCode::OK);
    }
}

/// Paginate the whole-Vink queue after recusal and apply current visibility to titles.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn scoped_pagination_cursors_handle_interleaving_hidden_works_and_stale_cursors(
    pool: PgPool,
) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let admin_id = Uuid::now_v7();
    let mod_id = Uuid::now_v7();
    let author_other = Uuid::now_v7();
    for (id, name) in [
        (admin_id, "Admin"),
        (mod_id, "Mod phân trang"),
        (author_other, "Tác giả phụ"),
    ] {
        insert_principal(&pool, id, name).await;
    }
    grant_admin(&pool, admin_id).await;

    let w1 = sample_work();
    let (w2_disallowed, _) = publish_work(&pool, &vink, author_other, "Bài ngoài phạm vi").await;
    let (w3_hidden, _) = publish_work(&pool, &vink, author_other, "Bài sẽ tự ẩn").await;
    let (w4_withdrawn, w4_rev) =
        publish_work(&pool, &vink, author_other, "Bài sẽ bị gỡ duyệt").await;
    let (w5_mods_own, _) = publish_work(&pool, &vink, mod_id, "Bài của chính mod").await;

    // Interleave comments across eligible, disallowed and recused works.
    let c_w1_1 = post_on(&vink, dev_seed::OTHER_PRINCIPAL, w1, None, "E1").await;
    let _c_w2_a = post_on(&vink, mod_id, w2_disallowed, None, "D1").await;
    let _c_recused_author = post_on(&vink, mod_id, w1, None, "R1: mod viết").await;
    let c_w3 = post_on(
        &vink,
        dev_seed::OTHER_PRINCIPAL,
        w3_hidden,
        None,
        "E2: trước ẩn",
    )
    .await;
    let _c_recused_owner = post_on(
        &vink,
        dev_seed::OTHER_PRINCIPAL,
        w5_mods_own,
        None,
        "R2: bài mod",
    )
    .await;
    let c_w4 = post_on(
        &vink,
        dev_seed::OTHER_PRINCIPAL,
        w4_withdrawn,
        None,
        "E3: trước rút",
    )
    .await;
    let _c_w2_b = post_on(&vink, mod_id, w2_disallowed, None, "D2").await;
    let c_w1_2 = post_on(&vink, dev_seed::OTHER_PRINCIPAL, w1, None, "E4").await;

    // Hide w3 via author `set_private`, and review-withdraw w4 via moderation case reject.
    vink.set_private(principal(author_other), w3_hidden, &key(), 2)
        .await
        .unwrap();
    let (st, _, case_body) = call(
        &app,
        "POST",
        &format!("/api/v1/staff/moderation/works/{w4_withdrawn}/revisions/{w4_rev}/cases"),
        Some(admin_id),
        Some(ORIGIN),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "open case: {case_body}");
    let case_id = json(&case_body)["case_id"].as_str().unwrap().to_string();
    let (st, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/staff/moderation/works/cases/{case_id}/claim"),
        Some(admin_id),
        Some(ORIGIN),
        Some(json!({ "expected_version": 1 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "claim: {body}");
    let (st, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/staff/moderation/works/cases/{case_id}/conclude"),
        Some(admin_id),
        Some(ORIGIN),
        Some(json!({
            "expected_version": 2,
            "verdict": "rejected",
            "reason": "Vi phạm kiểm thử rút duyệt",
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "conclude: {body}");

    let g_w1 = appoint(&pool, mod_id).await;
    // Walk limit=2 across the 4 eligible comments: no underfilled pages, no trailing empty page.
    let (st, _, page1) = get_queue_http(&app, community(mod_id), None, Some(2)).await;
    assert_eq!(st, StatusCode::OK, "{page1}");
    assert_eq!(page1["pending_total"], 4);
    assert_eq!(page1["items"].as_array().unwrap().len(), 2);
    assert_eq!(page1["items"][0]["comment_id"], c_w1_1.to_string());
    assert_eq!(
        page1["items"][0]["work_title"],
        json!(dev_seed::SAMPLE_TITLE)
    );
    assert_eq!(page1["items"][1]["comment_id"], c_w3.to_string());
    assert_eq!(page1["items"][1]["work_title"], Value::Null);
    let cursor1 = page1["next_cursor"].as_str().unwrap().to_string();

    let (st, _, page2) = get_queue_http(&app, community(mod_id), Some(&cursor1), Some(2)).await;
    assert_eq!(st, StatusCode::OK, "{page2}");
    assert_eq!(page2["pending_total"], 4);
    assert_eq!(page2["items"].as_array().unwrap().len(), 2);
    assert_eq!(page2["items"][0]["comment_id"], c_w4.to_string());
    assert_eq!(page2["items"][0]["work_title"], Value::Null);
    assert_eq!(page2["items"][1]["comment_id"], c_w1_2.to_string());
    assert_eq!(page2["next_cursor"], Value::Null);

    // Pending comments submitted earlier on hidden / review-withdrawn works can still be moderated.
    assert_eq!(
        decide_http(&app, community(mod_id), c_w3, 1, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        decide_http(&app, community(mod_id), c_w4, 1, "approve", None)
            .await
            .0,
        StatusCode::OK
    );

    revoke_grant_http(&app, admin_id, g_w1).await;
    let (st, _, body) = get_queue_http(&app, community(mod_id), Some(&cursor1), Some(2)).await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "not_moderator");
}

/// SQL schema checks enforce valid provenance tuples, audit failures roll back comment updates
/// atomically, audit rows survive revocations, and migration upgrade/backout matches pre/post
/// state constraints.
#[sqlx::test(migrations = false)]
async fn schema_provenance_atomicity_history_and_upgrade_backout(pool: PgPool) {
    let previous = Migrator::with_migrations(
        MIGRATOR
            .migrations
            .iter()
            .filter(|m| m.version < COMMENT_GOVERNANCE_MIGRATION)
            .cloned()
            .collect(),
    );
    previous.run(&pool).await.unwrap();
    let vink = seeded(&pool).await;
    let legacy_mod = Uuid::now_v7();
    insert_principal(&pool, legacy_mod, "Legacy trước nâng cấp").await;
    let legacy_grant = Uuid::now_v7();
    sqlx::query("INSERT INTO discussion_moderator_grants(id,principal_id,note) VALUES($1,$2,'Trước nâng cấp')")
        .bind(legacy_grant).bind(legacy_mod).execute(&pool).await.unwrap();
    // This test isolates the governance upgrade/backout while submitting through today's writer.
    sqlx::raw_sql(include_str!(
        "../../migrations/20261206000000_comment_body_format.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    legacy_standing_fixture(&pool).await;
    legacy_publication_fixture(&pool).await;
    let legacy_comment = post(&vink, other(), None, "Duyệt trước nâng cấp").await;
    sqlx::query("UPDATE comments SET review = 'approved', moderation_version = 2 WHERE id = $1")
        .bind(legacy_comment.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO comment_moderation_decisions
                (comment_id, version, action, moderator_id, grant_id, reason)
         VALUES ($1, 2, 'approve', $2, $3, NULL)",
    )
    .bind(legacy_comment.as_uuid())
    .bind(legacy_mod)
    .bind(legacy_grant)
    .execute(&pool)
    .await
    .unwrap();

    // Upgrade to 20261119000000: old row is preserved with authority_kind = 'legacy_grant'.
    let report = upgrade_before_cutover(&pool).await;
    assert_eq!(
        report.applied,
        vec![
            COMMENT_GOVERNANCE_MIGRATION,
            20261120000000,
            20261121000000,
            20261121120000,
            20261121120100
        ]
    );
    assert_eq!(
        decision_provenance(&pool, legacy_comment, 2).await,
        (
            "legacy_grant".into(),
            Some(legacy_grant),
            None,
            legacy_mod,
            None
        )
    );

    // Pre-activation backout succeeds when only legacy decisions exist, and re-migrates cleanly.
    let down_sql = include_str!(
        "../../migrations-rollback/20261119000000_comment_moderation_governance.down.sql"
    );
    sqlx::raw_sql(down_sql).execute(&pool).await.unwrap();
    let migrated = upgrade_before_cutover(&pool).await;
    assert_eq!(migrated.applied, vec![COMMENT_GOVERNANCE_MIGRATION]);

    sqlx::raw_sql(include_str!(
        "../../migrations/20261221000000_product_moderation_projection.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../migrations/20261223000000_post_moderation.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    // Governance provenance constraints reject every invalid/contradictory provenance combination.
    let app = app(&pool).await;
    let admin_id = Uuid::now_v7();
    let gov_mod = Uuid::now_v7();
    insert_principal(&pool, admin_id, "Admin schema").await;
    insert_principal(&pool, gov_mod, "Gov schema").await;
    grant_admin(&pool, admin_id).await;
    let gov_grant = appoint(&pool, gov_mod).await;
    let work_grant = self::legacy_grant(&pool, gov_mod, "works", None, false).await;

    let bad_c = post(&vink, other(), None, "Kiểm ràng buộc SQL").await;
    let shape = "comment_moderation_decisions_provenance_required";
    let authority = "comment_moderation_decisions_authority_matches";
    for (kind, actor, legacy, governance, expected) in [
        ("admin", admin_id, Some(legacy_grant), None, shape),
        ("admin", admin_id, None, Some(gov_grant), shape),
        ("governance_grant", gov_mod, None, None, shape),
        (
            "governance_grant",
            gov_mod,
            Some(legacy_grant),
            Some(gov_grant),
            shape,
        ),
        ("legacy_grant", gov_mod, None, Some(gov_grant), shape),
        ("legacy_grant", gov_mod, Some(legacy_grant), None, authority),
        (
            "governance_grant",
            admin_id,
            None,
            Some(gov_grant),
            authority,
        ),
        (
            "governance_grant",
            gov_mod,
            None,
            Some(work_grant),
            authority,
        ),
        ("admin", gov_mod, None, None, authority),
    ] {
        let err = sqlx::query(
            "INSERT INTO comment_moderation_decisions
                     (comment_id, version, action, moderator_id, authority_kind, grant_id, governance_grant_id)
             VALUES ($1, 8, 'approve', $2, $3, $4, $5)",
        )
        .bind(bad_c.as_uuid())
        .bind(actor)
        .bind(kind)
        .bind(legacy)
        .bind(governance)
        .execute(&pool)
        .await
        .unwrap_err();
        assert_eq!(constraint(err), expected);
    }

    // Audit insert failure rolls back the comment state update atomically.
    sqlx::raw_sql(
        "CREATE FUNCTION fail_comment_audit() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'fault audit insert'; END; $$;
         CREATE TRIGGER inject_fail_audit
           BEFORE INSERT ON comment_moderation_decisions
           FOR EACH ROW EXECUTE FUNCTION fail_comment_audit();",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (st, _, _) = decide_http(&app, community(gov_mod), bad_c, 1, "approve", None).await;
    assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(review_of(&pool, bad_c).await, ("pending".into(), 1));
    sqlx::raw_sql(
        "DROP TRIGGER inject_fail_audit ON comment_moderation_decisions;
         DROP FUNCTION fail_comment_audit();",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Commit real governance + admin decisions; history survives revocation/seat removal, and
    // down migration refuses to drop the column once non-legacy provenance exists.
    assert_eq!(
        decide_http(&app, community(gov_mod), bad_c, 1, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        decide_http(&app, staff(admin_id), bad_c, 2, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    revoke_grant_http(&app, admin_id, gov_grant).await;
    {
        let mut conn = pool.acquire().await.unwrap();
        remove_admin_seat(&mut conn, "op", PrincipalId::from_uuid(admin_id), None)
            .await
            .unwrap();
    }
    assert_eq!(
        decision_provenance(&pool, bad_c, 2).await,
        (
            "governance_grant".into(),
            None,
            Some(gov_grant),
            gov_mod,
            None
        )
    );
    assert_eq!(
        decision_provenance(&pool, bad_c, 3).await,
        ("admin".into(), None, None, admin_id, None)
    );
    let mut conn = pool.acquire().await.unwrap();
    let refused = sqlx::raw_sql(down_sql)
        .execute(&mut *conn)
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("roll forward"), "{refused}");
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
    assert_eq!(
        decision_provenance(&pool, bad_c, 2).await.2,
        Some(gov_grant)
    );
}

/// Human reaffirmation advances version cleanly, post-review worker never overrides a newer human
/// governance decision, and public/own overlays reflect decisions accurately (`rejection_reason`
/// reaches only the writer).
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn reaffirmation_post_review_and_public_overlay_behave_honestly(pool: PgPool) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let admin_id = Uuid::now_v7();
    let mod_id = Uuid::now_v7();
    insert_principal(&pool, admin_id, "Admin").await;
    insert_principal(&pool, mod_id, "Mod PR").await;
    grant_admin(&pool, admin_id).await;
    appoint(&pool, mod_id).await;

    let c_app = post(&vink, other(), None, "Duyệt rồi tái xác nhận").await;
    let c_rej = post(&vink, other(), None, "Sẽ bị từ chối").await;

    // Approve -> Reaffirm approve increments version 1 -> 2 -> 3.
    let (st, _, res1) = decide_http(&app, community(mod_id), c_app, 1, "approve", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(res1["version"], 2);
    let (st, _, res2) = decide_http(&app, community(mod_id), c_app, 2, "approve", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(res2["review"], "approved");
    assert_eq!(res2["version"], 3);

    // Enqueue operator post-review at observed version 3, then supersede with newer human reject
    // before post-review worker finishes: worker records `superseded` and does not overwrite.
    let ReviewWrite::Accepted(ticket) = vink
        .request_review(
            ReviewAuthority::operator(),
            true,
            &RequestReview {
                key: Uuid::now_v7(),
                comment: c_app,
                expected: ModerationVersion::new(3).unwrap(),
                note: GrantNote::parse("Operator kiểm lại").unwrap(),
            },
        )
        .await
        .unwrap()
    else {
        panic!("expected post-review ticket");
    };
    vink.record_review_result(
        ReviewAuthority::operator(),
        &ReviewResult {
            ticket,
            key: Uuid::now_v7(),
            finding: PostReviewFinding::Flagged,
            note: GrantNote::parse("Flagged bởi operator").unwrap(),
        },
    )
    .await
    .unwrap();
    let (st, _, res3) = decide_http(
        &app,
        staff(admin_id),
        c_app,
        3,
        "reject",
        Some("Quyết định người mới hơn"),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(res3["version"], 4);

    let mut batch = queue::claim(&pool, &[POST_REVIEW_CONSUMER], 2, OutboxPolicy::DEFAULT)
        .await
        .unwrap();
    for claimed in &batch.claimed {
        if claimed.event.comment_id == c_app.as_uuid() {
            let done = queue::complete(
                &pool,
                claimed,
                &OperatorPostReview,
                OutboxPolicy::DEFAULT,
                0,
            )
            .await
            .unwrap();
            assert!(matches!(done, Completion::Succeed { .. }));
        }
    }
    let outcome: (String, i64, i64) = sqlx::query_as(
        "SELECT outcome, observed_version, resulting_version
           FROM comment_post_review_receipts WHERE ticket_id = $1",
    )
    .bind(ticket)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(outcome, ("superseded".into(), 4, 4));
    assert_eq!(review_of(&pool, c_app).await, ("rejected".into(), 4));

    // The legacy reject on a public version now owns a hide binding (#797).
    // An ordinary approval cannot restore it. Reversing a prepublication rejection
    // still works with its current version and the same public/own overlay rules.
    let (st, _, blocked) = decide_http(&app, community(mod_id), c_app, 4, "approve", None).await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert_eq!(blocked["error"]["code"], "comment_hidden_by_moderation");
    let ordinary = post(&vink, other(), None, "Bản tiền kiểm được duyệt lại").await;
    let (st, _, _) =
        decide_http(&app, community(mod_id), ordinary, 1, "reject", Some(REASON)).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _, again) = decide_http(&app, community(mod_id), ordinary, 2, "approve", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(again["version"], 3);
    let (st, _, _) = decide_http(&app, community(mod_id), c_rej, 1, "reject", Some(REASON)).await;
    assert_eq!(st, StatusCode::OK);

    let (_, _, pub_body) = call(
        &app,
        "GET",
        &format!("/api/v1/works/{}/discussion/public", sample_work()),
        None,
        None,
        None,
    )
    .await;
    assert!(!pub_body.contains("Duyệt rồi tái xác nhận"));
    assert!(pub_body.contains("Bản tiền kiểm được duyệt lại"));
    assert!(!pub_body.contains("Sẽ bị từ chối"));
    assert!(!pub_body.contains(REASON));

    let own = vink
        .own_comments(
            other(),
            sample_work(),
            &OwnCommentsQuery {
                cursor: None,
                limit: None,
                ids: Some(c_rej.to_string()),
            },
        )
        .await
        .unwrap();
    assert_eq!(own.items[0].status, OwnStatus::Rejected);
    assert_eq!(own.items[0].rejection_reason.as_deref(), Some(REASON));

    let other_me = vink
        .own_comments(
            principal(mod_id),
            sample_work(),
            &OwnCommentsQuery {
                cursor: None,
                limit: None,
                ids: Some(c_rej.to_string()),
            },
        )
        .await
        .unwrap();
    assert!(other_me.items.is_empty());

    // Writer own removal remains terminal and blocks late moderator decisions (`409 comment_removed`).
    let c_rm = post(&vink, other(), None, "Sắp tự gỡ").await;
    vink.remove_own_comment(other(), sample_work(), c_rm)
        .await
        .unwrap();
    let (st, _, body) = decide_http(&app, community(mod_id), c_rm, 2, "approve", None).await;
    assert_eq!(st, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"]["code"], "comment_removed");
    let _ = batch.claimed.drain(..);
}

/// Verify revocation, standing, expiry and Staff seat changes at the decision boundary.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn concurrent_revocations_membership_seat_expiry_and_self_admin_races(pool: PgPool) {
    let vink = Arc::new(seeded(&pool).await);
    let admin_mod = Uuid::now_v7();
    let solo_mod = Uuid::now_v7();
    insert_principal(&pool, admin_mod, "Admin tự thu hồi").await;
    insert_principal(&pool, solo_mod, "Duyệt độc lập").await;
    grant_admin(&pool, admin_mod).await;

    let now = OffsetDateTime::now_utc();
    // A concurrent decision observes the committed revocation.
    let revoke_only_g = create_moderation_grant(
        &pool,
        PrincipalId::from_uuid(admin_mod),
        GrantSpec {
            grantee: Grantee::Principal(PrincipalId::from_uuid(solo_mod)),
            capability: ReviewCapability::Moderator,
            scope: GrantScope::Global,
            expires_at: None,
        },
        now,
    )
    .await
    .unwrap();
    let c1 = post(&vink, other(), None, "Race 1: revoke trước").await;
    let mut revoking = pool.begin().await.unwrap();
    let rev_pid = backend_pid(&mut revoking).await;
    sqlx::query("UPDATE moderation_grants SET revoked = true, revoked_at = now() WHERE id = $1")
        .bind(revoke_only_g.as_uuid())
        .execute(&mut *revoking)
        .await
        .unwrap();
    let deciding = {
        let vink = Arc::clone(&vink);
        tokio::spawn(async move {
            vink.moderate_comment(
                principal(solo_mod).map(ReviewActor::Moderator),
                ModerateComment {
                    comment_id: c1,
                    expected_version: 1,
                    action: ModerationAction::Approve,
                    reason: None,
                },
            )
            .await
        })
    };
    wait_blocked_by(&pool, rev_pid).await;
    revoking.commit().await.unwrap();
    assert_eq!(deciding.await.unwrap(), Err(DiscussionError::NotModerator));

    // A membership change cannot revoke an explicit appointment, even for a seated moderator.
    let group = vink_app::persistence::moderation::create_moderation_group(
        &pool,
        PrincipalId::from_uuid(admin_mod),
        "Lịch sử",
        now,
    )
    .await
    .unwrap();
    let pid = PrincipalId::from_uuid(admin_mod);
    appoint(&pool, admin_mod).await;
    set_group_membership(&pool, pid, group, pid, true, now)
        .await
        .unwrap();
    set_group_membership(&pool, pid, group, pid, false, now)
        .await
        .unwrap();
    assert!(
        decide(
            &vink,
            principal(admin_mod),
            c1,
            1,
            ModerationAction::Approve
        )
        .await
        .is_ok()
    );

    let temp_admin = Uuid::now_v7();
    insert_principal(&pool, temp_admin, "Admin tạm").await;
    grant_admin(&pool, temp_admin).await;
    let c4_pause = post(&vink, other(), None, "Race 4a: admin giữ hàng").await;
    let mut pauser_admin = pool.begin().await.unwrap();
    let pauser_admin_pid = backend_pid(&mut pauser_admin).await;
    sqlx::query("SELECT 1 FROM comments WHERE id = $1 FOR UPDATE")
        .bind(c4_pause.as_uuid())
        .execute(&mut *pauser_admin)
        .await
        .unwrap();
    let deciding_admin = {
        let vink = Arc::clone(&vink);
        tokio::spawn(async move {
            vink.moderate_comment(
                principal(temp_admin).map(ReviewActor::Admin),
                ModerateComment {
                    comment_id: c4_pause,
                    expected_version: 1,
                    action: ModerationAction::Approve,
                    reason: None,
                },
            )
            .await
        })
    };
    wait_blocked_by(&pool, pauser_admin_pid).await;
    let rm_seat_task = {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut conn = pool.acquire().await.unwrap();
            remove_admin_seat(&mut conn, "op", PrincipalId::from_uuid(temp_admin), None).await
        })
    };
    wait_blocked(&pool, 2).await;
    pauser_admin.rollback().await.unwrap();
    assert_eq!(
        deciding_admin.await.unwrap().unwrap().review(),
        Review::Approved
    );
    assert!(rm_seat_task.await.unwrap().unwrap());

    grant_admin(&pool, temp_admin).await;
    let c4 = post(&vink, other(), None, "Race 4b: mất ghế admin").await;
    let mut del_seat = pool.begin().await.unwrap();
    let del_seat_pid = backend_pid(&mut del_seat).await;
    sqlx::query("DELETE FROM moderation_admin_seats WHERE principal_id = $1")
        .bind(temp_admin)
        .execute(&mut *del_seat)
        .await
        .unwrap();
    let deciding = {
        let vink = Arc::clone(&vink);
        tokio::spawn(async move {
            vink.moderate_comment(
                principal(temp_admin).map(ReviewActor::Admin),
                ModerateComment {
                    comment_id: c4,
                    expected_version: 1,
                    action: ModerationAction::Approve,
                    reason: None,
                },
            )
            .await
        })
    };
    wait_blocked_by(&pool, del_seat_pid).await;
    del_seat.commit().await.unwrap();
    assert_eq!(deciding.await.unwrap(), Err(DiscussionError::NotModerator));

    // 4. Expiry advancing WHILE `moderate_comment` waits on `comments FOR UPDATE`: post-lock
    //    clock recheck refuses the decision after expiry.
    let db_now: OffsetDateTime = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let exp = db_now + TimeDuration::milliseconds(800);
    let _g_expiring = create_moderation_grant(
        &pool,
        PrincipalId::from_uuid(admin_mod),
        GrantSpec {
            grantee: Grantee::Principal(PrincipalId::from_uuid(solo_mod)),
            capability: ReviewCapability::Moderator,
            scope: GrantScope::Global,
            expires_at: Some(exp),
        },
        db_now - TimeDuration::seconds(1),
    )
    .await
    .unwrap();
    let mut pauser = pool.begin().await.unwrap();
    let pauser_pid = backend_pid(&mut pauser).await;
    sqlx::query("SELECT 1 FROM comments WHERE id = $1 FOR UPDATE")
        .bind(c4.as_uuid())
        .execute(&mut *pauser)
        .await
        .unwrap();
    let deciding = {
        let vink = Arc::clone(&vink);
        tokio::spawn(async move {
            vink.moderate_comment(
                principal(solo_mod).map(ReviewActor::Moderator),
                ModerateComment {
                    comment_id: c4,
                    expected_version: 1,
                    action: ModerationAction::Approve,
                    reason: None,
                },
            )
            .await
        })
    };
    wait_blocked_by(&pool, pauser_pid).await;
    loop {
        let passed: bool = sqlx::query_scalar("SELECT clock_timestamp() >= $1")
            .bind(exp)
            .fetch_one(&pool)
            .await
            .unwrap();
        if passed {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    pauser.rollback().await.unwrap();
    assert_eq!(deciding.await.unwrap(), Err(DiscussionError::NotModerator));

    // An explicit renewal of the expired appointment allows subsequent decisions.
    assert!(
        vink_app::persistence::renew_moderator(
            &pool,
            PrincipalId::from_uuid(solo_mod),
            &GrantNote::parse("Gia hạn").unwrap(),
            None
        )
        .await
        .unwrap()
        .is_some()
    );

    // 5. Concurrent `moderate_comment` vs writer `remove_own_comment` and vs `PostReview`: 0 deadlocks.
    let c5 = post(&vink, other(), None, "Race 5: đồng thời gỡ & hậu kiểm").await;
    let (res_mod, res_rm) = tokio::join!(
        vink.moderate_comment(
            principal(solo_mod).map(ReviewActor::Moderator),
            ModerateComment {
                comment_id: c5,
                expected_version: 1,
                action: ModerationAction::Approve,
                reason: None,
            },
        ),
        vink.remove_own_comment(other(), sample_work(), c5),
    );
    assert!(res_rm.is_ok(), "writer removal race: {res_rm:?}");
    assert!(
        matches!(res_mod, Ok(_) | Err(DiscussionError::Removed)),
        "moderation race: {res_mod:?}"
    );

    let c6 = post(
        &vink,
        other(),
        None,
        "Race 6: đồng thời với post-review worker",
    )
    .await;
    assert_eq!(
        vink.moderate_comment(
            principal(solo_mod).map(ReviewActor::Moderator),
            ModerateComment {
                comment_id: c6,
                expected_version: 1,
                action: ModerationAction::Approve,
                reason: None,
            },
        )
        .await
        .unwrap()
        .review(),
        Review::Approved
    );
    let ReviewWrite::Accepted(ticket) = vink
        .request_review(
            ReviewAuthority::operator(),
            true,
            &RequestReview {
                key: Uuid::now_v7(),
                comment: c6,
                expected: ModerationVersion::new(2).unwrap(),
                note: GrantNote::parse("Kiểm race worker").unwrap(),
            },
        )
        .await
        .unwrap()
    else {
        panic!("expected post-review ticket");
    };
    vink.record_review_result(
        ReviewAuthority::operator(),
        &ReviewResult {
            ticket,
            key: Uuid::now_v7(),
            finding: PostReviewFinding::Flagged,
            note: GrantNote::parse("Flagged").unwrap(),
        },
    )
    .await
    .unwrap();
    let mut pr_batch = queue::claim(&pool, &[POST_REVIEW_CONSUMER], 5, OutboxPolicy::DEFAULT)
        .await
        .unwrap();
    let claimed = pr_batch
        .claimed
        .drain(..)
        .find(|c| c.event.comment_id == c6.as_uuid())
        .expect("claimed c6 delivery");
    let (res_human, res_worker) = tokio::join!(
        vink.moderate_comment(
            principal(solo_mod).map(ReviewActor::Moderator),
            ModerateComment {
                comment_id: c6,
                expected_version: 2,
                action: ModerationAction::Approve,
                reason: None,
            },
        ),
        queue::complete(
            &pool,
            &claimed,
            &OperatorPostReview,
            OutboxPolicy::DEFAULT,
            0
        ),
    );
    // Either contender may acquire the comment first. A worker hold advances version 2 → 3,
    // so a human carrying version 2 must then conflict; a human first supersedes the ticket.
    // Require the matching durable state, receipt and audit, never accept an arbitrary error.
    let (review, outcome, observed, audits) = match res_human {
        Ok(state) => {
            assert_eq!(state.review(), Review::Approved);
            assert_eq!(state.version().get(), 3);
            ("approved", "superseded", 3_i64, 2_i64)
        }
        Err(DiscussionError::ModerationConflict { current: 3 }) => ("pending", "held", 2, 1),
        other => panic!("human race: {other:?}"),
    };
    assert!(
        matches!(
            res_worker,
            Ok(Completion::Succeed {
                already_applied: false
            })
        ),
        "worker race: {res_worker:?}"
    );
    let final_state: (String, i64, Option<String>) =
        sqlx::query_as("SELECT review, moderation_version, removal FROM comments WHERE id = $1")
            .bind(c6.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(final_state, (review.into(), 3, None));
    let receipt: (String, i64, i64) = sqlx::query_as(
        "SELECT outcome, observed_version, resulting_version
           FROM comment_post_review_receipts WHERE ticket_id = $1",
    )
    .bind(ticket)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(receipt, (outcome.into(), observed, 3));
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM comment_moderation_decisions WHERE comment_id = $1",
    )
    .bind(c6.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, audits);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_seat_added_during_product_review_requires_a_staff_request(pool: PgPool) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let admin = Uuid::now_v7();
    let reviewer = Uuid::now_v7();
    insert_principal(&pool, admin, "Quản trị viên").await;
    insert_principal(&pool, reviewer, "Người duyệt").await;
    grant_admin(&pool, admin).await;
    let grant = appoint(&pool, reviewer).await;
    let comment = post(&vink, other(), None, "Chờ kiểm duyệt").await;

    let mut barrier = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut barrier).await;
    sqlx::query("SELECT id FROM comments WHERE id = $1 FOR UPDATE")
        .bind(comment.as_uuid())
        .execute(&mut *barrier)
        .await
        .unwrap();
    let deciding = tokio::spawn({
        let app = app.clone();
        async move { decide_http(&app, community(reviewer), comment, 1, "approve", None).await }
    });
    wait_blocked_by(&pool, blocker).await;
    grant_admin(&pool, reviewer).await;
    barrier.commit().await.unwrap();

    assert_eq!(deciding.await.unwrap().0, StatusCode::OK);
    assert_eq!(
        decision_provenance(&pool, comment, 2).await,
        ("governance_grant".into(), None, Some(grant), reviewer, None)
    );
    assert_eq!(
        decide_http(&app, staff(reviewer), comment, 2, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        decision_provenance(&pool, comment, 3).await,
        ("admin".into(), None, None, reviewer, None)
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn governance_revocation_can_wait_on_the_admin_without_blocking_a_case_grant_fk(
    pool: PgPool,
) {
    let app = app(&pool).await;
    let admin = Uuid::now_v7();
    insert_principal(&pool, admin, "Quản trị viên").await;
    grant_admin(&pool, admin).await;
    let grant = appoint(&pool, admin).await;

    let mut case_write = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut case_write).await;
    sqlx::query("SELECT id FROM principals WHERE id = $1 FOR UPDATE")
        .bind(admin)
        .execute(&mut *case_write)
        .await
        .unwrap();
    let revoking = tokio::spawn(async move { revoke_grant_http(&app, admin, grant).await });
    wait_blocked_by(&pool, blocker).await;
    // A work-case write already holding its principal/case locks takes this same lock through
    // claimed_basis_grant_id_fkey (or concluded_basis_grant_id_fkey).
    sqlx::query("SET LOCAL lock_timeout = '2s'")
        .execute(&mut *case_write)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM moderation_grants WHERE id = $1 FOR KEY SHARE")
        .bind(grant)
        .execute(&mut *case_write)
        .await
        .unwrap();
    case_write.commit().await.unwrap();
    revoking.await.unwrap();
}

async fn post_moderation(
    app: &Router,
    reviewer: ReviewActor,
    path: &str,
    payload: Value,
) -> (StatusCode, Value) {
    let prefix = match reviewer {
        ReviewActor::Moderator(_) => "/api/v1",
        ReviewActor::Admin(_) => "/api/v1/staff",
    };
    let (status, cache, body) = call(
        app,
        "POST",
        &format!("{prefix}/moderation/{path}"),
        Some(reviewer.principal().as_uuid()),
        Some(ORIGIN),
        Some(payload),
    )
    .await;
    assert_eq!(cache.as_deref(), Some("no-store"));
    (status, json(&body))
}

async fn observed_version(app: &Router, actor: Uuid, path: &str) -> Value {
    let (status, cache, body) = call(
        app,
        "GET",
        &format!("/api/v1/moderation/{path}/post-review"),
        Some(actor),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    json(&body)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn post_moderation_cas_and_visibility_through_both_surfaces(pool: PgPool) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let moderator = Uuid::now_v7();
    insert_principal(&pool, moderator, "Người hậu kiểm thử").await;
    let grant = appoint(&pool, moderator).await;
    let owner = dev_seed::SAMPLE_AUTHOR;
    let admin = dev_seed::OTHER_PRINCIPAL;
    grant_admin(&pool, admin).await;
    vink_app::persistence::notification::set_activation(&pool, true, "Kiểm outbox hậu kiểm")
        .await
        .unwrap();
    let (work, revision) = publish_work(&pool, &vink, owner, "Phiên bản công khai").await;
    let comment = post_on(&vink, owner, work, None, "Chữ đã duyệt").await;
    let (status, _, _) = decide_http(&app, community(moderator), comment, 1, "approve", None).await;
    assert_eq!(status, StatusCode::OK);
    let hide = format!("comments/{comment}/hide");
    let restore = format!("comments/{comment}/restore");
    let reason = "Lý do thử nghiệm";
    let mut cmd = observed_version(&app, moderator, &format!("comments/{comment}")).await;
    assert_eq!(cmd, json!({"expected_version":2}));
    cmd["reason"] = json!(reason);
    assert_eq!(
        post_moderation(&app, community(admin), &hide, cmd.clone())
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post_moderation(
            &app,
            community(moderator),
            &hide,
            json!({"expected_version":2})
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    grant_admin(&pool, owner).await;
    let recused = post_moderation(&app, staff(owner), &hide, cmd.clone()).await;
    assert_eq!(recused.0, StatusCode::FORBIDDEN);
    assert_eq!(recused.1["error"]["code"], "moderator_recused");
    let (first, second) = tokio::join!(
        post_moderation(&app, community(moderator), &hide, cmd.clone()),
        post_moderation(&app, staff(admin), &hide, cmd)
    );
    assert!(
        [first.0, second.0].contains(&StatusCode::OK),
        "{first:?} {second:?}"
    );
    assert!([first.0, second.0].contains(&StatusCode::CONFLICT));
    let persisted: (String, Option<Uuid>, i64) = sqlx::query_as("SELECT authority_kind, governance_grant_id, version FROM comment_moderation_decisions WHERE comment_id=$1 AND action='hide'")
        .bind(comment.as_uuid()).fetch_one(&pool).await.unwrap();
    assert_eq!(persisted.2, 3);
    if first.0 == StatusCode::OK {
        assert_eq!(persisted.1, Some(grant));
    } else {
        assert_eq!(persisted.0, "admin");
    }
    let request = json!({"expected_version":3,"reason":reason});
    assert_eq!(
        decide_http(&app, staff(admin), comment, 3, "approve", None)
            .await
            .0,
        StatusCode::CONFLICT
    );
    // Synthetic edit on the scratch row: a matching version alone cannot restore other text.
    sqlx::query("UPDATE comments SET body='Đã sửa' WHERE id=$1")
        .bind(comment.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        post_moderation(&app, staff(admin), &restore, request.clone())
            .await
            .1["error"]["code"],
        "hidden_approval_changed"
    );
    let ordinary = post_on(&vink, owner, work, None, "Gỡ bởi tác giả").await;
    vink.remove_own_comment(principal(owner), work, ordinary)
        .await
        .unwrap();
    assert_eq!(
        post_moderation(
            &app,
            staff(admin),
            &format!("comments/{ordinary}/restore"),
            json!({"expected_version":2,"reason":reason})
        )
        .await
        .1["error"]["code"],
        "comment_removed"
    );
    let author_hidden = post_on(&vink, owner, work, None, "Tác giả gỡ sau hậu kiểm").await;
    assert_eq!(
        decide_http(
            &app,
            community(moderator),
            author_hidden,
            1,
            "approve",
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        post_moderation(
            &app,
            community(moderator),
            &format!("comments/{author_hidden}/hide"),
            json!({"expected_version":2,"reason":reason})
        )
        .await
        .0,
        StatusCode::OK
    );
    vink.remove_own_comment(principal(owner), work, author_hidden)
        .await
        .unwrap();
    let gone = post_moderation(
        &app,
        staff(admin),
        &format!("comments/{author_hidden}/restore"),
        json!({"expected_version":4,"reason":reason}),
    )
    .await;
    assert_eq!(gone.0, StatusCode::CONFLICT);
    assert_eq!(gone.1["error"]["code"], "comment_removed");
    let mut command = observed_version(&app, moderator, &format!("works/{work}")).await;
    assert_eq!(command["expected_revision_id"], revision.to_string());
    assert_eq!(command.as_object().unwrap().len(), 2);
    let version = command["expected_decision_version"].as_i64().unwrap();
    command["reason"] = json!(reason);
    let withdraw = format!("works/{work}/unpublish");
    let denied = post_moderation(&app, staff(owner), &withdraw, command.clone()).await;
    assert_eq!(denied.1["error"]["code"], "moderator_recused");
    let mut stale = command.clone();
    stale["expected_revision_id"] = json!(Uuid::now_v7());
    assert_eq!(
        post_moderation(&app, staff(admin), &withdraw, stale)
            .await
            .0,
        StatusCode::CONFLICT
    );
    let mut wrong_decision = command.clone();
    wrong_decision["expected_decision_version"] = json!(version + 1);
    assert_eq!(
        post_moderation(&app, community(moderator), &withdraw, wrong_decision)
            .await
            .0,
        StatusCode::CONFLICT
    );
    // A refused outbox insert rolls back the case, history and pointer in the same transaction.
    sqlx::raw_sql(
        "ALTER TABLE notification_events ADD CONSTRAINT test_797_outbox
        CHECK (event_type <> 'work.moderation.decided') NOT VALID",
    )
    .execute(&pool)
    .await
    .unwrap();
    let failed = post_moderation(&app, staff(admin), &withdraw, command.clone()).await;
    assert!(failed.0.is_server_error(), "{failed:?}");
    assert_eq!(
        observed_version(&app, moderator, &format!("works/{work}")).await["expected_decision_version"],
        version
    );
    sqlx::raw_sql("ALTER TABLE notification_events DROP CONSTRAINT test_797_outbox")
        .execute(&pool)
        .await
        .unwrap();
    let (a, b) = tokio::join!(
        post_moderation(&app, staff(admin), &withdraw, command.clone()),
        post_moderation(&app, community(moderator), &withdraw, command)
    );
    assert!([a.0, b.0].contains(&StatusCode::OK), "{a:?} {b:?}");
    assert!([a.0, b.0].contains(&StatusCode::CONFLICT));
    let (_, _, body) = call(
        &app,
        "GET",
        &format!("/api/v1/works/{work}/reader"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(json(&body)["status"], "review_withdrawn", "{body}");
    assert!(json(&body).get("document").is_none());
    assert_eq!(
        post_moderation(&app, staff(admin), &restore, request)
            .await
            .1["error"]["code"],
        "work_not_public"
    );
    for (event, kind, id) in [
        ("work.moderation.decided", "revision_id", revision),
        (
            "comment.moderation.adverse",
            "comment_id",
            comment.as_uuid(),
        ),
    ] {
        let envelopes: Vec<String> = sqlx::query_scalar("SELECT e.envelope FROM notification_events e
            JOIN notification_deliveries d ON d.event_id=e.id WHERE e.event_type=$1 AND e.envelope::jsonb->'target'->>$2=$3
              AND e.envelope::jsonb->>'semantic_kind'='rejected'")
            .bind(event).bind(kind).bind(id.to_string()).fetch_all(&pool).await.unwrap();
        assert_eq!(envelopes.len(), 1, "{event}: {envelopes:?}");
        let envelope = json(&envelopes[0]);
        assert_eq!(envelope["recipients"], json!([owner]));
        assert_eq!(envelope["actor_id"], Value::Null);
    }
    let history: (String, String, String) = sqlx::query_as("SELECT r.title, h.reason, h.moderation FROM revisions r JOIN work_revision_decision_history h ON h.revision_id=r.id WHERE r.id=$1 AND h.decision_version=$2 AND h.case_id IS NOT NULL")
        .bind(revision).bind(version+1).fetch_one(&pool).await.unwrap();
    assert_eq!(
        history,
        (
            "Phiên bản công khai".into(),
            reason.into(),
            "rejected".into()
        )
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn post_moderation_upgrade_backout_and_actor_budget(pool: PgPool) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let writer = dev_seed::SAMPLE_AUTHOR;
    let reviewer = dev_seed::OTHER_PRINCIPAL;
    grant_admin(&pool, reviewer).await;
    let comment = post(&vink, principal(writer), None, "Bản ẩn cũ").await;
    assert_eq!(
        decide_http(
            &app,
            staff(reviewer),
            comment,
            1,
            "remove",
            Some("gỡ theo cơ chế cũ")
        )
        .await
        .0,
        StatusCode::OK
    );
    const DOWN: &str =
        include_str!("../../migrations-rollback/20261223000000_post_moderation.down.sql");
    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    let path = format!("comments/{comment}/restore");
    assert_eq!(
        post_moderation(
            &app,
            staff(reviewer),
            &path,
            json!({"expected_version":2,"reason":"đối chiếu"})
        )
        .await
        .1["error"]["code"],
        "comment_removed"
    );
    let visible = post(&vink, principal(writer), None, "Đã duyệt").await;
    assert_eq!(
        decide_http(&app, staff(reviewer), visible, 1, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        post_moderation(
            &app,
            staff(reviewer),
            &format!("comments/{visible}/hide"),
            json!({"expected_version":2,"reason":"ẩn thử"})
        )
        .await
        .0,
        StatusCode::OK
    );
    let mut conn = pool.acquire().await.unwrap();
    assert!(sqlx::raw_sql(DOWN).execute(&mut *conn).await.is_err());
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM comment_moderation_decisions WHERE action='hide'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
    let visible_legacy = post(&vink, principal(writer), None, "Bài kiểm hạn mức gỡ cũ").await;
    assert_eq!(
        decide_http(&app, staff(reviewer), visible_legacy, 1, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    // Pin both adjacent windows so the HTTP assertion is stable at a minute boundary.
    sqlx::query("INSERT INTO auth_rate_limits(bucket,network_key,window_start,window_seconds,hits)
        SELECT 'moderation.post_review',sha256(uuid_send($1)),to_timestamp(floor(extract(epoch FROM now())/60)*60)+n*interval '1 minute',60,30 FROM generate_series(0,1) n
        ON CONFLICT (bucket,network_key,window_start) DO UPDATE SET hits=30")
        .bind(reviewer).execute(&pool).await.unwrap();
    assert_eq!(
        decide_http(
            &app,
            staff(reviewer),
            visible_legacy,
            2,
            "remove",
            Some("Kiểm hạn mức")
        )
        .await
        .0,
        StatusCode::TOO_MANY_REQUESTS
    );
    let remains: bool=sqlx::query_scalar("SELECT review='approved' AND removal IS NULL AND moderation_version=2 FROM comments WHERE id=$1")
        .bind(visible_legacy.as_uuid()).fetch_one(&pool).await.unwrap();
    assert!(remains);
    assert_eq!(
        post_moderation(
            &app,
            staff(reviewer),
            &path,
            json!({"expected_version":2,"reason":"kiểm hạn mức"})
        )
        .await
        .0,
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn post_moderation_in_flight_revocation_preserves_both_targets(pool: PgPool) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let actor = Uuid::now_v7();
    insert_principal(&pool, actor, "Người duyệt bị thu hồi").await;
    let grant = appoint(&pool, actor).await;
    let (work, revision) =
        publish_work(&pool, &vink, dev_seed::SAMPLE_AUTHOR, "Kiểm khóa giao dịch").await;
    let id = post_on(
        &vink,
        dev_seed::OTHER_PRINCIPAL,
        work,
        None,
        "Còn công khai",
    )
    .await;
    assert_eq!(
        decide_http(&app, community(actor), id, 1, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    let version: i64 = sqlx::query_scalar(
        "SELECT decision_version FROM work_revision_moderation WHERE revision_id=$1",
    )
    .bind(revision)
    .fetch_one(&pool)
    .await
    .unwrap();
    let hidden = post_on(
        &vink,
        dev_seed::OTHER_PRINCIPAL,
        work,
        None,
        "Chờ khôi phục",
    )
    .await;
    assert_eq!(
        decide_http(&app, community(actor), hidden, 1, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        post_moderation(
            &app,
            community(actor),
            &format!("comments/{hidden}/hide"),
            json!({"expected_version":2,"reason":"Ẩn thử"})
        )
        .await
        .0,
        StatusCode::OK
    );
    let history = post_review_history(&pool, hidden).await;
    let mut revoking = pool.begin().await.unwrap();
    let blocker = backend_pid(&mut revoking).await;
    sqlx::query("UPDATE moderation_grants SET revoked=true,revoked_at=now() WHERE id=$1")
        .bind(grant)
        .execute(&mut *revoking)
        .await
        .unwrap();
    let hide = {
        let app = app.clone();
        tokio::spawn(async move {
            post_moderation(
                &app,
                community(actor),
                &format!("comments/{id}/hide"),
                json!({"expected_version":2,"reason":"kiểm quyền"}),
            )
            .await
        })
    };
    wait_blocked_by(&pool, blocker).await;
    let withdraw = {
        let app = app.clone();
        tokio::spawn(async move {
            post_moderation(&app,community(actor),&format!("works/{work}/unpublish"),json!({"expected_revision_id":revision,"expected_decision_version":version,"reason":"kiểm quyền"})).await
        })
    };
    let restore = {
        let app = app.clone();
        tokio::spawn(async move {
            post_moderation(
                &app,
                community(actor),
                &format!("comments/{hidden}/restore"),
                json!({"expected_version":3,"reason":"Kiểm thu hồi quyền"}),
            )
            .await
        })
    };
    wait_blocked(&pool, 3).await;
    revoking.commit().await.unwrap();
    assert_eq!(hide.await.unwrap().0, StatusCode::FORBIDDEN);
    assert_eq!(withdraw.await.unwrap().0, StatusCode::FORBIDDEN);
    assert_eq!(restore.await.unwrap().0, StatusCode::FORBIDDEN);
    assert_eq!(post_review_history(&pool, hidden).await, history);
    let intact:bool=sqlx::query_scalar("SELECT EXISTS (SELECT FROM readable_work_publications WHERE work_id=$1 AND revision_id=$2)
        AND EXISTS(SELECT FROM comments WHERE id=$3 AND review='approved' AND moderation_version=2)
        AND NOT EXISTS(SELECT FROM comment_moderation_decisions WHERE comment_id=$3 AND action='hide')")
        .bind(work.as_uuid()).bind(revision).bind(id.as_uuid()).fetch_one(&pool).await.unwrap();
    assert!(intact);
}

async fn post_review_history(pool: &PgPool, comment: CommentId) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT to_jsonb(d) FROM comment_moderation_decisions d
        WHERE comment_id=$1 ORDER BY version",
    )
    .bind(comment.as_uuid())
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn post_moderation_restore_appends_history_and_atomically_restores_visibility(pool: PgPool) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let first = Uuid::now_v7();
    let peer = Uuid::now_v7();
    let admin = Uuid::now_v7();
    for id in [first, peer, admin] {
        insert_principal(&pool, id, "Người duyệt thử").await;
    }
    let first_grant = appoint(&pool, first).await;
    let peer_grant = appoint(&pool, peer).await;
    grant_admin(&pool, admin).await;
    let writer = dev_seed::OTHER_PRINCIPAL;
    let owner = dev_seed::SAMPLE_AUTHOR;
    grant_admin(&pool, owner).await;
    appoint(&pool, writer).await;
    let text = "Nhận xét tổng hợp được khôi phục.";
    let work = sample_work();
    let id = post_on(&vink, writer, work, None, text).await;
    vink_app::persistence::notification::set_activation(&pool, true, "Kiểm outbox khôi phục")
        .await
        .unwrap();
    assert_eq!(
        decide_http(&app, community(first), id, 1, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    let hide = format!("comments/{id}/hide");
    let restore = format!("comments/{id}/restore");
    let command = |version, reason| json!({"expected_version":version, "reason":reason});
    let why_hide = "Ẩn để hậu kiểm";
    let why_restore = "Đã đối chiếu bản đã duyệt";
    let hidden = post_moderation(&app, community(first), &hide, command(2, why_hide)).await;
    assert_eq!(hidden.0, StatusCode::OK, "{hidden:?}");
    let original = post_review_history(&pool, id).await;
    assert_eq!(original.len(), 2);
    assert_eq!(original[1]["action"], "hide");
    assert_eq!(original[1]["reason"], why_hide);
    assert_eq!(original[1]["moderator_id"], first.to_string());
    assert_eq!(original[1]["governance_grant_id"], first_grant.to_string());
    assert!(original[1]["decided_at"].is_string());
    for actor in [community(writer), staff(owner)] {
        let result = post_moderation(&app, actor, &restore, command(3, why_restore)).await;
        assert_eq!(result.0, StatusCode::FORBIDDEN);
        assert_eq!(result.1["error"]["code"], "moderator_recused");
    }
    for actor in [community(admin), staff(peer)] {
        assert_eq!(
            post_moderation(&app, actor, &restore, command(3, why_restore))
                .await
                .0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        post_moderation(
            &app,
            community(peer),
            &restore,
            json!({"expected_version":3})
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    sqlx::raw_sql(
        "ALTER TABLE notification_events ADD CONSTRAINT test_797_restore_event
        CHECK (event_type <> 'comment.root.approved') NOT VALID",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        post_moderation(&app, community(peer), &restore, command(3, why_restore))
            .await
            .0
            .is_server_error()
    );
    assert_eq!(post_review_history(&pool, id).await, original);
    assert_eq!(review_of(&pool, id).await, ("rejected".into(), 3));
    sqlx::raw_sql("ALTER TABLE notification_events DROP CONSTRAINT test_797_restore_event")
        .execute(&pool)
        .await
        .unwrap();

    // B restores A's decision. Neither is the writer or the work owner.
    let restored = post_moderation(&app, community(peer), &restore, command(3, why_restore)).await;
    assert_eq!(restored.0, StatusCode::OK, "{restored:?}");
    assert_eq!(
        restored.1,
        json!({"comment_id":id.to_string(),"review":"approved","removed":false,"version":4})
    );
    let after = post_review_history(&pool, id).await;
    assert_eq!(after.len(), 3);
    assert_eq!(&after[..2], original.as_slice());
    assert_eq!(after[2]["action"], "restore");
    assert_eq!(after[2]["moderator_id"], peer.to_string());
    assert_eq!(after[2]["governance_grant_id"], peer_grant.to_string());
    assert_eq!(after[2]["reason"], why_restore);
    assert!(after[2]["decided_at"].is_string());
    let (status, _, public) = call(
        &app,
        "GET",
        &format!("/api/v1/works/{work}/discussion/public"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(public.contains(text));
    for private in [
        first.to_string(),
        peer.to_string(),
        why_hide.into(),
        why_restore.into(),
    ] {
        assert!(!public.contains(&private));
    }
    let notices: Vec<String> = sqlx::query_scalar(
        "SELECT envelope FROM notification_events
        WHERE event_type='comment.root.approved' AND envelope::jsonb->'target'->>'comment_id'=$1
          AND envelope::jsonb->'target'->>'moderation_version'='4'",
    )
    .bind(id.to_string())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(notices.len(), 1);
    assert_eq!(json(&notices[0])["recipients"], json!([owner]));
    assert_eq!(json(&notices[0])["actor_id"], json!(writer));

    assert_eq!(
        post_moderation(&app, community(peer), &hide, command(4, why_hide))
            .await
            .0,
        StatusCode::OK
    );
    let staff_restore =
        post_moderation(&app, staff(admin), &restore, command(5, why_restore)).await;
    assert_eq!(staff_restore.0, StatusCode::OK, "{staff_restore:?}");
    let staff_history = post_review_history(&pool, id).await;
    assert_eq!(&staff_history[..3], after.as_slice());
    assert_eq!(staff_history[4]["authority_kind"], "admin");
    assert_eq!(staff_history[4]["moderator_id"], admin.to_string());
    assert_eq!(staff_history[4]["reason"], why_restore);
    assert_eq!(
        post_moderation(&app, staff(admin), &hide, command(6, why_hide))
            .await
            .0,
        StatusCode::OK
    );
    let (a, b) = tokio::join!(
        post_moderation(&app, community(first), &restore, command(7, why_restore)),
        post_moderation(&app, community(peer), &restore, command(7, why_restore))
    );
    assert!(
        [a.0, b.0].contains(&StatusCode::OK) && [a.0, b.0].contains(&StatusCode::CONFLICT),
        "{a:?} {b:?}"
    );
    let raced = post_review_history(&pool, id).await;
    assert_eq!(raced.len(), 7);
    assert_eq!(
        raced[6]["moderator_id"],
        if a.0 == StatusCode::OK { first } else { peer }.to_string()
    );
    assert_eq!(raced[6]["version"], 8);

    assert_eq!(
        post_moderation(&app, community(first), &hide, command(8, why_hide))
            .await
            .0,
        StatusCode::OK
    );
    let before_delete = post_review_history(&pool, id).await;
    let generation: i64 =
        sqlx::query_scalar("SELECT generation FROM work_publications WHERE work_id=$1")
            .bind(work.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    let (status, _, body) = call(
        &app,
        "POST",
        &format!("/api/v1/works/{work}/delete"),
        Some(owner),
        Some(ORIGIN),
        Some(json!({"command_key":"delete-restore-797","expected_generation":generation})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let after_delete = post_moderation(&app, staff(admin), &restore, command(9, why_restore)).await;
    assert_eq!(after_delete.0, StatusCode::CONFLICT, "{after_delete:?}");
    assert_eq!(after_delete.1["error"]["code"], "work_not_public");
    assert_eq!(post_review_history(&pool, id).await, before_delete);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn post_moderation_restore_refuses_expired_authority_after_lock_wait(pool: PgPool) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let admin = Uuid::now_v7();
    let peer = Uuid::now_v7();
    for actor in [admin, peer] {
        insert_principal(&pool, actor, "Người duyệt thử").await;
    }
    grant_admin(&pool, admin).await;
    let id = post(&vink, other(), None, "Khôi phục khi hết hạn").await;
    assert_eq!(
        decide_http(&app, staff(admin), id, 1, "approve", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        post_moderation(
            &app,
            staff(admin),
            &format!("comments/{id}/hide"),
            json!({"expected_version":2,"reason":"Ẩn thử"})
        )
        .await
        .0,
        StatusCode::OK
    );
    let original = post_review_history(&pool, id).await;
    let mut lock = pool.begin().await.unwrap();
    let pid = backend_pid(&mut lock).await;
    sqlx::query("SELECT id FROM comments WHERE id=$1 FOR UPDATE")
        .bind(id.as_uuid())
        .execute(&mut *lock)
        .await
        .unwrap();
    let now: OffsetDateTime = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let expiry = now + TimeDuration::seconds(3);
    create_moderation_grant(
        &pool,
        PrincipalId::from_uuid(admin),
        GrantSpec {
            grantee: Grantee::Principal(PrincipalId::from_uuid(peer)),
            capability: ReviewCapability::Moderator,
            scope: GrantScope::Global,
            expires_at: Some(expiry),
        },
        now,
    )
    .await
    .unwrap();
    let restoring = tokio::spawn(async move {
        post_moderation(
            &app,
            community(peer),
            &format!("comments/{id}/restore"),
            json!({"expected_version":3,"reason":"Kiểm hạn khi commit"}),
        )
        .await
    });
    wait_blocked_by(&pool, pid).await;
    sqlx::query("SELECT pg_sleep(GREATEST(EXTRACT(EPOCH FROM ($1::timestamptz - clock_timestamp())),0)::double precision + 0.02)")
        .bind(expiry).execute(&pool).await.unwrap();
    lock.rollback().await.unwrap();
    assert_eq!(restoring.await.unwrap().0, StatusCode::FORBIDDEN);
    assert_eq!(post_review_history(&pool, id).await, original);
    assert_eq!(review_of(&pool, id).await, ("rejected".into(), 3));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn post_moderation_history_keeps_the_actor_after_handle_change_and_grant_revocation(
    pool: PgPool,
) {
    let app = app(&pool).await;
    let vink = seeded(&pool).await;
    let owner = dev_seed::SAMPLE_AUTHOR;
    let account = Uuid::new_v4();
    let reviewer = super::super::handle::create(&pool, &account.to_string(), "Kiểm duyệt lịch sử")
        .await
        .as_uuid();
    let admin = Uuid::now_v7();
    insert_principal(&pool, admin, "Quản trị lịch sử").await;
    grant_admin(&pool, admin).await;
    let grant = appoint(&pool, reviewer).await;
    let comment = post(
        &vink,
        principal(owner),
        None,
        "Thân nhận xét riêng sau khi gỡ",
    )
    .await;
    let history = format!("/api/v1/staff/moderation/history/comments/{comment}");
    let (status, _, _) = call(&app, "GET", &history, Some(reviewer), None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = call(
        &app,
        "GET",
        &history.replace("/staff", ""),
        Some(reviewer),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, body) =
        decide_http(&app, community(reviewer), comment, 1, "approve", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = post_moderation(
        &app,
        community(reviewer),
        &format!("comments/{comment}/hide"),
        json!({"expected_version":2,"reason":"Ẩn để đối chiếu."}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = post_moderation(
        &app,
        staff(admin),
        &format!("comments/{comment}/restore"),
        json!({"expected_version":3,"reason":"Đã đối chiếu."}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, _, body) = call(&app, "GET", &history, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let before = json(&body);
    let events = before["events"].as_array().unwrap();
    let actions: Vec<_> = events
        .iter()
        .map(|e| {
            (
                e["moderation_version"].as_i64().unwrap(),
                e["action"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        actions,
        [(1, "admit"), (2, "approve"), (3, "hide"), (4, "restore")]
    );
    assert_eq!(events[2]["actor_id"], reviewer.to_string());
    assert_eq!(events[2]["grant_id"], grant.to_string());
    assert_eq!(events[2]["author_message"], "Ẩn để đối chiếu.");
    assert_eq!(events[3]["actor_id"], admin.to_string());
    assert!(!body.contains("Thân nhận xét"));
    assert!(events[0].get("actor").is_none() && events[0].get("actor_role").is_none());
    let old_handle = events[2]["actor"]["handle"].clone();
    assert_eq!(
        events[2]["actor"],
        json!({"principal_id":reviewer,"display_name":"Kiểm duyệt lịch sử","handle":old_handle,"standing":"active"})
    );
    assert_eq!(events[3]["actor"]["display_name"], "Quản trị lịch sử");
    let roles = |history: &Value| -> Vec<Value> {
        let events = history["events"].as_array().unwrap();
        events.iter().map(|e| e["actor_role"].clone()).collect()
    };
    assert_eq!(
        roles(&before),
        [
            Value::Null,
            json!("moderator"),
            json!("moderator"),
            json!("admin")
        ]
    );
    assert!(before["work_title"].is_string());
    assert_eq!(before["work_author"]["principal_id"], owner.to_string());

    for (intent, handle) in [("setup", "reviewer-cu"), ("rename", "reviewer-moi")] {
        let own = PgStore::new(pool.clone())
            .own_handle(PrincipalId::from_uuid(reviewer))
            .await
            .unwrap();
        let (status, _, body) = call(
            &app, "POST", "/api/v1/me/handle", Some(reviewer), Some(ORIGIN),
            Some(json!({"principal_id":reviewer,"command_id":Uuid::now_v7(),"expected_version":own.version,"intent":intent,"handle":handle})),
        ).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(json(&body)["handle"], handle);
    }
    for sql in [
        "UPDATE principals SET display_name = 'Bút danh mới' WHERE id = $1",
        "UPDATE author_profiles SET avatar_id = 'literary-fountain-nib' WHERE principal_id = $1",
    ] {
        let changed = sqlx::query(sql).bind(reviewer).execute(&pool).await;
        assert_eq!(changed.unwrap().rows_affected(), 1);
    }
    revoke_grant_http(&app, admin, grant).await;
    let (status, cache, body) = call(&app, "GET", &history, Some(admin), None, None).await;
    assert_eq!(
        (status, cache.as_deref()),
        (StatusCode::OK, Some("no-store"))
    );
    // The recorded role outlives the revoked grant; only the current identity changed.
    let avatar = json(&body)["events"][1]["actor"]["avatar"].clone();
    assert_eq!(avatar["id"], "literary-fountain-nib");
    let mut renamed = before.clone();
    for event in [1, 2] {
        renamed["events"][event]["actor"] = json!({"principal_id":reviewer,"display_name":"Bút danh mới",
            "handle":"reviewer-moi","avatar":avatar,"standing":"active"});
    }
    assert_eq!(json(&body), renamed);
    let (status, _, audit) = call(
        &app,
        "GET",
        &format!(
            "/api/v1/staff/system/audit?actor={reviewer}&action_kind=hide&target_type=comment"
        ),
        Some(admin),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert_eq!(
        json(&audit)["items"][0]["target_id"],
        comment.as_uuid().to_string()
    );
    assert!(!audit.contains("Ẩn để đối chiếu."));
    let event = &json(&audit)["items"][0];
    assert_eq!(event["actor"]["handle"], "reviewer-moi");
    assert_eq!(event["actor_role"], "moderator");
    assert!(event.get("target_person").is_none());

    // The directory row and the single read agree, before and after the account is deleted.
    let member = format!("/api/v1/staff/members/{reviewer}");
    let (status, _, body) = call(&app, "GET", &member, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let found = json(&body);
    assert_eq!(found["handle"], "reviewer-moi");
    let directory = "/api/v1/staff/members?q=reviewer-moi";
    let (_, _, body) = call(&app, "GET", directory, Some(admin), None, None).await;
    assert_eq!(json(&body)["items"], json!([found]));
    for unknown in ["khong-phai-id".to_string(), Uuid::now_v7().to_string()] {
        let path = format!("/api/v1/staff/members/{unknown}");
        let (status, _, _) = call(&app, "GET", &path, Some(admin), None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");
    }
    let (status, _, _) = call(&app, "GET", &member, Some(reviewer), None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    PgStore::new(pool.clone())
        .apply_account_deletion(vink_app::application::account::AccountDeletion {
            account_id: account,
            operation_id: Uuid::new_v4(),
            accepted_at: time::OffsetDateTime::now_utc()
                .replace_nanosecond(0)
                .unwrap(),
        })
        .await
        .unwrap();
    let deleted =
        json!({"principal_id":reviewer,"display_name":"Tài khoản đã xóa","standing":"deleted"});
    let (status, _, body) = call(&app, "GET", &history, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(json(&body)["events"][2]["actor"], deleted);
    assert_eq!(json(&body)["events"][2]["actor_role"], "moderator");
    let (status, _, body) = call(&app, "GET", &member, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let gone = json(&body);
    assert_eq!(gone["display_name"], deleted["display_name"]);
    assert_eq!(gone["standing"], "deleted");
    assert!(gone["handle"].is_null() && gone.get("avatar").is_none());

    vink.remove_own_comment(principal(owner), sample_work(), comment)
        .await
        .unwrap();
    let (status, _, body) = call(&app, "GET", &history, Some(admin), None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let after = json(&body);
    assert_eq!(after["events"][2]["actor_id"], reviewer.to_string());
    assert!(
        after["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["reason"].is_null() && e["author_message"].is_null())
    );
    assert!(after.get("work_title").is_none() && after.get("work_author").is_none());
}

#[path = "comment_moderation_governance/withdraw_readable.rs"]
mod withdraw_readable;

#[path = "comment_moderation_governance/staff_comment_read.rs"]
mod staff_comment_read;
