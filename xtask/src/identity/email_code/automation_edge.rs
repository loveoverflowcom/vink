//! #1280 bot tokens at the App edge with the real `vink-app` and `vink-identity`: the gate, one
//! allowed read and write without `Origin`, refusals outside the list, revocation, suspension and
//! an Identity outage. The full operation matrix is `http::automation::tests` in the App.

use std::ffi::OsStr;
use std::time::Duration;

use crate::notifications::gateway::{exchange_bytes, int};
use prost::Message;
use serde_json::json;
use sqlx::{Connection, PgConnection, types::Uuid};

use super::super::Run;
use super::{Reply, exchange, operator};

const ACCOUNT: &str = "/api/v1/auth/session/account";
const DRAFTS: &str = "/api/v1/drafts";
const WORKS: &str = "/api/v1/works";
const DRAFT: &str = r##"{"work_id":"018f3c2e-0000-7000-8000-00000000e001","document":{"format":"markdown","source":"# Bot\n\nMột dòng"}}"##;

impl Run<'_> {
    pub(in crate::identity) fn automation_edge(&self) -> Result<(), String> {
        let uid = self.uid()?;
        let s = self.scratch;
        let mut identity = Some(self.start_with(
            "automation-edge-identity",
            &s.identity_runtime,
            Some(uid),
            &[("VINK_IDENTITY_AUTHORITY", OsStr::new("password"))],
        )?);
        let subject = self
            .automation_ok(&["subject", "create", "bot edge"])?
            .split(':')
            .next()
            .unwrap_or_default()
            .to_owned();
        let (first_id, first, first_expiry) = self.issue_token(&subject, "máy A")?;
        let (_, second, second_expiry) = self.issue_token(&subject, "máy B")?;

        let (mut closed, port) = self.start_app("automation-edge-closed", &s.app_runtime, uid)?;
        let refused = bot(port, &first, "GET", WORKS, &[], None);
        let _ = closed.terminate(Duration::from_secs(15));
        refused?.expect("gate off refuses a token", 401, "unauthenticated")?;

        let (mut app, port) = self.start_app_with(
            "automation-edge-app",
            &s.app_runtime,
            uid,
            &[("VINK_AUTOMATION", "enabled")],
        )?;
        let checked = (|| {
            let origin = format!("http://127.0.0.1:{port}");
            let env = [
                ("DATABASE_URL", s.app_runtime.as_str()),
                ("VINK_PUBLIC_ORIGIN", origin.as_str()),
            ];
            let account = |token: &str| bot(port, token, "GET", ACCOUNT, &[], None);

            account(&first)?.expect("a subject without a bot", 401, "unauthenticated")?;
            operator(
                self,
                "vink-app",
                &env,
                &["bot", "create", &subject, "Bot kiểm"],
            )?;
            let own = account(&first)?;
            own.expect("the bot's account", 200, "Bot kiểm")?;
            let own: serde_json::Value =
                serde_json::from_str(&own.body).map_err(|e| format!("account: {e}"))?;
            let principal = own["principal_id"].as_str().unwrap_or_default().to_owned();

            if first_expiry == second_expiry {
                return Err("test requires distinct token expiries".into());
            }
            let check_both = |remaining, pending| {
                for (token, expiry) in [(&first, &first_expiry), (&second, &second_expiry)] {
                    check_context(port, token, &principal, expiry, remaining, pending)?;
                }
                Ok::<_, String>(())
            };
            check_both(1, 0)?;

            let create =
                |headers: &[(&str, &str)]| bot(port, &first, "POST", DRAFTS, headers, Some(DRAFT));
            let created = create(&[])?;
            created.expect("a write without Origin", 201, "work_id")?;
            let work = created.json()["work_id"]
                .as_str()
                .and_then(|id| Uuid::parse_str(id).ok())
                .ok_or("missing bot work ID")?;
            create(&[("Origin", "https://evil.example")])?.expect(
                "a foreign Origin",
                403,
                "forbidden",
            )?;
            create(&[("Cookie", "theme=dark")])?.expect("any cookie", 401, "unauthenticated")?;
            for (method, path) in [
                ("GET", WORKS),
                ("GET", DRAFTS),
                ("GET", "/api/v1/auth/session"),
                ("GET", "/health/live"),
            ] {
                bot(port, &first, method, path, &[], None)?.expect(path, 403, "forbidden")?;
            }

            // #1284 AC-05: the credential changes, the bot's pending publication does not.
            let work = race_submissions(port, &first, &second, work)?;
            check_both(0, 1)?;
            let snapshot = || pending_publication(&s.app_runtime, work);
            let before = snapshot()?;
            self.automation_ok(&["token", "revoke", &first_id])?;
            account(&first)?.expect("revoked token", 401, "unauthenticated")?;
            account(&second)?.expect("the other token", 200, &principal)?;
            if snapshot()? != before {
                return Err("revoking one token changed the bot's publication".into());
            }
            let (_, replacement, _) = self.issue_token(&subject, "máy A mới")?;
            account(&replacement)?.expect("replacement token", 200, &principal)?;
            account(&first)?.expect("old token stays revoked", 401, "unauthenticated")?;
            if snapshot()? != before {
                return Err("rotating a token changed the bot's publication".into());
            }
            operator(
                self,
                "vink-app",
                &env,
                &["principal", "suspend", &principal, "Kiểm", "thử", "#1280"],
            )?;
            account(&second)?.expect("suspended bot", 403, "principal_suspended")?;
            operator(
                self,
                "vink-app",
                &env,
                &["principal", "reinstate", &principal],
            )?;
            account(&second)?.expect("reinstated bot", 200, &principal)?;

            if let Some(identity) = identity.take() {
                self.stop(identity)?;
            }
            account(&second)?.expect("Identity down", 503, "dependency_unavailable")?;
            exchange(port, "GET", WORKS, &[], None)?.expect("public reading stays up", 200, "works")
        })();
        let _ = app.terminate(Duration::from_secs(15));
        if let Some(identity) = identity.take() {
            self.stop(identity)?;
        }
        checked?;
        self.no_token_in_logs()?;
        println!(
            "==> App automation edge: gate, per-token expiry and shared quota in both codecs, own draft, Origin, cookies, closed list, two-token daily limit and protobuf replay, revoke and rotate without changing the pending case, suspension, outage"
        );
        Ok(())
    }
}

