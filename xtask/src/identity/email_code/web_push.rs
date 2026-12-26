//! The local Web Push Gateway, native Identity and private Notifications sockets on scratch PG.

use std::os::unix::fs::PermissionsExt;
use std::process::Stdio;

use prost::Message;
use ring::{
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use serde_json::json;

use super::*;
use crate::lifecycle::Guard;
use crate::notifications::gateway::{exchange_bytes, int, message};

const ENVIRONMENT: &str = "local-web-push";
const PATH: &str = "/api/v1/me/notifications/push/";
const INSTALLATION: &str = "__Host-vink_push_installation";
const GENERATOR: &str = "046b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c2964fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5";

#[derive(Clone, PartialEq, Message)]
struct Config {
    #[prost(uint32, tag = "1")]
    version: u32,
}

#[derive(Clone, PartialEq, Message)]
struct CommandBody {
    #[prost(uint32, tag = "1")]
    version: u32,
    #[prost(string, tag = "2")]
    key: String,
    #[prost(string, tag = "3")]
    scope: String,
    #[prost(string, optional, tag = "4")]
    generation: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
struct Subscription {
    #[prost(string, tag = "1")]
    endpoint: String,
    #[prost(bytes = "vec", tag = "2")]
    public: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    auth: Vec<u8>,
    #[prost(string, tag = "5")]
    key: String,
    #[prost(string, tag = "6")]
    worker_scope: String,
}

#[derive(Clone, PartialEq, Message)]
struct Register {
    #[prost(message, optional, tag = "1")]
    command: Option<CommandBody>,
    #[prost(message, optional, tag = "2")]
    subscription: Option<Subscription>,
}

fn key() -> Vec<u8> {
    let (pairs, _) = GENERATOR.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn operation<M: Message>(
    flow: &Flow<'_>,
    caller: Option<(&Client, &str, &str)>,
    path: &str,
    request: M,
) -> Result<(u16, String, Vec<u8>), String> {
    let mut headers = vec![
        ("Origin", flow.origin.as_str()),
        ("Content-Type", "application/protobuf"),
        ("Accept", "application/protobuf"),
    ];
    let cookie;
    if let Some((client, scope, installation)) = caller {
        cookie = if installation.is_empty() {
            client.cookie()
        } else {
            format!("{}; {INSTALLATION}={installation}", client.cookie())
        };
        headers.push(("Cookie", &cookie));
        headers.push(("X-Vink-Notification-Scope", scope));
    }
    let answer = exchange_bytes(
        flow.port,
        "POST",
        &format!("{PATH}{path}"),
        &headers,
        &request.encode_to_vec(),
    )?;
    if !answer.1.contains("cache-control: no-store") {
        return Err("Web Push response must use no-store".into());
    }
    Ok(answer)
}

fn expect_status(label: &str, actual: u16, expected: u16) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{label}: expected {expected}, received {actual}"))
    }
}

fn scope(flow: &Flow<'_>, client: &Client) -> Result<String, String> {
    let state = flow.call("GET", "/api/v1/auth/session", Some(&client.cookie()), None)?;
    state.expect("current Product session", 200, "notification_scope")?;
    state.json()["account"]["notification_scope"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "missing current notifications scope".into())
}

fn register(scope: &str, sequence: &str) -> Register {
    Register {
        command: Some(CommandBody {
            version: 1,
            key: sequence.into(),
            scope: scope.into(),
            generation: None,
        }),
        subscription: Some(Subscription {
            endpoint: format!("https://fixture.invalid/{sequence}"),
            public: key(),
            auth: vec![1; 16],
            key: "local-key".into(),
            worker_scope: "/".into(),
        }),
    }
}

fn provision(flow: &Flow<'_>, client: &Client) -> Result<String, String> {
    let reply = flow.call(
        "POST",
        "/api/v1/auth/principal",
        Some(&client.cookie()),
        Some(r#"{"pen_name":"Thành viên Web Push thử"}"#),
    )?;
    reply.expect("provision fixture principal", 201, "principal_id")?;
    reply.json()["principal_id"]
        .as_str()
        .map(str::to_owned)
        .ok_or("missing fixture principal".into())
}

fn synthetic_delivery(
    scratch: &crate::notifications::Scratch<'_>,
    ingest: &Path,
    owner: &str,
    kill_file: &Path,
) -> Result<String, String> {
    use crate::notifications::{canonical, sha256_hex};
    let owner = sqlx::types::Uuid::try_parse(owner).map_err(|_| "invalid fixture principal")?;
    const WORK: &str = "41897898-1189-4497-a234-120000001335";
    const REVISION: &str = "41897898-1189-4497-a234-120000001336";
    const EVENT: &str = "f86c4d48-f2a9-417e-8dd5-cca203112938";
    // Gateway deletes the dev-seed work in --scenario all. Give this owner a separate
    // active work and an approved revision, committed together before ingest.
    sql(&scratch.admin_app, &format!(
        "INSERT INTO works (id, owner_id) VALUES ('{WORK}', '{owner}');
         INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         VALUES ('{REVISION}', '{WORK}', '[Mẫu] Web Push',
                 jsonb_build_object('format', 'default', 'source', 'Mưa rơi trên mái hiên.'),
                 'd2ccc9fca935b8ba82be0bb4bd74612e245ccae819ea809703cf3ceb8e7582a4', '{owner}');
         INSERT INTO work_publications (work_id, audience, lifecycle, generation)
         VALUES ('{WORK}', 'private', 'active', 3);
         INSERT INTO work_revision_moderation
             (work_id, revision_id, decision_version, moderation, provenance_kind)
         VALUES ('{WORK}', '{REVISION}', 2, 'approved', 'legacy_bootstrap');
         INSERT INTO work_revision_decision_history
             (id, work_id, revision_id, decision_version, moderation, policy_version, provenance_kind)
         VALUES ('{EVENT}', '{WORK}', '{REVISION}', 2, 'approved', 1, 'legacy_bootstrap')",
    ))?;
    std::thread::sleep(Duration::from_millis(10));
    let when = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| e.to_string())?;
    let mut envelope = json!({
        "event_id": EVENT, "schema_version":1, "event_type":"work.moderation.decided",
        "source_owner":"publication_moderation", "activation_epoch":1,
        "source_order":2, "occurred_at":when, "actor_id":null, "recipients":[owner.to_string()],
        "target":{"kind":"work_moderation_decision","work_id":WORK,"revision_id":REVISION,"decision_version":2},
        "semantic_kind":"approved", "action_required":false,
    });
    envelope["payload_digest"] = sha256_hex(canonical(&envelope).as_bytes()).into();
    let body = json!({"events":[{"event_id":EVENT,"envelope":canonical(&envelope)}]}).to_string();
    let (status, reply) = request(
        ingest,
        "POST",
        "/v1/ingest",
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    )?;
    if status != 200 || !reply.contains("applied") {
        return Err("fixture ingest refused".into());
    }
    // The worker ticks every second. Keep the kill file present through a full tick.
    std::thread::sleep(Duration::from_millis(1300));
    if sql(
        &scratch.admin_notifications,
        "SELECT count(*) FROM web_push_jobs",
    )? != 0
    {
        return Err("Web Push claimed a job while paused".into());
    }
    std::fs::remove_file(kill_file).map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        let accepted = sql(
            &scratch.admin_notifications,
            "SELECT count(*) FROM web_push_jobs WHERE terminal_outcome = 'accepted_by_provider'",
        )?;
        let retrying = sql(
            &scratch.admin_notifications,
            "SELECT count(*) FROM web_push_jobs WHERE attempts > 0 AND state = 'pending'",
        )?;
        if accepted == 1 && retrying == 1 {
            return Ok(body);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("synthetic transport did not record one provider acceptance and one retry".into())
}

fn backup_notifications(
    scratch: &crate::notifications::Scratch<'_>,
    archive: &Path,
    restore: bool,
) -> Result<(), String> {
    let (program, flags) = if restore {
        (
            "pg_restore",
            &[
                "--clean",
                "--if-exists",
                "--exit-on-error",
                "--single-transaction",
            ][..],
        )
    } else {
        ("pg_dump", &["--format=custom", "--file"][..])
    };
    let program = std::env::var_os("VINK_PG_BIN").map_or_else(
        || Path::new(program).to_path_buf(),
        |dir| Path::new(&dir).join(program),
    );
    let mut command = Command::new(program);
    command
        .args(["--dbname", scratch.notifications_database])
        .args(flags)
        .arg(archive);
    let outcome = command
        .envs(scratch.pg_env.iter().map(|(name, value)| (*name, value)))
        .output()
        .map_err(|e| e.to_string())?;
    if !outcome.status.success() {
        return Err(format!(
            "Notifications scratch backup/restore failed: {}",
            String::from_utf8_lossy(&outcome.stderr)
        ));
    }
    Ok(())
}

impl Run<'_> {
    pub(in crate::identity) fn web_push_live(
        &self,
        notifications: &crate::notifications::Scratch<'_>,
    ) -> Result<(), String> {
        let uid = self.uid()?;
        let uid_text = uid.to_string();
        let sockets = lifecycle::SocketDir::new()?;
        let inbox = sockets.0.join("inbox");
        let ingest = sockets.0.join("ingest");
        let authority = sockets.0.join("authority");
        let outbox = sockets.0.join("outbox");
        std::fs::create_dir(&outbox).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&outbox, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        let config_file = sockets.0.join("push.json");
        let kill_file = sockets.0.join("pause-push");
        std::fs::File::create(&kill_file).map_err(|e| e.to_string())?;
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| "cannot generate synthetic VAPID key")?;
        let signing_key =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
                .map_err(|_| "invalid synthetic VAPID key")?;
        let clock = time::OffsetDateTime::now_utc();
        let at = |delta: time::Duration| {
            (clock + delta)
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap()
        };
        std::fs::write(
            &config_file,
            json!({
                "environment": ENVIRONMENT,
                "epoch": "363483e0-7834-4278-9761-a892c52b3946",
                "activated_at": at(time::Duration::seconds(-1)),
                "custody_key": vec![27; 32],
                "current": {
                    "id": "local-key",
                    "public": signing_key.public_key().as_ref(),
                    "private_pkcs8": pkcs8.as_ref(),
                    "opens": at(time::Duration::minutes(-1)),
                    "closes": at(time::Duration::minutes(10))
                },
                "retiring": null, "authority_socket":authority, "authority_uid":uid,
                "kill_file":kill_file,
            })
            .to_string(),
        )
        .map_err(|e| e.to_string())?;
        std::fs::set_permissions(&config_file, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
        let text = |path: &Path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or("fixture path is not UTF-8")
        };
        let (config_s, inbox_s, authority_s) =
            (text(&config_file)?, text(&inbox)?, text(&authority)?);
        let runtime = notifications.runtime.as_str();
        let settings = [
            ("VINK_NOTIFICATIONS_DATABASE_URL", runtime),
            ("VINK_WEB_PUSH_FAKE_CONFIG", &config_s),
        ];
        operator(
            self,
            "vink-notifications",
            &settings,
            &["maintenance", "activate-push-fixture"],
        )?;
        let start_notifications = |label: &str| -> Result<Guard, String> {
            let process = Command::new(lifecycle::binary(self.scratch.root, "vink-notifications"))
                .arg("serve")
                .current_dir(self.scratch.root)
                .env_clear()
                .envs(settings)
                .env("VINK_NOTIFICATIONS_INGEST_SOCKET", &ingest)
                .env("VINK_NOTIFICATIONS_INBOX_SOCKET", &inbox)
                .env("VINK_NOTIFICATIONS_RELAY_UID", &uid_text)
                .env("VINK_NOTIFICATIONS_GATEWAY_UID", &uid_text)
                .env(
                    "RUST_LOG",
                    "info,vink_notifications::web_push=debug,sqlx=warn",
                )
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(self.log(label)).map_err(|e| e.to_string())?)
                .spawn()
                .map_err(|e| e.to_string())?;
            let mut worker = Guard(Some(process));
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while std::time::Instant::now() < deadline {
                if worker
                    .0
                    .as_mut()
                    .and_then(|child| child.try_wait().ok())
                    .flatten()
                    .is_some()
                {
                    return Err(format!("{label} exited early"));
                }
                if request(&ingest, "GET", "/health/live", &[], b"")
                    .is_ok_and(|(status, _)| status == 200)
                {
                    return Ok(worker);
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(format!("{label} did not open its ingest socket"))
        };
        let mut worker = start_notifications("push-notifications")?;
        let mut identity = self.start_with(
            "push-identity",
            &self.scratch.identity_runtime,
            Some(uid),
            &[
                ("VINK_IDENTITY_AUTHORITY", OsStr::new("email-code")),
                ("VINK_IDENTITY_LOCAL_OUTBOX", outbox.as_os_str()),
            ],
        )?;
        let (mut app, port) = self.start_app_with(
            "push-app",
            &self.scratch.app_runtime,
            uid,
            &[
                ("VINK_PROFILE", "local"),
                ("VINK_AUTH_SIGN_IN", "enabled"),
                ("VINK_TRUSTED_PROXIES", "127.0.0.1"),
                ("VINK_NOTIFICATIONS_INBOX_SOCKET", &inbox_s),
                ("VINK_NOTIFICATIONS_SERVER_UID", &uid_text),
                ("VINK_WEB_PUSH_FAKE_ENVIRONMENT", ENVIRONMENT),
                ("VINK_WEB_PUSH_AUTHORITY_SOCKET", &authority_s),
                ("VINK_WEB_PUSH_AUTHORITY_CALLER_UID", &uid_text),
            ],
        )?;
        let mut flow = Flow {
            run: self,
            port,
            origin: format!("http://127.0.0.1:{port}"),
            outbox: &outbox,
            client: "198.51.100.0".into(),
            secrets: Vec::new(),
        };
        let config = Config { version: 1 };
        expect_status(
            "guest config",
            operation(&flow, None, "config", config.clone())?.0,
            401,
        )?;
        let forged_staff_surface = exchange_bytes(
            flow.port,
            "POST",
            &format!("{PATH}config"),
            &[
                ("Origin", &flow.origin),
                ("Content-Type", "application/protobuf"),
                ("Accept", "application/protobuf"),
                ("Cookie", "__Host-vink_staff_session=fixture"),
            ],
            &config.encode_to_vec(),
        )?;
        expect_status("Staff-only carrier", forged_staff_surface.0, 401)?;
        let (_, a) = flow.sign_in("push-a@vi-du.vn")?;
        let a = a.ok_or("fixture A missing session")?;
        let principal_a = provision(&flow, &a)?;
        let a_scope = scope(&flow, &a)?;
        let response = operation(&flow, Some((&a, &a_scope, "")), "config", config.clone())?;
        expect_status("push config", response.0, 200)?;
        if int(&response.2, 2)? != 2 {
            return Err("fixture push config is unavailable".into());
        }
        let installation = response
            .1
            .lines()
            .find_map(|line| {
                line.strip_prefix(&format!(
                    "set-cookie: {}=",
                    INSTALLATION.to_ascii_lowercase()
                ))
                .and_then(|tail| tail.split(';').next())
            })
            .ok_or("missing installation cookie")?
            .to_owned();
        let a_token = std::str::from_utf8(message(&response.2, 7)?)
            .map_err(|e| e.to_string())?
            .to_owned();
        let a_request = register(&a_token, "a-first");
        let a_headers = Some((&a, a_scope.as_str(), installation.as_str()));
        let grant = operation(&flow, a_headers, "register", a_request.clone())?;
        expect_status("register for A", grant.0, 200)?;
        let retry = operation(&flow, a_headers, "register", a_request.clone())?;
        if retry.0 != 200 || retry.2 != grant.2 {
            return Err("exact register retry changed grant".into());
        }

        let archive = sockets.0.join("notifications-before-delivery.dump");
        backup_notifications(notifications, &archive, false)?;
        let (code, headers, body) =
            operation(&flow, Some((&a, &a_scope, "")), "config", config.clone())?;
        expect_status("second device config", code, 200)?;
        let second_installation = headers
            .lines()
            .find_map(|line| {
                line.strip_prefix(&format!(
                    "set-cookie: {}=",
                    INSTALLATION.to_ascii_lowercase()
                ))
                .and_then(|tail| tail.split(';').next())
            })
            .ok_or("missing second installation cookie")?;
        let second_token = std::str::from_utf8(message(&body, 7)?).map_err(|e| e.to_string())?;
        let retry_endpoint = "https://retry.invalid/synthetic-outage-path";
        let mut retry_request = register(second_token, "outage-binding");
        retry_request
            .subscription
            .as_mut()
            .ok_or("missing synthetic subscription")?
            .endpoint = retry_endpoint.into();
        let second_headers = Some((&a, a_scope.as_str(), second_installation));
        expect_status(
            "register for failing synthetic provider",
            operation(&flow, second_headers, "register", retry_request)?.0,
            200,
        )?;
        let replay_body = synthetic_delivery(notifications, &ingest, &principal_a, &kill_file)?;
        flow.call(
            "GET",
            "/api/v1/me/notifications/count",
            Some(&a.cookie()),
            None,
        )?
        .expect("inbox count during provider outage", 200, "")?;
        flow.call("POST", "/api/v1/drafts", Some(&a.cookie()), Some(r#"{"work_id":"41897898-1189-4497-a234-120000000001","document":{"format":"markdown","source":"Mưa"}}"#))?
            .expect("App mutation during provider outage", 201, "work_id")?;
        expect_status(
            "Notifications readiness during provider outage",
            request(&inbox, "GET", "/health/ready", &[], b"")?.0,
            200,
        )?;
        let log =
            std::fs::read_to_string(self.log("push-notifications")).map_err(|e| e.to_string())?;
        if !log.contains("Web Push retry considered")
            || !log.contains("queue_age_seconds")
            || log.contains("synthetic-outage-path")
            || log.contains("retry.invalid")
        {
            return Err("missing Web Push telemetry or synthetic endpoint leaked into logs".into());
        }

        flow.call("DELETE", "/api/v1/auth/session", Some(&a.cookie()), None)?
            .expect("logout A", 204, "")?;
        expect_status(
            "A cannot reuse prior command after logout",
            operation(&flow, a_headers, "register", a_request)?.0,
            401,
        )?;
        let (_, b) = flow.sign_in("push-b@vi-du.vn")?;
        let b = b.ok_or("fixture B missing session")?;
        provision(&flow, &b)?;
        let b_scope = scope(&flow, &b)?;
        let b_headers = Some((&b, b_scope.as_str(), installation.as_str()));
        let response = operation(&flow, b_headers, "config", config.clone())?;
        expect_status("B config", response.0, 200)?;
        if message(&response.2, 8).is_ok() {
            return Err("A's binding reached B".into());
        }
        let token = std::str::from_utf8(message(&response.2, 7)?).map_err(|e| e.to_string())?;
        expect_status(
            "B can register a fresh endpoint",
            operation(&flow, b_headers, "register", register(token, "b-first"))?.0,
            200,
        )?;
        flow.call("DELETE", "/api/v1/auth/session", Some(&b.cookie()), None)?
            .expect("logout B", 204, "")?;
        let (_, a_again) = flow.sign_in("push-a@vi-du.vn")?;
        let a_again = a_again.ok_or("fixture A did not sign in again")?;
        let a_again_scope = scope(&flow, &a_again)?;
        let headers = Some((&a_again, a_again_scope.as_str(), installation.as_str()));
        let response = operation(&flow, headers, "config", config.clone())?;
        expect_status("A again config", response.0, 200)?;
        if message(&response.2, 8).is_ok() {
            return Err("old binding revived for A".into());
        }
        let counts = sql(
            &notifications.admin_notifications,
            "SELECT count(*) FROM web_push_endpoint_tags WHERE expires_at IS NOT NULL",
        )?;
        if counts != 3 {
            return Err(format!(
                "expected three endpoint tombstones, observed {counts}"
            ));
        }
        let pre_restore_token = std::str::from_utf8(message(&response.2, 7)?)
            .map_err(|e| e.to_string())?
            .to_owned();
        if !worker.terminate(Duration::from_secs(15))?.success() {
            return Err("Notifications did not stop before scratch restore".into());
        }
        backup_notifications(notifications, &archive, true)?;
        operator(
            self,
            "vink-notifications",
            &settings,
            &["maintenance", "recovery", "begin", "#938 scratch restore"],
        )?;
        worker = start_notifications("push-restored")?;
        let replay = || {
            request(
                &ingest,
                "POST",
                "/v1/ingest",
                &[("Content-Type", "application/json")],
                replay_body.as_bytes(),
            )
        };
        let (status, answer) = replay()?;
        if status != 200 || !answer.contains("\"status\":\"applied\"") {
            return Err("fresh replay did not apply to restored inbox".into());
        }
        operator(
            self,
            "vink-notifications",
            &settings,
            &[
                "maintenance",
                "recovery",
                "end",
                "#938 scratch replay complete",
            ],
        )?;
        let response = operation(&flow, headers, "config", config.clone())?;
        if response.0 != 200 || int(&response.2, 2)? != 3 {
            return Err("opening the inbox gate also opened the old push epoch".into());
        }
        flow.call("POST", "/api/v1/drafts", Some(&a_again.cookie()), Some(r#"{"work_id":"41897898-1189-4497-a234-120000000002","document":{"format":"markdown","source":"Mưa"}}"#))?
            .expect("App mutation with the push epoch fenced", 201, "work_id")?;
        let counts = sql(
            &notifications.admin_notifications,
            "SELECT count(*) FROM web_push_intents",
        )?;
        if counts != 0 {
            return Err("restore replay created historical push work".into());
        }

        if !worker.terminate(Duration::from_secs(15))?.success() {
            return Err("Notifications did not stop before epoch activation".into());
        }
        let mut next: Value =
            serde_json::from_slice(&std::fs::read(&config_file).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        next["epoch"] = "90620bdd-5939-47b6-8eea-0bd8b4416938".into();
        next["activated_at"] = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|e| e.to_string())?
            .into();
        std::fs::write(&config_file, next.to_string()).map_err(|e| e.to_string())?;
        operator(
            self,
            "vink-notifications",
            &settings,
            &["maintenance", "activate-push-fixture"],
        )?;
        worker = start_notifications("push-new-epoch")?;
        let old_command = operation(
            &flow,
            headers,
            "register",
            register(&pre_restore_token, "before-restore"),
        )?;
        expect_status("pre-restore Product command", old_command.0, 409)?;
        let config = operation(&flow, headers, "config", config)?;
        if config.0 != 200 || int(&config.2, 2)? != 2 || message(&config.2, 8).is_ok() {
            return Err("new epoch did not require explicit re-opt-in".into());
        }
        let token = std::str::from_utf8(message(&config.2, 7)?).map_err(|e| e.to_string())?;
        expect_status(
            "new epoch re-opt-in",
            operation(&flow, headers, "register", register(token, "after-restore"))?.0,
            200,
        )?;
        let (status, body) = replay()?;
        if status != 200 || !body.contains("already_applied") {
            return Err("replay after re-opt-in changed the inbox receipt".into());
        }
        if sql(
            &notifications.admin_notifications,
            "SELECT count(*) FROM web_push_jobs",
        )? != 0
        {
            return Err("re-opt-in produced historical jobs".into());
        }
        let (status, _) = flow.identity_rpc(
            "/identity/v1/sessions/revoke",
            &json!({"credential": a_again.session}).to_string(),
        )?;
        expect_status("remote Identity revocation", status, 200)?;
        expect_status(
            "remotely revoked Product session",
            operation(&flow, headers, "config", Config { version: 1 })?.0,
            401,
        )?;
        for guard in [&mut app, &mut identity, &mut worker] {
            let result = guard.terminate(Duration::from_secs(15))?;
            if !result.success() {
                return Err(format!("push fixture process stopped with {result}"));
            }
        }
        println!(
            "==> Web Push live Gateway: guest/Staff refusal, exact retry, synthetic encryption and acceptance, paused worker, isolated provider outage with inbox/App/readiness, redacted telemetry, logout and restore fences, re-opt-in after a new epoch"
        );
        Ok(())
    }
}
