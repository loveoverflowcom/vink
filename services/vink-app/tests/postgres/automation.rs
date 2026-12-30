//! #1280 bot tokens on real PostgreSQL: the bot's own drafts and tags through the real binding,
//! standing and counters. Identity is scripted; its real tokens are `verify api live
//! --scenario identity-rpc`, and the closed operation list is `http::automation::tests`.

use std::collections::HashSet;
use std::sync::Mutex;

use axum::extract::ConnectInfo;
use prost::Message;
use vink_app::domain::abuse::AUTOMATION_WRITE;
use vink_app::domain::principal::{PenName, SubjectKey, SuspensionReason};
use vink_app::http::proto::{auth_pb, common_pb};
use vink_app::http::wire::MEDIA_TYPE_PROTOBUF;
use vink_app::identity::{AutomationCredential, AutomationFuture};
use vink_app::persistence::{bot, reinstate_principal, suspend_principal};

use super::*;

const ACCOUNT: &str = "/api/v1/auth/session/account";
const SUBJECT: Uuid = Uuid::from_u128(0x018f3c2e_0000_7000_8000_00000000d001);
const UNBOUND: Uuid = Uuid::from_u128(0x018f3c2e_0000_7000_8000_00000000d002);

/// Two tokens of one bot, one of a subject without a bot; a revoked token is refused.
#[derive(Default)]
struct Tokens(Mutex<HashSet<String>>);

impl IdentityResolver for Tokens {
    fn resolve<'a>(&'a self, _: &'a Parts, _: Option<SocketAddr>) -> ResolveFuture<'a> {
        panic!("a bot request never resolves a member credential")
    }

    fn verify_automation<'a>(&'a self, token: &'a str) -> AutomationFuture<'a> {
        let subject = match token {
            _ if self.0.lock().unwrap().contains(token) => None,
            "vink_a1_first" | "vink_a1_second" => Some(SUBJECT),
            "vink_a1_unbound" => Some(UNBOUND),
            _ => None,
        };
        Box::pin(std::future::ready(subject.map_or(
            AutomationCredential::Rejected,
            |id| AutomationCredential::Subject {
                subject: SubjectKey::automation(id),
                expires_at: if token == "vink_a1_second" {
                    time::macros::datetime!(2027-01-25 09:00 UTC)
                } else {
                    time::macros::datetime!(2027-01-24 09:00 UTC)
                },
            },
        )))
    }
}

pub(super) struct Edge {
    pub(super) app: Router,
    tokens: Arc<Tokens>,
    pub(super) bot: PrincipalId,
}

pub(super) async fn edge(pool: &PgPool) -> Edge {
    edge_with_images(pool, false).await
}

pub(super) async fn edge_with_images(pool: &PgPool, images: bool) -> Edge {
    seed(pool).await;
    let store = PgStore::new(pool.clone()).with_image_review(images);
    let name = PenName::parse("Bot thử").unwrap();
    let bot = bot::create(&store, SUBJECT, &name)
        .await
        .unwrap()
        .bound
        .principal;
    let tokens = Arc::new(Tokens::default());
    let app = router(
        AppState::new(
            Vink::new(store),
            tokens.clone(),
            ORIGIN,
            std::path::Path::new("target/site"),
        )
        .with_automation_enabled(true),
    )
    .layer(axum::Extension(ConnectInfo(SocketAddr::from((
        [203, 0, 113, 9],
        50_000,
    )))));
    Edge { app, tokens, bot }
}

impl Edge {
    /// Replace the first credential with the other token for the same automation subject.
    /// The App sees only the resolver's answer, as it does after an Identity revocation.
    pub(super) async fn rotate(&self) {
        let account = async |token: &str| {
            self.call(token, "GET", "/api/v1/auth/session/account", None)
                .await
        };
        let first = "vink_a1_first";
        let (status, before) = account(first).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(before["principal_id"], self.bot.to_string());
        self.tokens.0.lock().unwrap().insert(first.into());
        assert_eq!(account(first).await.0, StatusCode::UNAUTHORIZED);
        let (status, after) = account("vink_a1_second").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(after["principal_id"], before["principal_id"]);
    }