// Compare the public projection with the expiry printed at issuance. Check explicit
// presence of zero too: the generic varint helper treats missing fields as zero.
#[derive(Clone, PartialEq, Message)]
struct Counts {
    #[prost(string, tag = "1")]
    expiry: String,
    #[prost(uint32, optional, tag = "2")]
    remaining: Option<u32>,
    #[prost(uint32, optional, tag = "3")]
    pending: Option<u32>,
    #[prost(uint32, optional, tag = "4")]
    limit: Option<u32>,
}

// Gateway diagnostics can include the raw wire payload. Never print an account or receipt.
fn message(bytes: &[u8], field: u64) -> Result<&[u8], String> {
    crate::notifications::gateway::message(bytes, field)
        .map_err(|_| format!("missing or invalid bot Protobuf field {field}"))
}

pub(super) fn check_context(
    port: u16,
    token: &str,
    principal: &str,
    expiry: &str,
    remaining: u32,
    pending: u32,
) -> Result<(), String> {
    let reply = bot(port, token, "GET", ACCOUNT, &[], None)?;
    let body = reply.json();
    if reply.status != 200
        || !reply
            .head
            .to_ascii_lowercase()
            .contains("cache-control: no-store")
        || !reply.cookies.is_empty()
        || body["account_kind"] != "bot"
        || body["principal_id"] != principal
        || ["moderation", "notification_scope", "web_push_available"]
            .iter()
            .any(|key| body.get(key).is_some())
        || body["automation"]
            != json!({
                "token_expires_at": expiry, "new_works_remaining_today": remaining,
                "pending_reviews": pending, "max_pending_reviews": 2
            })
    {
        return Err("bot JSON account must match issuance and the shared quota".into());
    }
    let (status, headers, bytes) = exchange_bytes(
        port,
        "GET",
        ACCOUNT,
        &[
            ("Authorization", &format!("Bearer {token}")),
            ("Accept", "application/protobuf"),
        ],
        &[],
    )
    .map_err(|_| "bot Protobuf account exchange failed")?;
    let expected = Counts {
        expiry: expiry.into(),
        remaining: Some(remaining),
        pending: Some(pending),
        limit: Some(2),
    };
    if status != 200
        || !headers.contains("cache-control: no-store")
        || headers.contains("set-cookie:")
        || message(&bytes, 2)? != principal.as_bytes()
        || message(&bytes, 7)? != b"bot"
        || Counts::decode(message(&bytes, 8)?).map_err(|e| e.to_string())? != expected
        || message(&bytes, 1).is_ok()
        || message(&bytes, 5).is_ok()
        || int(&bytes, 6)? != 0
    {
        return Err("bot Protobuf account must match issuance and the shared quota".into());
    }
    Ok(())
}

