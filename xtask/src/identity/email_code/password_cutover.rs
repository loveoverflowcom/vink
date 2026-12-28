//! Retired App and Identity operations, and sign-in by email instead of username (#1357), over the
//! real TCP and Unix sockets with both databases.

use super::{Client, Flow, OsStr, PermissionsExt, Reply, Run, Value, exchange, sql};

const ENROLL: &str = "/api/v1/auth/password/enroll";
const CHALLENGES: &str = "/api/v1/auth/password/enroll/challenges";
const MAIL: &str = "enroll.tac.gia@vi-du.vn";
const USERNAME: &str = "cutover_writer";
const PASSWORD: &str = "enrollment-cutover-fixture";
const LOGIN: &str = "/api/v1/auth/login";
const DELETE: &str = "/api/v1/auth/account-deletion/confirm";

impl Run<'_> {
    pub(in crate::identity) fn password_cutover_end_to_end(&self) -> Result<(), String> {
        let s = self.scratch;
        let uid = self.uid()?;
        let outbox = self.dir.join("enrollment-outbox");
        std::fs::create_dir(&outbox).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&outbox, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        let identity = self.start_with(
            "enrollment-identity",
            &s.identity_runtime,
            Some(uid),
            &[
                ("VINK_IDENTITY_AUTHORITY", OsStr::new("native")),
                ("VINK_IDENTITY_LOCAL_OUTBOX", outbox.as_os_str()),
            ],
        )?;
        let (app, port) = self.start_app_with(
            "enrollment-app",
            &s.app_runtime,
            uid,
            &[
                ("VINK_AUTH_SIGN_IN", "enabled"),
                ("VINK_TRUSTED_PROXIES", "127.0.0.1"),
            ],
        )?;
        let mut flow = Flow {
            run: self,
            port,
            origin: format!("http://127.0.0.1:{port}"),
            outbox: &outbox,
            client: "198.51.100.210".into(),
            secrets: Vec::new(),
        };
        let checked = flow
            .check_enrollment()
            .and_then(|()| flow.check_email_password());
        self.stop(app)?;
        self.stop(identity)?;
        let _ = std::fs::remove_dir_all(&outbox);
        checked?;
        for name in ["enrollment-identity", "enrollment-app"] {
            let log = std::fs::read_to_string(self.log(name)).map_err(|e| e.to_string())?;
            if flow.secrets.iter().any(|secret| log.contains(secret)) {
                return Err(format!("{name}.log contains enrollment input"));
            }
        }
        Ok(())
    }
}

