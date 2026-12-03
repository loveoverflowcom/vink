//! Prerequisite checks. Prints locations and versions, never credentials.

use std::path::Path;
use std::process::{Command, ExitCode};
use std::str::FromStr;
use std::time::Duration;

use sqlx::ConnectOptions;
use sqlx::postgres::PgConnectOptions;

use crate::env::Env;
use crate::root;

pub fn run(env: &Env) -> ExitCode {
    let root = root();
    let mut failed = false;
    let mut line = |required: bool, name: &str, result: Result<String, String>| match result {
        Ok(detail) => println!("[PASS] {name}: {detail}"),
        Err(fix) if required => {
            failed = true;
            println!("[FAIL] {name}: {fix}");
        }
        Err(fix) => println!("[WARN] {name}: {fix}"),
    };

    line(true, "rust toolchain", toolchain(&root));
    line(true, "wasm32 target", wasm_target(&root));
    line(
        true,
        "wasm-bindgen CLI",
        require_wasm_bindgen(&root).map(|v| v.to_string()),
    );
    line(
        false,
        ".env",
        if env.has_file() {
            Ok("loaded (real environment variables take precedence)".into())
        } else {
            Err("not found; `cp .env.example .env` for local defaults".into())
        },
    );
    // Runtime and migration credentials are both needed by `cargo xtask dev`.
    for (key, purpose) in [
        ("DATABASE_URL", "runtime role"),
        ("VINK_MIGRATE_DATABASE_URL", "migration role"),
    ] {
        match env.get(key) {
            None => line(
                true,
                key,
                Err(format!(
                    "not set ({purpose}); start and provision services/postgres, then copy .env.example to .env"
                )),
            ),
            Some(url) => {
                line(true, key, describe_database(&url));
                line(
                    true,
                    &format!("PostgreSQL reachable as the {purpose}"),
                    probe_database(&url).map(|()| "SELECT 1 ok".into()),
                );
            }
        }
    }
    // Identity is optional for the App; when its socket is configured, `dev` needs both URLs.
    match env.get("VINK_IDENTITY_SOCKET") {
        None => line(
            false,
            "Identity (services/vink-identity)",
            Err("VINK_IDENTITY_SOCKET not set; `dev` runs the App alone (private routes stay closed outside the local fixture)".into()),
        ),
        Some(socket) => {
            line(true, "VINK_IDENTITY_SOCKET", Ok(socket));
            for key in ["VINK_IDENTITY_DATABASE_URL", "VINK_IDENTITY_MIGRATE_DATABASE_URL"] {
                match env.get(key) {
                    None => line(
                        true,
                        key,
                        Err("not set; provision services/postgres and copy .env.example".into()),
                    ),
                    Some(url) => line(
                        true,
                        key,
                        describe_database(&url).and_then(|description| {
                            probe_database(&url).map(|()| format!("{description}, SELECT 1 ok"))
                        }),
                    ),
                }
            }
        }
    }
    line(
        false,
        crate::TEST_DATABASE_URL,
        env.get(crate::TEST_DATABASE_URL)
            .ok_or_else(|| "not set; needed by `verify postgres` and `verify web`".to_string())
            .and_then(|url| describe_database(&url)),
    );
    line(
        false,
        "psql 15+ (services/postgres/provision.sh, verify postgres)",
        output("psql", &["--version"], Path::new("."))
            .ok_or_else(|| "not found; install a PostgreSQL client (e.g. libpq)".to_string()),
    );
    line(
        false,
        "container runtime (local PostgreSQL)",
        first_available(&["podman", "docker"], "--version").ok_or_else(|| {
            "neither podman nor docker found; any provisioned PostgreSQL 17 works".into()
        }),
    );
    line(
        true,
        "Node.js >= 22 (editor runtime, verify web)",
        node_version(),
    );
    line(true, "npm (editor runtime)", npm_version());
    line(
        false,
        "Chrome/Chromium (verify web)",
        chrome_binary(env).ok_or_else(|| "not found; install Chrome or set VINK_CHROME".into()),
    );
    if failed {
        println!("\nSome prerequisites for `cargo xtask dev` are missing.");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn output(program: &str, args: &[&str], dir: &Path) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn pinned_toolchain(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("rust-toolchain.toml")).ok()?;
    text.lines()
        .find_map(|l| l.trim().strip_prefix("channel = "))
        .map(|v| v.trim_matches('"').to_string())
}

pub fn toolchain(root: &Path) -> Result<String, String> {
    let pinned = pinned_toolchain(root).ok_or("rust-toolchain.toml has no channel")?;
    let version = output("rustc", &["--version"], root).ok_or("rustc not found; install rustup")?;
    if version.starts_with(&format!("rustc {pinned} ")) {
        Ok(version)
    } else {
        Err(format!(
            "expected {pinned}, found `{version}`; run `rustup toolchain install` in the repository"
        ))
    }
}

fn wasm_target(root: &Path) -> Result<String, String> {
    let targets = output("rustup", &["target", "list", "--installed"], root).unwrap_or_default();
    if targets.lines().any(|t| t == "wasm32-unknown-unknown") {
        Ok("installed".into())
    } else {
        Err("missing; run `rustup target add wasm32-unknown-unknown`".into())
    }
}

fn locked_wasm_bindgen(root: &Path) -> Result<String, String> {
    let lock =
        std::fs::read_to_string(root.join("Cargo.lock")).map_err(|e| format!("Cargo.lock: {e}"))?;
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line == "name = \"wasm-bindgen\""
            && let Some(version) = lines.next().and_then(|l| l.strip_prefix("version = "))
        {
            return Ok(version.trim_matches('"').to_string());
        }
    }
    Err("wasm-bindgen not found in Cargo.lock".into())
}

