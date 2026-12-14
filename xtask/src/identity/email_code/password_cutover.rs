//! Retired App and Identity operations over the real TCP and Unix sockets with both databases.

use super::{Client, Flow, OsStr, PermissionsExt, Reply, Run, exchange, sql};

const ENROLL: &str = "/api/v1/auth/password/enroll";
const CHALLENGES: &str = "/api/v1/auth/password/enroll/challenges";
const MAIL: &str = "enroll.tac.gia@vi-du.vn";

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
        let checked = flow.check_enrollment();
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
        let password = "enrollment-cutover-fixture";
        self.secrets.push(password.to_owned());
        let register = |email: &str| {
            self.call(
                "POST",
                "/api/v1/auth/password/register",
                Some(&format!("__Host-vink_reg_session={proof}")),
                Some(&format!(
                    r#"{{"email":"{email}","username":"cutover_writer","password":"{password}"}}"#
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