fn prepare_submission(port: u16, token: &str, work: Uuid) -> Result<serde_json::Value, String> {
    let tags = bot(
        port,
        token,
        "GET",
        &format!("{DRAFTS}/{work}/tags"),
        &[],
        None,
    )?;
    tags.expect("bot draft tags", 200, "version")?;
    let post = |path: &str, body: serde_json::Value| {
        bot(
            port,
            token,
            "POST",
            &format!("{WORKS}/{work}/{path}"),
            &[],
            Some(&body.to_string()),
        )
    };
    let revision = post(
        "snapshots",
        json!({
            "command_key": "bot-snapshot-1284",
            "expected_draft_version": 1,
            "expected_metadata_version": tags.json()["version"],
        }),
    )?;
    revision.expect("bot snapshot", 201, "revision_id")?;
    let mut submit = json!({
        "command_key": "bot-submit-1284",
        "expected_generation": 1,
        "revision_id": revision.json()["revision_id"],
    });
    post("publication/request-public", submit.clone())?.expect(
        "missing bot review level",
        422,
        "review_level_required",
    )?;
    submit["review_level"] = json!("moderator");
    Ok(submit)
}

#[derive(Clone, PartialEq, Message)]
struct Submit {
    #[prost(string, tag = "1")]
    key: String,
    #[prost(string, tag = "2")]
    revision: String,
    #[prost(int64, tag = "3")]
    generation: i64,
    #[prost(string, tag = "4")]
    level: String,
}

// Real Identity credentials, HTTP and the restricted App role. The SQLx tests
// separately hold the principal lock to force both writers to wait.
fn race_submissions(port: u16, first: &str, second: &str, work: Uuid) -> Result<Uuid, String> {
    let other = Uuid::from_u128(0x018f3c2e_0000_7000_8000_00000000e002);
    let mut draft: serde_json::Value = serde_json::from_str(DRAFT).map_err(|e| e.to_string())?;
    draft["work_id"] = json!(other.to_string());
    bot(port, second, "POST", DRAFTS, &[], Some(&draft.to_string()))?.expect(
        "second bot work",
        201,
        "work_id",
    )?;
    let a = prepare_submission(port, first, work)?;
    let b = prepare_submission(port, second, other)?;
    // Keep the live race on one Vietnam day. Midnight itself has a controlled PG test.
    let utc = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?;
    let until_midnight = 86400 - (utc.as_secs() + 7 * 3600) % 86400;
    if until_midnight <= 15 {
        std::thread::sleep(Duration::from_secs(until_midnight + 1));
    }
    race_and_replay(port, (first, work, &a), (second, other, &b), None)
}