/// The CLI must equal the locked `wasm-bindgen` crate, or the generated JS will not load.
pub fn require_wasm_bindgen(root: &Path) -> Result<String, String> {
    let locked = locked_wasm_bindgen(root)?;
    let install = format!("cargo install wasm-bindgen-cli --version {locked} --locked");
    let found = output("wasm-bindgen", &["--version"], root)
        .ok_or_else(|| format!("not found; run `{install}`"))?;
    if found.split_whitespace().nth(1) == Some(locked.as_str()) {
        Ok(found)
    } else {
        Err(format!(
            "found `{found}`, Cargo.lock needs {locked}; run `{install}`"
        ))
    }
}

fn describe_database(url: &str) -> Result<String, String> {
    let options =
        PgConnectOptions::from_str(url).map_err(|_| "not a valid PostgreSQL URL".to_string())?;
    Ok(format!(
        "{}:{} database `{}` (credentials hidden)",
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap_or("<default>")
    ))
}

pub fn probe_database(url: &str) -> Result<(), String> {
    let options = PgConnectOptions::from_str(url)
        .map_err(|_| "DATABASE_URL is not a valid PostgreSQL URL".to_string())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async move {
        let connect = async {
            let mut connection = options.connect().await?;
            sqlx::query("SELECT 1").execute(&mut connection).await?;
            Ok::<_, sqlx::Error>(())
        };
        match tokio::time::timeout(Duration::from_secs(5), connect).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(format!(
                "cannot connect ({}); is PostgreSQL running and provisioned? see services/postgres/README.md",
                redact(&error.to_string())
            )),
            Err(_) => Err("connection timed out after 5s".into()),
        }
    })
}

/// sqlx errors do not normally include the URL; strip anything URL-like defensively.
fn redact(message: &str) -> String {
    message
        .split_whitespace()
        .map(|word| if word.contains("://") { "<url>" } else { word })
        .collect::<Vec<_>>()
        .join(" ")
}

fn first_available(programs: &[&str], flag: &str) -> Option<String> {
    programs
        .iter()
        .find_map(|p| output(p, &[flag], Path::new(".")))
}

pub fn node_version() -> Result<String, String> {
    let version = output("node", &["--version"], Path::new("."))
        .ok_or("node not found; install Node.js 22 or newer")?;
    let major: u32 = version
        .trim_start_matches('v')
        .split('.')
        .next()
        .and_then(|m| m.parse().ok())
        .unwrap_or(0);
    if major >= 22 {
        Ok(version)
    } else {
        Err(format!(
            "found {version}; Node.js 22+ is needed for the built-in WebSocket client"
        ))
    }
}

/// npm installs the editor runtime's locked dependencies during `cargo xtask build`.
pub fn npm_version() -> Result<String, String> {
    output("npm", &["--version"], Path::new("."))
        .ok_or_else(|| "npm not found; it ships with Node.js".to_string())
}

pub fn chrome_binary(env: &Env) -> Option<String> {
    if let Some(path) = env.get("VINK_CHROME") {
        return Some(path);
    }
    [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "chrome",
    ]
    .iter()
    .find(|p| output(p, &["--version"], Path::new(".")).is_some())
    .map(|p| p.to_string())
}

/// The same resolved plan drives both preflight and execution; no optional tool can fail an
/// unrelated scope. This function probes dependencies but never builds/migrates/starts services.
pub fn scoped(plan: &crate::plan::Plan, env: &Env) -> Result<(), String> {
    if plan.request.operation == crate::plan::Operation::Dev
        && plan.request.target != crate::plan::Target::Preview
        && (plan.request.staff || plan.request.scratch)
    {
        crate::workflow::validate_local_config(plan, env)?;
    }
    use crate::plan::Tool;
    for tool in &plan.tools {
        let detail = match tool {
            Tool::Rust => toolchain(&root()),
            Tool::WasmTarget => wasm_target(&root()),
            Tool::Bindgen => require_wasm_bindgen(&root()),
            Tool::Node => node_version(),
            Tool::Npm => npm_version(),
            Tool::Psql => crate::provision::psql_version(),
            Tool::PgBackup => crate::provision::backup_clients(),
            Tool::Rustfmt => output("cargo", &["fmt", "--version"], &root())
                .ok_or_else(|| "rustfmt is unavailable for the pinned toolchain".into()),
            Tool::Chrome => {
                chrome_binary(env).ok_or_else(|| "Chrome not found; set VINK_CHROME".into())
            }
        }?;
        println!("[PASS] {tool:?}: {detail}");
    }
    for key in &plan.databases {
        let url = env
            .get(key)
            .ok_or_else(|| format!("{key} is required by the selected plan"))?;
        if matches!(*key, "DATABASE_URL" | "VINK_IDENTITY_DATABASE_URL") {
            probe_runtime_database(&url)?;
        } else {
            probe_database(&url)?;
        }
        println!("[PASS] {key}: {}", describe_database(&url)?);
    }
    Ok(())
}

fn probe_runtime_database(url: &str) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let pool=sqlx::postgres::PgPoolOptions::new().max_connections(1).acquire_timeout(Duration::from_secs(5)).connect(url).await.map_err(|_|"runtime database connection failed (credentials hidden)")?;
        let privileged=vink_store_postgres::role_is_privileged(&pool).await.map_err(|_|"runtime role probe failed")?;
        pool.close().await;
        if privileged {Err("dev runtime must use a restricted runtime role, never migrator/test-superuser credentials".into())}else{Ok(())}
    })
}
