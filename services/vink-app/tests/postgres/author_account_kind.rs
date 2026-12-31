//! End-to-end PostgreSQL tests for #1288 (EPIC #1269 slice 09A): every in-scope Product and
//! Staff endpoint reports `account_kind = "bot"` in both JSON and Protobuf while omitting the
//! field on Product member responses, retired identities and anonymous Reader replacements.

use prost::Message;
use time::OffsetDateTime;
use time::macros::datetime;
use vink_app::application::follow::SetFollowInput;
use vink_app::application::saved_works::SavedWorksStore;
use vink_app::application::social_retirement::SocialRetirement;
use vink_app::domain::document::DocumentData;
use vink_app::domain::ids::CaseId;
use vink_app::domain::moderation::authority::ReviewActor;
use vink_app::domain::moderation::case::{CaseVerdict, CaseVersion};
use vink_app::domain::moderation::{DecisionReason, ReviewLevel};
use vink_app::domain::principal::PenName;
use vink_app::domain::saved_work::{SaveIntent, SavedGeneration, SavedWorkKey, SetSaved};
use vink_app::http::proto::{
    common_pb, discovery_pb, follow_pb, profile_pb, publication_pb, saved_works_pb,
    vink::staff::moderation::v1 as staff_pb,
};
use vink_app::persistence::{PgStore, bot, moderation};

use super::*;

