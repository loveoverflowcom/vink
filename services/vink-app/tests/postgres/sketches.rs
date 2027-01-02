//! #1518. Real operator binary, router and PostgreSQL. HeaderIdentity only
//! supplies the signed-in Work author on the existing draft-tag PUT.
use super::*;
use dev_seed::{OTHER_PRINCIPAL as MODERATOR, SAMPLE_AUTHOR as ADMIN};
use vink_app::application::sketches::{Change, Editor, Error};
use vink_app::domain::sketches::{Approval, Pointer, Revision};
use vink_app::domain::taxonomy::TagLabel;

const LIST: &str = "/api/v1/sketches";
const SAMPLE: &str = include_str!("../fixtures/sketch.json");

fn admin() -> Editor {
    Editor::Admin(PrincipalId::from_uuid(ADMIN))
}
fn moderator() -> Editor {
    Editor::Moderator(PrincipalId::from_uuid(MODERATOR))
}

async fn setup(pool: &PgPool) -> Vink<PgStore> {
    let service = seeded(pool).await;
    sqlx::query("INSERT INTO moderation_admin_seats(principal_id) VALUES ($1)")
        .bind(ADMIN)
        .execute(pool)
        .await
        .unwrap();
    appoint(pool, MODERATOR).await;
    service
}

fn run(pool: &PgPool, args: &[&str], code: i32) -> String {
    let base = std::env::var("DATABASE_URL").unwrap();
    let (prefix, _) = base.rsplit_once('/').unwrap();
    let db = pool.connect_options().get_database().unwrap().to_owned();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_vink-app"))
        .env_clear()
        .env("DATABASE_URL", format!("{prefix}/{db}"))
        .env("VINK_PROFILE", "local")
        .env("RUST_LOG", "warn")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let output = String::from_utf8(out.stdout).unwrap();
    for forbidden in ["Do\u{300}ng thử", "private-reason", "Đoạn thử nghiệm"] {
        assert!(!output.contains(forbidden));
        assert!(!String::from_utf8_lossy(&out.stderr).contains(forbidden));
    }
    output
}

fn input(id: Uuid, revision: i32, tag: Uuid) -> Value {
    let mut value = json(SAMPLE);
    value["id"] = json!(id);
    value["revision"] = json!(revision);
    value["tags"] = json!([tag]);
    value
}

fn import(id: Uuid, revision: i32, tag: Uuid) -> Change {
    Change::Import(Revision::parse(input(id, revision, tag).to_string().as_bytes()).unwrap())
}

async fn create_tag(vink: &Vink<PgStore>) -> Uuid {
    vink.edit_sketch(
        admin(),
        Change::CreateTag(TagLabel::parse("Thẻ thử").unwrap()),
    )
    .await
    .unwrap()
    .id
}

async fn submit(vink: &Vink<PgStore>, id: Uuid, n: i32, tag: Uuid, replaces: Pointer) -> Approval {
    let r = vink
        .edit_sketch(moderator(), import(id, n, tag))
        .await
        .unwrap();
    Approval {
        id,
        revision: n,
        digest: r.digest.unwrap(),
        replaces,
    }
}

