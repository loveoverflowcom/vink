//! #1280 bot tokens at the App edge with the real `vink-app` and `vink-identity`: the gate, one
//! allowed read and write without `Origin`, refusals outside the list, revocation, suspension and
//! an Identity outage. The full operation matrix is `http::automation::tests` in the App.

use std::ffi::OsStr;
use std::time::Duration;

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
            create(&[])?.expect("a write without Origin", 201, "work_id")?;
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

            self.automation_ok(&["token", "revoke", &first_id])?;
            account(&first)?.expect("revoked token", 401, "unauthenticated")?;
            account(&second)?.expect("the other token", 200, &principal)?;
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
            "==> App automation edge: gate, own account and draft, Origin, cookies, closed list, revoke, suspension, outage"
        );
        Ok(())
    }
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