impl Flow<'_> {
    fn check_enrollment(&mut self) -> Result<(), String> {
        let (reply, session) = self.sign_in(MAIL)?;
        no_store(&reply)?.expect("new native mailbox", 200, "registration_required")?;
        let proof = reply
            .cookie("__Host-vink_reg_session")
            .filter(|value| !value.is_empty())
            .ok_or("missing registration proof")?;
        if session.is_some() || reply.body.contains(proof) {
            return Err("email verification issued a login session or exposed its proof".into());
        }
        self.secrets.push(proof.to_string());
        self.secrets
            .extend([MAIL, "Enroll.Tac.Gia@VI-DU.vn", USERNAME, PASSWORD].map(str::to_owned));
        let register = |email: &str| {
            self.call(
                "POST",
                "/api/v1/auth/password/register",
                Some(&format!("__Host-vink_reg_session={proof}")),
                Some(&format!(
                    r#"{{"email":"{email}","username":"{USERNAME}","password":"{PASSWORD}"}}"#
                )),
            )
        };
        no_store(&register("other@vi-du.vn")?)?.expect(
            "mismatched mailbox",
            409,
            "registration_session_expired",
        )?;
        let created = register(MAIL)?;
        no_store(&created)?.expect("account setup", 200, "needs_principal")?;
        let author = Client {
            session: created
                .cookie("__Host-vink_session")
                .filter(|value| !value.is_empty())
                .ok_or("missing original session")?
                .to_owned(),
        };
        self.secrets.push(author.session.clone());
        let session = author.cookie();
        let subject = self.subject_of(&author)?;
        let db = &self.run.scratch.admin_identity;
        let snapshot = || -> Result<[i64; 4], String> {
            Ok([
                sql(db, "SELECT count(*) FROM email_challenges")?,
                sql(db, "SELECT count(*) FROM mail_deliveries")?,
                sql(db, "SELECT count(*) FROM account_passwords")?,
                sql(db, "SELECT count(*) FROM sessions")?,
            ])
        };
        let before_requests = snapshot()?;
        let old_cookie = format!("{session}; __Host-vink_enroll=retired-fixture");
        for cookie in [None, Some(old_cookie.as_str())] {
            for (method, path) in [("GET", ENROLL), ("POST", CHALLENGES), ("POST", ENROLL)] {
                let response = self.call(method, path, cookie, None)?;
                response.expect("retired App operation", 404, "not_found")?;
                if !response.cookies.is_empty() {
                    return Err("retired route set a cookie".into());
                }
            }
        }
        for path in [
            "/identity/v1/password/enroll",
            "/identity/v1/password/enroll/challenges",
            "/identity/v1/password/enroll/status",
        ] {
            let (status, _) = self.identity_rpc(path, "{}")?;
            if status != 404 {
                return Err(format!("retired RPC {path}: {status}"));
            }
        }
        if snapshot()? != before_requests || self.subject_of(&author)? != subject {
            return Err("retired requests changed Identity state".into());
        }
        let registration = r#"{"username":"enroll_other","password":"１２３４５６７８９０"}"#;
        let register =
            |flow: &Self, path, cookie| flow.call("POST", path, cookie, Some(registration));
        let before = sql(
            &self.run.scratch.admin_identity,
            "SELECT count(*) FROM accounts",
        )?;
        let unbound = register(self, "/api/v1/auth/register", Some(&session))?;
        no_store(&unbound)?.expect(
            "unbound account cannot register again",
            409,
            "already_signed_in",
        )?;
        if !unbound.cookies.is_empty()
            || sql(
                &self.run.scratch.admin_identity,
                "SELECT count(*) FROM accounts",
            )? != before
        {
            return Err("registration with a session created an account or set a cookie".into());
        }
        // An invalid Bearer must never shadow the browser account during registration.
        let shadowed = exchange(
            self.port,
            "POST",
            "/api/v1/auth/password/register",
            &[
                ("Origin", &self.origin),
                ("Cookie", &session),
                ("Authorization", "Bearer invalid-session"),
            ],
            Some(registration),
        )?;
        no_store(&shadowed)?.expect("browser session is protected", 409, "already_signed_in")?;
        if !shadowed.cookies.is_empty() {
            return Err("refused registration changed a cookie".into());
        }
        Ok(())
    }

    /// #1357 on both binaries and both databases: `cutover_writer` was registered the way the old
    /// Web does it, and everything here is what the next Web sends.
    fn check_email_password(&mut self) -> Result<(), String> {
        let db = self.run.scratch.admin_identity.clone();
        let attempts = || sql(&db, "SELECT count(*) FROM password_login_attempts");

        // One account and one kind of session, whichever identifier was typed.
        let by_email = self.password_login(r#""email":"  Enroll.Tac.Gia@VI-DU.vn ""#)?;
        let by_username = self.password_login(&format!(r#""username":"{USERNAME}""#))?;
        let owner = self.subject_of(&by_email)?;
        let kinds = format!(
            "SELECT count(DISTINCT (purpose, expires_at - created_at)) FROM sessions \
             WHERE account_id = '{owner}' AND purpose = 'product'"
        );
        if self.subject_of(&by_username)? != owner || sql(&db, &kinds)? != 1 {
            return Err("email and username must open the same kind of session".into());
        }

        // A request naming nobody or two people is refused at both doors and counts nothing.
        let before = attempts()?;
        for named in [
            String::new(),
            format!(r#""email":"{MAIL}","username":"{USERNAME}","#),
        ] {
            let body = format!(r#"{{{named}"password":"{PASSWORD}"}}"#);
            self.next_client();
            self.call("POST", LOGIN, None, Some(&body))?.expect(
                "one identifier at the App",
                422,
                r#""field":"email""#,
            )?;
            let (status, answer) = self.identity_rpc("/identity/v1/password/sign-in", &body)?;
            if status != 422 || !answer.contains("invalid_identifier") {
                return Err(format!("one identifier at Identity: {status} {answer}"));
            }
        }
        if attempts()? != before {
            return Err("a request without one identifier used up an attempt".into());
        }

        // The App from before this change sends only a username.
        let (status, answer) = self.identity_rpc(
            "/identity/v1/password/sign-in",
            &format!(r#"{{"username":"{USERNAME}","password":"{PASSWORD}"}}"#),
        )?;
        let old_app: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
        let issued = old_app["session"]["credential"].as_str();
        if status != 200 || old_app["subject"]["id"] != owner.as_str() || issued.is_none() {
            return Err(format!("a username from the previous App: {status}"));
        }
        self.secrets.extend(issued.map(str::to_owned));

        // Accounts made with a password alone have no username, and there can be many.
        let reader =
            self.register_password_only("doc.gia.moi@vi-du.vn", "reader-only-fixture-1")?;
        self.register_password_only("doc.gia.hai@vi-du.vn", "reader-only-fixture-2")?;
        let unnamed = "SELECT count(*) FROM account_passwords WHERE username IS NULL";
        if sql(&db, unnamed)? != 2 {
            return Err("password-only registration stored a username".into());
        }

        // No answer tells whether an address has an account.
        let mut refusals = Vec::new();
        for (named, password) in [
            (format!(r#""email":"{MAIL}""#), "wrong-password-fixture"),
            (r#""email":"nobody.here@vi-du.vn""#.into(), PASSWORD),
            (r#""email":"not-an-address""#.into(), PASSWORD),
            (r#""username":"nobody_here""#.into(), PASSWORD),
        ] {
            self.next_client();
            let body = format!(r#"{{{named},"password":"{password}"}}"#);
            let refused = self.call("POST", LOGIN, None, Some(&body))?;
            no_store(&refused)?.expect("refused sign-in", 401, "invalid_credentials")?;
            let error = refused.json()["error"].clone();
            refusals.push((error["code"].clone(), error["message"].clone()));
        }
        if refusals.iter().any(|refusal| *refusal != refusals[0]) {
            return Err(format!("refusals differ: {refusals:?}"));
        }
        self.secrets.extend(
            [
                "wrong-password-fixture",
                "nobody.here@vi-du.vn",
                "not-an-address",
                "nobody_here",
            ]
            .map(str::to_owned),
        );

        self.check_password_deletion(&reader, &owner)?;

        // Ten checks per account, shared by its email and its old username.
        self.password_login(&format!(r#""email":"{MAIL}""#))?;
        for attempt in 0..11 {
            self.next_client();
            let named = if attempt % 2 == 0 {
                format!(r#""email":"{MAIL}""#)
            } else {
                format!(r#""username":"{USERNAME}""#)
            };
            let body = format!(r#"{{{named},"password":"wrong-password-fixture"}}"#);
            let (status, code) = if attempt < 10 {
                (401, "invalid_credentials")
            } else {
                (429, "rate_limited")
            };
            self.call("POST", LOGIN, None, Some(&body))?.expect(
                &format!("shared budget, attempt {attempt}"),
                status,
                code,
            )?;
        }
        println!("PASS #1357 email or retired username, password-only accounts, one budget");
        Ok(())
    }

    /// The session names the account to delete; nobody else can be named through it.
    fn check_password_deletion(&mut self, reader: &Client, owner: &str) -> Result<(), String> {
        let db = self.run.scratch.admin_identity.clone();
        let subject = self.subject_of(reader)?;
        let deleted = || {
            sql(
                &db,
                &format!(
                    "SELECT count(*) FROM account_deletions \
                     WHERE account_id IN ('{subject}', '{owner}')"
                ),
            )
        };
        let cookie = reader.cookie();
        let password = "reader-only-fixture-1";
        for (what, cookie, named, password, status, code) in [
            (
                "another email through a session",
                Some(cookie.as_str()),
                format!(r#""email":"{MAIL}","#),
                PASSWORD,
                401,
                "invalid_credentials",
            ),
            (
                "another password through a session",
                Some(cookie.as_str()),
                String::new(),
                PASSWORD,
                401,
                "invalid_credentials",
            ),
            (
                "a guest naming nobody",
                None,
                String::new(),
                password,
                422,
                r#""field":"email""#,
            ),
            (
                "a guest with another account's password",
                None,
                format!(r#""email":"{MAIL}","#),
                password,
                401,
                "invalid_credentials",
            ),
        ] {
            self.next_client();
            self.call("POST", DELETE, cookie, Some(&deletion(&named, password)))?
                .expect(what, status, code)?;
        }
        if deleted()? != 0 || self.subject_of(reader)? != subject {
            return Err("a refused deletion changed an account".into());
        }
        self.next_client();
        let accepted = self.call("POST", DELETE, Some(&cookie), Some(&deletion("", password)))?;
        if !matches!(accepted.status, 200 | 202) || deleted()? != 1 {
            return Err(format!(
                "deletion by session and password: {} {}",
                accepted.status, accepted.body
            ));
        }
        if self.subject_of(reader).is_ok() {
            return Err("the session outlived its account".into());
        }
        println!("PASS #1357 a session and its password delete only that account");
        Ok(())
    }

    fn password_login(&mut self, named: &str) -> Result<Client, String> {
        self.next_client();
        let body = format!(r#"{{{named},"password":"{PASSWORD}"}}"#);
        let reply = self.call("POST", LOGIN, None, Some(&body))?;
        no_store(&reply)?.expect("password sign-in", 200, "needs_principal")?;
        self.issued(&reply)
    }

    fn register_password_only(&mut self, email: &str, password: &str) -> Result<Client, String> {
        self.secrets.extend([email, password].map(str::to_owned));
        let (reply, _) = self.sign_in(email)?;
        let proof = reply
            .cookie("__Host-vink_reg_session")
            .filter(|value| !value.is_empty())
            .ok_or("missing registration proof")?
            .to_owned();
        self.secrets.push(proof.clone());
        let reply = self.call(
            "POST",
            "/api/v1/auth/password/register",
            Some(&format!("__Host-vink_reg_session={proof}")),
            Some(&format!(r#"{{"password":"{password}"}}"#)),
        )?;
        no_store(&reply)?.expect("password-only registration", 200, "needs_principal")?;
        self.issued(&reply)
    }

    fn issued(&mut self, reply: &Reply) -> Result<Client, String> {
        let session = reply
            .cookie("__Host-vink_session")
            .filter(|value| !value.is_empty())
            .ok_or("no Product session was issued")?
            .to_owned();
        self.secrets.push(session.clone());
        Ok(Client { session })
    }
}

fn deletion(named: &str, password: &str) -> String {
    let operation = "018f3c2e-0000-7000-8000-000000001357";
    format!(
        r#"{{"method":"password","operation_id":"{operation}",{named}"password":"{password}"}}"#
    )
}

fn no_store(reply: &Reply) -> Result<&Reply, String> {
    if reply.head.lines().any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.eq_ignore_ascii_case("cache-control") && value.trim() == "no-store"
        })
    }) {
        Ok(reply)
    } else {
        Err("auth response missing Cache-Control: no-store".into())
    }
}