async fn events(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM sketch_events")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn get(app: &Router, path: &str, condition: &str, code: u16) -> (String, Value) {
    let (status, h, bytes) = send_raw_request(
        app,
        "GET",
        path,
        None,
        &[("if-none-match", condition)],
        vec![],
    )
    .await;
    assert_eq!(status.as_u16(), code, "{path}");
    if code >= 400 {
        assert_eq!(h[header::CACHE_CONTROL], "no-store");
        assert!(!h.contains_key(header::ETAG));
    } else {
        assert_eq!(h[header::CACHE_CONTROL], "private, no-cache");
        assert!(
            h[header::VARY]
                .to_str()
                .unwrap()
                .to_lowercase()
                .contains("accept")
        );
    }
    let tag = h
        .get(header::ETAG)
        .map(|t| t.to_str().unwrap().to_string())
        .unwrap_or_default();
    let body = if code == 304 {
        assert!(bytes.is_empty());
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    let wire = body.to_string();
    for private in [
        &ADMIN.to_string(),
        &MODERATOR.to_string(),
        "private-reason",
        "admin_id",
        "digest",
        "rights_notes",
        "withdrawn_at",
    ] {
        assert!(!wire.contains(private));
    }
    (tag, body)
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn operator_to_router_immutable_retries_visibility_and_withdrawal(pool: PgPool) {
    use prost::Message;
    use vink_app::http::proto::vink::product::sketches::v1 as pb;
    let vink = setup(&pool).await;
    let app = app_router(&pool);
    let a = ADMIN.to_string();
    let m = MODERATOR.to_string();
    let out = run(
        &pool,
        &["sketch-tag", "create", "Thẻ thử", "--admin", &a],
        0,
    );
    let tag = Uuid::parse_str(out.split('\t').nth(1).unwrap()).unwrap();
    let t = tag.to_string();
    assert!(run(&pool, &["sketch-tag", "list"], 0).contains("thẻ-thử"));
    run(
        &pool,
        &["sketch-tag", "create", "THẺ THỬ", "--admin", &a],
        2,
    );
    let id = Uuid::now_v7();
    let key = id.to_string();
    let path = format!("{LIST}/{id}");
    let unknown = get(&app, &path, "*", 404).await.1;
    let file = std::env::temp_dir().join(format!("sketch-{id}.json"));
    let cmd = [
        "sketch",
        "import",
        file.to_str().unwrap(),
        "--moderator",
        &m,
    ];
    let sample = input(id, 1, tag);
    let mut invalid = sample.clone();
    invalid["rights_notes"] = json!("private-reason");
    std::fs::write(&file, invalid.to_string()).unwrap();
    run(&pool, &cmd, 2);
    std::fs::write(&file, input(id, 1, Uuid::now_v7()).to_string()).unwrap();
    run(&pool, &cmd, 2);
    assert_eq!(vink.sketch_tags().await.unwrap().len(), 1);
    assert!(vink.sketch_status().await.unwrap().is_empty());
    std::fs::write(&file, sample.to_string()).unwrap();
    let result = run(&pool, &cmd, 0);
    let digest = result.trim().split('\t').next_back().unwrap();
    assert_eq!(digest.len(), 64);
    assert!(run(&pool, &cmd, 0).contains("unchanged"));
    let mut changed = sample.clone();
    changed["title"] = json!("changed");
    std::fs::write(&file, changed.to_string()).unwrap();
    run(&pool, &cmd, 2);
    std::fs::remove_file(file).unwrap();
    assert_eq!(events(&pool).await, 2);
    assert_eq!(get(&app, &path, "*", 404).await.1, unknown);
    assert_eq!(get(&app, LIST, "", 200).await.1, json!({"sketches":[]}));
    let publish = |who: &str, n: &str, hash: &str, replaces: &str, code| {
        run(
            &pool,
            &[
                "sketch",
                "publish",
                &key,
                n,
                hash,
                "--admin",
                who,
                "--replaces",
                replaces,
            ],
            code,
        )
    };
    publish(&m, "1", digest, "none", 2);
    publish(&Uuid::now_v7().to_string(), "1", digest, "none", 2);
    publish(&a, "2", digest, "none", 2);
    publish(&a, "1", "wrong", "none", 2);
    assert_eq!(events(&pool).await, 2);
    publish(&a, "1", digest, "none", 0);
    assert!(publish(&a, "1", digest, "none", 0).contains("unchanged"));
    assert!(run(&pool, &["sketch", "list"], 0).contains(digest));
    assert_eq!(events(&pool).await, 3);
    let audit: (Uuid, i32, bool) = sqlx::query_as(
        "SELECT actor_id,revision,recorded_at IS NOT NULL
           FROM sketch_events WHERE action='publish'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit, (ADMIN, 1, true));
    let (first, list) = get(&app, LIST, "", 200).await;
    let card = &list["sketches"][0];
    assert_eq!(
        card,
        &json!({"id":id,"slug":"net-thu","title":sample["title"],"description":sample["description"],
        "lang":"vi","opening":sample["document"]["frames"][0]["blocks"][0]["text"],"frame_count":2,
        "tags":[{"id":tag,"slug":"thẻ-thử","label":"Thẻ thử"}]})
    );
    let (old, detail) = get(&app, &path, "", 200).await;
    for (k, v) in sample["document"].as_object().unwrap() {
        assert_eq!(detail[k], *v)
    }
    get(&app, &path, &old, 304).await;
    let (code, h, bytes) = send_raw_request(
        &app,
        "GET",
        &path,
        None,
        &[("accept", "application/protobuf"), ("if-none-match", &old)],
        vec![],
    )
    .await;
    assert_eq!(code, StatusCode::OK);
    assert_ne!(h[header::ETAG], old);
    let decoded = pb::Detail::decode(bytes.as_slice()).unwrap();
    assert_eq!(decoded.revision, 1);
    assert_eq!(
        decoded.frames[0].blocks[0].text,
        card["opening"].as_str().unwrap()
    );
    for op in ["rename", "retire"] {
        let mut args = vec!["sketch-tag", op, &t];
        if op == "rename" {
            args.push("Tên thử")
        }
        args.extend(["--admin", &m]);
        run(&pool, &args, 2);
        *args.last_mut().unwrap() = &a;
        run(&pool, &args, 0);
        let (_, list) = get(&app, LIST, &first, 200).await;
        assert_eq!(
            list["sketches"][0]["tags"][0],
            json!({"id":tag,"slug":"thẻ-thử","label":"Tên thử"})
        );
    }
    assert!(vink.edit_sketch(admin(), import(id, 2, tag)).await.is_err());
    assert_eq!(vink.sketch_status().await.unwrap()[0].revision, 1);
    let new_tag = create_other_tag(&vink).await;
    for statement in [
        "UPDATE sketch_revisions SET title='tamper'",
        "DELETE FROM sketch_revision_tags",
        "DELETE FROM sketch_events",
        "UPDATE sketch_tags SET slug='tamper'",
    ] {
        assert!(sqlx::raw_sql(statement).execute(&pool).await.is_err())
    }
    assert!(
        sqlx::query("INSERT INTO sketch_revision_tags VALUES ($1,1,2,$2)")
            .bind(id)
            .bind(new_tag)
            .execute(&pool)
            .await
            .is_err()
    );
    let b = submit(&vink, id, 2, new_tag, Pointer::Public(1)).await;
    let (etag, still_a) = get(&app, &path, &old, 200).await;
    assert_eq!(still_a["revision"], 1);
    assert_eq!(still_a["tags"][0]["label"], "Tên thử");
    publish(&a, "2", &b.digest, "none", 2);
    let withdraw = |reason: &str, code| {
        run(
            &pool,
            &[
                "sketch",
                "withdraw",
                &key,
                "--current",
                "1",
                "--moderator",
                &m,
                "--reason",
                reason,
            ],
            code,
        )
    };
    withdraw("  ", 2);
    let mut reader = pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *reader)
        .await
        .unwrap();
    let visible = async |conn: &mut PgConnection| {
        sqlx::query_scalar::<_, i32>("SELECT revision FROM sketch_cards")
            .fetch_one(conn)
            .await
            .unwrap()
    };
    assert_eq!(visible(&mut reader).await, 1);
    withdraw("private-reason", 0);
    assert_eq!(visible(&mut reader).await, 1);
    reader.commit().await.unwrap();
    assert_eq!(get(&app, &path, &etag, 404).await.1, unknown);
    assert_eq!(get(&app, LIST, &first, 200).await.1, json!({"sketches":[]}));
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT reason FROM sketch_events WHERE action='withdraw'")
            .fetch_one(&pool)
            .await
            .unwrap(),
        "private-reason"
    );
    publish(&a, "1", digest, "none", 2);
    publish(&a, "2", &b.digest, "1", 2);
    publish(&m, "2", &b.digest, "withdrawn:1", 2);
    publish(&a, "2", &b.digest, "withdrawn:1", 0);
    let corrected = get(&app, &path, &etag, 200).await.1;
    assert_eq!(corrected["revision"], 2);
    assert!(corrected["corrected_on"].is_string());
    assert_eq!(corrected["published_on"], detail["published_on"]);
}

