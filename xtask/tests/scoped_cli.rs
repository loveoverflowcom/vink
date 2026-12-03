//! Actual binary boundary: inspection and parse rejection must not run even a tool probe.
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
#[test]
fn inspection_and_invalid_selection_never_call_executor_or_reveal_credentials() {
    let dir = std::env::temp_dir().join(format!("vink-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let marker = dir.join("called");
    for tool in [
        "cargo",
        "rustc",
        "node",
        "npm",
        "wasm-bindgen",
        "psql",
        "google-chrome",
    ] {
        let path = dir.join(tool);
        std::fs::write(
            &path,
            format!("#!/bin/sh\n: > '{}'\nexit 99\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    for (args, code) in [
        (vec!["dev", "api", "--plan"], 0),
        (
            vec!["dev", "api", "--auth", "identity", "--staff", "--plan"],
            0,
        ),
        (
            vec![
                "dev",
                "api",
                "--auth",
                "identity",
                "--staff",
                "--scratch",
                "--plan",
            ],
            0,
        ),
        (vec!["verify", "api", "--plan"], 0),
        (vec!["verify", "api", "--plan", "--json"], 0),
        (
            vec!["verify", "api", "contract", "--domain", "auth", "--plan"],
            0,
        ),
        (
            vec![
                "verify", "api", "pg", "--domain", "staff", "--plan", "--json",
            ],
            0,
        ),
        (
            vec![
                "verify",
                "api",
                "live",
                "--scenario",
                "staff-session",
                "--plan",
            ],
            0,
        ),
        (vec!["verify", "web", "--scenario", "restart", "--plan"], 0),
        (vec!["verify", "static", "docs", "--plan"], 0),
        (
            vec!["verify", "check", "web", "--target", "hydrate", "--plan"],
            0,
        ),
        (
            vec![
                "verify",
                "postgres",
                "store",
                "--filter",
                "fresh_database",
                "--plan",
            ],
            0,
        ),
        (vec!["verify", "postgres", "--plan"], 0),
        (vec!["verify", "api", "--json"], 2),
        (vec!["verify", "api", "typo"], 2),
        (vec!["verify", "api", "contract", "--domain", "typo"], 2),
        (vec!["verify", "api", "live", "--scenario", "typo"], 2),
        (vec!["dev", "api", "--staff"], 2),
        (vec!["dev", "api", "--auth", "fixture", "--staff"], 2),
        (vec!["verify", "web", "--scenario", ""], 2),
        (vec!["verify", "postgres", "lifecycle", "--filter", "x"], 2),
        (vec!["verify", "check", "store", "--target", "csr"], 2),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(args)
            .env("PATH", &dir)
            .env("CARGO", dir.join("cargo"))
            // Documented local-only placeholder; the assertion below still detects its marker.
            .env(
                "DATABASE_URL",
                "postgres://secret:private-test-only-local-only@host/dev",
            )
            .env(
                "VINK_TEST_DATABASE_URL",
                "postgres://private-test-only@host/test",
            )
            .env("VINK_BIND", "private-test-only")
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(code),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!String::from_utf8_lossy(&out.stdout).contains("private-test-only"));
        assert!(!marker.exists(), "inspection/parse unexpectedly ran a tool");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn changed_plan_and_guard_reject_redirected_git_inputs() {
    let bin = env!("CARGO_BIN_EXE_xtask");
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
    ] {
        for args in [
            &[
                "verify",
                "changed",
                "--base",
                "HEAD",
                "--worktree",
                "--plan",
            ][..],
            &[
                "verify",
                "static",
                "docs",
                "--from-diff",
                "HEAD",
                "HEAD",
                "committed",
            ],
        ] {
            let out = Command::new(bin)
                .args(args)
                .env(key, "a-different-checkout-or-index")
                .output()
                .unwrap();
            assert!(!out.status.success());
            assert!(
                String::from_utf8_lossy(&out.stderr)
                    .contains(&format!("{key} overrides Git inputs"))
            );
            assert!(out.stdout.is_empty());
        }
    }
}

#[test]
fn changed_reports_no_work_and_rejects_invalid_selection_before_execution() {
    let bin = env!("CARGO_BIN_EXE_xtask");
    let run = |args: &[&str]| {
        let out = Command::new(bin).args(args).output().unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let empty = ["verify", "changed", "--base", "HEAD", "--head", "HEAD"];
    let (code, stdout, _) = run(&[&empty[..], &["--plan"]].concat());
    assert_eq!(code, Some(0));
    assert!(stdout.contains("NO_WORK") && stdout.contains("not a PASS"));
    let (code, stdout, _) = run(&empty);
    assert_eq!(code, Some(3), "NO_WORK must not exit like a PASS");
    assert!(stdout.contains("overall: NO_WORK") && !stdout.contains("overall: PASS"));

    let (code, _, stderr) = run(&["verify", "changed", "--base", "no-such-ref", "--plan"]);
    assert_eq!(code, Some(1));
    assert!(stderr.contains("unknown revision `no-such-ref`"));
    let (code, _, _) = run(&["verify", "changed", "--head", "HEAD", "--worktree"]);
    assert_eq!(code, Some(2));

    // A real committed range: these all fail before any selected check could start.
    let parent = Command::new("git")
        .args(["rev-parse", "--verify", "--quiet", "HEAD~1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    if !parent.status.success() {
        eprintln!("shallow checkout without HEAD~1: committed-range assertions NOT_RUN");
        return;
    }
    let last = ["verify", "changed", "--base", "HEAD~1", "--head", "HEAD"];
    let (code, stdout, stderr) = run(&[&last[..], &["--only", "verify unit apx"]].concat());
    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("unknown check") && !stdout.contains("==> ["));
    let (code, stdout, stderr) = run(&[&last[..], &["--expect", "0000000000000000"]].concat());
    assert_eq!(code, Some(1));
    assert!(stderr.contains("plan changed since it was reviewed") && !stdout.contains("==> ["));
}

#[test]
fn dev_api_staff_fails_closed_on_non_scratch_db_or_non_loopback_origin_before_tools() {
    let dir = std::env::temp_dir().join(format!("vink-staff-guard-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let marker = dir.join("called");
    for tool in ["cargo", "rustc", "psql"] {
        let path = dir.join(tool);
        std::fs::write(
            &path,
            format!("#!/bin/sh\n: > '{}'\nexit 99\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let bin = env!("CARGO_BIN_EXE_xtask");
    for (args, envs) in [
        (
            vec!["doctor", "dev", "api", "--auth", "identity", "--staff"],
            vec![
                (
                    "DATABASE_URL",
                    "postgres://vink:private-test-only@127.0.0.1:5432/vink",
                ),
                (
                    "VINK_IDENTITY_DATABASE_URL",
                    "postgres://vink:private-test-only@127.0.0.1:5432/vink_scratch_identity",
                ),
            ],
        ),
        (
            vec!["doctor", "dev", "api", "--auth", "identity", "--staff"],
            vec![
                ("VINK_STAFF_ORIGIN", "https://admin.vink.forum"),
                (
                    "DATABASE_URL",
                    "postgres://vink:private-test-only@127.0.0.1:5432/vink_scratch_app",
                ),
                (
                    "VINK_IDENTITY_DATABASE_URL",
                    "postgres://vink:private-test-only@127.0.0.1:5432/vink_scratch_identity",
                ),
            ],
        ),
        (
            vec![
                "doctor",
                "dev",
                "api",
                "--auth",
                "identity",
                "--staff",
                "--scratch",
            ],
            vec![(
                "VINK_TEST_DATABASE_URL",
                "postgres://vink:private-test-only@db.prod.example:5432/postgres",
            )],
        ),
        (
            vec!["doctor", "dev", "api", "--auth", "identity", "--staff"],
            vec![
                (
                    "DATABASE_URL",
                    "postgres://vink:private-test-only@127.0.0.1:5432/vink_scratch_app?host=prod.internal",
                ),
                (
                    "VINK_IDENTITY_DATABASE_URL",
                    "postgres://vink:private-test-only@127.0.0.1:5432/vink_scratch_identity",
                ),
            ],
        ),
        (
            vec!["doctor", "dev", "api", "--auth", "identity", "--staff"],
            vec![
                (
                    "DATABASE_URL",
                    "postgres://vink:private-test-only@127.0.0.1:5432/vink_scratch_app",
                ),
                (
                    "VINK_IDENTITY_DATABASE_URL",
                    "postgres://vink:private-test-only@127.0.0.1:5432/vink_scratch_identity?dbname=vink_prod",
                ),
            ],
        ),
    ] {
        let mut cmd = Command::new(bin);
        cmd.args(&args)
            .env("PATH", &dir)
            .env("CARGO", dir.join("cargo"))
            .env("VINK_PROFILE", "local")
            .env("VINK_BIND", "127.0.0.1:3000")
            .env("VINK_PUBLIC_ORIGIN", "http://127.0.0.1:3000")
            .env_remove("VINK_STAFF_ORIGIN")
            .env_remove("DATABASE_URL")
            .env_remove("VINK_IDENTITY_DATABASE_URL")
            .env_remove("VINK_TEST_DATABASE_URL");
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!combined.contains("private-test-only"), "{combined}");
        assert!(
            !marker.exists(),
            "fail-closed guard ran a tool for {args:?}"
        );
    }

    // Binary boundary: verify api --plan --json emits clean parseable JSON without running tools.
    let plan_out = Command::new(bin)
        .args(["verify", "api", "--plan", "--json"])
        .env("PATH", &dir)
        .env("CARGO", dir.join("cargo"))
        .output()
        .unwrap();
    assert_eq!(plan_out.status.code(), Some(0));
    let plan_json = String::from_utf8_lossy(&plan_out.stdout);
    assert!(plan_json.trim_start().starts_with('{'), "{plan_json}");
    assert!(plan_json.contains("\"status\": \"NOT_RUN\""), "{plan_json}");
    assert!(plan_json.contains("WASM build"), "{plan_json}");
    assert!(!marker.exists(), "verify api --plan --json called a tool");

    // Binary boundary: api-otp redacts OTP and secret handle by default without running tools.
    let outbox = dir.join("outbox");
    std::fs::create_dir(&outbox).unwrap();
    std::fs::set_permissions(&outbox, std::fs::Permissions::from_mode(0o700)).unwrap();
    let challenge_id = "019a9b10000170008000000000000099";
    std::fs::write(
        outbox.join(format!("{challenge_id}.txt")),
        "X-Vink-Purpose: staff_sign_in\nX-Vink-Expires-At: 2026-12-03T10:10:00Z\nX-Vink-Code: 849201\n\n849201\n",
    )
    .unwrap();
    let otp_out = Command::new(bin)
        .args([
            "api-otp",
            "--outbox",
            outbox.to_str().unwrap(),
            "--handle",
            &format!("vink_c1.{challenge_id}.topsecret-handle-suffix"),
        ])
        .env("PATH", &dir)
        .env("CARGO", dir.join("cargo"))
        .output()
        .unwrap();
    assert_eq!(otp_out.status.code(), Some(0));
    let otp_combined = format!(
        "{}{}",
        String::from_utf8_lossy(&otp_out.stdout),
        String::from_utf8_lossy(&otp_out.stderr)
    );
    assert!(otp_combined.contains("otp=<redacted>"), "{otp_combined}");
    assert!(!otp_combined.contains("849201"), "{otp_combined}");
    assert!(
        !otp_combined.contains("topsecret-handle-suffix"),
        "{otp_combined}"
    );
    assert!(!marker.exists(), "api-otp called a tool");

    std::fs::remove_dir_all(dir).unwrap();
}
