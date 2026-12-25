//! Execute the typed local plan. No helper may append a full build or infer auth from `.env`.
use crate::{
    build, doctor,
    env::{self, Env},
    identity,
    lifecycle::{self, Guard, Lock},
    plan::*,
    process, root, ui_preview, verify, web,
};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

pub fn execute(plan: &Plan, env: &Env) -> Result<(), String> {
    match execute_with_exit(plan, env)? {
        ExitCode::SUCCESS => Ok(()),
        _ => Err("selected checks did not pass (PARTIAL or FAIL)".into()),
    }
}

pub fn execute_with_exit(plan: &Plan, env: &Env) -> Result<ExitCode, String> {
    if let Target::ApiVerify(scope) = plan.request.target {
        let _lock = Lock::acquire(&root().join("target/.xtask-artifacts.lock"))?;
        return crate::api_verify::execute(scope, plan.request.filter.as_deref(), env);
    }
    println!("{}", plan.describe());
    let _lock = Lock::acquire(&root().join("target/.xtask-artifacts.lock"))?;
    if plan.request.operation == Operation::Verify && plan.request.target == Target::Web {
        let mut report = process::Report::default();
        let passed = web::verify_selected(&mut report, env, plan);
        let _ = report.finish();
        return if passed {
            Ok(ExitCode::SUCCESS)
        } else {
            Err("selected Web verification failed (later checks NOT_RUN)".into())
        };
    }
    if let Target::Postgres(scope) = plan.request.target {
        return verify::selected_postgres(scope, env, plan.request.filter.as_deref())
            .map(|()| ExitCode::SUCCESS);
    }
    // Validate endpoint/capability/scratch boundaries BEFORE any DB probe, build or migration.
    let config =
        if plan.request.operation == Operation::Dev && plan.request.target != Target::Preview {
            Some(Local::resolve(plan, env)?)
        } else {
            None
        };
    doctor::scoped(plan, env)?;
    match plan.request.target {
        Target::Unit(owner) => {
            return verify::unit(
                owner,
                plan.request.test.as_deref(),
                plan.request.filter.as_deref(),
            )
            .map(|()| ExitCode::SUCCESS);
        }
        Target::Static(scope) => return verify::static_checks(scope).map(|()| ExitCode::SUCCESS),
        Target::Check(owner, target) => {
            let mut command = process::cargo(&root());
            command.args(target.args(owner));
            env::clear_capabilities(&mut command);
            return process::run(&mut command, "selected compile check")
                .map(|()| ExitCode::SUCCESS);
        }
        _ => {}
    }
    if let Some(config) = &config {
        config.available(plan)?;
    }
    if plan.request.target == Target::Preview {
        if plan.request.operation == Operation::Verify {
            return if ui_preview::verify(env, "leptos") == ExitCode::SUCCESS {
                Ok(ExitCode::SUCCESS)
            } else {
                Err("preview verification failed".into())
            };
        }
        return ui_preview::run(
            env,
            "leptos",
            if plan.request.operation == Operation::Build {
                "build"
            } else {
                "run"
            },
        )
        .map(|()| ExitCode::SUCCESS);
    }
    artifacts(plan)?;
    if let Some(config) = config {
        run_local(plan, env, &config)?;
    }
    Ok(ExitCode::SUCCESS)
}

pub fn artifacts(plan: &Plan) -> Result<(), String> {
    for artifact in &plan.artifacts {
        match artifact {
            Artifact::Spa => build::spa(
                plan.request.release,
                plan.scenarios.contains(&Scenario::Standalone)
                    || plan.scenarios.contains(&Scenario::Collections)
                    || plan.scenarios.contains(&Scenario::ModeratorReview),
            )?,
            Artifact::App
                if plan.request.target == Target::Api
                    || plan.scenarios == [Scenario::Standalone] =>
            {
                build::api(plan.request.release)?
            }
            Artifact::Bundle => build::bundle(
                plan.request.release,
                plan.scenarios.iter().any(|s| {
                    matches!(
                        s,
                        Scenario::PerfBaseline | Scenario::ReturnPosition | Scenario::Storage
                    )
                }),
                plan.request.operation,
            )?,
            Artifact::Admin => crate::admin::build(&root(), plan.request.release)?,
            Artifact::Preview => ui_preview::leptos_build(&root())?,
            other => build::binary(*other, plan.request.release)?,
        }
    }
    Ok(())
}

