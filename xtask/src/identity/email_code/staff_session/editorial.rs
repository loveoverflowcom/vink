//! Live editorial qualification on the staff-session scenario's scratch App and Identity.
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sqlx::{Connection, PgConnection, types::Uuid};

use super::{Client, Flow, Reply, Staff, operator};
use crate::identity::sql;
use crate::lifecycle::{self, Guard};

impl Flow<'_> {
    pub(super) fn editorial(
        &self,
        author: &Client,
        member: &Client,
        moderator: &Client,
        moderator_id: &str,
        staff: &Staff,
        comment: &str,
    ) -> Result<(), String> {
        self.call("GET", "/api/v1/auth/session", None, None)?
            .expect("Guest session", 200, r#""state":"anonymous""#)?;
        self.call(
            "GET",
            "/api/v1/works/33333333-3333-4333-8333-333333333333/reader",
            None,
            None,
        )?
        .expect("Guest published reader", 200, r#""status":"published""#)?;

        let author_cookie = author.cookie();
        let authored = |method, path: &str, body: Option<Value>| {
            self.call(
                method,
                path,
                Some(&author_cookie),
                body.map(|v| v.to_string()).as_deref(),
            )
        };
        let draft = authored(
            "POST",
            "/api/v1/drafts",
            Some(
                serde_json::json!({"work_id":"41897898-1189-4497-a234-120000000003","document":{"format":"markdown","source":"Mưa"}}),
            ),
        )?;
        draft.expect("Author creates a private draft", 201, "work_id")?;
        let draft = draft.json();
        let work = uuid_value(&draft["work_id"])?;
        let version = number(&draft["version"])?;
        let draft_url = format!("/api/v1/drafts/{work}");
        self.call("GET", &draft_url, Some(&member.cookie()), None)?
            .expect(
                "Another member cannot read the private draft",
                404,
                "not_found",
            )?;
        let reader = format!("/api/v1/works/{work}/reader");
        self.call("GET", &reader, None, None)?.expect(
            "Guest cannot read the private draft",
            404,
            "not_found",
        )?;
        let saved = authored(
            "PUT",
            &draft_url,
            Some(json!({
                "expected_version":version, "title":"Bài thử kiểm duyệt",
                "document":{"format":"default","source":"Văn bản tổng hợp để kiểm thử quy trình phản đối."}
            })),
        )?;
        saved.expect("Author saves draft", 200, "version")?;
        let version = number(&saved.json()["version"])?;

        let database = &self.run.scratch.admin_app;
        let catalog_version = sql(database, "SELECT version FROM tag_catalog")?;
        let catalog_env = [
            ("DATABASE_URL", database.as_str()),
            ("VINK_PROFILE", "local"),
            ("VINK_PUBLIC_ORIGIN", self.origin.as_str()),
        ];
        operator(
            self.run,
            "vink-app",
            &catalog_env,
            &[
                "tag",
                "create",
                &catalog_version.to_string(),
                "form",
                "Tản văn kiểm thử",
            ],
        )?;
        operator(
            self.run,
            "vink-app",
            &catalog_env,
            &[
                "tag",
                "create",
                &(catalog_version + 1).to_string(),
                "theme",
                "Ký ức kiểm thử",
            ],
        )?;
        let catalog = self.call("GET", "/api/v1/tags", None, None)?;
        catalog.expect("Public taxonomy", 200, "tags")?;
        let catalog = catalog.json();
        let tags = catalog["tags"].as_array().ok_or("expected a tag list")?;
        let tag = |facet: &str| {
            tags.iter()
                .find(|t| t["facet"] == facet && t["status"] == "active")
                .and_then(|t| t["tag_id"].as_str())
                .ok_or_else(|| format!("no active {facet} tag"))
        };
        let tags_url = format!("{draft_url}/tags");
        let metadata = authored("GET", &tags_url, None)?;
        metadata.expect("Author draft tags", 200, "version")?;
        let tags = authored(
            "PUT",
            &tags_url,
            Some(json!({
                "expected_version":number(&metadata.json()["version"])?,
                "form":tag("form")?, "themes":[tag("theme")?]
            })),
        )?;
        tags.expect("Author saves tags", 200, "version")?;
        let snapshot = authored(
            "POST",
            &format!("/api/v1/works/{work}/snapshots"),
            Some(json!({
                "command_key":"qualification-snapshot-801",
                "expected_draft_version":version, "expected_metadata_version":number(&tags.json()["version"])?
            })),
        )?;
        snapshot.expect("Author captures a snapshot", 201, "revision_id")?;
        let revision = uuid_value(&snapshot.json()["revision_id"])?;
        let state = authored(
            "GET",
            &format!("/api/v1/works/{work}/publication/state"),
            None,
        )?;
        state.expect("Author publication state", 200, "generation")?;
        let submit = authored(
            "POST",
            &format!("/api/v1/works/{work}/publication/request-public"),
            Some(json!({
                "command_key":"qualification-publish-801",
                "expected_generation":number(&state.json()["generation"])?,
                "revision_id":revision.to_string()
            })),
        )?;
        submit.expect("Author submits the exact revision", 200, "submitted")?;

        let worker = self.editorial_worker()?;
        let deadline = Instant::now() + Duration::from_secs(20);
        let decision_version = loop {
            let found = sql(
                database,
                &format!(
                    "SELECT coalesce(max(decision_version),0) FROM work_revision_decision_history
                 WHERE work_id='{work}' AND revision_id='{revision}'
                   AND moderation='rejected' AND evaluator_kind='ai_mock'"
                ),
            )?;
            if found > 0 {
                break found;
            }
            if Instant::now() >= deadline {
                return Err("mock worker did not record rejection and mock provenance".into());
            }
            std::thread::sleep(Duration::from_millis(150));
        };
        self.run.stop(worker)?;

        let appeal = authored(
            "POST",
            &format!("/api/v1/works/{work}/revisions/{revision}/appeals"),
            Some(json!({
                "expected_decision_version":decision_version, "author_reason":"Xin xem lại bản thử"
            })),
        )?;
        appeal.expect("Author appeals the mock decision", 200, r#""state":"open""#)?;
        let appeal = uuid_value(&appeal.json()["appeal"]["id"])?;
        let conclude = format!("/api/v1/staff/moderation/appeals/{appeal}/conclude");
        let payload = json!({"expected_decision_version":decision_version,
            "verdict":"reverse","reason":"Đọc lại bản thử"})
        .to_string();
        self.staff_call(
            "POST",
            &conclude,
            &[("Cookie", &moderator.cookie())],
            Some(&payload),
        )?
        .expect(
            "Moderator cannot conclude a Staff appeal",
            401,
            "unauthenticated",
        )?;
        let staff_cookie = staff.cookie();
        let staff_headers = [("Cookie", staff_cookie.as_str())];
        self.staff_call(
            "GET",
            "/api/v1/staff/moderation/appeals/page",
            &staff_headers,
            None,
        )?
        .expect("Staff sees the open appeal", 200, &appeal.to_string())?;
        self.staff_call("POST", &conclude, &staff_headers, Some(&payload))?
            .expect("Staff reverses the appeal", 200, r#""state":"reversed""#)?;
        self.call("GET", &reader, None, None)?.expect(
            "Guest can read the approved revision",
            200,
            &revision.to_string(),
        )?;
        self.qualification_reads(work, comment, moderator, &staff_headers)?;

        let moderator_cookie = moderator.cookie();
        let review = self.call(
            "GET",
            &format!("/api/v1/moderation/works/{work}/post-review"),
            Some(&moderator_cookie),
            None,
        )?;
        review.expect(
            "Moderator sees exact public revision",
            200,
            &revision.to_string(),
        )?;
        let version = number(&review.json()["expected_decision_version"])?;
        let unpublish = format!("/api/v1/moderation/works/{work}/unpublish");
        let update =
            json!({"expected_revision_id":revision.to_string(),"expected_decision_version":version,
            "reason":"Đối chứng thu hồi quyền trên scratch"})
            .to_string();
        let history_size = || {
            sql(
                database,
                &format!(
                    "SELECT count(*) FROM work_revision_decision_history WHERE work_id='{work}'"
                ),
            )
        };
        let before = history_size()?;
        let moderator_id = Uuid::parse_str(moderator_id).map_err(|e| e.to_string())?;
        revoke_while_in_flight(database, moderator_id, || {
            self.call("POST", &unpublish, Some(&moderator_cookie), Some(&update))
        })?
        .expect(
            "Commit observes concurrent grant revocation",
            403,
            "not_authorized",
        )?;
        if history_size()? != before {
            return Err("a refused moderation request wrote decision history".into());
        }
        self.call("GET", &reader, None, None)?.expect(
            "Refusal preserves the public pointer",
            200,
            &revision.to_string(),
        )?;
        self.staff_call(
            "POST",
            &format!("/api/v1/staff/members/{moderator_id}/moderator"),
            &staff_headers,
            Some(r#"{"reason":"Khôi phục fixture sau thử thu hồi đồng thời"}"#),
        )?
        .expect(
            "Restore the scratch moderator for subsequent checks",
            201,
            "grant_id",
        )?;
        println!(
            "PASS Guest/Member/Author, mock Work decision, Comment hide/restore, Staff Appeal, and in-flight grant revocation"
        );
        Ok(())
    }

    fn qualification_reads(
        &self,
        work: Uuid,
        comment: &str,
        moderator: &Client,
        staff_headers: &[(&str, &str)],
    ) -> Result<(), String> {
        let database = &self.run.scratch.admin_app;
        // Optional measurement on a scratch server that preloads the PostgreSQL extension.
        // Authentication, route and provenance assertions still run on a stock server.
        let query_counts = sql(
            database,
            "SELECT (position('pg_stat_statements' in current_setting('shared_preload_libraries')) > 0)::int::bigint",
        )? != 0;
        if query_counts {
            sql(
                database,
                "CREATE EXTENSION IF NOT EXISTS pg_stat_statements",
            )?;
        }
        let calls = || {
            sql(database, "SELECT coalesce(sum(calls), 0)::bigint FROM pg_stat_statements
                            WHERE dbid = (SELECT oid FROM pg_database WHERE datname = current_database())
                            AND userid <> (SELECT oid FROM pg_roles WHERE rolname = current_user)")
        };
        let staff_reads = [
            (
                format!("/api/v1/staff/moderation/history/works/{work}"),
                r#""source_kind":"ai_mock""#,
            ),
            (
                format!("/api/v1/staff/moderation/history/comments/{comment}"),
                r#""action":"restore""#,
            ),
            ("/api/v1/staff/system/audit".into(), "items"),
            ("/api/v1/staff/feedback".into(), "items"),
            ("/api/v1/staff/moderation/reports".into(), "items"),
        ];
        let moderator_cookie = moderator.cookie();
        for (path, body, staff) in staff_reads
            .iter()
            .map(|(path, body)| (path.as_str(), *body, true))
            .chain([("/api/v1/moderation/reports", "items", false)])
        {
            let before = query_counts.then(calls).transpose()?;
            let response = if staff {
                self.staff_call("GET", path, staff_headers, None)?
            } else {
                self.call("GET", path, Some(&moderator_cookie), None)?
            };
            response.expect(path, 200, body)?;
            if let Some(before) = before {
                let count = calls()? - before;
                if count <= 0 {
                    return Err(format!("PostgreSQL statement count for {path} is {count}"));
                }
                println!("PostgreSQL statements for {path}: {count}");
            }
        }
        Ok(())
    }

    fn editorial_worker(&self) -> Result<Guard, String> {
        let log =
            std::fs::File::create(self.run.log("editorial-worker")).map_err(|e| e.to_string())?;
        let mut worker = Command::new(lifecycle::binary(self.run.scratch.root, "vink-worker"));
        crate::env::clear_capabilities(&mut worker);
        worker
            .current_dir(self.run.scratch.root)
            .env("DATABASE_URL", &self.run.scratch.app_runtime)
            .env("VINK_PROFILE", "local")
            .env("VINK_EVALUATOR", "mock")
            .env("VINK_MOCK_EVALUATION_SCENARIO", "reject")
            .env("VINK_WORKER_OUTBOX", "disabled")
            .env("VINK_WORKER_REPUTATION", "disabled")
            .stderr(log)
            .stdout(Stdio::null());
        worker
            .spawn()
            .map(|child| Guard(Some(child)))
            .map_err(|e| format!("start mock worker: {e}"))
    }
}

fn uuid_value(value: &Value) -> Result<Uuid, String> {
    Uuid::parse_str(value.as_str().ok_or("missing identifier")?).map_err(|e| e.to_string())
}

fn number(value: &Value) -> Result<i64, String> {
    value
        .as_i64()
        .ok_or_else(|| "missing numeric version".into())
}

// Hold an uncommitted revocation on the scratch grant, then prove the HTTP request reached its
// commit-time authority check by observing its actual PostgreSQL lock dependency.
fn revoke_while_in_flight(
    database: &str,
    moderator: Uuid,
    write: impl FnOnce() -> Result<Reply, String> + Send,
) -> Result<Reply, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    std::thread::scope(|threads| {
        runtime.block_on(async {
            let mut owner = PgConnection::connect(database)
                .await
                .map_err(|e| e.to_string())?;
            let mut observer = PgConnection::connect(database)
                .await
                .map_err(|e| e.to_string())?;
            let mut revoke = owner.begin().await.map_err(|e| e.to_string())?;
            let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
                .fetch_one(&mut *revoke)
                .await
                .map_err(|e| e.to_string())?;
            let changed = sqlx::query(
                "UPDATE moderation_grants SET revoked = true, revoked_at = clock_timestamp()
             WHERE appointment_principal_id = $1 AND capability = 'moderator' AND NOT revoked",
            )
            .bind(moderator)
            .execute(&mut *revoke)
            .await
            .map_err(|e| e.to_string())?;
            if changed.rows_affected() != 1 {
                return Err("expected one active Moderator grant".into());
            }
            let request = threads.spawn(write);
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut blocked = false;
            while !request.is_finished() && Instant::now() < deadline {
                blocked = sqlx::query_scalar::<_, bool>(
                    "SELECT EXISTS(SELECT FROM pg_stat_activity WHERE datname = current_database()
                 AND $1 = ANY(pg_blocking_pids(pid)))",
                )
                .bind(pid)
                .fetch_one(&mut observer)
                .await
                .map_err(|e| e.to_string())?;
                if blocked {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            if !blocked {
                revoke.rollback().await.map_err(|e| e.to_string())?;
                return Err("HTTP request never waited on the revoking transaction".into());
            }
            revoke.commit().await.map_err(|e| e.to_string())?;
            request.join().map_err(|_| "moderation request panicked")?
        })
    })
}