    /// No `Origin` and no cookie, as a program sends it.
    pub(super) async fn call(
        &self,
        token: &str,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let response = exchange(&self.app, request).await;
        let status = response.status();
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "no-store",
            "{method} {path}"
        );
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    pub(super) async fn get_proto(&self, token: &str, path: &str, expected: u16) -> Vec<u8> {
        let request = Request::get(path)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::ACCEPT, MEDIA_TYPE_PROTOBUF)
            .body(Body::empty())
            .unwrap();
        let response = exchange(&self.app, request).await;
        assert_eq!(response.status().as_u16(), expected);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            MEDIA_TYPE_PROTOBUF
        );
        assert!(!response.headers().contains_key(header::SET_COOKIE));
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec()
    }

    pub(super) async fn check_quota(&self, remaining: u32, pending: u32) {
        for (token, expiry) in [
            ("vink_a1_first", "2027-01-24T09:00:00Z"),
            ("vink_a1_second", "2027-01-25T09:00:00Z"),
        ] {
            let (status, body) = self.call(token, "GET", ACCOUNT, None).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(
                body,
                json!({
                    "principal_id":self.bot.to_string(), "display_name":"Bot thử", "account_kind":"bot",
                    "automation":{"token_expires_at":expiry,"new_works_remaining_today":remaining,
                        "pending_reviews":pending,"max_pending_reviews":2}
                })
            );
            let bytes = self.get_proto(token, ACCOUNT, 200).await;
            let pb = auth_pb::CurrentAccount::decode(bytes.as_slice()).unwrap();
            assert_eq!(
                pb,
                auth_pb::CurrentAccount {
                    principal_id: self.bot.to_string(),
                    display_name: "Bot thử".into(),
                    account_kind: "bot".into(),
                    automation: Some(auth_pb::AutomationContext {
                        token_expires_at_rfc3339: expiry.into(),
                        new_works_remaining_today: Some(remaining),
                        pending_reviews: Some(pending),
                        max_pending_reviews: Some(2),
                    }),
                    ..Default::default()
                }
            );
        }
    }

    pub(super) async fn create(&self, token: &str, work: Uuid, text: &str) -> (StatusCode, Value) {
        let body = json!({"work_id": work, "document": {"format": "markdown", "source": text}});
        self.call(token, "POST", "/api/v1/drafts", Some(body)).await
    }

    pub(super) async fn save(
        &self,
        token: &str,
        work: Uuid,
        version: i64,
        text: &str,
    ) -> (StatusCode, Value) {
        let body = json!({
            "expected_version": version,
            "document": {"format": "markdown", "source": text},
        });
        let path = format!("/api/v1/drafts/{work}");
        self.call(token, "PUT", &path, Some(body)).await
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn account_never_guesses_a_quota_on_failure_timeout_or_suspension(pool: PgPool) {
    let edge = edge(&pool).await;
    edge.check_quota(1, 0).await;
    let failed = async |status: u16, expected: &str| {
        let (actual, body) = edge.call("vink_a1_first", "GET", ACCOUNT, None).await;
        assert_eq!(actual.as_u16(), status);
        assert_eq!(code(&body), expected);
        assert!(body.get("automation").is_none());
        let bytes = edge.get_proto("vink_a1_second", ACCOUNT, status).await;
        assert_eq!(
            common_pb::ErrorEnvelope::decode(bytes.as_slice())
                .unwrap()
                .error
                .unwrap()
                .code,
            expected
        );
    };
    // Fail only the quota statement. Directory and profile lookups still work.
    sqlx::query(
        "ALTER TABLE work_publications RENAME COLUMN bot_first_submitted_at TO missing_first",
    )
    .execute(&pool)
    .await
    .unwrap();
    failed(503, "dependency_unavailable").await;
    sqlx::query(
        "ALTER TABLE work_publications RENAME COLUMN missing_first TO bot_first_submitted_at",
    )
    .execute(&pool)
    .await
    .unwrap();
    // PostgreSQL cancels this read at the statement deadline.
    sqlx::raw_sql(
        "CREATE OR REPLACE FUNCTION bot_submission_now() RETURNS timestamptz
                   LANGUAGE sql VOLATILE AS $$ SELECT clock_timestamp() FROM pg_sleep(8) $$",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (status, body) = edge.call("vink_a1_first", "GET", ACCOUNT, None).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable")
    );
    let reason = SuspensionReason::parse("Đình chỉ tài khoản thử").unwrap();
    suspend_principal(&pool, edge.bot, &reason).await.unwrap();
    failed(403, "principal_suspended").await;
}