async fn create_other_tag(vink: &Vink<PgStore>) -> Uuid {
    vink.edit_sketch(
        admin(),
        Change::CreateTag(TagLabel::parse("Thử tiếp").unwrap()),
    )
    .await
    .unwrap()
    .id
}

fn race(
    pool: &PgPool,
    actor: Editor,
    change: Change,
) -> tokio::task::JoinHandle<Result<(), Error>> {
    let service = Vink::new(PgStore::new(pool.clone()));
    tokio::spawn(async move { service.edit_sketch(actor, change).await.map(|_| ()) })
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn only_one_sixth_publication_and_stale_revisions_lose_in_both_orders(pool: PgPool) {
    let vink = setup(&pool).await;
    sqlx::query("INSERT INTO moderation_admin_seats(principal_id) VALUES ($1)")
        .bind(MODERATOR)
        .execute(&pool)
        .await
        .unwrap();
    let tag = create_tag(&vink).await;
    let id = Uuid::now_v7();
    let initial = submit(&vink, id, 1, tag, Pointer::Never).await;
    vink.edit_sketch(admin(), Change::Publish(initial))
        .await
        .unwrap();

    // Hold both real transactions at the serialization point, releasing
    // the queued writer first. A newer import invalidates a late approval.
    for approve_first in [false, true] {
        let n = if approve_first { 4 } else { 2 };
        let approval = submit(&vink, id, n, tag, Pointer::Public(1)).await;
        let (a, b) = (Change::Publish(approval), import(id, n + 1, tag));
        let (first, second) = if approve_first { (a, b) } else { (b, a) };
        let mut gate = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE sketch_publications IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *gate)
            .await
            .unwrap();
        let left = race(&pool, admin(), first);
        wait_blocked(&pool, 1).await;
        let right = race(&pool, admin(), second);
        wait_blocked(&pool, 2).await;
        gate.commit().await.unwrap();
        left.await.unwrap().unwrap();
        let outcome = right.await.unwrap();
        if approve_first {
            outcome.unwrap()
        } else {
            assert!(matches!(outcome, Err(Error::Refused(_))))
        }
        assert_eq!(
            vink.sketch(id).await.unwrap().unwrap().revision,
            if approve_first { 4 } else { 1 }
        );
    }
    for _ in 1..5 {
        let approval = submit(&vink, Uuid::now_v7(), 1, tag, Pointer::Never).await;
        vink.edit_sketch(admin(), Change::Publish(approval))
            .await
            .unwrap();
    }
    let a = submit(&vink, Uuid::now_v7(), 1, tag, Pointer::Never).await;
    let b = submit(&vink, Uuid::now_v7(), 1, tag, Pointer::Never).await;
    let mut gate = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE sketch_publications IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *gate)
        .await
        .unwrap();
    let left = race(&pool, admin(), Change::Publish(a));
    let right = race(
        &pool,
        Editor::Admin(PrincipalId::from_uuid(MODERATOR)),
        Change::Publish(b),
    );
    wait_blocked(&pool, 2).await;
    gate.commit().await.unwrap();
    let results = [left.await.unwrap(), right.await.unwrap()];
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert!(
        results
            .iter()
            .any(|r| matches!(r, Err(Error::Refused("six sketches already public"))))
    );
    let total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sketch_publications WHERE withdrawn_at IS NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(total, 6);
    let list = get(&app_router(&pool), LIST, "", 200).await.1;
    assert_eq!(list["sketches"].as_array().unwrap().len(), 6);
    assert_eq!(list["sketches"][5]["id"], json!(id));
    let update = submit(&vink, id, 6, tag, Pointer::Public(4)).await;
    vink.edit_sketch(admin(), Change::Publish(update))
        .await
        .unwrap();
    assert_eq!(vink.sketches().await.unwrap().sketches[5].id, id);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn ordered_tags_are_sealed_and_expiry_or_suspension_blocks_edits(pool: PgPool) {
    let vink = setup(&pool).await;
    let mut tags = Vec::new();
    for name in ["Tư", "Ba", "Hai", "Một"] {
        let create = Change::CreateTag(TagLabel::parse(name).unwrap());
        tags.push(vink.edit_sketch(admin(), create).await.unwrap().id);
    }
    let id = Uuid::now_v7();
    let mut payload = input(id, 1, tags[0]);
    payload["tags"] = json!(tags);
    let revision = Revision::parse(payload.to_string().as_bytes()).unwrap();
    let approval = Approval {
        id,
        digest: revision.digest(),
        revision: 1,
        replaces: Pointer::Never,
    };
    vink.edit_sketch(admin(), Change::Import(revision))
        .await
        .unwrap();
    vink.edit_sketch(admin(), Change::Publish(approval))
        .await
        .unwrap();
    let public = vink.sketch(id).await.unwrap().unwrap();
    assert_eq!(
        public.summary.tags.iter().map(|t| t.id).collect::<Vec<_>>(),
        tags
    );

    sqlx::query(
        "UPDATE moderation_grants SET expires_at = now() - interval '1 second'
          WHERE appointment_principal_id=$1",
    )
    .bind(MODERATOR)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO principal_suspensions(id,principal_id,reason)
         VALUES(gen_random_uuid(),$1,'fixture')",
    )
    .bind(ADMIN)
    .execute(&pool)
    .await
    .unwrap();
    for editor in [moderator(), admin()] {
        assert!(
            vink.edit_sketch(editor, import(id, 2, tags[0]))
                .await
                .is_err()
        );
        let withdraw = Change::Withdraw {
            id,
            current: 1,
            reason: "fixture".into(),
        };
        assert!(vink.edit_sketch(editor, withdraw).await.is_err());
    }
    assert_eq!(events(&pool).await, 6);
    assert_eq!(vink.sketch_status().await.unwrap()[0].revision, 1);
    assert_eq!(vink.sketch(id).await.unwrap().unwrap().revision, 1);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn losing_authority_and_audit_failure_roll_back_every_write(pool: PgPool) {
    let vink = setup(&pool).await;
    let tag = create_tag(&vink).await;
    let id = Uuid::now_v7();
    let a = submit(&vink, id, 1, tag, Pointer::Never).await;
    // Force a late error after the pointer write, at the audit INSERT.
    sqlx::query("ALTER TABLE sketch_events ADD CONSTRAINT test_refuse CHECK (action <> 'publish')")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        vink.edit_sketch(admin(), Change::Publish(a)).await,
        Err(Error::Storage(_))
    ));
    assert!(vink.sketch(id).await.unwrap().is_none());
    sqlx::query("ALTER TABLE sketch_events DROP CONSTRAINT test_refuse")
        .execute(&pool)
        .await
        .unwrap();
    let a = submit(&vink, id, 1, tag, Pointer::Never).await;
    let mut tx = pool.begin().await.unwrap();
    let pid = backend_pid(&mut tx).await;
    sqlx::query("DELETE FROM moderation_admin_seats WHERE principal_id=$1")
        .bind(ADMIN)
        .execute(&mut *tx)
        .await
        .unwrap();
    let writer = race(&pool, admin(), Change::Publish(a));
    wait_blocked_by(&pool, pid).await;
    tx.commit().await.unwrap();
    assert!(matches!(writer.await.unwrap(), Err(Error::Refused(_))));
    assert!(vink.sketch(id).await.unwrap().is_none());
    for actor in [admin(), moderator()] {
        let label = TagLabel::parse("Thử").unwrap();
        for command in [
            Change::CreateTag(label.clone()),
            Change::RenameTag(tag, label),
            Change::RetireTag(tag),
        ] {
            assert!(matches!(
                vink.edit_sketch(actor, command).await,
                Err(Error::Refused(_))
            ));
        }
    }
    let mut tx = pool.begin().await.unwrap();
    let pid = backend_pid(&mut tx).await;
    sqlx::query("UPDATE moderation_grants SET revoked=true WHERE appointment_principal_id=$1")
        .bind(MODERATOR)
        .execute(&mut *tx)
        .await
        .unwrap();
    let writer = race(&pool, moderator(), import(id, 2, tag));
    wait_blocked_by(&pool, pid).await;
    tx.commit().await.unwrap();
    assert!(matches!(writer.await.unwrap(), Err(Error::Refused(_))));
    assert_eq!(events(&pool).await, 2);
    assert_eq!(vink.sketch_status().await.unwrap()[0].revision, 1);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn no_work_tag_or_http_write_surface_and_no_stale_304_during_outage(pool: PgPool) {
    let vink = setup(&pool).await;
    let tag = vink
        .edit_sketch(
            admin(),
            Change::CreateTag(TagLabel::parse("NetTest").unwrap()),
        )
        .await
        .unwrap()
        .id;
    let id = Uuid::now_v7();
    let approval = submit(&vink, id, 1, tag, Pointer::Never).await;
    vink.edit_sketch(admin(), Change::Publish(approval))
        .await
        .unwrap();
    let app = app_router(&pool);
    // A nonempty Work catalog keeps the sitemap reachable (empty sections return 404).
    run(&pool, &["tag", "create", "1", "theme", "WorkOnly"], 0);
    for path in [
        "/api/v1/tags",
        "/api/v1/tags?facet=theme",
        "/api/v1/tags/suggestions?q=nettest",
        "/sitemap-tags.xml",
        "/api/v1/works",
    ] {
        let (code, _, body) = call(&app, "GET", path, None, None, None).await;
        assert_eq!(code, StatusCode::OK, "{path}");
        assert!(
            !body.contains(&tag.to_string()) && !body.contains("NetTest"),
            "{path}"
        );
        if path.contains("xml") {
            assert!(body.contains("workonly"));
            assert!(!body.contains("nettest"));
        }
    }
    for path in [
        "/api/v1/tags/slugs/nettest",
        &format!("/tags/{tag}/nettest"),
    ] {
        assert_eq!(
            call(&app, "GET", path, None, None, None).await.0,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    let (status, _, body) = call(
        &app,
        "PUT",
        &format!("/api/v1/drafts/{}/tags", dev_seed::SAMPLE_WORK),
        Some(ADMIN),
        Some(ORIGIN),
        Some(json!({"expected_version":1,"form":null,"themes":[tag]})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json(&body)["error"]["code"], "unknown_tag");
    let path = format!("{LIST}/{id}");
    let edge = automation::edge(&pool).await;
    for url in [LIST, &path] {
        for method in ["POST", "PUT", "PATCH", "DELETE"] {
            assert_eq!(
                call(&app, method, url, None, Some(ORIGIN), None).await.0,
                StatusCode::METHOD_NOT_ALLOWED
            );
        }
        assert_eq!(
            edge.call("vink_a1_first", "GET", url, None).await.0,
            StatusCode::FORBIDDEN
        );
        get(&app, &format!("{url}?extra=x"), "*", 422).await;
    }
    get(&app, "/api/v1/sketches/bad", "*", 422).await;
    let (etag, _) = get(&app, &path, "", 200).await;
    sqlx::query("ALTER VIEW sketch_cards RENAME TO test_unavailable")
        .execute(&pool)
        .await
        .unwrap();
    get(&app, &path, &etag, 503).await;
    get(&app, LIST, "*", 503).await;
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn sketch_documents_track_the_public_pointer(pool: PgPool) {
    let vink = setup(&pool).await;
    let tag = create_tag(&vink).await;
    let id = Uuid::parse_str("00000000-1519-4000-8000-000000000001").unwrap();
    let app = app_router(&pool);
    let vectors = json(include_str!(
        "../../../../docs/architecture/canonical-urls-fixtures.json"
    ));
    let path = format!("/sketches/{id}/net-thu");
    let sitemap = "/sitemap-sketches.xml";
    for method in ["GET", "HEAD"] {
        let (code, headers, body) = send_raw_request(
            &app,
            method,
            "/sketches/00000000-1519-4000-8000-000000000099/old",
            None,
            &[],
            vec![],
        )
        .await;
        assert_eq!(code, StatusCode::NOT_FOUND);
        assert!(!headers.contains_key(header::LOCATION));
        assert!(!String::from_utf8_lossy(&body).contains("og:title"));
    }
    let mut approval = Some(submit(&vink, id, 1, tag, Pointer::Never).await);
    for phase in ["pending", "published", "withdrawn", "unavailable"] {
        match phase {
            "published" => {
                vink.edit_sketch(admin(), Change::Publish(approval.take().unwrap()))
                    .await
                    .unwrap();
            }
            "withdrawn" => {
                vink.edit_sketch(
                    admin(),
                    Change::Withdraw {
                        id,
                        current: 1,
                        reason: "private-reason".into(),
                    },
                )
                .await
                .unwrap();
            }
            "unavailable" => {
                sqlx::query("ALTER VIEW sketch_cards RENAME TO gone")
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            _ => {}
        }
        let status = match phase {
            "published" => 200,
            "unavailable" => 503,
            _ => 404,
        };
        if phase == "published" {
            let old = format!("/sketches/{id}/old?cursor=stale&tag=old");
            let (code, headers, _) = send_raw_request(&app, "GET", &old, None, &[], vec![]).await;
            assert_eq!(code, StatusCode::MOVED_PERMANENTLY);
            assert_eq!(headers[header::LOCATION], path);
        }
        let (code, headers, bytes) =
            send_raw_request(&app, "GET", sitemap, None, &[], vec![]).await;
        let xml = String::from_utf8(bytes.to_vec()).unwrap();
        let list_status = if status == 503 { 503 } else { 200 };
        assert_eq!(code.as_u16(), list_status);
        assert_eq!(
            xml.contains(&format!("<loc>{ORIGIN}/sketches</loc>")),
            list_status == 200
        );
        assert!(!xml.contains("?tag="));
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            xml.contains(&format!("<loc>{ORIGIN}{path}</loc>")),
            status == 200
        );
        let (_, _, index) = call(&app, "GET", "/sitemap.xml", None, None, None).await;
        assert!(index.contains(sitemap));
        for case in vectors["sketch_indexes"].as_array().unwrap() {
            let url = case["input"].as_str().unwrap();
            let filtered = case["filtered"].as_bool().unwrap();
            for method in ["GET", "HEAD"] {
                let (code, headers, bytes) =
                    send_raw_request(&app, method, url, None, &[], vec![]).await;
                assert_eq!(code.as_u16(), list_status, "{method} {url} {phase}");
                assert_eq!(headers[header::CACHE_CONTROL], "no-store");
                assert_eq!(
                    headers.contains_key("x-robots-tag"),
                    filtered || list_status == 503
                );
                if method == "HEAD" {
                    assert!(bytes.is_empty());
                    continue;
                }
                let html = String::from_utf8(bytes.to_vec()).unwrap();
                assert!(html.contains("Chuyện văn chương do Vink biên tập"));
                assert!(html.contains(&format!("{ORIGIN}/sketches")));
                assert!(!html.contains("private-reason"));
                if list_status == 503 {
                    assert!(
                        html.contains("Chưa tải được danh sách Nét") && html.contains("Thử lại")
                    );
                    assert!(!html.contains("Chưa có Nét nào"));
                } else if filtered {
                    assert!(
                        html.contains("Không có Nét nào mang thẻ này")
                            && html.contains("Xem mọi Nét")
                    );
                } else {
                    assert_eq!(html.contains("Chưa có Nét nào"), status != 200);
                    assert_eq!(html.contains(&path), status == 200);
                }
            }
        }
        for case in vectors["sketch_documents"].as_array().unwrap() {
            let input = case["input"].as_str().unwrap();
            let location = case["location"].as_str().filter(|_| status == 200);
            for (method, probe) in [("GET", false), ("HEAD", false), ("HEAD", true)] {
                let mut request = Request::builder()
                    .method(method)
                    .uri(input)
                    .header(header::IF_NONE_MATCH, "*");
                if probe {
                    request = request.header("x-vink-document", "1");
                }
                let response = exchange(&app, request.body(Body::empty()).unwrap()).await;
                let headers = response.headers();
                assert_eq!(
                    response.status().as_u16(),
                    if location.is_some() { 301 } else { status },
                    "{phase} {method} {input} probe={probe}"
                );
                assert_eq!(headers[header::CACHE_CONTROL], "no-store");
                assert_eq!(
                    headers.get(header::LOCATION).map(|h| h.to_str().unwrap()),
                    location
                );
                assert_eq!(
                    headers.contains_key("x-vink-public-path"),
                    probe && location.is_none() && status == 200
                );
                let html = String::from_utf8(
                    response
                        .into_body()
                        .collect()
                        .await
                        .unwrap()
                        .to_bytes()
                        .to_vec(),
                )
                .unwrap();
                if method == "HEAD" {
                    assert!(html.is_empty());
                }
                if method == "GET" && location.is_none() && status == 200 {
                    for expected in [
                        "Ne\u{301}t thử",
                        "Do\u{300}ng thử",
                        "<blockquote",
                        "Nguồn kiểm thử",
                        "Viết dòng thử.",
                        "Ban biên tập Vink",
                        "og:title",
                        "og:description",
                        "rel=\"canonical\"",
                    ] {
                        assert!(html.contains(expected), "missing {expected}");
                    }
                } else {
                    for private in [
                        "Ne\u{301}t thử",
                        "Do\u{300}ng thử",
                        "private-reason",
                        "og:title",
                        "rel=\"canonical\"",
                    ] {
                        assert!(!html.contains(private), "{phase} leaked {private}");
                    }
                }
            }
        }
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn sketch_read_is_not_a_work_view_or_author_publication(pool: PgPool) {
    let vink = setup(&pool).await;
    let id = Uuid::now_v7();
    let tag = create_tag(&vink).await;
    let approval = submit(&vink, id, 1, tag, Pointer::Never).await;
    reputation_http::authors(&pool, 3).await;
    reputation_http::project(&pool, 3).await;
    vink_app::persistence::reputation::set_activation(&pool, true, "fixture")
        .await
        .unwrap();
    reputation_http::historical(&pool).await;
    vink.edit_sketch(admin(), Change::Publish(approval))
        .await
        .unwrap();
    let app = reputation_http::public_router(&pool, true);
    let path = format!("/sketches/{id}/net-thu");
    assert_eq!(
        call(&app, "GET", &path, None, None, None).await.0,
        StatusCode::OK
    );
    vink_app::persistence::reputation_statistics::refresh(&pool, true)
        .await
        .unwrap();
    // Discovery TOP is specified but not implemented. Check the live author board.
    for path in [
        "/api/v1/works",
        "/api/v1/reputation/boards/rating/week",
        &format!("/api/v1/authors/test-{}", ADMIN.simple()),
    ] {
        let (code, _, body) = call(&app, "GET", path, None, None, None).await;
        assert_eq!(code, StatusCode::OK, "{path} {body}");
        assert!(
            !body.contains(&id.to_string()) && !body.contains("Ne\u{301}t thử"),
            "{path}"
        );
    }
    let seen:bool=sqlx::query_scalar("SELECT EXISTS(SELECT FROM works WHERE id=$1) OR EXISTS(SELECT FROM work_view_totals WHERE work_id=$1)").bind(id).fetch_one(&pool).await.unwrap();
    assert!(!seen);
}