/// Both credentials belong to the same bot. Only the clock-controlled scenario knows
/// the exact retry time. The other one exercises the unmodified database clock.
pub(super) fn race_and_replay(
    port: u16,
    (first, work, a): (&str, Uuid, &serde_json::Value),
    (second, other, b): (&str, Uuid, &serde_json::Value),
    retry: Option<(&str, &str)>,
) -> Result<Uuid, String> {
    let path = |id| format!("{WORKS}/{id}/publication/request-public");
    let start = std::sync::Barrier::new(2);
    let send = |token: &str, id, cmd: &serde_json::Value| {
        start.wait();
        bot(port, token, "POST", &path(id), &[], Some(&cmd.to_string()))
    };
    let (left, right) = std::thread::scope(|scope| {
        let pending = scope.spawn(|| send(first, work, a));
        let right = send(second, other, b);
        (
            pending
                .join()
                .map_err(|_| "bot submit thread failed".to_owned())
                .and_then(|r| r),
            right,
        )
    });
    let (left, right) = (left?, right?);
    let (winner, accepted, loser, limited, command, token) = if left.status == 200 {
        (work, left, other, right, a, second)
    } else {
        (other, right, work, left, b, first)
    };
    accepted.expect("bot submission", 200, "moderator")?;
    limited.expect("daily limit", 429, "bot_daily_submission_limit")?;
    if limited.retry_after.is_none() || !limited.json()["error"]["retry_at"].is_string() {
        return Err("daily refusal missing retry time".into());
    }
    let receipt = accepted.json();
    if receipt["outcome"] != "submitted"
        || receipt["revision_id"] != command["revision_id"]
        || receipt["generation"] != 2
        || receipt["review_level"] != "moderator"
        || receipt["replayed"] != false
        || !receipt["ticket_id"].is_null()
    {
        return Err("invalid original bot submission receipt".into());
    }
    if limited.json()["error"]["code"] != "bot_daily_submission_limit"
        || retry.is_some_and(|(seconds, at)| {
            limited.retry_after.as_deref() != Some(seconds)
                || limited.json()["error"]["retry_at"] != at
        })
    {
        return Err("daily refusal must identify the next Vietnam midnight".into());
    }
    let body = Submit {
        key: command["command_key"].as_str().ok_or("no key")?.into(),
        revision: command["revision_id"].as_str().ok_or("no revision")?.into(),
        generation: 1,
        level: "moderator".into(),
    };
    let auth = format!("Bearer {token}");
    let (status, headers, reply) = exchange_bytes(
        port,
        "POST",
        &path(winner),
        &[
            ("Authorization", &auth),
            ("Content-Type", "application/protobuf"),
            ("Accept", "application/protobuf"),
        ],
        &body.encode_to_vec(),
    )
    .map_err(|_| "bot Protobuf replay exchange failed")?;
    if status != 200
        || !headers.contains("cache-control: no-store")
        || message(&reply, 1)? != b"submitted"
        || message(&reply, 4).is_ok()
        || int(&reply, 5)? != 1
        || message(&reply, 6)? != b"moderator"
        || message(&reply, 2)? != body.revision.as_bytes()
        || int(&reply, 3)? != 2
    {
        return Err("the other token must replay the original bot receipt".into());
    }
    let untouched = bot(
        port,
        token,
        "GET",
        &format!("{WORKS}/{loser}/publication/state"),
        &[],
        None,
    )?;
    untouched.expect("unsubmitted work", 200, "generation")?;
    if untouched.json()["generation"] != 1 {
        return Err("daily refusal changed generation".into());
    }
    Ok(winner)
}

/// Require a real open case on the intended revision and compare all four rows, including
/// both review levels, the intent generation and the (currently absent) public pointer.
fn pending_publication(database: &str, work: Uuid) -> Result<String, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(async {
            let mut conn = PgConnection::connect(database).await?;
            sqlx::query_scalar(
                "SELECT jsonb_build_array(c, m, w, p)::text
                   FROM work_publications w
                   JOIN moderation_cases c ON c.work_id = w.work_id AND c.revision_id = w.intent_revision_id
                   JOIN work_revision_moderation m ON m.work_id = w.work_id AND m.revision_id = c.revision_id
                   LEFT JOIN publications p ON p.work_id = w.work_id
                  WHERE w.work_id = $1 AND c.state = 'queued' AND w.pointer_revision_id IS NULL
                    AND p.work_id IS NULL",
            )
            .bind(work)
            .fetch_one(&mut conn)
            .await
        })
        .map_err(|e| format!("pending bot publication: {e}"))
}

pub(super) fn bot(
    port: u16,
    token: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Result<Reply, String> {
    let bearer = format!("Bearer {token}");
    let mut all = vec![("Authorization", bearer.as_str())];
    all.extend_from_slice(headers);
    exchange(port, method, path, &all, body)
}
