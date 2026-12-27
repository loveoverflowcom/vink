//! #1280 bot tokens at the App edge with the real `vink-app` and `vink-identity`: the gate, one
//! allowed read and write without `Origin`, refusals outside the list, revocation, suspension and
//! an Identity outage. The full operation matrix is `http::automation::tests` in the App.

use std::ffi::OsStr;
use std::time::Duration;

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
        let (first_id, first) = self.issue_token(&subject, "máy A")?;
        let (_, second) = self.issue_token(&subject, "máy B")?;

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
            submit_for_review(port, &first, work)?;
            let snapshot = || pending_publication(&s.app_runtime, work);
            let before = snapshot()?;
            self.automation_ok(&["token", "revoke", &first_id])?;
            account(&first)?.expect("revoked token", 401, "unauthenticated")?;
            account(&second)?.expect("the other token", 200, &principal)?;
            if snapshot()? != before {
                return Err("revoking one token changed the bot's publication".into());
            }
            let (_, replacement) = self.issue_token(&subject, "máy A mới")?;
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
            "==> App automation edge: gate, own account and draft, Origin, cookies, closed list, revoke and rotate without changing the pending case, suspension, outage"
        );
        Ok(())
    }
}

fn submit_for_review(port: u16, token: &str, work: Uuid) -> Result<(), String> {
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
    post(
        "publication/request-public",
        json!({
            "command_key": "bot-submit-1284",
            "expected_generation": 1,
            "revision_id": revision.json()["revision_id"],
        }),
    )?
    .expect("bot submission", 200, "revision_id")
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

fn bot(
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