fn code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or_default()
}

async fn hits(pool: &PgPool, bucket: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT coalesce(sum(hits), 0)::bigint FROM auth_rate_limits WHERE bucket = $1",
    )
    .bind(bucket)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// AC-05, AC-09: replay, stale versions and two tokens on one draft; other people's work is 404.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_bot_writes_its_own_drafts_and_tags_and_sees_nobody_elses(pool: PgPool) {
    let edge = edge(&pool).await;
    let (first, second) = ("vink_a1_first", "vink_a1_second");
    let work = Uuid::now_v7();
    let (status, draft) = edge.create(first, work, "# Mưa\n\nMột dòng").await;
    assert_eq!(status, StatusCode::CREATED, "{draft}");
    let owner: Uuid = sqlx::query_scalar("SELECT owner_id FROM works WHERE id = $1")
        .bind(work)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(owner, edge.bot.as_uuid());

    // Same content at version 1 replays, with either token; other content does not overwrite.
    let (status, replay) = edge.create(second, work, "# Mưa\n\nMột dòng").await;
    assert_eq!(
        (status, &replay["version"]),
        (StatusCode::CREATED, &json!(1))
    );
    let (status, other) = edge.create(first, work, "# Mưa\n\nKhác").await;
    assert!(status.is_client_error(), "{status} {other}");

    // Two tokens save version 1 at once: one wins, the other learns the current version.
    let (a, b) = tokio::join!(
        edge.save(first, work, 1, "# Mưa\n\nBản A"),
        edge.save(second, work, 1, "# Mưa\n\nBản B")
    );
    let a_won = a.0 == StatusCode::OK;
    let (won, lost) = if a_won { (a, b) } else { (b, a) };
    assert_eq!(won.0, StatusCode::OK, "{}", won.1);
    assert_eq!(lost.0, StatusCode::CONFLICT, "{}", lost.1);
    assert_eq!(won.1["version"], 2);
    assert_eq!(code(&lost.1), "version_conflict");
    let error = lost.1["error"].as_object().unwrap();
    assert_eq!(error["current_version"], 2);
    assert!(
        error
            .keys()
            .all(|key| matches!(key.as_str(), "code" | "message" | "current_version"))
    );
    let (status, reread) = edge
        .call(
            if a_won { second } else { first },
            "GET",
            &format!("/api/v1/drafts/{work}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reread}");
    assert_eq!(reread["version"], 2);
    let winning_text = if a_won { "Bản A" } else { "Bản B" };
    assert_eq!(
        reread["document"]["source"],
        format!("# Mưa\n\n{winning_text}")
    );
    let (status, _) = edge.create(first, work, "# Mưa\n\nMột dòng").await;
    assert!(
        status.is_client_error(),
        "no replay past version 1: {status}"
    );

    let tags = format!("/api/v1/drafts/{work}/tags");
    let (status, stored) = edge.call(first, "GET", &tags, None).await;
    assert_eq!(status, StatusCode::OK, "{stored}");
    let version = stored["version"].as_i64().unwrap();
    // The second token saves a real tag. The first tries to clear it with the old version.
    let vink = Vink::new(PgStore::new(pool.clone()));
    let form = taxonomy_v2::create(&vink, "form", "Tản văn")
        .await
        .to_string();
    let change =
        |form: Option<&str>| Some(json!({"expected_version": version, "form": form, "themes": []}));
    let (status, saved) = edge.call(second, "PUT", &tags, change(Some(&form))).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["version"], version + 1);
    let (status, stale) = edge.call(first, "PUT", &tags, change(None)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale}");
    assert_eq!(code(&stale), "version_conflict");
    assert_eq!(stale["error"]["current_version"], version + 1);
    assert_eq!(stale["error"]["tags"], json!({"form": form, "themes": []}));
    let (status, reread) = edge.call(first, "GET", &tags, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reread["version"], version + 1);
    assert_eq!(reread["form"]["tag_id"], form);
    assert_eq!(reread["themes"], json!([]));

    let (status, works) = edge.call(first, "GET", "/api/v1/author/works", None).await;
    assert_eq!(status, StatusCode::OK, "{works}");
    let (status, account) = edge
        .call(first, "GET", "/api/v1/auth/session/account", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{account}");
    assert_eq!(account["principal_id"], edge.bot.to_string());
    assert!(account.get("notification_scope").is_none(), "{account}");

    // The sample author's work: the same 404 a member gets, for reads and writes.
    let sample = dev_seed::SAMPLE_WORK;
    for path in [
        format!("/api/v1/drafts/{sample}"),
        format!("/api/v1/drafts/{sample}/tags"),
        format!("/api/v1/works/{sample}/publication/state"),
        format!("/api/v1/works/{sample}/publication/review"),
    ] {
        let (status, body) = edge.call(first, "GET", &path, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path} {body}");
    }
    let (status, body) = edge.save(first, sample, 1, "# Chiếm\n\nbài").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = edge.create(first, sample, "# Chiếm\n\nbài").await;
    assert!(status.is_client_error(), "{status} {body}");
    let owner: Uuid = sqlx::query_scalar("SELECT owner_id FROM works WHERE id = $1")
        .bind(sample)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(owner, dev_seed::SAMPLE_AUTHOR);
}

