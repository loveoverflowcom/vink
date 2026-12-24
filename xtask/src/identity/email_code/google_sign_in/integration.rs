//! #1246: lost responses, cancellation and refusal paths across both live services.
use super::{
    CANCEL, CONFIRM, Flow, GOOGLE, Issuer, Jar, LINK, NEXT, SESSION, START, check, exchange, gmail,
    landed, no_cookies, private, sql,
};
use serde_json::json;
use std::time::Instant;

const GOOGLE_FIRST_EMAIL: &str = "lost.reply@gmail.com";

fn check_confirmation_cookie(reply: &super::Reply) -> Result<(), String> {
    let attributes = super::header(reply, "set-cookie")
        .ok_or("missing confirmation cookie")?
        .split(';')
        .skip(1)
        .map(str::trim)
        .collect::<Vec<_>>();
    let age = attributes
        .iter()
        .find_map(|attr| attr.strip_prefix("Max-Age="))
        .and_then(|seconds| seconds.parse::<u64>().ok());
    check(
        matches!(age, Some(1..=600))
            && ["Path=/", "Secure", "HttpOnly", "SameSite=Strict"]
                .iter()
                .all(|attr| attributes.contains(attr)),
        "unsafe confirmation cookie or lifetime",
    )
}

impl Flow<'_> {
    /// During a rollout a browser can reach either App against the same Identity.
    pub(super) fn check_app_cutoff(
        &mut self,
        closed: &mut Flow<'_>,
        issuer: &Issuer,
        delivered: &Jar,
    ) -> Result<(), String> {
        let mut jar = Jar::default();
        let email = "pending.cutoff@vi-du.vn";
        self.secrets.push(email.into());
        let reply = self.google(issuer, &mut jar, "Sub-Cutoff", gmail(email))?;
        landed(&reply, "before App cutoff", &format!("confirm{NEXT}"))?;
        jar.get(GOOGLE)?;
        let handle = jar.get(CONFIRM)?;
        self.secrets.push(handle.into());
        let body = json!({"code":self.code(handle)?}).to_string();
        let mut replay = jar.clone();
        let db = &self.run.scratch.admin_identity;
        let counts = || {
            Ok::<_, String>((
                sql(db, "SELECT count(*) FROM accounts")?,
                sql(db, "SELECT count(*) FROM account_external_identities")?,
                sql(db, "SELECT count(*) FROM sessions")?,
            ))
        };
        let before = counts()?;
        let proofs = || sql(db, "SELECT count(*) FROM external_link_proofs");
        let pending = proofs()?;
        let reply = closed.browse(&mut jar, "POST", LINK, Some(&body))?;
        reply.expect(
            "valid code during App cutoff",
            501,
            "authority_not_configured",
        )?;
        private(&reply, "App cutoff")?;
        no_cookies(&reply, "App cutoff")?;
        check(
            pending > 0 && proofs()? == pending,
            "App cutoff spent the proof before cancellation",
        )?;
        closed.browse(&mut jar, "DELETE", CANCEL, None)?.expect(
            "cancel during App cutoff",
            204,
            "",
        )?;
        check(
            jar.0.is_empty() && proofs()? == pending - 1,
            "App cutoff left confirmation cookies or a live proof",
        )?;
        self.browse(&mut replay, "POST", LINK, Some(&body))?
            .expect("cancelled proof on enabled App", 409, "challenge_closed")?;
        check(
            replay.0.is_empty()
                && counts()? == before
                && closed.state_of(delivered)?["state"] == "needs_principal",
            "App cutoff changed accounts, links or delivered sessions",
        )?;

        // A Google-first account has no password. Its verified mailbox must still
        // lead to that same Identity subject, even before it has a pen name.
        let original = self.track_session(delivered.get(SESSION)?)?;
        let (reply, fallback) = closed.sign_in(GOOGLE_FIRST_EMAIL)?;
        reply.expect("email during App cutoff", 200, "needs_principal")?;
        let fallback = fallback.ok_or("no email session during App cutoff")?;
        check(
            closed.track_session(&fallback.session)? == original,
            "email during App cutoff changed the Google-first subject",
        )
    }

    pub(super) fn check_logout_during_exchange(&mut self, issuer: &Issuer) -> Result<(), String> {
        let mut jar = Jar::default();
        let attempt = self.start(&mut jar)?;
        let path = self.approve(
            issuer,
            &attempt,
            "Sub-Logout",
            gmail("during.logout@gmail.com"),
        )?;
        let db = &self.run.scratch.admin_identity;
        let accounts = sql(db, "SELECT count(*) FROM accounts")?;
        let sessions = sql(db, "SELECT count(*) FROM sessions")?;
        let hits = issuer.token_hits()?;
        let mut other_tab = jar.clone();
        let (late, ()) = self.while_exchanging(issuer, &jar, &path, || {
            let duplicate = self.arrive(&mut jar.clone(), &path)?;
            landed(&duplicate, "concurrent callback", "closed")?;
            no_cookies(&duplicate, "concurrent callback")?;
            self.browse(&mut other_tab, "DELETE", "/api/v1/auth/session", None)?
                .expect("logout during token exchange", 204, "")
        })?;
        landed(&late, "callback after logout during exchange", "closed")?;
        no_cookies(&late, "callback after logout during exchange")?;
        check(
            other_tab.0.is_empty()
                && issuer.token_hits()? == hits + 1
                && sql(db, "SELECT count(*) FROM accounts")? == accounts
                && sql(db, "SELECT count(*) FROM sessions")? == sessions,
            "logout or the duplicate callback failed to fence the pending sign-in",
        )
    }

    pub(super) fn check_directory_failure(&mut self, issuer: &Issuer) -> Result<(), String> {
        let mut jar = Jar::default();
        let attempt = self.start(&mut jar)?;
        let path = self.approve(issuer, &attempt, "Sub-Author", json!({}))?;
        let s = self.run.scratch;
        let revoked = "SELECT count(*) FROM sessions WHERE revoked_at IS NOT NULL";
        let before = sql(&s.admin_identity, revoked)?;
        // Only the App directory is unavailable. Restore it before propagating any HTTP error.
        sql(
            &s.admin_app,
            "ALTER TABLE principal_bindings RENAME TO unavailable_bindings",
        )?;
        let result = self.arrive(&mut jar, &path);
        sql(
            &s.admin_app,
            "ALTER TABLE unavailable_bindings RENAME TO principal_bindings",
        )?;
        landed(
            &result?,
            "directory unavailable",
            &format!("unavailable{NEXT}"),
        )?;
        check(
            jar.0.is_empty() && sql(&s.admin_identity, revoked)? == before + 1,
            "the App failed to revoke an undeliverable session",
        )
    }

    pub(super) fn check_lost_response(&mut self, issuer: &Issuer) -> Result<Jar, String> {
        let mut delivered = Jar::default();
        let mut browser = Jar::default();
        let attempt = self.start(&mut browser)?;
        let path = self.approve(issuer, &attempt, "Sub-Lost", gmail(GOOGLE_FIRST_EMAIL))?;
        let db = &self.run.scratch.admin_identity;
        let count = || sql(db, "SELECT count(*) FROM sessions");
        let before = count()?;
        let hits = issuer.token_hits()?;
        // Keep the response for the oracle only. The browser did not apply its Set-Cookie.
        let first = self.arrive(&mut browser.clone(), &path)?;
        landed(&first, "lost response", &format!("ok{NEXT}"))?;
        delivered.keep(&first);
        let original = self.track_session(delivered.get(SESSION)?)?;
        let replay = self.arrive(&mut browser, &path)?;
        landed(&replay, "retry after lost response", "closed")?;
        no_cookies(&replay, "retry after lost response")?;
        check(
            self.state_of(&browser)?["state"] == "anonymous"
                && self.state_of(&delivered)?["state"] == "needs_principal"
                && count()? == before + 1
                && issuer.token_hits()? == hits + 1,
            "replay after a lost response issued another session or exchanged twice",
        )?;
        self.browse(&mut browser, "DELETE", CANCEL, None)?.expect(
            "cancel lost response",
            204,
            "",
        )?;
        check(
            self.state_of(&delivered)?["state"] == "anonymous",
            "a late Set-Cookie still works after cancellation",
        )?;
        let again = self.google(issuer, &mut delivered, "Sub-Lost", json!({}))?;
        landed(&again, "return after cancellation", &format!("ok{NEXT}"))?;
        check(
            self.state_of(&delivered)?["state"] == "needs_principal"
                && self.track_session(delivered.get(SESSION)?)? == original,
            "return visit lost the confirmed link",
        )?;
        Ok(delivered)
    }

    fn check_foreign_origin(&self, jar: &Jar, valid: &str) -> Result<(), String> {
        let cookie = jar.header();
        for (method, route, body) in [
            ("POST", START, Some("{}")),
            ("POST", LINK, Some(valid)),
            ("DELETE", CANCEL, None),
        ] {
            for (what, origins) in [
                ("missing Origin", &[][..]),
                ("foreign Origin", &["https://staff.example"]),
                (
                    "ambiguous Origin",
                    &[self.origin.as_str(), "https://staff.example"],
                ),
            ] {
                let mut headers = vec![("Cookie", cookie.as_str())];
                headers.extend(origins.iter().map(|value| ("Origin", *value)));
                let denied = exchange(self.port, method, route, &headers, body)?;
                denied.expect(what, 403, "forbidden")?;
                no_cookies(&denied, what)?;
                private(&denied, what)?;
            }
        }
        Ok(())
    }

    pub(super) fn check_private_confirmations(&mut self, issuer: &Issuer) -> Result<(), String> {
        // Same third-party domain, one mailbox already belongs to an account. Google has
        // no authority over either address now, including the one it verified in the past.
        let existing = "owned@vi-du.vn";
        let seed = json!({"email":existing,"email_verified":true,"hd":"vi-du.vn"});
        let seeded = self.google(issuer, &mut Jar::default(), "Sub-Owner", seed)?;
        landed(&seeded, "existing account", &format!("ok{NEXT}"))?;
        let db = &self.run.scratch.admin_identity;
        let counts = || {
            Ok::<_, String>((
                sql(db, "SELECT count(*) FROM accounts")?,
                sql(db, "SELECT count(*) FROM account_external_identities")?,
                sql(db, "SELECT count(*) FROM sessions")?,
                sql(
                    db,
                    "SELECT count(*) FROM mail_deliveries WHERE purpose = 'google_link'",
                )?,
                sql(
                    db,
                    "SELECT count(*) FROM mail_deliveries WHERE purpose = 'google_sign_up'",
                )?,
            ))
        };
        let (accounts, links, sessions, link_mail, signup_mail) = counts()?;
        let mut errors = Vec::new();
        for (rule, email) in [(3, existing), (5, "other@vi-du.vn")] {
            self.secrets.push(email.into());
            let mut timings = Vec::new();
            for round in 1..=4 {
                let mut jar = Jar::default();
                let attempt = self.start(&mut jar)?;
                let facts = json!({"email":email,"email_verified":true,"hd":""});
                let path = self.approve(issuer, &attempt, &format!("Sub-Private-{rule}"), facts)?;
                let start = Instant::now();
                let reply = self.arrive(&mut jar, &path)?;
                if round == 4 {
                    landed(&reply, "mailbox limit", &format!("limited{NEXT}"))?;
                    no_cookies(&reply, "mailbox limit")?;
                    break;
                }
                timings.push(start.elapsed().as_micros());
                landed(&reply, "private confirmation", &format!("confirm{NEXT}"))?;
                check(
                    reply.cookies.len() == 1
                        && jar.get(SESSION).is_err()
                        && jar.get(GOOGLE).is_ok(),
                    "unexpected cookies before proof",
                )?;
                let handle = jar.get(CONFIRM)?.to_owned();
                check_confirmation_cookie(&reply)?;
                self.secrets.push(handle.clone());
                let code = self.code(&handle)?;
                let valid = json!({"code":code}).to_string();
                if round == 1 {
                    self.check_foreign_origin(&jar, &valid)?;
                    let wrong = if code == "000000" { "000001" } else { "000000" };
                    let mut refusals = Vec::new();
                    let held = jar.clone();
                    for n in 1..=5 {
                        let reply = self.browse(
                            &mut jar,
                            "POST",
                            LINK,
                            Some(&json!({"code":wrong}).to_string()),
                        )?;
                        private(&reply, "wrong proof")?;
                        if n < 5 {
                            reply.expect("wrong proof", 422, "code_rejected")?;
                            no_cookies(&reply, "wrong proof")?;
                        } else {
                            reply.expect("exhausted proof", 409, "challenge_closed")?;
                            check(jar.0.is_empty(), "exhausted proof kept cookies")?;
                        }
                        refusals.push((reply.body, reply.cookies));
                    }
                    errors.push(refusals);
                    jar = held;
                } else {
                    self.browse(&mut jar.clone(), "DELETE", CANCEL, None)?
                        .expect("cancel at OTP", 204, "")?;
                }
                let replay = self.browse(&mut jar, "POST", LINK, Some(&valid))?;
                replay.expect("correct proof after closure", 409, "challenge_closed")?;
                check(jar.0.is_empty(), "stale OTP kept a cookie")?;
            }
            println!(
                "==> rule {rule} local callback times (us), before mailbox limit: {timings:?}"
            );
        }
        check(
            matches!(errors.as_slice(), [link, signup] if link == signup),
            "wrong proof disclosed account existence",
        )?;
        check(
            counts()? == (accounts, links, sessions, link_mail + 3, signup_mail + 3),
            "a refused proof mutated identity data or exceeded the mail limit",
        )
    }
}