pub(crate) fn validate_local_config(plan: &Plan, env: &Env) -> Result<(), String> {
    Local::resolve(plan, env).map(|_| ())
}

struct Local {
    bind: SocketAddr,
    origin: String,
    staff_origin: Option<String>,
    staff_sign_in: Option<String>,
    socket: PathBuf,
    outbox: PathBuf,
    uid: String,
    app_db_override: Option<String>,
    identity_db_override: Option<String>,
}
impl Local {
    fn resolve(plan: &Plan, env: &Env) -> Result<Self, String> {
        if env.get("VINK_PROFILE").is_some_and(|p| p != "local") {
            return Err(
                "dev is local-only; VINK_PROFILE must be local (production is never unlocked)"
                    .into(),
            );
        }
        let app = plan.services.contains(&Service::App);
        let bind: SocketAddr = app
            .then(|| env.get("VINK_BIND"))
            .flatten()
            .unwrap_or_else(|| "127.0.0.1:3000".into())
            .parse()
            .map_err(|_| "VINK_BIND must be a loopback socket address")?;
        if !bind.ip().is_loopback() || bind.port() == 0 {
            return Err("dev requires a nonzero loopback VINK_BIND port".into());
        }
        let origin = app
            .then(|| env.get("VINK_PUBLIC_ORIGIN"))
            .flatten()
            .unwrap_or_else(|| format!("http://{bind}"));
        if origin != format!("http://{bind}") {
            return Err("dev requires VINK_PUBLIC_ORIGIN to equal http://VINK_BIND".into());
        }
        let (staff_origin, staff_sign_in) = if plan.request.staff {
            let raw = env
                .get("VINK_STAFF_ORIGIN")
                .unwrap_or_else(|| format!("http://localhost:{}", bind.port()));
            let validated = crate::api_verify::validate_local_staff_origin(&raw, &origin)?;
            let sign_in = env
                .get("VINK_STAFF_SIGN_IN")
                .unwrap_or_else(|| "enabled".into());
            if !matches!(sign_in.as_str(), "enabled" | "disabled") {
                return Err("VINK_STAFF_SIGN_IN must be `enabled` or `disabled`".into());
            }
            (Some(validated), Some(sign_in))
        } else {
            (None, None)
        };
        if plan.request.scratch {
            let test_url = env
                .get(crate::TEST_DATABASE_URL)
                .ok_or(crate::TEST_DATABASE_URL_MISSING)?;
            let parsed = crate::pgurl::PgUrl::parse(&test_url).map_err(|_| {
                format!(
                    "{}: invalid PostgreSQL URL (credentials hidden)",
                    crate::TEST_DATABASE_URL
                )
            })?;
            if !parsed.is_loopback() {
                return Err(format!(
                    "{}: --scratch refuses non-loopback PostgreSQL host `{}`",
                    crate::TEST_DATABASE_URL,
                    parsed.host()
                ));
            }
        } else if plan.request.staff {
            let mut app_db_name = None;
            let mut identity_db_name = None;
            for key in &plan.databases {
                let url = env.get(key).ok_or_else(|| {
                    format!("{key} is required by dev api --auth identity --staff")
                })?;
                let parsed = crate::api_verify::validate_scratch_database_url(key, &url)?;
                if *key == "DATABASE_URL" {
                    app_db_name = Some(parsed.database().to_string());
                } else if *key == "VINK_IDENTITY_DATABASE_URL" {
                    identity_db_name = Some(parsed.database().to_string());
                }
            }
            if app_db_name.is_some() && app_db_name == identity_db_name {
                return Err(
                    "DATABASE_URL and VINK_IDENTITY_DATABASE_URL must name distinct scratch databases"
                        .into(),
                );
            }
        }
        let socket = root().join(
            env.get("VINK_IDENTITY_SOCKET")
                .unwrap_or_else(|| "target/identity/identity.sock".into()),
        );
        let outbox = root().join(
            env.get("VINK_IDENTITY_LOCAL_OUTBOX")
                .unwrap_or_else(|| "target/identity/outbox".into()),
        );
        if plan.request.auth == Auth::Fixture && env.get("VINK_DEV_PRINCIPAL").is_none() {
            return Err("--auth fixture requires explicit VINK_DEV_PRINCIPAL; no automatic sample principal".into());
        }
        if plan.services.contains(&Service::Identity) {
            if env
                .get("VINK_IDENTITY_MAIL_TRANSPORT")
                .is_some_and(|s| s != "local-outbox")
            {
                return Err(
                    "local Identity requires local-outbox; dev never sends real mail".into(),
                );
            }
            if env
                .get("VINK_IDENTITY_AUTHORITY")
                .is_some_and(|s| s != "native")
            {
                return Err(
                    "--auth identity requires native authority (username/password and email codes)"
                        .into(),
                );
            }
        }
        // Read-only UID discovery; only the executor calls this, never --plan.
        let uid = std::os::unix::fs::MetadataExt::uid(
            &std::fs::metadata(root()).map_err(|e| e.to_string())?,
        )
        .to_string();
        Ok(Self {
            bind,
            origin,
            staff_origin,
            staff_sign_in,
            socket,
            outbox,
            uid,
            app_db_override: None,
            identity_db_override: None,
        })
    }
    fn available(&self, plan: &Plan) -> Result<(), String> {
        if plan.services.contains(&Service::App) {
            let socket = if self.bind.is_ipv4() {
                tokio::net::TcpSocket::new_v4()
            } else {
                tokio::net::TcpSocket::new_v6()
            }
            .map_err(|e| e.to_string())?;
            socket.set_reuseaddr(true).map_err(|e| e.to_string())?;
            socket
                .bind(self.bind)
                .map_err(|_| format!("{} is occupied; no process was stopped", self.bind))?;
        }
        if plan.services.contains(&Service::Identity) && self.socket.symlink_metadata().is_ok() {
            return Err(format!(
                "Identity socket already exists: {}; stop its owner or inspect a stale socket manually",
                self.socket.display()
            ));
        }
        Ok(())
    }
}