/// AC-02, AC-05, AC-08: the three publication commands and the two publication reads act as the
/// bot on its own work, replay across its tokens, answer 404 elsewhere and stop once suspended.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_bot_requests_and_withdraws_publication_of_its_own_work_only(pool: PgPool) {
    let edge = edge(&pool).await;
    let (first, second) = ("vink_a1_first", "vink_a1_second");
    let work = Uuid::now_v7();
    let (status, _) = edge.create(first, work, "# Nắng\n\nMột dòng").await;
    assert_eq!(status, StatusCode::CREATED);
    let at = |work: Uuid, action: &str| format!("/api/v1/works/{work}/{action}");
    let generation = async || {
        let (status, state) = edge
            .call(first, "GET", &at(work, "publication/state"), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{state}");
        state["generation"].as_i64().unwrap()
    };

    let (status, tags) = edge
        .call(first, "GET", &format!("/api/v1/drafts/{work}/tags"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{tags}");
    let capture = json!({
        "command_key": "bot-1280-chup",
        "expected_draft_version": 1,
        "expected_metadata_version": tags["version"],
    });
    let path = at(work, "snapshots");
    let (status, captured) = edge.call(first, "POST", &path, Some(capture.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{captured}");
    let (status, again) = edge.call(second, "POST", &path, Some(capture)).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["revision_id"], captured["revision_id"]);

    let request = json!({
        "command_key": "bot-1280-xin",
        "revision_id": captured["revision_id"],
        "expected_generation": generation().await,
    });
    let path = at(work, "publication/request-public");
    let (status, missing) = edge.call(first, "POST", &path, Some(request.clone())).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{missing}");
    assert_eq!(missing["error"]["code"], "review_level_required");
    let mut request = request;
    request["review_level"] = json!("moderator");
    let (status, asked) = edge.call(first, "POST", &path, Some(request.clone())).await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    let (status, again) = edge.call(second, "POST", &path, Some(request)).await;
    assert_eq!((status, &again["replayed"]), (StatusCode::OK, &json!(true)));
    let (status, review) = edge
        .call(first, "GET", &at(work, "publication/review"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{review}");

    // Somebody else's work, with a well-formed command: the 404 a member gets.
    let sample = dev_seed::SAMPLE_WORK;
    for (action, body) in [
        (
            "snapshots",
            json!({"command_key": "bot-1280-la-1", "expected_draft_version": 1, "expected_metadata_version": 1}),
        ),
        (
            "publication/request-public",
            json!({"command_key": "bot-1280-la-2", "revision_id": captured["revision_id"], "expected_generation": 1}),
        ),
        (
            "publication/set-private",
            json!({"command_key": "bot-1280-la-3", "expected_generation": 1}),
        ),
    ] {
        let (status, body) = edge
            .call(first, "POST", &at(sample, action), Some(body))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{action} {body}");
    }

    let withdraw = json!({
        "command_key": "bot-1280-rieng",
        "expected_generation": generation().await,
    });
    let path = at(work, "publication/set-private");
    let reason = SuspensionReason::parse("Tạm khóa trong bộ test bot").unwrap();
    suspend_principal(&pool, edge.bot, &reason).await.unwrap();
    let (status, body) = edge
        .call(first, "POST", &path, Some(withdraw.clone()))
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::FORBIDDEN, "principal_suspended")
    );
    reinstate_principal(&pool, edge.bot).await.unwrap();
    let (status, body) = edge.call(second, "POST", &path, Some(withdraw)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// AC-05, AC-06, AC-08: revocation and suspension from the next request, no provisioning.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn revocation_and_suspension_hold_from_the_next_request(pool: PgPool) {
    let edge = edge(&pool).await;
    let work = Uuid::now_v7();
    let (status, _) = edge.create("vink_a1_first", work, "# Gió\n\nDòng").await;
    assert_eq!(status, StatusCode::CREATED);

    edge.tokens.0.lock().unwrap().insert("vink_a1_first".into());
    let (status, body) = edge.save("vink_a1_first", work, 1, "# Gió\n\nSau").await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNAUTHORIZED, "unauthenticated")
    );
    let (_, wrong) = edge.save("vink_a1_unknown", work, 1, "# Gió\n\nSau").await;
    assert_eq!(body, wrong, "a revoked and an unknown token read the same");
    let (status, _) = edge.save("vink_a1_second", work, 1, "# Gió\n\nCòn").await;
    assert_eq!(status, StatusCode::OK, "the other token keeps working");

    let reason = SuspensionReason::parse("Tạm khóa trong bộ test bot").unwrap();
    suspend_principal(&pool, edge.bot, &reason).await.unwrap();
    for (method, path) in [
        ("GET", "/api/v1/author/works".to_owned()),
        ("PUT", format!("/api/v1/drafts/{work}")),
    ] {
        let (status, body) = edge.call("vink_a1_second", method, &path, None).await;
        assert_eq!(
            (status, code(&body)),
            (StatusCode::FORBIDDEN, "principal_suspended")
        );
    }
    reinstate_principal(&pool, edge.bot).await.unwrap();
    let (status, _) = edge
        .save("vink_a1_second", work, 2, "# Gió\n\nMở lại")
        .await;
    assert_eq!(status, StatusCode::OK);

    let principals = "SELECT count(*) FROM principals";
    let before: i64 = sqlx::query_scalar(principals)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (status, _) = edge
        .create("vink_a1_unbound", Uuid::now_v7(), "# A\n\nB")
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let provision = Some(json!({"pen_name": "Tự tạo"}));
    let (status, _) = edge
        .call(
            "vink_a1_unbound",
            "POST",
            "/api/v1/auth/principal",
            provision,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let after: i64 = sqlx::query_scalar(principals)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after, before, "a bare subject never gets a principal");
}

/// AC-08: a suspension that commits while an admitted write waits refuses that write.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_suspension_during_an_admitted_write_refuses_it_at_commit(pool: PgPool) {
    let edge = Arc::new(edge(&pool).await);
    let work = Uuid::now_v7();
    let (status, _) = edge.create("vink_a1_first", work, "# Sương\n\nDòng").await;
    assert_eq!(status, StatusCode::CREATED);
    let mut suspending = pool.begin().await.unwrap();
    let pid = backend_pid(&mut suspending).await;
    sqlx::query(
        "INSERT INTO principal_suspensions (id, principal_id, reason)
         VALUES ($1, $2, 'Tạm khóa trong bộ test bot')",
    )
    .bind(Uuid::now_v7())
    .bind(edge.bot.as_uuid())
    .execute(&mut *suspending)
    .await
    .unwrap();
    let writing = {
        let edge = edge.clone();
        tokio::spawn(async move { edge.save("vink_a1_first", work, 1, "# Sương\n\nĐua").await })
    };
    wait_blocked_by(&pool, pid).await;
    suspending.commit().await.unwrap();
    let (status, body) = writing.await.unwrap();
    assert_eq!(
        (status, code(&body)),
        (StatusCode::FORBIDDEN, "principal_suspended")
    );
    let version: i64 = sqlx::query_scalar("SELECT version FROM working_drafts WHERE work_id = $1")
        .bind(work)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(version, 1);
}

/// AC-07: both tokens of a bot share one write window; refused tokens count by network, apart
/// from sign-in, and never hold a valid token back.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn writes_share_a_ceiling_per_bot_and_wrong_tokens_count_by_network(pool: PgPool) {
    let edge = Arc::new(edge(&pool).await);
    // The window is fixed to the minute; start early enough in one to stay inside it.
    let left: f64 = sqlx::query_scalar(
        "SELECT (60 - extract(epoch FROM clock_timestamp())::numeric % 60)::float8",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    if left < 20.0 {
        tokio::time::sleep(Duration::from_secs_f64(left + 0.1)).await;
    }
    let mut writes = tokio::task::JoinSet::new();
    let extra = 6;
    for n in 0..AUTOMATION_WRITE.limit + extra {
        let edge = edge.clone();
        writes.spawn(async move {
            let token = ["vink_a1_first", "vink_a1_second"][n as usize % 2];
            edge.call(token, "POST", "/api/v1/drafts", Some(json!({})))
                .await
        });
    }
    let mut limited = 0;
    while let Some(answer) = writes.join_next().await {
        let (status, body) = answer.unwrap();
        if status == StatusCode::TOO_MANY_REQUESTS {
            assert_eq!(code(&body), "rate_limited");
            limited += 1;
        }
    }
    assert_eq!(limited, extra);
    let (status, _) = edge
        .call("vink_a1_first", "GET", "/api/v1/author/works", None)
        .await;
    assert_eq!(status, StatusCode::OK, "reads are not write requests");
    assert_eq!(hits(&pool, "automation.rejected").await, 0);

    let mut last = StatusCode::OK;
    for _ in 0..=vink_app::domain::abuse::AUTOMATION_REJECTED.limit {
        last = edge
            .call("vink_a1_wrong", "GET", "/api/v1/author/works", None)
            .await
            .0;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    let (status, _) = edge
        .call("vink_a1_second", "GET", "/api/v1/author/works", None)
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a valid token of that network still works"
    );
    let sign_in: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_rate_limits WHERE bucket NOT LIKE 'automation.%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sign_in, 0);
}

/// AC-01, AC-06: Staff, member and guest responses match with the automation gate off or on;
/// outside the 12 operations, valid and wrong bot tokens both get `403` without counting.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn staff_member_and_guest_keep_their_behaviour_when_gate_toggles(pool: PgPool) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use vink_app::identity::{SESSION_COOKIE, StaffSessionFacts, presented_credential};
    use vink_app::persistence::moderation;

    struct GateIdentity {
        admin: StaffSessionFacts,
        tokens: Tokens,
        verified: AtomicUsize,
    }

    impl IdentityResolver for GateIdentity {
        fn resolve<'a>(&'a self, parts: &'a Parts, _: Option<SocketAddr>) -> ResolveFuture<'a> {
            let resolution = match presented_credential(parts) {
                Some("member") => {
                    Resolution::Principal(PrincipalId::from_uuid(dev_seed::SAMPLE_AUTHOR))
                }
                _ => Resolution::Anonymous,
            };
            Box::pin(std::future::ready(resolution))
        }

        fn verify_staff<'a>(&'a self, credential: &'a str) -> StaffFuture<'a> {
            Box::pin(std::future::ready(if credential == "admin" {
                StaffCredential::Subject(self.admin.clone())
            } else {
                StaffCredential::Rejected
            }))
        }

        fn verify_automation<'a>(&'a self, token: &'a str) -> AutomationFuture<'a> {
            self.verified.fetch_add(1, Ordering::Relaxed);
            self.tokens.verify_automation(token)
        }
    }

    seed(&pool).await;
    let store = PgStore::new(pool.clone());
    let bot_name = PenName::parse("Bot thử").unwrap();
    let bot = bot::create(&store, SUBJECT, &bot_name)
        .await
        .unwrap()
        .bound
        .principal;
    let admin = dev_seed::OTHER_PRINCIPAL;
    let admin_subject = "11111111-1111-4111-8111-111111111280";
    sqlx::query(
        "INSERT INTO principal_bindings (principal_id, authority, subject_id)
         VALUES ($1, 'vink-identity', $2)",
    )
    .bind(admin)
    .bind(admin_subject)
    .execute(&pool)
    .await
    .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    moderation::grant_admin_seat(
        &mut conn,
        "test",
        PrincipalId::from_uuid(admin),
        None,
        Some(&FixtureInvalidation(
            Uuid::parse_str(admin_subject).unwrap(),
        )),
    )
    .await
    .unwrap();
    drop(conn);

    let identity = Arc::new(GateIdentity {
        admin: staff_session_facts(
            SubjectKey::new("vink-identity", admin_subject).unwrap(),
            false,
        ),
        tokens: Tokens::default(),
        verified: AtomicUsize::new(0),
    });
    let build = |enabled: bool| {
        router(
            AppState::new(
                Vink::new(PgStore::new(pool.clone())),
                identity.clone(),
                ORIGIN,
                std::path::Path::new("target/site"),
            )
            .with_staff(Some(staff_test_entrance()))
            .with_automation_enabled(enabled),
        )
        .layer(axum::Extension(ConnectInfo(SocketAddr::from((
            [203, 0, 113, 9],
            50_000,
        )))))
    };
    let closed = build(false);
    let open = build(true);

    let get = async |app: &Router, path: &str, headers: &[(&str, String)], expected: StatusCode| {
        let mut req = Request::get(path);
        for (name, value) in headers {
            req = req.header(*name, value);
        }
        let resp = exchange(app, req.body(Body::empty()).unwrap()).await;
        assert_eq!(resp.status(), expected, "{path}");
        assert_eq!(resp.headers()[header::CACHE_CONTROL], "no-store", "{path}");
        assert!(!resp.headers().contains_key(header::SET_COOKIE), "{path}");
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice::<Value>(&bytes).unwrap()
    };
    let unchanged = async |path: &str, headers: &[(&str, String)]| {
        let off = get(&closed, path, headers, StatusCode::OK).await;
        let on = get(&open, path, headers, StatusCode::OK).await;
        assert_eq!(off, on, "{path}");
        off
    };

    let staff_cookie = [("cookie", format!("{STAFF_SESSION_COOKIE}=admin"))];
    let session = unchanged("/api/v1/staff/auth/session", &staff_cookie).await;
    assert_eq!(session["state"], "active");
    assert_eq!(session["staff"]["principal_id"], admin.to_string());
    unchanged("/api/v1/staff/members", &staff_cookie).await;

    let member_cookie = [("cookie", format!("{SESSION_COOKIE}=member"))];
    let member = unchanged(ACCOUNT, &member_cookie).await;
    assert_eq!(member["principal_id"], dev_seed::SAMPLE_AUTHOR.to_string());
    assert_eq!(member["account_kind"], "member");
    assert!(member["notification_scope"].is_string());
    assert!(member.get("automation").is_none());
    assert_eq!(
        unchanged("/api/v1/auth/session", &[]).await["state"],
        "anonymous"
    );

    // Public reads retain their validator and can revalidate across a gate change.
    let works = "/api/v1/works";
    let guest = discovery::get(&closed, works, None).await;
    let etag = guest.headers[header::ETAG].to_str().unwrap();
    for app in [&closed, &open] {
        let reply = discovery::get(app, works, None).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.headers[header::CACHE_CONTROL], "private, no-cache");
        assert_eq!(reply.headers[header::ETAG], etag);
        assert!(!reply.headers.contains_key(header::SET_COOKIE));
        assert_eq!(reply.json(), guest.json());
        let cached = discovery::get(app, works, Some(etag)).await;
        assert_eq!(cached.status, StatusCode::NOT_MODIFIED);
        assert_eq!(cached.headers[header::CACHE_CONTROL], "private, no-cache");
        assert_eq!(cached.headers[header::ETAG], etag);
        assert!(cached.body.is_empty());
    }
    assert_eq!(identity.verified.load(Ordering::Relaxed), 0);

    let bot_header = [("authorization", "Bearer vink_a1_first".to_owned())];
    let off = get(&closed, ACCOUNT, &bot_header, StatusCode::UNAUTHORIZED).await;
    assert_eq!(code(&off), "unauthenticated");
    assert_eq!(identity.verified.load(Ordering::Relaxed), 0);
    let on = get(&open, ACCOUNT, &bot_header, StatusCode::OK).await;
    assert_eq!(on["principal_id"], bot.to_string());
    assert_eq!(on["account_kind"], "bot");
    assert_eq!(identity.verified.load(Ordering::Relaxed), 1);

    for token in ["vink_a1_first", "vink_a1_wrong"] {
        let headers = [("authorization", format!("Bearer {token}"))];
        for path in [works, "/api/v1/staff/auth/session"] {
            let body = get(&open, path, &headers, StatusCode::FORBIDDEN).await;
            assert_eq!(code(&body), "forbidden", "{path}");
            assert_eq!(identity.verified.load(Ordering::Relaxed), 1);
        }
    }
    assert_eq!(hits(&pool, "automation.rejected").await, 0);
}