pub(super) async fn publish_bot_work(
    pool: &PgPool,
    admin: PrincipalId,
    bot: PrincipalId,
    title: &str,
    body: &str,
) -> (Uuid, Uuid) {
    let vink = Vink::new(PgStore::new(pool.clone()));
    let work = WorkId::from_uuid(Uuid::now_v7());
    vink.create_draft(
        Some(bot),
        work,
        DocumentData {
            format: "markdown".into(),
            source: format!("# {title}\n\n{body}"),
        },
    )
    .await
    .unwrap();
    let snap = vink
        .capture_snapshot(Some(bot), work, &format!("snap-{}", work.as_uuid()), 1, 1)
        .await
        .unwrap();
    let rev = snap.revision_id;
    vink.request_public_with_level(
        Some(bot),
        work,
        &format!("sub-{}", work.as_uuid()),
        rev,
        1,
        ReviewLevel::Admin,
    )
    .await
    .unwrap();
    let case_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM moderation_cases
          WHERE work_id = $1 AND revision_id = $2
            AND state IN ('queued', 'claimed', 'escalated')
            AND subject_kind = 'work_revision'",
    )
    .bind(work.as_uuid())
    .bind(rev.as_uuid())
    .fetch_one(pool)
    .await
    .unwrap();
    let claimed = moderation::case_command(
        pool,
        ReviewActor::Admin(admin),
        CaseId::from_uuid(case_id),
        CaseVersion::FIRST,
        moderation::CaseCommand::Claim,
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap()
    .version();
    moderation::conclude_case(
        pool,
        ReviewActor::Admin(admin),
        CaseId::from_uuid(case_id),
        claimed,
        CaseVerdict::Approve,
        Some(DecisionReason::parse("Duyệt bài bot kiểm thử #1288").unwrap()),
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    (work.as_uuid(), rev.as_uuid())
}

const PB_ACCEPT: &str = "application/protobuf";
const SESSION: (&str, &str) = ("cookie", "__Host-vink_session=account-kind-session-1288");

async fn get_json(app: &Router, path: &str, actor: Option<Uuid>, extra: &[(&str, &str)]) -> Value {
    let mut request = Request::builder().method("GET").uri(path);
    let staff = path.starts_with("/api/v1/staff/");
    if let Some(id) = actor {
        request = if staff {
            request
                .header(header::COOKIE, format!("{STAFF_SESSION_COOKIE}=staff-{id}"))
                .header(header::ORIGIN, STAFF_ORIGIN)
        } else {
            request.header("x-test-principal", id.to_string())
        };
    }
    for (k, v) in extra {
        request = request.header(*k, *v);
    }
    let response = exchange(app, request.body(Body::empty()).unwrap()).await;
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        status,
        StatusCode::OK,
        "GET {path}: {}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes).unwrap()
}

async fn get_pb<T: Message + Default>(
    app: &Router,
    path: &str,
    actor: Option<Uuid>,
    extra: &[(&str, &str)],
) -> T {
    let mut request = Request::builder()
        .method("GET")
        .uri(path)
        .header(header::ACCEPT, PB_ACCEPT);
    let staff = path.starts_with("/api/v1/staff/");
    if let Some(id) = actor {
        request = if staff {
            request
                .header(header::COOKIE, format!("{STAFF_SESSION_COOKIE}=staff-{id}"))
                .header(header::ORIGIN, STAFF_ORIGIN)
        } else {
            request.header("x-test-principal", id.to_string())
        };
    }
    for (k, v) in extra {
        request = request.header(*k, *v);
    }
    let response = exchange(app, request.body(Body::empty()).unwrap()).await;
    let status = response.status();
    let ct = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(status, StatusCode::OK, "GET pb {path}");
    assert_eq!(ct.as_deref(), Some(PB_ACCEPT), "GET pb {path} content-type");
    T::decode(bytes.as_ref()).unwrap()
}

async fn create_bot_with_handle(pool: &PgPool, name: &str) -> (PrincipalId, String) {
    let store = PgStore::new(pool.clone());
    let created = bot::create(&store, Uuid::now_v7(), &PenName::parse(name).unwrap())
        .await
        .unwrap();
    let principal = created.bound.principal;
    let handle = store.own_handle(principal).await.unwrap().handle;
    (principal, handle)
}

async fn create_member_with_handle(pool: &PgPool, name: &str, seed: &str) -> (PrincipalId, String) {
    let id = super::handle::create(pool, seed, name).await;
    sqlx::query(
        r#"UPDATE author_profiles
              SET policies = policies || '{"following_list":"everyone","following_count":"everyone"}'::jsonb
            WHERE principal_id = $1"#,
    )
        .bind(id.as_uuid())
        .execute(pool)
        .await
        .unwrap();
    let handle = PgStore::new(pool.clone())
        .own_handle(id)
        .await
        .unwrap()
        .handle;
    (id, handle)
}

async fn set_work_control(pool: &PgPool, work: Uuid, revision: Uuid, state: &str) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(work)
        .execute(&mut *tx)
        .await
        .unwrap();
    match state {
        "review_withdrawn" => {
            sqlx::query(
                "INSERT INTO work_publications (
                     work_id, lifecycle, audience, generation, intent_revision_id, intent_generation,
                     review_withdrawn_revision_id, review_withdrawn_intent_generation, ever_public
                 ) VALUES ($1, 'active', 'public', 2, $2, 2, $2, 2, ARRAY[$2]::uuid[])
                 ON CONFLICT (work_id) DO UPDATE SET
                     lifecycle = 'active', audience = 'public', generation = work_publications.generation + 1,
                     intent_revision_id = $2, intent_generation = work_publications.generation + 1,
                     pointer_revision_id = NULL, pointer_intent_generation = NULL,
                     review_withdrawn_revision_id = $2, review_withdrawn_intent_generation = work_publications.generation + 1,
                     hidden_revision_id = NULL, hidden_intent_generation = NULL,
                     deletion_provenance = NULL, tombstone_revision_id = NULL, tombstone_intent_generation = NULL",
            )
            .bind(work)
            .bind(revision)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        "hidden" => {
            sqlx::query(
                "UPDATE work_publications SET audience = 'private', generation = generation + 1,
                        intent_revision_id = NULL, intent_generation = NULL,
                        review_withdrawn_revision_id = NULL, review_withdrawn_intent_generation = NULL,
                        hidden_revision_id = $2, hidden_intent_generation = 2 WHERE work_id = $1",
            )
            .bind(work)
            .bind(revision)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        "author_deleted" => {
            sqlx::query(
                "UPDATE work_publications SET lifecycle = 'author_deleted', generation = generation + 1,
                        hidden_revision_id = NULL, hidden_intent_generation = NULL,
                        deletion_provenance = 'tombstone', tombstone_revision_id = $2,
                        tombstone_intent_generation = 2 WHERE work_id = $1",
            )
            .bind(work)
            .bind(revision)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        other => panic!("unexpected state {other}"),
    }
    tx.commit().await.unwrap();
}

fn author_kind_of(projection: &common_pb::AuthorProjection) -> Option<&str> {
    use common_pb::author_projection::Kind;
    match projection.kind.as_ref() {
        Some(Kind::Linked(author)) => author.account_kind.as_deref(),
        Some(Kind::Unavailable(label)) => label.account_kind.as_deref(),
        Some(Kind::Deleted(label)) => label.account_kind.as_deref(),
        None => None,
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn product_and_staff_apis_expose_bot_account_kind_across_both_codecs(pool: PgPool) {
    let app = app(&pool).await;
    let store = PgStore::new(pool.clone());
    sqlx::query("UPDATE author_handle_rollout SET ready = true WHERE singleton")
        .execute(&pool)
        .await
        .unwrap();

    let (bot_id, bot_handle) = create_bot_with_handle(&pool, "Bot Gợi Chuyện").await;
    let (member_id, member_handle) =
        create_member_with_handle(&pool, "Thành viên Minh", "thanh-vien-minh").await;
    let (reader_id, reader_handle) =
        create_member_with_handle(&pool, "Người đọc Lan", "nguoi-doc-lan").await;
    let admin_id = PrincipalId::from_uuid(dev_seed::OTHER_PRINCIPAL);
    moderation::add_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "fixture",
        admin_id,
        None,
    )
    .await
    .unwrap();

    let (bot_work, _) =
        publish_bot_work(&pool, admin_id, bot_id, "Bài Bot Gợi", "Dòng của bot.").await;
    let member_work = Uuid::now_v7();
    super::conditional_reads::publish(
        &pool,
        member_work,
        member_id.as_uuid(),
        "Bài Thành Viên",
        "Dòng của thành viên.",
        datetime!(2026-12-01 08:00:00 UTC),
    )
    .await;

    // Reader follows both bot and member, saves bot work, and records a recent read of bot work.
    for target in [bot_handle.as_str(), member_handle.as_str()] {
        store
            .set_follow(
                reader_id,
                target,
                SetFollowInput {
                    command_id: Uuid::new_v4(),
                    expected_order: 0,
                    following: true,
                },
            )
            .await
            .unwrap();
    }
    store
        .set_membership(SetSaved {
            key: SavedWorkKey {
                principal: reader_id,
                work: WorkId::from_uuid(bot_work),
            },
            desired: SaveIntent::Saved,
            expected_generation: SavedGeneration::FIRST,
        })
        .await
        .unwrap();
    let principal_header = reader_id.as_uuid().to_string();
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/me/recent-reads")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ORIGIN, ORIGIN)
        .header("x-test-principal", &principal_header)
        .header("x-vink-expected-principal", &principal_header)
        .body(Body::from(
            serde_json::to_vec(&json!({
                "work_id": bot_work,
                "event_id": Uuid::now_v7(),
            }))
            .unwrap(),
        ))
        .unwrap();
    let res = exchange(&app, req).await;
    assert_eq!(res.status(), StatusCode::OK);

    // 1. Works list & 2. Works search
    for path in ["/api/v1/works", "/api/v1/works?q=Gợi"] {
        let list_json = get_json(&app, path, None, &[]).await;
        let works = list_json["works"].as_array().unwrap();
        let bot_card = works
            .iter()
            .find(|w| w["work_id"] == bot_work.to_string())
            .unwrap();
        assert_eq!(bot_card["author"]["account_kind"], "bot", "{path}");
        if let Some(member_card) = works
            .iter()
            .find(|w| w["work_id"] == member_work.to_string())
        {
            assert!(
                member_card["author"].get("account_kind").is_none(),
                "{path} member must omit account_kind"
            );
        }

        let list_pb: discovery_pb::WorkList = get_pb(&app, path, None, &[]).await;
        let bot_card_pb = list_pb
            .works
            .iter()
            .find(|w| w.work_id == bot_work.to_string())
            .unwrap();
        assert_eq!(
            author_kind_of(bot_card_pb.author.as_ref().unwrap()),
            Some("bot"),
            "pb {path}"
        );
        if let Some(member_card_pb) = list_pb
            .works
            .iter()
            .find(|w| w.work_id == member_work.to_string())
        {
            assert_eq!(
                author_kind_of(member_card_pb.author.as_ref().unwrap()),
                None,
                "pb {path} member must omit account_kind"
            );
        }
    }

    // 3. Following feed
    let feed_json = get_json(
        &app,
        "/api/v1/me/following-feed",
        Some(reader_id.as_uuid()),
        &[SESSION],
    )
    .await;
    let feed_works = feed_json["works"].as_array().unwrap();
    let bot_feed = feed_works
        .iter()
        .find(|w| w["work_id"] == bot_work.to_string())
        .unwrap();
    assert_eq!(bot_feed["author"]["account_kind"], "bot");
    let member_feed = feed_works
        .iter()
        .find(|w| w["work_id"] == member_work.to_string())
        .unwrap();
    assert!(member_feed["author"].get("account_kind").is_none());

    let feed_pb: discovery_pb::FollowingFeedResponse = get_pb(
        &app,
        "/api/v1/me/following-feed",
        Some(reader_id.as_uuid()),
        &[SESSION],
    )
    .await;
    let Some(discovery_pb::following_feed_response::State::Page(page)) = feed_pb.state else {
        panic!("expected feed page");
    };
    let bot_feed_pb = page
        .works
        .iter()
        .find(|w| w.work_id == bot_work.to_string())
        .unwrap();
    assert_eq!(
        author_kind_of(bot_feed_pb.author.as_ref().unwrap()),
        Some("bot")
    );
    let member_feed_pb = page
        .works
        .iter()
        .find(|w| w.work_id == member_work.to_string())
        .unwrap();
    assert_eq!(
        author_kind_of(member_feed_pb.author.as_ref().unwrap()),
        None
    );

    // 4. Publication & 5. Reader (published)
    for path in [
        format!("/api/v1/works/{bot_work}/publication"),
        format!("/api/v1/works/{bot_work}/reader"),
    ] {
        let j = get_json(&app, &path, None, &[]).await;
        assert_eq!(j["author"]["account_kind"], "bot", "{path}");
    }
    let pub_pb: publication_pb::Publication = get_pb(
        &app,
        &format!("/api/v1/works/{bot_work}/publication"),
        None,
        &[],
    )
    .await;
    assert_eq!(author_kind_of(pub_pb.author.as_ref().unwrap()), Some("bot"));
    let reader_pb: publication_pb::ReaderResponse =
        get_pb(&app, &format!("/api/v1/works/{bot_work}/reader"), None, &[]).await;
    let Some(publication_pb::reader_response::Status::Published(read_pub)) = reader_pb.status
    else {
        panic!("expected published");
    };
    assert_eq!(
        author_kind_of(read_pub.author.as_ref().unwrap()),
        Some("bot")
    );

    // 6. Author profile
    let profile_path = format!("/api/v1/authors/{bot_handle}");
    let profile_json = get_json(&app, &profile_path, None, &[]).await;
    assert_eq!(profile_json["author"]["account_kind"], "bot");
    let profile_pb: profile_pb::AuthorResolution = get_pb(&app, &profile_path, None, &[]).await;
    let Some(profile_pb::author_resolution::State::Current(current)) = profile_pb.state else {
        panic!("expected current profile");
    };
    assert_eq!(current.author.unwrap().account_kind.as_deref(), Some("bot"));

    let member_profile_json =
        get_json(&app, &format!("/api/v1/authors/{member_handle}"), None, &[]).await;
    assert!(member_profile_json["author"].get("account_kind").is_none());

    // 7. Author search
    let search_json = get_json(&app, "/api/v1/authors?q=Bot+Gợi", None, &[]).await;
    assert_eq!(search_json["authors"][0]["account_kind"], "bot");
    let search_pb: discovery_pb::AuthorPage =
        get_pb(&app, "/api/v1/authors?q=Bot+Gợi", None, &[]).await;
    assert_eq!(search_pb.authors[0].account_kind.as_deref(), Some("bot"));

    let member_search_json = get_json(&app, "/api/v1/authors?q=Minh", None, &[]).await;
    assert!(
        member_search_json["authors"][0]
            .get("account_kind")
            .is_none()
    );

    // 8. Follow lists (public & own)
    let pub_following_path = format!("/api/v1/authors/{reader_handle}/following");
    let pub_following_json = get_json(&app, &pub_following_path, None, &[]).await;
    assert!(pub_following_json["author"].get("account_kind").is_none());
    let bot_person = pub_following_json["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["handle"] == bot_handle)
        .unwrap();
    assert_eq!(bot_person["account_kind"], "bot");
    let member_person = pub_following_json["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["handle"] == member_handle)
        .unwrap();
    assert!(member_person.get("account_kind").is_none());

    let pub_following_pb: follow_pb::PublicRelationshipListResponse =
        get_pb(&app, &pub_following_path, None, &[]).await;
    let Some(follow_pb::public_relationship_list_response::State::Page(pub_page)) =
        pub_following_pb.state
    else {
        panic!("expected public following page");
    };
    assert_eq!(
        pub_page
            .people
            .iter()
            .find(|p| p.handle == bot_handle)
            .unwrap()
            .account_kind
            .as_deref(),
        Some("bot")
    );

    let followers_path = format!("/api/v1/authors/{bot_handle}/followers");
    let followers = get_json(&app, &followers_path, None, &[]).await;
    assert_eq!(followers["author"]["account_kind"], "bot");
    let followers: follow_pb::PublicRelationshipListResponse =
        get_pb(&app, &followers_path, None, &[]).await;
    let Some(follow_pb::public_relationship_list_response::State::Page(page)) = followers.state
    else {
        panic!("expected public followers page");
    };
    assert_eq!(page.author.unwrap().account_kind.as_deref(), Some("bot"));

    // Exercise the directory projection via the test principal, not automation admission.
    let own_path = "/api/v1/me/relationships/followers";
    let own = get_json(&app, own_path, Some(bot_id.as_uuid()), &[SESSION]).await;
    assert_eq!(own["author"]["account_kind"], "bot");
    assert_eq!(own["people"][0]["author"]["handle"], reader_handle);
    let own: follow_pb::OwnRelationshipListResponse =
        get_pb(&app, own_path, Some(bot_id.as_uuid()), &[SESSION]).await;
    let Some(follow_pb::own_relationship_list_response::State::Page(page)) = own.state else {
        panic!("expected own followers page");
    };
    assert_eq!(page.author.unwrap().account_kind.as_deref(), Some("bot"));
    assert_eq!(page.people[0].author.as_ref().unwrap().account_kind, None);

    let own_following_json = get_json(
        &app,
        "/api/v1/me/relationships/following",
        Some(reader_id.as_uuid()),
        &[SESSION],
    )
    .await;
    assert!(own_following_json["author"].get("account_kind").is_none());
    let own_bot = own_following_json["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["author"]["handle"] == bot_handle)
        .unwrap();
    assert_eq!(own_bot["author"]["account_kind"], "bot");

    let own_following_pb: follow_pb::OwnRelationshipListResponse = get_pb(
        &app,
        "/api/v1/me/relationships/following",
        Some(reader_id.as_uuid()),
        &[SESSION],
    )
    .await;
    let Some(follow_pb::own_relationship_list_response::State::Page(own_page)) =
        own_following_pb.state
    else {
        panic!("expected own following page");
    };
    assert_eq!(
        own_page
            .people
            .iter()
            .find(|p| p.author.as_ref().unwrap().handle == bot_handle)
            .unwrap()
            .author
            .as_ref()
            .unwrap()
            .account_kind
            .as_deref(),
        Some("bot")
    );

    // 9. Saved works & 10. Recent reads
    let saved_json = get_json(
        &app,
        "/api/v1/me/saved-works",
        Some(reader_id.as_uuid()),
        &[],
    )
    .await;
    assert_eq!(saved_json["items"][0]["author"]["account_kind"], "bot");
    let saved_pb: saved_works_pb::SavedWorksPage = get_pb(
        &app,
        "/api/v1/me/saved-works",
        Some(reader_id.as_uuid()),
        &[],
    )
    .await;
    let Some(saved_works_pb::saved_work_row::Kind::Readable(saved_row)) =
        saved_pb.items[0].kind.as_ref()
    else {
        panic!("expected readable saved work");
    };
    assert_eq!(
        author_kind_of(saved_row.author.as_ref().unwrap()),
        Some("bot")
    );

    let recent_json = get_json(
        &app,
        "/api/v1/me/recent-reads",
        Some(reader_id.as_uuid()),
        &[("x-vink-expected-principal", principal_header.as_str())],
    )
    .await;
    assert_eq!(recent_json["items"][0]["author"]["account_kind"], "bot");
    let recent_pb: saved_works_pb::RecentReads = get_pb(
        &app,
        "/api/v1/me/recent-reads",
        Some(reader_id.as_uuid()),
        &[("x-vink-expected-principal", principal_header.as_str())],
    )
    .await;
    assert_eq!(
        author_kind_of(recent_pb.items[0].author.as_ref().unwrap()),
        Some("bot")
    );

    // AC-07: Staff member list & detail return exact account_kind for both bot and member.
    let staff_page_json =
        get_json(&app, "/api/v1/staff/members", Some(admin_id.as_uuid()), &[]).await;
    let staff_items = staff_page_json["items"].as_array().unwrap();
    assert_eq!(
        staff_items
            .iter()
            .find(|m| m["principal_id"] == bot_id.as_uuid().to_string())
            .unwrap()["account_kind"],
        "bot"
    );
    assert_eq!(
        staff_items
            .iter()
            .find(|m| m["principal_id"] == member_id.as_uuid().to_string())
            .unwrap()["account_kind"],
        "member"
    );
    let staff_bot_json = get_json(
        &app,
        &format!("/api/v1/staff/members/{bot_id}"),
        Some(admin_id.as_uuid()),
        &[],
    )
    .await;
    assert_eq!(staff_bot_json["account_kind"], "bot");
    let staff_member_json = get_json(
        &app,
        &format!("/api/v1/staff/members/{member_id}"),
        Some(admin_id.as_uuid()),
        &[],
    )
    .await;
    assert_eq!(staff_member_json["account_kind"], "member");

    let staff_page_pb: staff_pb::MemberPage =
        get_pb(&app, "/api/v1/staff/members", Some(admin_id.as_uuid()), &[]).await;
    assert_eq!(
        staff_page_pb
            .items
            .iter()
            .find(|m| m.principal_id == bot_id.as_uuid().to_string())
            .unwrap()
            .account_kind
            .as_deref(),
        Some("bot")
    );
    assert_eq!(
        staff_page_pb
            .items
            .iter()
            .find(|m| m.principal_id == member_id.as_uuid().to_string())
            .unwrap()
            .account_kind
            .as_deref(),
        Some("member")
    );
    let staff_bot_pb: staff_pb::Member = get_pb(
        &app,
        &format!("/api/v1/staff/members/{bot_id}"),
        Some(admin_id.as_uuid()),
        &[],
    )
    .await;
    assert_eq!(staff_bot_pb.account_kind.as_deref(), Some("bot"));
    let staff_member_pb: staff_pb::Member = get_pb(
        &app,
        &format!("/api/v1/staff/members/{member_id}"),
        Some(admin_id.as_uuid()),
        &[],
    )
    .await;
    assert_eq!(staff_member_pb.account_kind.as_deref(), Some("member"));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn review_withdrawn_exposes_bot_kind_while_hidden_deleted_and_retired_stay_neutral(
    pool: PgPool,
) {
    let app = app(&pool).await;
    let store = PgStore::new(pool.clone());
    sqlx::query("UPDATE author_handle_rollout SET ready = true WHERE singleton")
        .execute(&pool)
        .await
        .unwrap();

    let (bot_id, bot_handle) = create_bot_with_handle(&pool, "Bot Thu Hồi").await;
    let (member_id, _) = create_member_with_handle(&pool, "Thành viên Thu Hồi", "tv-thu-hoi").await;
    let (reader_id, _) = create_member_with_handle(&pool, "Độc giả Thu Hồi", "dg-thu-hoi").await;
    let subject = Uuid::now_v7();
    let (admin_id, _) =
        create_member_with_handle(&pool, "Quản trị Thu Hồi", &subject.to_string()).await;
    moderation::grant_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "fixture",
        admin_id,
        None,
        Some(&FixtureInvalidation(subject)),
    )
    .await
    .unwrap();

    let (bot_work, bot_rev) =
        publish_bot_work(&pool, admin_id, bot_id, "Bài Bot Thu Hồi", "Nội dung.").await;
    let member_work = Uuid::now_v7();
    let member_rev = super::conditional_reads::publish(
        &pool,
        member_work,
        member_id.as_uuid(),
        "Bài Member Thu Hồi",
        "Nội dung.",
        datetime!(2026-12-01 08:00:00 UTC),
    )
    .await;

    store
        .set_membership(SetSaved {
            key: SavedWorkKey {
                principal: reader_id,
                work: WorkId::from_uuid(bot_work),
            },
            desired: SaveIntent::Saved,
            expected_generation: SavedGeneration::FIRST,
        })
        .await
        .unwrap();

    // Non-retired bot review_withdrawn returns account_kind = "bot"; member omits it.
    set_work_control(&pool, bot_work, bot_rev, "review_withdrawn").await;
    set_work_control(&pool, member_work, member_rev, "review_withdrawn").await;
    let reader_path = format!("/api/v1/works/{bot_work}/reader");
    let withdrawn_json = get_json(&app, &reader_path, None, &[]).await;
    assert_eq!(withdrawn_json["status"], "review_withdrawn");
    assert_eq!(withdrawn_json["author_name"], "Bot Thu Hồi");
    assert_eq!(withdrawn_json["account_kind"], "bot");

    let withdrawn_pb: publication_pb::ReaderResponse = get_pb(&app, &reader_path, None, &[]).await;
    let Some(publication_pb::reader_response::Status::ReviewWithdrawn(row)) = withdrawn_pb.status
    else {
        panic!("expected review_withdrawn");
    };
    assert_eq!(row.account_kind.as_deref(), Some("bot"));

    let member_withdrawn = get_json(
        &app,
        &format!("/api/v1/works/{member_work}/reader"),
        None,
        &[],
    )
    .await;
    assert_eq!(member_withdrawn["status"], "review_withdrawn");
    assert!(member_withdrawn.get("account_kind").is_none());

    // Pre-handle rollout: Unavailable variant still reports bot on review_withdrawn and omits on retired.
    sqlx::query("UPDATE author_handle_rollout SET ready = false WHERE singleton")
        .execute(&pool)
        .await
        .unwrap();
    let pre_rollout = get_json(&app, &reader_path, None, &[]).await;
    assert_eq!(pre_rollout["account_kind"], "bot");
    sqlx::query("UPDATE author_handle_rollout SET ready = true WHERE singleton")
        .execute(&pool)
        .await
        .unwrap();

    // A live bot and a separate work prevent retirement from masking a leak on Reader.
    // The private library retains the current byline until the account is retired (W13/W14).
    advance_bot_day(&pool).await;
    let (other_work, other_rev) =
        publish_bot_work(&pool, admin_id, bot_id, "Bài tự ẩn", "Nội dung.").await;
    store
        .set_membership(SetSaved {
            key: SavedWorkKey {
                principal: reader_id,
                work: WorkId::from_uuid(other_work),
            },
            desired: SaveIntent::Saved,
            expected_generation: SavedGeneration::FIRST,
        })
        .await
        .unwrap();
    set_work_control(&pool, other_work, other_rev, "review_withdrawn").await;
    let other_path = format!("/api/v1/works/{other_work}/reader");
    for state in ["hidden", "author_deleted"] {
        set_work_control(&pool, other_work, other_rev, state).await;
        let reader = get_json(&app, &other_path, None, &[]).await;
        assert_eq!(reader, json!({"status":state, "work_id":other_work}));
        let reader = super::conditional_reads::get_protobuf(&app, &other_path, None).await;
        let work = publication_pb::ReaderWork {
            work_id: other_work.to_string(),
        };
        use publication_pb::reader_response::Status;
        let status = if state == "hidden" {
            Status::Hidden(work)
        } else {
            Status::AuthorDeleted(work)
        };
        let expected = publication_pb::ReaderResponse {
            status: Some(status),
        };
        assert_eq!(reader.status, StatusCode::OK);
        assert_eq!(reader.body, expected.encode_to_vec());

        let saved = get_json(
            &app,
            "/api/v1/me/saved-works",
            Some(reader_id.as_uuid()),
            &[],
        )
        .await;
        let row = saved["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["work_id"] == other_work.to_string())
            .unwrap();
        assert_eq!(row["kind"], state);
        assert_eq!(row["author"]["account_kind"], "bot");
        let saved: saved_works_pb::SavedWorksPage = get_pb(
            &app,
            "/api/v1/me/saved-works",
            Some(reader_id.as_uuid()),
            &[],
        )
        .await;
        use saved_works_pb::saved_work_row::Kind;
        let row = match (state, saved.items[0].kind.as_ref().unwrap()) {
            ("hidden", Kind::Hidden(row)) | ("author_deleted", Kind::AuthorDeleted(row)) => row,
            _ => panic!("expected saved work {state}"),
        };
        assert_eq!(row.work_id, other_work.to_string());
        assert_eq!(author_kind_of(row.author.as_ref().unwrap()), Some("bot"));
    }

    // Retire the bot while still in review_withdrawn (before terminal author_deleted):
    // review_withdrawn, profile and saved-works must not leak account_kind.
    store
        .fence_social_retirement(SocialRetirement::new(bot_id, Uuid::new_v4()).unwrap())
        .await
        .unwrap();
    let kind: Option<String> =
        sqlx::query_scalar("SELECT account_kind FROM public_author_attribution WHERE id = $1")
            .bind(bot_id.as_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kind, None);

    let retired_withdrawn_json = get_json(&app, &reader_path, None, &[]).await;
    assert_eq!(retired_withdrawn_json["author_name"], "Tài khoản đã xóa");
    assert!(retired_withdrawn_json.get("account_kind").is_none());
    let retired_withdrawn_pb: publication_pb::ReaderResponse =
        get_pb(&app, &reader_path, None, &[]).await;
    let Some(publication_pb::reader_response::Status::ReviewWithdrawn(retired_row)) =
        retired_withdrawn_pb.status
    else {
        panic!("expected review_withdrawn");
    };
    assert_eq!(retired_row.account_kind, None);

    let retired_profile = get_json(&app, &format!("/api/v1/authors/{bot_handle}"), None, &[]).await;
    assert_eq!(retired_profile, json!({"state": "gone"}));

    let saved_retired = get_json(
        &app,
        "/api/v1/me/saved-works",
        Some(reader_id.as_uuid()),
        &[],
    )
    .await;
    assert_eq!(saved_retired["items"][0]["work_id"], other_work.to_string());
    assert_eq!(saved_retired["items"][0]["kind"], "author_deleted");
    assert_eq!(saved_retired["items"][0]["author"]["kind"], "deleted");
    assert!(
        saved_retired["items"][0]["author"]
            .get("account_kind")
            .is_none()
    );
    let saved: saved_works_pb::SavedWorksPage = get_pb(
        &app,
        "/api/v1/me/saved-works",
        Some(reader_id.as_uuid()),
        &[],
    )
    .await;
    let Some(saved_works_pb::saved_work_row::Kind::AuthorDeleted(row)) =
        saved.items[0].kind.as_ref()
    else {
        panic!("expected saved tombstone");
    };
    let Some(common_pb::author_projection::Kind::Deleted(label)) =
        row.author.as_ref().unwrap().kind.as_ref()
    else {
        panic!("expected a neutral author");
    };
    assert_eq!(label.account_kind, None);
}