/// Least-capability environment. Migration URLs are never passed to serve/worker/browser.
fn command(plan: &Plan, env: &Env, config: &Local, artifact: Artifact, operation: &str) -> Command {
    let bin = match artifact {
        Artifact::Identity => "vink-identity",
        Artifact::Worker => "vink-worker",
        _ => "vink-app",
    };
    let mut cmd = Command::new(lifecycle::binary(&root(), bin));
    cmd.current_dir(root());
    if !operation.is_empty() {
        cmd.arg(operation);
    }
    env::clear_capabilities(&mut cmd);
    cmd.env("VINK_LOG_FORMAT", "text")
        .env("VINK_PROFILE", "local");
    if operation == "migrate" {
        env.copy(
            &mut cmd,
            &[if artifact == Artifact::Identity {
                "VINK_IDENTITY_MIGRATE_DATABASE_URL"
            } else {
                "VINK_MIGRATE_DATABASE_URL"
            }],
        );
        return cmd;
    }
    if artifact == Artifact::Identity {
        env.copy(
            &mut cmd,
            &["VINK_IDENTITY_DATABASE_URL", "VINK_IDENTITY_CALLER_UID"],
        );
        if let Some(url) = &config.identity_db_override {
            cmd.env("VINK_IDENTITY_DATABASE_URL", url);
        }
        cmd.env("VINK_IDENTITY_SOCKET", &config.socket)
            .env("VINK_IDENTITY_AUTHORITY", "native")
            .env("VINK_IDENTITY_MAIL_TRANSPORT", "local-outbox")
            .env("VINK_IDENTITY_LOCAL_OUTBOX", &config.outbox);
        if env.get("VINK_IDENTITY_CALLER_UID").is_none() {
            cmd.env("VINK_IDENTITY_CALLER_UID", &config.uid);
        }
    } else {
        env.copy(&mut cmd, &["DATABASE_URL", "VINK_TRUSTED_PROXIES"]);
        if let Some(url) = &config.app_db_override {
            cmd.env("DATABASE_URL", url);
        }
        cmd.env("VINK_BIND", config.bind.to_string())
            .env("VINK_PUBLIC_ORIGIN", &config.origin)
            .env("VINK_AUTH_SIGN_IN", "disabled");
        if artifact == Artifact::Worker {
            env.copy(
                &mut cmd,
                &["VINK_WORKER_OUTBOX", "VINK_WORKER_OUTBOX_CONCURRENCY"],
            );
            // Evaluation is deliberately not activated by a local worker workflow.
        } else {
            cmd.env("VINK_SITE_ROOT", root().join("target/site"));
            match plan.request.auth {
                Auth::None => {}
                Auth::Fixture => env.copy(&mut cmd, &["VINK_DEV_PRINCIPAL"]),
                Auth::Identity => {
                    cmd.env("VINK_IDENTITY_SOCKET", &config.socket)
                        .env(
                            "VINK_IDENTITY_SERVER_UID",
                            env.get("VINK_IDENTITY_SERVER_UID")
                                .unwrap_or_else(|| config.uid.clone()),
                        )
                        .env(
                            "VINK_AUTH_SIGN_IN",
                            env.get("VINK_AUTH_SIGN_IN")
                                .unwrap_or_else(|| "enabled".into()),
                        );
                    if let Some(staff_origin) = &config.staff_origin {
                        cmd.env("VINK_STAFF_ORIGIN", staff_origin).env(
                            "VINK_STAFF_SIGN_IN",
                            config.staff_sign_in.as_deref().unwrap_or("enabled"),
                        );
                    }
                }
            }
        }
    }
    cmd
}

