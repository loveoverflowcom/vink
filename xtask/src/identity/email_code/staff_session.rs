//! #744 Product/Staff session isolation, end to end with the real `vink-identity` and `vink-app`
//! binaries on the provisioned scratch databases: the Staff entrance closed by default and in
//! production without `VINK_STAFF_SIGN_IN`, one account holding a Product and a Staff session at
//! once, cross-use refused both ways, independent logout, admin seat removal and re-add,
//! a grant-only Moderator, App suspension, an Identity outage and restart, the operator's
//! `sessions revoke staff`, and Identity account disable. #747 Q14: Staff sign-in needs the
//! password and then the mailed code, Staff sessions last eight hours, and sensitive commands
//! need a sign-in within five minutes.
//!
//! Like the email-code step this is process/socket/database evidence, not a browser: cookies are
//! sent by this client exactly as the App set them, and the two origins are only names compared
//! by the App's origin seams (both are served on one loopback port).

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;

use super::{Client, Flow, Reply, exchange, operator};
use crate::identity::{Run, sql};

mod editorial;

pub(super) const STAFF_ORIGIN: &str = "http://staff.localhost";
const STAFF_COOKIE: &str = "__Host-vink_staff_session";
const STAFF_CHALLENGE: &str = "__Host-vink_staff_sign_in";
const REAUTH: &str = "/api/v1/staff/auth/reauthentication";
const SESSION: &str = "/api/v1/staff/auth/session";
const AUTOMATION: &str = "/api/v1/staff/moderation/automation";
pub(super) const PASSWORD: &str = "mat-khau-thu-744";

impl Run<'_> {
    pub(in crate::identity) fn staff_session_end_to_end(
        &self,
        editorial: bool,
    ) -> Result<(), String> {
        let s = self.scratch;
        let uid = self.uid()?;
        let outbox = self.dir.join("staff-outbox");
        let _ = std::fs::remove_dir_all(&outbox);
        std::fs::create_dir(&outbox).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&outbox, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        let authority: [(&str, &OsStr); 2] = [
            ("VINK_IDENTITY_AUTHORITY", OsStr::new("native")),
            ("VINK_IDENTITY_LOCAL_OUTBOX", outbox.as_os_str()),
        ];
        let identity =
            self.start_with("staff-identity", &s.identity_runtime, Some(uid), &authority)?;
        let product = [
            ("VINK_AUTH_SIGN_IN", "enabled"),
            ("VINK_TRUSTED_PROXIES", "127.0.0.1"),
        ];

        // Closed by default: no Staff origin, no Staff route.
        let (closed, port) =
            self.start_app_with("staff-app-closed", &s.app_runtime, uid, &product)?;
        let absent = exchange(port, "GET", SESSION, &[], None);
        self.stop(closed)?;
        absent?.expect("no Staff route without VINK_STAFF_ORIGIN", 404, "not_found")?;
        // Production with an origin but without VINK_STAFF_SIGN_IN: sessions are read, none start.
        let mut locked_env = product.to_vec();
        locked_env.push(("VINK_STAFF_ORIGIN", STAFF_ORIGIN));
        let (locked, port) =
            self.start_app_with("staff-app-locked", &s.app_runtime, uid, &locked_env)?;
        let read = exchange(port, "GET", SESSION, &[], None);
        let start = exchange(
            port,
            "POST",
            "/api/v1/staff/auth/login",
            &[("Origin", STAFF_ORIGIN)],
            Some(r#"{"username":"quan_tri_744","password":"mat-khau-thu-744"}"#),
        );
        self.stop(locked)?;
        read?.expect(
            "Staff session read while sign-in is locked",
            200,
            "anonymous",
        )?;
        start?.expect(
            "production Staff sign-in stays closed until VINK_STAFF_SIGN_IN=enabled",
            501,
            "authority_not_configured",
        )?;

        let mut open_env = locked_env.clone();
        open_env.push(("VINK_STAFF_SIGN_IN", "enabled"));
        let (app, port) = self.start_app_with("staff-app", &s.app_runtime, uid, &open_env)?;
        let mut flow = Flow {
            run: self,
            port,
            origin: format!("http://127.0.0.1:{port}"),
            outbox: &outbox,
            client: "198.51.100.120".into(),
            secrets: Vec::new(),
        };
        let mut identity = Some(identity);
        let checked = flow.check_staff_isolation(&mut identity, &authority, uid, editorial);
        self.stop(app)?;
        if let Some(identity) = identity {
            self.stop(identity)?;
        }
        let _ = std::fs::remove_dir_all(&outbox);
        checked?;
        for name in [
            "staff-identity",
            "staff-identity-restarted",
            "staff-app-closed",
            "staff-app-locked",
            "staff-app",
            "editorial-worker",
        ] {
            let Ok(log) = std::fs::read_to_string(self.log(name)) else {
                continue;
            };
            if flow.secrets.iter().any(|secret| log.contains(secret)) {
                return Err(format!("{name}.log contains a credential, handle or code"));
            }
        }
        println!(
            "==> staff session: closed by default, production lock, two factors, 8 h Staff lifetime, 5 min reauthentication, two sessions per account, cross-use refused, independent logout, seat/suspension/outage/revoke/disable follow current state"
        );
        Ok(())
    }
}

/// A Staff session cookie as the App set it.
pub(super) struct Staff(String);

impl Staff {
    pub(super) fn cookie(&self) -> String {
        format!("{STAFF_COOKIE}={}", self.0)
    }
}

