//! #1372 (MOD-04): the author reads who decided each version of their own work. Only a Moderator is
//! named, by the current public profile, for every decision whatever its age.
use super::*;
use prost::Message;
use time::OffsetDateTime;
use time::macros::datetime;
use vink_app::application::social_retirement::SocialRetirement;
use vink_app::domain::moderation::DecisionReason;
use vink_app::domain::moderation::authority::ReviewActor;
use vink_app::domain::moderation::case::{CaseVerdict, CaseVersion};
use vink_app::http::proto::publication_pb;
use vink_app::persistence::moderation::{
    CaseCommand, case_command, conclude_case, open_intervention_case,
};

const PEN_NAME: &str = "An Nhiên";
const RENAMED: &str = "Nhiên An";
const AVATAR: &str = "robot-but-do";

fn review_path() -> String {
    format!("/api/v1/works/{}/publication/review", dev_seed::SAMPLE_WORK)
}

/// The decisions of the sample work by version, after checking that both codecs agree on every
/// source field and that neither carries the reviewer's account ID, handle or profile link.
async fn decisions(app: &Router, forbidden: &[String]) -> std::collections::BTreeMap<i64, Value> {
    let author = Some(dev_seed::SAMPLE_AUTHOR);
    let (status, cache, body) = call(app, "GET", &review_path(), author, None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(cache.as_deref(), Some("no-store"));
    let (status, headers, bytes) = send_raw_request(
        app,
        "GET",
        &review_path(),
        author,
        &[("accept", "application/protobuf")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/protobuf");
    let raw = String::from_utf8_lossy(&bytes).into_owned();
    for secret in forbidden {
        assert!(!body.contains(secret), "JSON leaks {secret}");
        assert!(!raw.contains(secret), "Protobuf leaks {secret}");
    }
    let wire = publication_pb::AuthorWorkReview::decode(bytes.as_slice()).unwrap();
    let data = json(&body);
    let list = data["decisions"].as_array().unwrap();
    assert_eq!(list.len(), wire.decisions.len());
    for (json, pb) in list.iter().zip(&wire.decisions) {
        assert_eq!(json["decision_version"], pb.decision_version);
        assert_eq!(json["decided_by"].as_str(), pb.decided_by.as_deref());
        let reviewer = json.get("reviewer");
        assert_eq!(reviewer.is_some(), pb.reviewer.is_some());
        if let (Some(json), Some(pb)) = (reviewer, &pb.reviewer) {
            assert_eq!(json["pen_name"], pb.pen_name);
            let avatar = pb.avatar.as_ref();
            assert_eq!(json["avatar"]["id"].as_str(), avatar.map(|a| a.id.as_str()));
            assert_eq!(
                json["avatar"]["url_128"].as_str(),
                avatar.map(|a| a.url_128.as_str())
            );
            let keys: Vec<_> = json.as_object().unwrap().keys().collect();
            assert!(
                keys.iter()
                    .all(|key| ["pen_name", "avatar"].contains(&key.as_str()))
            );
        }
    }
    list.iter()
        .map(|decision| {
            (
                decision["decision_version"].as_i64().unwrap(),
                decision.clone(),
            )
        })
        .collect()
}

/// One stored decision of the sample revision, as the append-only history keeps it.
async fn record(
    pool: &PgPool,
    version: i64,
    outcome: &str,
    provenance: &str,
    actor: Option<PrincipalId>,
    at: OffsetDateTime,
) {
    sqlx::query(
        "INSERT INTO work_revision_decision_history
           (id, work_id, revision_id, decision_version, moderation, policy_version,
            provenance_kind, policy_reason_code, actor_id, reason, created_at)
         VALUES ($1, $2, $3, $4, $5, 1, $6, $7, $8, $9, $10)",
    )
    .bind(Uuid::now_v7())
    .bind(dev_seed::SAMPLE_WORK)
    .bind(dev_seed::SAMPLE_REVISION)
    .bind(version)
    .bind(outcome)
    .bind(provenance)
    .bind((provenance == "ai_rejected").then_some("safety_policy"))
    .bind(actor.map(|actor| actor.as_uuid()))
    .bind(actor.map(|_| "Lời nhắn của người duyệt"))
    .bind(at)
    .execute(pool)
    .await
    .unwrap();
}

/// AC-01 to AC-04 over the five provenances, then a rename and a deleted account.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_review_names_the_source_and_only_a_public_moderator(pool: PgPool) {
    let app = app(&pool).await;
    let moderator = handle::create(&pool, "review-moderator", PEN_NAME).await;
    let unlisted = Uuid::now_v7();
    sqlx::query("INSERT INTO principals (id, display_name) VALUES ($1, 'Không hồ sơ')")
        .bind(unlisted)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE author_profiles SET avatar_id = $2 WHERE principal_id = $1")
        .bind(moderator.as_uuid())
        .bind(AVATAR)
        .execute(&pool)
        .await
        .unwrap();
    let store = PgStore::new(pool.clone());
    let own_handle = store.own_handle(moderator).await.unwrap().handle;
    let forbidden = [
        moderator.to_string(),
        own_handle.clone(),
        unlisted.to_string(),
        dev_seed::OTHER_PRINCIPAL.to_string(),
        "Không hồ sơ".to_owned(),
    ];
    let admin = PrincipalId::from_uuid(dev_seed::OTHER_PRINCIPAL);
    let old = datetime!(2026-11-20 08:00 UTC);
    let now = datetime!(2026-12-28 08:00 UTC);
    let someone = PrincipalId::from_uuid(unlisted);
    for (version, outcome, provenance, actor, at) in [
        (21, "approved", "legacy_bootstrap", None, old),
        (22, "approved", "ai_approved", None, old),
        (23, "rejected", "ai_rejected", None, old),
        (24, "rejected", "moderator", Some(moderator), old),
        (25, "approved", "admin", Some(admin), now),
        (26, "approved", "moderator", Some(moderator), now),
        (27, "rejected", "moderator", Some(someone), now),
    ] {
        record(&pool, version, outcome, provenance, actor, at).await;
    }

    let read = decisions(&app, &forbidden).await;
    // An unrecorded source leaves the keys out; it is never a bot.
    assert!(read[&21].get("decided_by").is_none() && read[&21].get("reviewer").is_none());
    for (version, source) in [
        (22, "bot"),
        (23, "bot"),
        (24, "moderator"),
        (25, "admin"),
        (26, "moderator"),
        (27, "moderator"),
    ] {
        assert_eq!(read[&version]["decided_by"], source, "version {version}");
    }
    for version in [22, 23, 25, 27] {
        assert!(
            read[&version].get("reviewer").is_none(),
            "version {version}"
        );
    }
    // The same Moderator reads the same on a decision made long before the field existed.
    assert_eq!(read[&24]["reviewer"], read[&26]["reviewer"]);
    let reviewer = &read[&26]["reviewer"];
    assert_eq!(reviewer["pen_name"], PEN_NAME);
    assert_eq!(reviewer["avatar"]["id"], AVATAR);
    for size in ["url_128", "url_256"] {
        assert!(!reviewer["avatar"][size].as_str().unwrap().is_empty());
    }

    // AC-04: nobody else reads the review, the deciding Moderator included.
    for stranger in [dev_seed::OTHER_PRINCIPAL, moderator.as_uuid()] {
        let (status, _, body) = call(&app, "GET", &review_path(), Some(stranger), None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(!body.contains(PEN_NAME));
    }

    // AC-03: the current pen name, then nothing once the account is gone.
    sqlx::query("UPDATE principals SET display_name = $2 WHERE id = $1")
        .bind(moderator.as_uuid())
        .bind(RENAMED)
        .execute(&pool)
        .await
        .unwrap();
    let renamed = decisions(&app, &forbidden).await;
    for version in [24, 26] {
        assert_eq!(renamed[&version]["reviewer"]["pen_name"], RENAMED);
    }
    store
        .fence_social_retirement(SocialRetirement::new(moderator, Uuid::new_v4()).unwrap())
        .await
        .unwrap();
    let names = [PEN_NAME, RENAMED, AVATAR, "Tài khoản đã xóa"].map(str::to_owned);
    let gone = decisions(&app, &[forbidden.as_slice(), names.as_slice()].concat()).await;
    for version in [24, 26] {
        assert_eq!(gone[&version]["decided_by"], "moderator");
        assert!(gone[&version].get("reviewer").is_none());
    }
}

/// The review case path records the concluding Moderator, so a real decision names them too.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_concluded_case_names_its_moderator_to_the_author(pool: PgPool) {
    let app = app(&pool).await;
    let moderator = handle::create(&pool, "case-moderator", PEN_NAME).await;
    appoint(&pool, moderator.as_uuid()).await;
    let actor = ReviewActor::Moderator(moderator);
    let now = OffsetDateTime::now_utc();
    let opened = open_intervention_case(
        &pool,
        actor,
        WorkId::from_uuid(dev_seed::SAMPLE_WORK),
        RevisionId::from_uuid(dev_seed::SAMPLE_REVISION),
        now,
    )
    .await
    .unwrap();
    let claimed = case_command(
        &pool,
        actor,
        opened,
        CaseVersion::FIRST,
        CaseCommand::Claim,
        now,
    )
    .await
    .unwrap()
    .version();
    conclude_case(
        &pool,
        actor,
        opened,
        claimed,
        CaseVerdict::Reject,
        Some(DecisionReason::parse("Cần sửa phần trích dẫn").unwrap()),
        now,
    )
    .await
    .unwrap();
    let read = decisions(&app, &[moderator.to_string()]).await;
    let (_, latest) = read.last_key_value().unwrap();
    assert_eq!(latest["is_current"], true);
    assert_eq!(latest["outcome"], "rejected");
    assert_eq!(latest["reason_message"], "Cần sửa phần trích dẫn");
    assert_eq!(latest["decided_by"], "moderator");
    assert_eq!(latest["reviewer"]["pen_name"], PEN_NAME);
}