fn private_directory(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    if !path.exists() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .create(path)
            .map_err(|e| e.to_string())?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn spawn(mut cmd: Command, log: &Path) -> Result<Guard, String> {
    let file = std::fs::File::create(log).map_err(|e| e.to_string())?;
    let child = cmd
        .stdout(Stdio::null())
        .stderr(file)
        .spawn()
        .map_err(|e| e.to_string())?;
    println!(
        "==> owned {} pid={} log={}",
        cmd.get_program().to_string_lossy(),
        child.id(),
        log.display()
    );
    Ok(Guard(Some(child)))
}
fn alive(child: &mut Guard) -> Result<(), String> {
    lifecycle::check_cancelled()?;
    if let Some(status) = child
        .0
        .as_mut()
        .ok_or("child missing")?
        .try_wait()
        .map_err(|e| e.to_string())?
    {
        return Err(format!("owned child exited {status}; see retained logs"));
    }
    Ok(())
}
pub(crate) fn ready(child: &mut Guard, mut probe: impl FnMut() -> bool) -> Result<(), String> {
    ready_with_timeout(child, &mut probe, Duration::from_secs(25))
}
fn ready_with_timeout(
    child: &mut Guard,
    mut probe: impl FnMut() -> bool,
    timeout: Duration,
) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        alive(child)?;
        if probe() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "capability not ready after {timeout:?}; see retained logs"
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn run_local(plan: &Plan, env: &Env, config: &Local) -> Result<(), String> {
    let logs = lifecycle::run_directory(&root(), "dev-runs")?;
    let _socket_lock = if plan.services.contains(&Service::Identity) {
        private_directory(config.socket.parent().ok_or("socket parent missing")?)?;
        Some(Lock::acquire(&config.socket.with_extension("xtask.lock"))?)
    } else {
        None
    };
    config.available(plan)?;
    let mut owned_config = Local {
        bind: config.bind,
        origin: config.origin.clone(),
        staff_origin: config.staff_origin.clone(),
        staff_sign_in: config.staff_sign_in.clone(),
        socket: config.socket.clone(),
        outbox: config.outbox.clone(),
        uid: config.uid.clone(),
        app_db_override: None,
        identity_db_override: None,
    };
    // Acquired before `children` so reverse drop order stops child processes first,
    // removes the temporary operator env file next, then drops scratch DBs and releases the lock.
    let (_scratch_lock, _scratch_cluster, _operator_env_file) = if plan.request.scratch {
        let test_url = env
            .get(crate::TEST_DATABASE_URL)
            .ok_or(crate::TEST_DATABASE_URL_MISSING)?;
        let lock = lifecycle::ScratchLock::acquire(&test_url)?;
        let cluster =
            crate::provision::ScratchCluster::provision(&root(), &test_url, "vink_scratch_dev")?;
        cluster.migrate_app(&root())?;
        cluster.migrate_identity(&root())?;
        if plan.request.seed {
            cluster.seed_app(&root())?;
        }
        owned_config.app_db_override = Some(cluster.app_runtime());
        owned_config.identity_db_override = Some(cluster.identity_runtime());
        let env_path = logs.join("scratch-operator.env");
        write_private_operator_env(&env_path, &owned_config)?;
        println!(
            "==> scratch operator env (chmod 0600, runtime roles only, removed on stop): {}",
            env_path.display()
        );
        (Some(lock), Some(cluster), Some(PrivateEnvFile(env_path)))
    } else {
        for owner in &plan.migrations {
            let artifact = if *owner == "Identity" {
                Artifact::Identity
            } else {
                Artifact::App
            };
            process::run(
                &mut command(plan, env, &owned_config, artifact, "migrate"),
                &format!("migrate {owner}"),
            )?;
        }
        if plan.request.seed {
            process::run(
                &mut command(plan, env, &owned_config, Artifact::App, "dev-seed"),
                "explicit App sample seed",
            )?;
        }
        (None, None, None)
    };
    let mut children = vec![];
    for service in &plan.services {
        match service {
            Service::Identity => {
                private_directory(
                    owned_config
                        .socket
                        .parent()
                        .ok_or("socket parent missing")?,
                )?;
                private_directory(&owned_config.outbox)?;
                let mut child = spawn(
                    command(plan, env, &owned_config, Artifact::Identity, "serve"),
                    &logs.join("identity.log"),
                )?;
                ready(&mut child, || {
                    identity::request(&owned_config.socket, "GET", "/health/ready", &[], b"")
                        .is_ok_and(|(s, _)| s == 200)
                })?;
                children.push(child);
            }
            Service::App => {
                let mut child = spawn(
                    command(
                        plan,
                        env,
                        &owned_config,
                        Artifact::App,
                        if plan.request.target == Target::Api {
                            "serve-api"
                        } else {
                            "serve"
                        },
                    ),
                    &logs.join("app.log"),
                )?;
                ready(&mut child, || {
                    lifecycle::http_status_at(owned_config.bind, "/health/ready") == Some(200)
                })?;
                children.push(child);
                if let Some(staff_origin) = &owned_config.staff_origin {
                    println!(
                        "==> ready {} staff_origin={staff_origin} auth={:?} outbox={}",
                        owned_config.origin,
                        plan.request.auth,
                        owned_config.outbox.display()
                    );
                } else {
                    println!(
                        "==> ready {} auth={:?}",
                        owned_config.origin, plan.request.auth
                    );
                }
            }
            Service::Worker => {
                let log = logs.join("worker.log");
                let mut cmd = command(plan, env, &owned_config, Artifact::Worker, "");
                cmd.env("RUST_LOG", "info,sqlx=warn");
                let mut child = spawn(cmd, &log)?;
                ready(&mut child, || {
                    std::fs::read_to_string(&log).is_ok_and(|s| {
                        s.contains("vink-worker started")
                            && s.contains("current")
                            && (s.contains("outbox=\"ready\"") || s.contains("outbox=\"disabled\""))
                    })
                })?;
                children.push(child);
                println!("==> worker ready (no HTTP server)");
            }
            Service::Preview | Service::Notifications => unreachable!(),
        }
    }
    let result = loop {
        if let Some(error) = children.iter_mut().find_map(|c| alive(c).err()) {
            break Err(error);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    for child in children.iter_mut().rev() {
        let _ = child.terminate(Duration::from_secs(10));
    }
    drop(_operator_env_file);
    result
}

struct PrivateEnvFile(PathBuf);

impl Drop for PrivateEnvFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn shell_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn write_private_operator_env(path: &Path, config: &Local) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut content = String::new();
    content.push_str("VINK_PROFILE='local'\n");
    if let Some(db) = &config.app_db_override {
        content.push_str(&format!("DATABASE_URL={}\n", shell_single_quote(db)));
    }
    if let Some(db) = &config.identity_db_override {
        content.push_str(&format!(
            "VINK_IDENTITY_DATABASE_URL={}\n",
            shell_single_quote(db)
        ));
    }
    content.push_str(&format!(
        "VINK_BIND={}\nVINK_PUBLIC_ORIGIN={}\n",
        shell_single_quote(&config.bind.to_string()),
        shell_single_quote(&config.origin),
    ));
    if let Some(staff) = &config.staff_origin {
        content.push_str(&format!(
            "VINK_STAFF_ORIGIN={}\n",
            shell_single_quote(staff)
        ));
    }
    content.push_str(&format!(
        "VINK_IDENTITY_SOCKET={}\nVINK_IDENTITY_SERVER_UID={}\nVINK_IDENTITY_LOCAL_OUTBOX={}\n",
        shell_single_quote(&config.socket.display().to_string()),
        shell_single_quote(&config.uid),
        shell_single_quote(&config.outbox.display().to_string())
    ));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("write {}: {e}", path.display()))?;
    file.write_all(content.as_bytes())
        .map_err(|e| format!("write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readiness_propagates_child_failure_and_timeout() {
        let mut failed = Guard(Some(
            Command::new("sh").args(["-c", "exit 7"]).spawn().unwrap(),
        ));
        assert!(
            ready_with_timeout(&mut failed, || false, Duration::from_secs(2))
                .unwrap_err()
                .contains("exit status: 7")
        );
        let mut waiting = Guard(Some(Command::new("sleep").arg("10").spawn().unwrap()));
        assert!(
            ready_with_timeout(&mut waiting, || false, Duration::from_millis(20))
                .unwrap_err()
                .contains("not ready")
        );
        assert!(!waiting.terminate(Duration::from_secs(1)).unwrap().success());
    }
    #[test]
    fn worker_does_not_validate_unselected_app_bind_or_auth_configuration() {
        let env = Env::fixture(&[
            ("VINK_PROFILE", "local"),
            ("VINK_BIND", "invalid"),
            ("VINK_PUBLIC_ORIGIN", "invalid"),
            ("VINK_IDENTITY_MAIL_TRANSPORT", "resend-api"),
        ]);
        let plan = crate::cli::parse(&["dev", "worker"]).unwrap().unwrap().plan;
        assert!(Local::resolve(&plan, &env).is_ok());
    }
    #[test]
    fn explicit_scope_overrides_accidental_auth_and_privileged_settings() {
        let env = Env::fixture(&[
            ("DATABASE_URL", "runtime"),
            ("VINK_MIGRATE_DATABASE_URL", "migrator-secret"),
            ("VINK_TEST_DATABASE_URL", "admin-secret"),
            ("VINK_DEV_PRINCIPAL", "sample"),
            ("VINK_IDENTITY_SOCKET", "ambient.sock"),
            ("VINK_AUTH_SIGN_IN", "enabled"),
        ]);
        let plan = crate::cli::parse(&["dev", "api"]).unwrap().unwrap().plan;
        let config = Local {
            bind: "127.0.0.1:3000".parse().unwrap(),
            origin: "http://127.0.0.1:3000".into(),
            staff_origin: None,
            staff_sign_in: None,
            socket: "a.sock".into(),
            outbox: "outbox".into(),
            uid: "1".into(),
            app_db_override: None,
            identity_db_override: None,
        };
        let cmd = command(&plan, &env, &config, Artifact::App, "serve-api");
        let vars: std::collections::BTreeMap<_, _> = cmd
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert_eq!(vars["VINK_DEV_PRINCIPAL"], None);
        assert_eq!(vars["VINK_IDENTITY_SOCKET"], None);
        assert_eq!(vars["VINK_AUTH_SIGN_IN"], Some("disabled".into()));
        assert_eq!(vars["VINK_MIGRATE_DATABASE_URL"], None);
        assert_eq!(vars[crate::TEST_DATABASE_URL], None);
    }

    #[test]
    fn dev_api_staff_fails_closed_for_non_scratch_db_or_non_loopback_origin() {
        let plan = crate::cli::parse(&["dev", "api", "--auth", "identity", "--staff"])
            .unwrap()
            .unwrap()
            .plan;
        // Valid loopback + distinct scratch databases pass and wire VINK_STAFF_ORIGIN.
        let valid = Env::fixture(&[
            ("VINK_PROFILE", "local"),
            ("VINK_BIND", "127.0.0.1:3000"),
            ("VINK_PUBLIC_ORIGIN", "http://127.0.0.1:3000"),
            ("VINK_STAFF_ORIGIN", "http://localhost:3000"),
            (
                "DATABASE_URL",
                "postgres://r:p@127.0.0.1:5432/vink_scratch_app",
            ),
            (
                "VINK_IDENTITY_DATABASE_URL",
                "postgres://r:p@127.0.0.1:5432/vink_scratch_identity",
            ),
        ]);
        let resolved = Local::resolve(&plan, &valid).unwrap();
        assert_eq!(
            resolved.staff_origin.as_deref(),
            Some("http://localhost:3000")
        );
        let cmd = command(&plan, &valid, &resolved, Artifact::App, "serve-api");
        let vars: std::collections::BTreeMap<_, _> = cmd
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert_eq!(
            vars.get("VINK_STAFF_ORIGIN").and_then(|v| v.as_deref()),
            Some("http://localhost:3000")
        );
        assert_eq!(
            vars.get("VINK_STAFF_SIGN_IN").and_then(|v| v.as_deref()),
            Some("enabled")
        );

        // Without --staff, ambient VINK_STAFF_ORIGIN is never passed to vink-app.
        let no_staff_plan = crate::cli::parse(&["dev", "api", "--auth", "identity"])
            .unwrap()
            .unwrap()
            .plan;
        let no_staff_local = Local::resolve(&no_staff_plan, &valid).unwrap();
        let no_staff_cmd = command(
            &no_staff_plan,
            &valid,
            &no_staff_local,
            Artifact::App,
            "serve-api",
        );
        assert!(
            !no_staff_cmd
                .get_envs()
                .any(|(k, v)| k == "VINK_STAFF_ORIGIN" && v.is_some())
        );

        // Negative controls: non-scratch DB, remote DB, same DB, non-loopback bind/origin, remote staff origin.
        for bad in [
            Env::fixture(&[
                ("DATABASE_URL", "postgres://r:p@127.0.0.1:5432/vink"),
                (
                    "VINK_IDENTITY_DATABASE_URL",
                    "postgres://r:p@127.0.0.1:5432/vink_scratch_identity",
                ),
            ]),
            Env::fixture(&[
                (
                    "DATABASE_URL",
                    "postgres://r:p@db.prod.example:5432/vink_scratch_app",
                ),
                (
                    "VINK_IDENTITY_DATABASE_URL",
                    "postgres://r:p@127.0.0.1:5432/vink_scratch_identity",
                ),
            ]),
            Env::fixture(&[
                (
                    "DATABASE_URL",
                    "postgres://r:p@127.0.0.1:5432/vink_scratch_same",
                ),
                (
                    "VINK_IDENTITY_DATABASE_URL",
                    "postgres://r:p@127.0.0.1:5432/vink_scratch_same",
                ),
            ]),
            Env::fixture(&[
                ("VINK_STAFF_ORIGIN", "https://admin.vink.forum"),
                (
                    "DATABASE_URL",
                    "postgres://r:p@127.0.0.1:5432/vink_scratch_app",
                ),
                (
                    "VINK_IDENTITY_DATABASE_URL",
                    "postgres://r:p@127.0.0.1:5432/vink_scratch_identity",
                ),
            ]),
            Env::fixture(&[
                ("VINK_BIND", "0.0.0.0:3000"),
                ("VINK_PUBLIC_ORIGIN", "http://0.0.0.0:3000"),
                (
                    "DATABASE_URL",
                    "postgres://r:p@127.0.0.1:5432/vink_scratch_app",
                ),
                (
                    "VINK_IDENTITY_DATABASE_URL",
                    "postgres://r:p@127.0.0.1:5432/vink_scratch_identity",
                ),
            ]),
        ] {
            assert!(Local::resolve(&plan, &bad).is_err());
        }

        // --scratch fails closed when VINK_TEST_DATABASE_URL targets a non-loopback host.
        let scratch_plan =
            crate::cli::parse(&["dev", "api", "--auth", "identity", "--staff", "--scratch"])
                .unwrap()
                .unwrap()
                .plan;
        let remote_test = Env::fixture(&[(
            crate::TEST_DATABASE_URL,
            "postgres://vink:p@db.remote.example:5432/postgres",
        )]);
        assert!(Local::resolve(&scratch_plan, &remote_test).is_err());
    }

    #[test]
    fn scratch_operator_env_includes_local_profile_uid_and_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "vink-operator-env-{}-{stamp}.env",
            std::process::id()
        ));
        let config = Local {
            bind: "127.0.0.1:3793".parse().unwrap(),
            origin: "http://127.0.0.1:3793".into(),
            staff_origin: Some("http://localhost:3793".into()),
            staff_sign_in: Some("enabled".into()),
            socket: PathBuf::from("/tmp/identity dir/identity.sock"),
            outbox: PathBuf::from("/tmp/outbox'test"),
            uid: "501".into(),
            app_db_override: Some(
                "postgres://app_r:pw@127.0.0.1:5432/vink_scratch_dev_app?sslmode=disable".into(),
            ),
            identity_db_override: Some(
                "postgres://id_r:pw@127.0.0.1:5432/vink_scratch_dev_identity?sslmode=disable"
                    .into(),
            ),
        };
        write_private_operator_env(&path, &config).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let body = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        for line in [
            "VINK_PROFILE='local'",
            "VINK_BIND='127.0.0.1:3793'",
            "VINK_PUBLIC_ORIGIN='http://127.0.0.1:3793'",
            "VINK_STAFF_ORIGIN='http://localhost:3793'",
            "VINK_IDENTITY_SOCKET='/tmp/identity dir/identity.sock'",
            "VINK_IDENTITY_SERVER_UID='501'",
            "VINK_IDENTITY_LOCAL_OUTBOX='/tmp/outbox'\\''test'",
            "DATABASE_URL='postgres://app_r:pw@127.0.0.1:5432/vink_scratch_dev_app?sslmode=disable'",
            "VINK_IDENTITY_DATABASE_URL='postgres://id_r:pw@127.0.0.1:5432/vink_scratch_dev_identity?sslmode=disable'",
        ] {
            assert!(body.contains(line), "missing `{line}` in:\n{body}");
        }
    }
}