impl Flow<'_> {
    pub(super) fn staff_call(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> Result<Reply, String> {
        let mut all = vec![
            ("Origin", STAFF_ORIGIN),
            ("X-Forwarded-For", self.client.as_str()),
        ];
        all.extend_from_slice(headers);
        exchange(self.port, method, path, &all, body)
    }

    fn staff_state(&self, staff: &Staff) -> Result<Reply, String> {
        exchange(
            self.port,
            "GET",
            SESSION,
            &[("Cookie", &staff.cookie())],
            None,
        )
    }

    fn staff_automation(&self, staff: &Staff) -> Result<Reply, String> {
        self.staff_call("GET", AUTOMATION, &[("Cookie", &staff.cookie())], None)
    }

    /// #747 Q14 two-factor sign-in at the Staff entrance: the password, then the code mailed
    /// for it. A refused first step is returned as is; otherwise the second step's reply and,
    /// when delivered, the session.
    pub(super) fn staff_login(
        &mut self,
        identifier: &str,
    ) -> Result<(Reply, Option<Staff>), String> {
        let field = if identifier.contains('@') {
            "email"
        } else {
            "username"
        };
        self.staff_factors(
            "/api/v1/staff/auth/login",
            None,
            &format!(r#"{{"{field}":"{identifier}","password":"{PASSWORD}"}}"#),
        )
    }

    fn staff_factors(
        &mut self,
        path: &str,
        staff: Option<&Staff>,
        password_body: &str,
    ) -> Result<(Reply, Option<Staff>), String> {
        self.staff_factors_between(path, staff, password_body, || Ok(()))
    }

    fn staff_factors_between(
        &mut self,
        path: &str,
        staff: Option<&Staff>,
        password_body: &str,
        between: impl FnOnce() -> Result<(), String>,
    ) -> Result<(Reply, Option<Staff>), String> {
        self.next_client();
        let cookie = staff.map(Staff::cookie).unwrap_or_default();
        let headers = [("Cookie", cookie.as_str())];
        let reply = self.staff_call(
            "POST",
            path,
            if staff.is_some() { &headers } else { &[] },
            Some(password_body),
        )?;
        if reply.status != 202 {
            return Ok((reply, None));
        }
        reply.expect("staff first factor", 202, "expires_at")?;
        if reply.cookie(STAFF_COOKIE).is_some_and(|v| !v.is_empty()) {
            return Err("a password alone delivered a staff session".into());
        }
        if !reply.head.contains(&format!("{STAFF_CHALLENGE}="))
            || !reply.head.contains("SameSite=Strict")
        {
            return Err("invalid Staff challenge cookie attributes".into());
        }
        let handle = reply
            .cookie(STAFF_CHALLENGE)
            .ok_or("no staff challenge cookie")?
            .to_string();
        self.secrets.push(handle.clone());
        let code = self.code(&handle)?;
        between()?;
        let mut challenge = format!("{STAFF_CHALLENGE}={handle}");
        if staff.is_some() {
            challenge.push_str("; ");
            challenge.push_str(&cookie);
        }
        let reply = self.staff_call(
            "POST",
            "/api/v1/staff/auth/sign-in/complete",
            &[("Cookie", &challenge)],
            Some(&format!(r#"{{"code":"{code}"}}"#)),
        )?;
        self.staff_session_of(reply)
    }

    /// The Staff session a sign-in reply delivered, after checking how it was delivered.
    fn staff_session_of(&mut self, reply: Reply) -> Result<(Reply, Option<Staff>), String> {
        let session = reply
            .cookie(STAFF_COOKIE)
            .filter(|v| !v.is_empty())
            .map(str::to_string);
        if let Some(session) = &session {
            if reply.body.contains(session.as_str()) {
                return Err("the staff credential reached the response body".into());
            }
            if !session.starts_with("vink_t1_") {
                return Err("the staff credential does not carry the staff prefix".into());
            }
            let set = reply
                .head
                .lines()
                .find(|line| {
                    line.to_ascii_lowercase().starts_with("set-cookie")
                        && line.contains(STAFF_COOKIE)
                })
                .unwrap_or_default();
            for attribute in ["Path=/", "Secure", "HttpOnly", "SameSite=Strict"] {
                if !set.contains(attribute) {
                    return Err(format!("staff cookie lacks {attribute}"));
                }
            }
            if set.to_ascii_lowercase().contains("domain=") {
                return Err("staff cookie names a Domain".into());
            }
            self.secrets.push(session.clone());
        }
        Ok((reply, session.map(Staff)))
    }

    /// A new Product account with a password and a principal (one mailed code for the address).
    pub(super) fn product_principal(
        &mut self,
        email: &str,
        username: &str,
        pen_name: &str,
    ) -> Result<(Client, String), String> {
        self.next_client();
        let reply = self.call(
            "POST",
            "/api/v1/auth/password/register/challenges",
            None,
            Some(&format!(r#"{{"email":"{email}"}}"#)),
        )?;
        reply.expect("registration challenge", 202, "expires_at")?;
        let proof = reply
            .cookie("__Host-vink_register")
            .ok_or("no registration proof cookie")?
            .to_string();
        self.secrets.push(proof.clone());
        let code = self.code(&proof)?;
        let reply = self.call(
            "POST",
            "/api/v1/auth/register",
            Some(&format!("__Host-vink_register={proof}")),
            Some(&format!(
                r#"{{"email":"{email}","code":"{code}","username":"{username}","password":"{PASSWORD}"}}"#
            )),
        )?;
        reply.expect("registration", 200, "needs_principal")?;
        let client = Client {
            session: reply
                .cookie("__Host-vink_session")
                .ok_or("no product session after registration")?
                .to_string(),
        };
        self.secrets.push(client.session.clone());
        let provisioned = self.call(
            "POST",
            "/api/v1/auth/principal",
            Some(&client.cookie()),
            Some(&format!(r#"{{"pen_name":"{pen_name}"}}"#)),
        )?;
        let principal = provisioned.json()["principal_id"]
            .as_str()
            .ok_or("provisioning returned no principal id")?
            .to_string();
        Ok((client, principal))
    }

    /// One Product session per login request, readable on the same origin.
    fn product_login(&mut self, path: &str, username: &str) -> Result<Client, String> {
        let db = &self.run.scratch.admin_identity;
        let product_sessions = || {
            sql(
                db,
                "SELECT count(*) FROM sessions WHERE purpose = 'product'",
            )
        };
        let before = product_sessions()?;
        self.next_client();
        let reply = self.call(
            "POST",
            path,
            None,
            Some(&format!(
                r#"{{"username":"{username}","password":"{PASSWORD}"}}"#
            )),
        )?;
        reply.expect(path, 200, r#""state":"active""#)?;
        let session = reply
            .cookie("__Host-vink_session")
            .ok_or("no product session after login")?
            .to_string();
        self.secrets.push(session.clone());
        let client = Client { session };
        let read = self.call("GET", "/api/v1/auth/session", Some(&client.cookie()), None)?;
        read.expect("read Product session", 200, r#""state":"active""#)?;
        let login = reply.json();
        if read.json()["principal_id"] != login["principal_id"]
            || !login["principal_id"].is_string()
            || product_sessions()? != before + 1
        {
            return Err(format!(
                "{path} must create exactly one readable Product session"
            ));
        }
        println!("PASS POST {path} and GET /api/v1/auth/session; one Product session inserted");
        Ok(client)
    }

    /// Exercise post-publication moderation through each origin on real Identity sessions.
    fn check_comment_restore(
        &mut self,
        product: &Client,
        moderator: &Client,
        admin: &Staff,
    ) -> Result<(Client, String), String> {
        let (writer, _) =
            self.product_principal("nhan.xet@vi-du.vn", "nhan_xet_797", "Người viết thử")?;
        let submitted = self.call("POST", "/api/v1/works/33333333-3333-4333-8333-333333333333/discussion/comments",
            Some(&writer.cookie()), Some(r#"{"target_id":null,"body":"Nhận xét thử hậu kiểm","command_key":"restore-live-797"}"#))?;
        submitted.expect("submitted comment", 201, "pending")?;
        let row = submitted.json();
        let id = row["comment_id"].as_str().ok_or("missing comment ID")?;
        let path = format!("/moderation/comments/{id}");
        let review = |surface: &str, suffix: &str| format!("/api/v1{surface}{path}/{suffix}");
        let staff = |action: &str, body: &str| {
            self.staff_call(
                "POST",
                &review("/staff", action),
                &[("Cookie", &admin.cookie())],
                Some(body),
            )
        };
        let forum = |actor: &Client, action: &str, body: &str| {
            self.call(
                "POST",
                &review("", action),
                Some(&actor.cookie()),
                Some(body),
            )
        };
        let hide = |version| {
            serde_json::json!({"expected_version":version,"reason":"Ẩn đúng bản đã duyệt"})
                .to_string()
        };
        let restore = |version| {
            serde_json::json!({"expected_version":version,"reason":"Khôi phục bản đã đối chiếu"})
                .to_string()
        };
        forum(
            moderator,
            "decisions",
            r#"{"expected_version":1,"action":"approve"}"#,
        )?
        .expect("initial approval", 200, "approved")?;
        staff("hide", &hide(2))?.expect("Staff hides approved comment", 200, "rejected")?;
        self.staff_call("GET", SESSION, &[("Cookie", &moderator.cookie())], None)?
            .expect(
                "Moderator-only Product session at Staff entrance",
                200,
                r#""state":"anonymous""#,
            )?;
        self.staff_call(
            "POST",
            &review("/staff", "restore"),
            &[("Cookie", &moderator.cookie())],
            Some(&restore(3)),
        )?
        .expect(
            "Moderator-only Product cookie at Staff restore",
            401,
            "unauthenticated",
        )?;
        forum(product, "restore", &restore(3))?.expect(
            "Admin seat alone on Product restore",
            403,
            "not_moderator",
        )?;
        forum(moderator, "restore", &restore(3))?.expect(
            "Product Moderator restores",
            200,
            r#""version":4"#,
        )?;
        forum(moderator, "hide", &hide(4))?.expect("Product Moderator hides", 200, "rejected")?;
        staff("restore", &restore(5))?.expect("Staff Admin restores", 200, r#""version":6"#)?;
        Ok((writer, id.into()))
    }

    fn staff_appointments(
        &self,
        staff: &Staff,
        admin: &str,
        moderator: &str,
        product: &Client,
    ) -> Result<(), String> {
        let cookie = staff.cookie();
        let headers = [("Cookie", cookie.as_str())];
        let change = |method, target, body, status, expected| {
            let path = format!("/api/v1/staff/members/{target}/moderator");
            self.staff_call(method, &path, &headers, Some(body))?
                .expect("Staff appointment lifecycle", status, expected)
        };
        let why = r#"{"reason":"Bổ nhiệm trên scratch"}"#;
        let term = r#"{"reason":"Bổ nhiệm có hạn","expires_at":"2099-01-01T00:00:00Z"}"#;
        let read = |active: bool| {
            let session =
                self.call("GET", "/api/v1/auth/session", Some(&product.cookie()), None)?;
            session.expect("Moderator Product session", 200, "active")?;
            if session.json()["account"].get("moderation")
                != active
                    .then(|| serde_json::json!({"works":true,"comments":true}))
                    .as_ref()
            {
                return Err("Product session did not reflect Staff appointment".to_owned());
            }
            Ok(())
        };
        change("DELETE", moderator, why, 204, "")?;
        read(false)?;
        change("POST", moderator, term, 201, "grant_id")?;
        change("POST", admin, why, 201, "grant_id")?;
        read(true)?;
        change("PATCH", moderator, why, 200, "grant_id")?;
        change("DELETE", admin, why, 204, "")?;
        read(true)?;
        Ok(())
    }

    /// The operator receives the dedicated code in the isolated local outbox. The HTTP
    /// challenge exposes neither its Identity handle nor a general-purpose session.
    fn revoke_last_seat(&mut self, staff: &Staff, admin: &str) -> Result<(), String> {
        use std::collections::BTreeSet;
        let files = || -> Result<BTreeSet<std::path::PathBuf>, String> {
            std::fs::read_dir(self.outbox)
                .map_err(|e| e.to_string())?
                .map(|entry| entry.map(|e| e.path()).map_err(|e| e.to_string()))
                .filter(|p| {
                    p.as_ref()
                        .map_or(true, |p| p.extension().is_some_and(|e| e == "txt"))
                })
                .collect()
        };
        let before = files()?;
        let path = format!("/api/v1/staff/admin-seats/{admin}");
        let cookie = staff.cookie();
        let headers = [("Cookie", cookie.as_str())];
        let call =
            |method, path: &str, body: &str| self.staff_call(method, path, &headers, Some(body));
        let reason = r#"{"reason":"Diễn tập phục hồi CLI"}"#;
        call("DELETE", &path, reason)?.expect(
            "last seat needs confirmation",
            409,
            "last_seat_confirmation_required",
        )?;
        let confirmed = r#"{"reason":"Diễn tập phục hồi CLI","confirm_last_seat_revocation":true}"#;
        call("DELETE", &path, confirmed)?.expect(
            "new Staff sign-in alone cannot revoke last seat",
            403,
            "reauthentication_required",
        )?;
        for name in [
            r#""username":"kiem_duyet_744""#,
            r#""email":"kiem.duyet@vi-du.vn""#,
        ] {
            call(
                "POST",
                &format!("{path}/reauth"),
                &format!(r#"{{{name},"password":"{PASSWORD}"}}"#),
            )?
            .expect("wrong last-seat identifier", 401, "invalid_credentials")?;
            if sql(
                &self.run.scratch.admin_app,
                "SELECT count(*) FROM moderation_admin_seats",
            )? != 1
                || files()? != before
            {
                return Err("wrong Admin changed the seat or sent a code".into());
            }
        }
        let start = call(
            "POST",
            &format!("{path}/reauth"),
            &format!(r#"{{"username":"quan_tri_744","password":"{PASSWORD}"}}"#),
        )?;
        start.expect("last-seat first factor", 202, "expires_at")?;
        if !start.cookies.is_empty() || start.body.contains("vink_c1.") {
            return Err("dedicated challenge exposed a credential".into());
        }
        let end = std::time::Instant::now() + std::time::Duration::from_secs(15);
        let code = loop {
            let current = files()?;
            let mut new = current.difference(&before);
            if let Some(file) = new.next() {
                if new.next().is_some() {
                    return Err("unexpected second delivery in private outbox".into());
                }
                if let Some(code) = std::fs::read_to_string(file).ok().and_then(|s| {
                    s.lines()
                        .find_map(|l| l.strip_prefix("X-Vink-Code: ").map(str::to_owned))
                }) {
                    break code;
                }
            }
            if std::time::Instant::now() >= end {
                return Err("dedicated second factor was not delivered".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        let body=serde_json::json!({"reason":"Diễn tập phục hồi CLI","confirm_last_seat_revocation":true,"code":code}).to_string();
        self.secrets.push(code);
        let reply = self.staff_call("DELETE", &path, &headers, Some(&body))?;
        reply.expect("dedicated last-seat revocation", 204, "")?;
        if !reply.cookies.is_empty()
            || sql(
                &self.run.scratch.admin_app,
                "SELECT count(*) FROM moderation_admin_seats",
            )? != 0
        {
            return Err("last-seat revocation left an admin seat or issued a session".into());
        }
        Ok(())
    }

    fn refused_reauthentication(&self, cookie: &str) -> Result<(), String> {
        let mail = || {
            sql(
                &self.run.scratch.admin_identity,
                "SELECT count(*) FROM mail_deliveries WHERE purpose='staff_sign_in'",
            )
        };
        let before = mail()?;
        self.staff_call(
            "POST",
            REAUTH,
            &[("Cookie", cookie)],
            Some(&format!(r#"{{"password":"{PASSWORD}"}}"#)),
        )?
        .expect("rejected Staff cookie", 401, "unauthenticated")?;
        if mail()? != before {
            return Err("invalid session sent Staff mail".into());
        }
        Ok(())
    }

    fn staff_password_budget(&mut self, staff: &Staff) -> Result<(), String> {
        let cookie = staff.cookie();
        let db = &self.run.scratch.admin_identity;
        let before = sql(
            db,
            "SELECT count(*) FROM mail_deliveries WHERE purpose='staff_sign_in'",
        )?;
        for claim in ["username", "email", "account_id"] {
            self.next_client();
            self.staff_call(
                "POST",
                REAUTH,
                &[("Cookie", &cookie)],
                Some(&format!(r#"{{"{claim}":"other","password":"{PASSWORD}"}}"#)),
            )?
            .expect(
                "no selector at Staff reauthentication",
                422,
                "validation_failed",
            )?;
        }
        for attempt in 0..12 {
            self.next_client();
            let reply = if attempt % 2 == 0 {
                self.staff_call(
                    "POST",
                    REAUTH,
                    &[("Cookie", &cookie)],
                    Some(r#"{"password":"not-the-password"}"#),
                )?
            } else {
                self.staff_call(
                    "POST",
                    "/api/v1/staff/auth/login",
                    &[],
                    Some(r#"{"email":"quan.tri@vi-du.vn","password":"not-the-password"}"#),
                )?
            };
            if attempt < 10 {
                reply.expect("one shared password budget", 401, "invalid_credentials")?;
            } else {
                reply.expect("eleventh and twelfth attempts", 429, "rate_limited")?;
            }
            if !reply.cookies.is_empty() {
                return Err("a refusal altered the Staff cookies".into());
            }
        }
        if sql(
            db,
            "SELECT count(*) FROM mail_deliveries WHERE purpose='staff_sign_in'",
        )? != before
        {
            return Err("invalid credentials sent Staff mail".into());
        }
        self.staff_state(staff)?
            .expect("session after wrong passwords", 200, "active")?;
        if sql(db, "UPDATE password_login_attempts SET created_at = clock_timestamp() - interval '901 seconds'
               WHERE account_id = (SELECT account_id FROM account_emails WHERE address='quan.tri@vi-du.vn')")? != 10 {
            return Err("password budget did not count exactly ten checks".into());
        }
        Ok(())
    }

    fn active_staff_rows(&self) -> Result<i64, String> {
        sql(
            &self.run.scratch.admin_identity,
            "SELECT count(*) FROM sessions WHERE purpose = 'staff' AND revoked_at IS NULL",
        )
    }

    fn check_staff_isolation(
        &mut self,
        identity: &mut Option<crate::lifecycle::Guard>,
        authority: &[(&str, &OsStr)],
        uid: u32,
        editorial: bool,
    ) -> Result<(), String> {
        let run = self.run;
        let s = run.scratch;
        let origin = self.origin.clone();
        let identity_uid = uid.to_string();
        let socket = run.socket.display().to_string();
        let app_db = [
            ("VINK_IDENTITY_SOCKET", socket.as_str()),
            ("VINK_IDENTITY_SERVER_UID", identity_uid.as_str()),
            ("DATABASE_URL", s.app_runtime.as_str()),
            ("VINK_PUBLIC_ORIGIN", origin.as_str()),
        ];
        let identity_db = [("VINK_IDENTITY_DATABASE_URL", s.identity_runtime.as_str())];
        let app_cli = |args: &[&str]| operator(run, "vink-app", &app_db, args);

        // 1. No account, no seat: authenticated or not, nothing is delivered or provisioned.
        // One factor (mailbox control) has no Staff route any more.
        let accounts = sql(&s.admin_identity, "SELECT count(*) FROM accounts")?;
        self.staff_call(
            "POST",
            "/api/v1/staff/auth/sign-in/challenges",
            &[],
            Some(r#"{"email":"chua.co.tai.khoan@vi-du.vn"}"#),
        )?
        .expect("email-only Staff sign-in is retired", 404, "not_found")?;
        let (reply, staff) = self.staff_login("chua_co_tai_khoan")?;
        reply.expect(
            "staff sign-in without an account",
            401,
            "invalid_credentials",
        )?;
        if staff.is_some() || sql(&s.admin_identity, "SELECT count(*) FROM accounts")? != accounts {
            return Err("staff sign-in provisioned an account or delivered a session".into());
        }
        let (product, admin) =
            self.product_principal("quan.tri@vi-du.vn", "quan_tri_744", "Quản Trị Thử")?;
        let (reply, staff) = self.staff_login("quan_tri_744")?;
        reply.expect(
            "staff sign-in before an admin seat",
            403,
            "staff_ineligible",
        )?;
        if staff.is_some() || self.active_staff_rows()? != 0 {
            return Err("an undelivered staff session stayed open".into());
        }
        let (moderator_session, moderator) =
            self.product_principal("kiem.duyet@vi-du.vn", "kiem_duyet_744", "Kiểm Duyệt Thử")?;
        let read_role = |expected: bool| -> Result<usize, String> {
            let reply = self.call(
                "GET",
                "/api/v1/auth/session",
                Some(&moderator_session.cookie()),
                None,
            )?;
            reply.expect("Product Moderator session", 200, "active")?;
            if !reply
                .head
                .to_ascii_lowercase()
                .lines()
                .any(|line| line.trim() == "cache-control: no-store")
            {
                return Err("Product session must be no-store".into());
            }
            let body = reply.json();
            let account = self.call(
                "GET",
                "/api/v1/auth/session/account",
                Some(&moderator_session.cookie()),
                None,
            )?;
            if account.status != 200
                || !account
                    .head
                    .to_ascii_lowercase()
                    .contains("cache-control: no-store")
                || account.json() != body["account"]
                || body["account"]["account_kind"] != "member"
                || body["account"].get("automation").is_some()
                || !body["account"]["notification_scope"].is_string()
            {
                return Err(
                    "Product cookie account must match the private session projection".into(),
                );
            }
            use crate::notifications::gateway::{exchange_bytes, message};
            let (status, head, bytes) = exchange_bytes(
                self.port,
                "GET",
                "/api/v1/auth/session/account",
                &[
                    ("Cookie", &moderator_session.cookie()),
                    ("Accept", "application/protobuf"),
                ],
                &[],
            )?;
            if status != 200
                || !head.contains("cache-control: no-store")
                || message(&bytes, 7)? != b"member"
                || message(&bytes, 8).is_ok()
                || message(&bytes, 1).is_ok() != expected
                || message(&bytes, 5)?
                    != body["account"]["notification_scope"]
                        .as_str()
                        .unwrap_or_default()
                        .as_bytes()
            {
                return Err(
                    "Product Protobuf account lost the cookie scope or moderator role".into(),
                );
            }
            let actual = body["account"].get("moderation");
            if actual
                != expected
                    .then(|| serde_json::json!({"works":true,"comments":true}))
                    .as_ref()
            {
                return Err("Product Moderator session projection differs from appointment".into());
            }
            Ok(reply.body.len())
        };
        let before = read_role(false)?;
        app_cli(&[
            "moderator",
            "appoint",
            &moderator,
            "never",
            "Work Chat 02 fixture",
        ])?;
        let appointed = read_role(true)?;
        app_cli(&["moderator", "revoke", &moderator])?;
        let revoked = read_role(false)?;
        if before != revoked {
            return Err("revoked session payload size changed".into());
        }
        println!("Product GET /auth/session bytes: {before} -> {appointed} -> {revoked}");
        app_cli(&[
            "moderator",
            "appoint",
            &moderator,
            "never",
            "#744 grant-only",
        ])?;
        let (reply, staff) = self.staff_login("kiem_duyet_744")?;
        reply.expect("grant-only Moderator", 403, "staff_ineligible")?;
        if staff.is_some() {
            return Err("a grant-only Moderator received a staff session".into());
        }

        // 2. Seat added: the same account now holds two independent sessions.
        app_cli(&["admin", "add", &admin, "#744 E2E"])?;
        // A Product email-code challenge planted in the Staff challenge cookie is not a second
        // factor: the code proves the mailbox only, so no Staff session is issued.
        let planted = self.call(
            "POST",
            "/api/v1/auth/sign-in/challenges",
            None,
            Some(r#"{"email":"quan.tri@vi-du.vn"}"#),
        )?;
        planted.expect("product email challenge", 202, "expires_at")?;
        let handle = planted
            .cookie("__Host-vink_sign_in")
            .ok_or("no product challenge cookie")?
            .to_string();
        self.secrets.push(handle.clone());
        let code = self.code(&handle)?;
        let (reply, staff) = self.staff_session_of(self.staff_call(
            "POST",
            "/api/v1/staff/auth/sign-in/complete",
            &[("Cookie", &format!("{STAFF_CHALLENGE}={handle}"))],
            Some(&format!(r#"{{"code":"{code}"}}"#)),
        )?)?;
        reply.expect("one factor is not a Staff sign-in", 409, "challenge_closed")?;
        if staff.is_some() || self.active_staff_rows()? != 0 {
            return Err("an email code alone opened a staff session".into());
        }
        let (reply, staff) = self.staff_login("quan.tri@vi-du.vn")?;
        reply.expect(
            "admin staff sign-in (password + email code)",
            200,
            r#""state":"active""#,
        )?;
        let lifetime = sql(
            &s.admin_identity,
            "SELECT extract(epoch FROM expires_at - created_at)::bigint FROM sessions
              WHERE purpose = 'staff' AND revoked_at IS NULL",
        )?;
        if lifetime != 28800 {
            return Err(format!("staff session lifetime is {lifetime} s, not 8 h"));
        }
        reply.expect("minimal staff projection", 200, &admin)?;
        let staff = staff.ok_or("no staff session for the admin")?;
        self.staff_state(&staff)?
            .expect("staff session", 200, r#""state":"active""#)?;
        self.call("GET", "/api/v1/auth/session", Some(&product.cookie()), None)?
            .expect("product session beside it", 200, r#""state":"active""#)?;

        let (author, comment) = self.check_comment_restore(&product, &moderator_session, &staff)?;
        if editorial {
            self.editorial(
                &author,
                &product,
                &moderator_session,
                &moderator,
                &staff,
                &comment,
            )?;
        }
        let automation = self.staff_automation(&staff)?;
        automation.expect("staff automation", 200, "version")?;
        // #747 Q14: ten minutes after the sign-in, a grant needs a new sign-in; the emergency
        // stop (pause) does not. Nothing is written by the refused command.
        sql(
            &s.admin_identity,
            "UPDATE sessions SET created_at = created_at - interval '10 minutes'
              WHERE purpose = 'staff' AND revoked_at IS NULL",
        )?;
        let grant = format!(
            r#"{{"grantee_kind":"principal","grantee_id":"{moderator}","capability":"works","scope_kind":"global"}}"#
        );
        let stale_seat = self.staff_call(
            "DELETE",
            &format!("/api/v1/staff/admin-seats/{admin}"),
            &[("Cookie", &staff.cookie())],
            Some(r#"{"reason":"Kiểm cửa sổ đã hết"}"#),
        )?;
        stale_seat.expect(
            "expired seat reauthentication",
            403,
            "reauthentication_required",
        )?;
        let grants = || sql(&s.admin_app, "SELECT count(*) FROM moderation_grants");
        let before = grants()?;
        self.staff_call(
            "POST",
            "/api/v1/staff/moderation/grants",
            &[("Cookie", &staff.cookie())],
            Some(&grant),
        )?
        .expect("stale grant", 403, "reauthentication_required")?;
        if grants()? != before {
            return Err("a refused grant was written".into());
        }
        let version = automation.json()["version"]
            .as_i64()
            .ok_or("automation version")?;
        self.staff_call(
            "POST",
            "/api/v1/staff/moderation/automation/mode",
            &[("Cookie", &staff.cookie())],
            Some(&format!(
                r##"{{"mode":"paused","expected_version":{version},"reason":"#747 dừng khẩn cấp"}}"##
            )),
        )?
        .expect("stale session pauses automation (MOD-14)", 200, "paused")?;
        let (legacy, renewed) = self.staff_factors(
            "/api/v1/staff/auth/login",
            Some(&staff),
            &format!(r#"{{"username":"quan_tri_744","password":"{PASSWORD}"}}"#),
        )?;
        legacy.expect("legacy Admin step-up via login", 200, "recent_until")?;
        self.refused_reauthentication(&staff.cookie())?;
        let staff = renewed.ok_or("legacy Admin reauthentication issued no session")?;
        self.staff_password_budget(&staff)?;
        let (reply, fresh) = self.staff_factors(
            REAUTH,
            Some(&staff),
            &format!(r#"{{"password":"{PASSWORD}"}}"#),
        )?;
        self.refused_reauthentication(&staff.cookie())?;
        reply.expect("reauthentication", 200, "recent_until")?;
        let fresh = fresh.ok_or("no staff session after reauthentication")?;
        self.staff_call(
            "POST",
            "/api/v1/staff/moderation/grants",
            &[("Cookie", &fresh.cookie())],
            Some(&grant),
        )?
        .expect(
            "fresh staff cannot appoint a Works-only moderator",
            422,
            "moderator_appointment_required",
        )?;
        let staff = fresh;
        self.staff_appointments(&staff, &admin, &moderator, &moderator_session)?;
        self.call(
            "GET",
            "/api/v1/moderation/automation",
            Some(&product.cookie()),
            None,
        )?
        .expect("retired automation alias", 404, "not_found")?;
        self.call(
            "GET",
            "/api/v1/moderation/works/queue",
            Some(&product.cookie()),
            None,
        )?
        .expect("Product admin seat cannot review", 403, "not_authorized")?;
        self.staff_call("GET", AUTOMATION, &[("Cookie", &product.cookie())], None)?
            .expect(
                "Product cookie cannot read Staff automation",
                401,
                "unauthenticated",
            )?;
        exchange(
            self.port,
            "GET",
            AUTOMATION,
            &[("Origin", &self.origin), ("Cookie", &staff.cookie())],
            None,
        )?
        .expect("Staff automation from the Product origin", 403, "forbidden")?;

        // 3. Cross-use is refused both ways, with no fallback.
        let staff_as_product = format!("__Host-vink_session={}", staff.0);
        self.call("GET", "/api/v1/drafts", Some(&staff_as_product), None)?
            .expect(
                "staff credential in the product cookie",
                401,
                "unauthenticated",
            )?;
        let staff_bearer = format!("Bearer {}", staff.0);
        exchange(
            self.port,
            "GET",
            "/api/v1/drafts",
            &[("Authorization", &staff_bearer)],
            None,
        )?
        .expect(
            "staff credential as a product bearer",
            401,
            "unauthenticated",
        )?;
        let product_as_staff = format!("{STAFF_COOKIE}={}", product.session);
        self.refused_reauthentication(&product_as_staff)?;
        self.refused_reauthentication(&product.cookie())?;
        exchange(
            self.port,
            "GET",
            SESSION,
            &[("Cookie", &product_as_staff)],
            None,
        )?
        .expect(
            "product credential in the staff cookie",
            200,
            r#""state":"anonymous""#,
        )?;
        self.staff_call("GET", AUTOMATION, &[("Cookie", &product_as_staff)], None)?
            .expect(
                "wrong purpose cannot read Staff automation",
                401,
                "unauthenticated",
            )?;
        let product_bearer = format!("Bearer {}", product.session);
        exchange(
            self.port,
            "GET",
            SESSION,
            &[
                ("Cookie", &staff.cookie()),
                ("Authorization", &product_bearer),
            ],
            None,
        )?
        .expect("cookie plus bearer at the staff gate", 422, "session")?;
        let doubled = format!("{}; {}", staff.cookie(), staff.cookie());
        exchange(self.port, "GET", SESSION, &[("Cookie", &doubled)], None)?.expect(
            "duplicate staff cookies",
            422,
            "session",
        )?;
        exchange(
            self.port,
            "DELETE",
            SESSION,
            &[("Origin", &self.origin), ("Cookie", &staff.cookie())],
            None,
        )?
        .expect("staff logout from the product origin", 403, "forbidden")?;
        self.staff_call(
            "DELETE",
            "/api/v1/auth/session",
            &[("Cookie", &product.cookie())],
            None,
        )?
        .expect("product logout from the staff origin", 403, "forbidden")?;

        // 4. Logout is per session, including when the cookie carries the other purpose.
        self.staff_call("DELETE", SESSION, &[("Cookie", &product_as_staff)], None)?
            .expect("Staff logout with a Product credential", 204, "")?;
        self.call("GET", "/api/v1/drafts", Some(&product.cookie()), None)?
            .expect(
                "Product session survives the wrong logout surface",
                200,
                "drafts",
            )?;
        self.call(
            "DELETE",
            "/api/v1/auth/session",
            Some(&staff_as_product),
            None,
        )?
        .expect("Product logout with a Staff credential", 204, "")?;
        self.staff_state(&staff)?.expect(
            "Staff session survives the wrong logout surface",
            200,
            "active",
        )?;
        let out = self.staff_call("DELETE", SESSION, &[("Cookie", &staff.cookie())], None)?;
        out.expect("staff logout", 204, "")?;
        self.staff_state(&staff)?
            .expect("logged-out staff session", 200, "anonymous")?;
        self.call("GET", "/api/v1/drafts", Some(&product.cookie()), None)?
            .expect("product session survives staff logout", 200, "drafts")?;
        let (reply, staff) = self.staff_login("quan_tri_744")?;
        reply.expect("staff re-login", 200, "active")?;
        let staff = staff.ok_or("no staff session after re-login")?;
        self.call(
            "DELETE",
            "/api/v1/auth/session",
            Some(&product.cookie()),
            None,
        )?
        .expect("product logout", 204, "")?;
        self.staff_state(&staff)?
            .expect("staff session survives product logout", 200, "active")?;

        // 5. Current App state decides every request.
        sql(
            &s.admin_app,
            "WITH inserted AS (INSERT INTO principals (id, display_name) VALUES (gen_random_uuid(), 'kiem duyet vi du vn'), (gen_random_uuid(), 'absent example invalid') RETURNING id) SELECT count(*) FROM inserted",
        )?;
        let unresolved = self.staff_call(
            "GET",
            "/api/v1/staff/members?q=absent%40example.invalid",
            &[("Cookie", &staff.cookie())],
            None,
        )?;
        unresolved.expect("Staff unresolved exact email", 200, "items")?;
        if unresolved.json()["items"].as_array().map(Vec::len) != Some(0) {
            return Err("an unverified email matched a folded display name".into());
        }
        let members = self.staff_call(
            "GET",
            "/api/v1/staff/members?q=kiem.duyet%40vi-du.vn",
            &[("Cookie", &staff.cookie())],
            None,
        )?;
        // #1445 allows one verified address on the matching Admin row and profile.
        // Do not echo either response body on failure.
        let directory = members.json();
        if members.status != 200 || directory["items"].as_array().map(Vec::len) != Some(1) {
            return Err("Staff exact email lookup did not return one member".into());
        }
        let member_path = format!("/api/v1/staff/members/{moderator}");
        let profile = self.staff_call("GET", &member_path, &[("Cookie", &staff.cookie())], None)?;
        let member = profile.json();
        for (reply, row) in [(&members, &directory["items"][0]), (&profile, &member)] {
            if reply.status != 200
                || row["principal_id"] != moderator
                || row["email_status"] != "verified"
                || row["verified_email"] != "kiem.duyet@vi-du.vn"
                || reply.body.matches("@vi-du.vn").count() != 1
            {
                return Err(
                    "Staff email was missing, duplicated or attached to the wrong member".into(),
                );
            }
        }
        let denied = |flow: &Flow<'_>, cookie: String, status| -> Result<(), String> {
            let reply = flow.staff_call("GET", &member_path, &[("Cookie", &cookie)], None)?;
            if reply.status != status
                || reply.body.contains("@vi-du.vn")
                || reply.body.contains("verified_email")
            {
                return Err("Staff member profile was not private after a refused read".into());
            }
            Ok(())
        };
        denied(self, moderator_session.cookie(), 401)?;
        self.revoke_last_seat(&staff, &admin)?;
        denied(self, staff.cookie(), 403)?;
        self.staff_state(&staff)?
            .expect("seat removed", 200, "ineligible")?;
        self.staff_automation(&staff)?.expect(
            "Staff automation after seat removal",
            403,
            "staff_ineligible",
        )?;
        app_cli(&["admin", "list"])?;
        app_cli(&["admin", "add", &admin, "Khôi phục sau khi thu hồi ghế cuối"])?;
        if sql(&s.admin_app, "SELECT count(*) FROM moderation_admin_seats")? != 1 {
            return Err("operator recovery did not restore exactly one seat".into());
        }
        println!("Staff HTTP removed last seat; zero confirmed; operator CLI restored one seat.");
        self.staff_state(&staff)?
            .expect("seat re-added", 200, "active")?;
        // Eligibility at step one cannot grant a new session after losing the seat.
        let active_before = self.active_staff_rows()?;
        let (reply, issued) = self.staff_factors_between(
            REAUTH,
            Some(&staff),
            &format!(r#"{{"password":"{PASSWORD}"}}"#),
            || app_cli(&["admin", "remove", &admin, "Mất ghế giữa hai bước"]).map(|_| ()),
        )?;
        reply.expect("seat removed between factors", 403, "staff_ineligible")?;
        if issued.is_some()
            || self.active_staff_rows()? != active_before
            || sql(&s.admin_app, "SELECT count(*) FROM moderation_admin_seats")? != 0
        {
            return Err(
                "a removed seat received a session or changed while entering the code".into(),
            );
        }
        app_cli(&["admin", "add", &admin, "Khôi phục sau khi kiểm bước hai"])?;
        app_cli(&["principal", "suspend", &admin, "#744", "E2E"])?;
        self.staff_state(&staff)?
            .expect("suspended admin", 200, "ineligible")?;
        self.staff_automation(&staff)?.expect(
            "Staff automation while suspended",
            403,
            "staff_ineligible",
        )?;
        app_cli(&["principal", "reinstate", &admin])?;
        self.staff_state(&staff)?
            .expect("reinstated admin", 200, "active")?;

        // 6. Identity outage is a dependency error, not a refusal; restart restores the session.
        if let Some(guard) = identity.take() {
            self.run.stop(guard)?;
        }
        self.staff_state(&staff)?
            .expect("identity down", 503, "dependency_unavailable")?;
        self.staff_automation(&staff)?.expect(
            "Staff automation with Identity down",
            503,
            "dependency_unavailable",
        )?;
        *identity = Some(self.run.start_with(
            "staff-identity-restarted",
            &s.identity_runtime,
            Some(uid),
            authority,
        )?);
        self.staff_state(&staff)?
            .expect("identity restarted", 200, "active")?;

        // 7. Operator release stop: every open Staff session ends; Product sessions do not.
        self.product_login("/api/v1/auth/login", "quan_tri_744")?;
        let product = self.product_login("/api/v1/auth/password/login", "quan_tri_744")?;
        let out = operator(
            self.run,
            "vink-identity",
            &identity_db,
            &["sessions", "revoke", "staff"],
        )?;
        if !out.starts_with("staff: ") || self.active_staff_rows()? != 0 {
            return Err(format!("sessions revoke staff: {out}"));
        }
        self.staff_state(&staff)?
            .expect("staff session after release stop", 200, "anonymous")?;
        self.staff_automation(&staff)?.expect(
            "Staff automation after revoke",
            401,
            "unauthenticated",
        )?;
        self.call("GET", "/api/v1/drafts", Some(&product.cookie()), None)?
            .expect("product session after release stop", 200, "drafts")?;

        // 8. Identity disable closes both purposes at once.
        let (reply, staff) = self.staff_login("quan_tri_744")?;
        reply.expect("staff sign-in after release stop", 200, "active")?;
        let staff = staff.ok_or("no staff session")?;
        let subject = self.subject_of(&product)?;
        operator(
            self.run,
            "vink-identity",
            &identity_db,
            &["account", "disable", &subject],
        )?;
        self.staff_state(&staff)?
            .expect("disabled account's staff session", 200, "anonymous")?;
        self.call("GET", "/api/v1/drafts", Some(&product.cookie()), None)?
            .expect("disabled account's product session", 401, "unauthenticated")?;
        let (reply, staff) = self.staff_login("quan_tri_744")?;
        reply.expect(
            "disabled account cannot sign in to staff",
            403,
            "account_disabled",
        )?;
        if staff.is_some() {
            return Err("a disabled account received a staff session".into());
        }
        operator(
            self.run,
            "vink-identity",
            &identity_db,
            &["account", "enable", &subject],
        )?;
        let (reply, staff) = self.staff_login("quan_tri_744")?;
        reply.expect("re-enabled admin signs in again", 200, "active")?;
        let staff = staff.ok_or("no Staff session for expiry check")?;
        // Expire only disposable Staff rows in this dedicated scratch database. Move
        // creation time back too, to respect the database's positive-lifetime constraint.
        sql(
            &s.admin_identity,
            "UPDATE sessions SET created_at = now() - interval '2 days',
            expires_at = now() - interval '1 day' WHERE purpose = 'staff' AND revoked_at IS NULL",
        )?;
        self.staff_automation(&staff)?.expect(
            "Staff automation after expiry",
            401,
            "unauthenticated",
        )?;
        self.refused_reauthentication(&staff.cookie())?;
        Ok(())
    }
}
