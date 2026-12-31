//! #1297 end-to-end bot lifecycle rehearsal with all four real binaries (`vink-app serve-api`,
//! `vink-identity`, `vink-worker`, `vink-notifications`) on isolated scratch PostgreSQL databases:
//! - AC-01: gate closed/open, bot context (JSON + Protobuf), draft -> submit at `moderator` ->
//!   editorial rejection -> read reason / cannot appeal / zero notifications -> revise -> submit at
//!   `admin` -> Moderator cannot see or touch it -> Admin approves -> published with `bot` kind.
//! - AC-02: submit `r2` (effective level stays `admin`) -> Moderator withdraws `r1` (policy reason
//!   only, `r2` hidden and intact) -> suspend bot (refuses token and Admin approval) -> reinstate
//!   (`r2` stays unpublished) -> Admin approves `r2` -> rotate and revoke old token.
//! - AC-03: mock evaluator proves non-vacuous on a member work while bot works produce zero
//!   `work_evaluation_jobs` and zero `ai_mock` decisions under `ai` (mock), `hybrid` and `paused`
//!   (manual).
//! - AC-04: two active tokens race across a controlled Vietnam midnight (`Asia/Ho_Chi_Minh`)
//!   using `bot_submission_now()`, verifying shared daily limit, Protobuf replay and rollover.
//! - AC-05 (API slice): Staff member listing reports `account_kind = "bot"` and refuses Moderator
//!   appointment with `409 bot_role_forbidden`.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sqlx::types::Uuid;

use super::super::{Run, request, sql};
use super::automation_edge::{bot, check_context, race_and_replay};
use super::staff_session::{PASSWORD, STAFF_ORIGIN};
use super::{Flow, Reply, exchange, operator};
use crate::lifecycle::{self, Guard};

const ACCOUNT: &str = "/api/v1/auth/session/account";
const DRAFTS: &str = "/api/v1/drafts";
const WORKS: &str = "/api/v1/works";
const PRODUCT_MOD: &str = "/api/v1/moderation/works";
const STAFF_MOD: &str = "/api/v1/staff/moderation/works";
const AUTOMATION_STATE: &str = "/api/v1/staff/moderation/automation";
const AUTOMATION_MODE: &str = "/api/v1/staff/moderation/automation/mode";

impl Run<'_> {
    pub(in crate::identity) fn bot_lifecycle_end_to_end(
        &self,
        notifications: &crate::notifications::Scratch<'_>,
    ) -> Result<(), String> {
        let uid = self.uid()?;
        let uid_text = uid.to_string();
        let s = self.scratch;
        let sockets = lifecycle::SocketDir::new()?;
        let ingest = sockets.0.join("ingest.sock");
        let inbox = sockets.0.join("inbox.sock");
        let inbox_s = inbox
            .to_str()
            .ok_or("notifications inbox socket path is not UTF-8")?
            .to_owned();
        let outbox = tempfile::Builder::new()
            .prefix("bot-lifecycle-outbox")
            .tempdir_in(&self.dir)
            .map_err(|e| e.to_string())?;
        std::fs::set_permissions(outbox.path(), std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;

        let mut notif_server =
            self.start_notifications_server(notifications, &ingest, &inbox, &uid_text)?;
        let identity = self.start_with(
            "bot-lifecycle-identity",
            &s.identity_runtime,
            Some(uid),
            &[
                ("VINK_IDENTITY_AUTHORITY", OsStr::new("native")),
                ("VINK_IDENTITY_LOCAL_OUTBOX", outbox.path().as_os_str()),
            ],
        )?;

        // AC-01 step 1-2: subject + token while App automation gate is closed.
        let subject = self
            .automation_ok(&["subject", "create", "bot lifecycle 1297"])?
            .split(':')
            .next()
            .unwrap_or_default()
            .to_owned();
        let (mut closed, closed_port) = self.start_app_with(
            "bot-lifecycle-app-closed",
            &s.app_runtime,
            uid,
            &[
                ("VINK_AUTH_SIGN_IN", "enabled"),
                ("VINK_TRUSTED_PROXIES", "127.0.0.1"),
            ],
        )?;
        // An unbound subject would also get 401 with the gate open.
        operator(
            self,
            "vink-app",
            &[
                ("DATABASE_URL", &s.app_runtime),
                (
                    "VINK_PUBLIC_ORIGIN",
                    &format!("http://127.0.0.1:{closed_port}"),
                ),
            ],
            &["bot", "create", &subject, "Bot diễn tập 1297"],
        )?;
        let (t1_id, t1, t1_expiry) = self.issue_token(&subject, "máy 1297 A")?;
        let closed_reply = bot(closed_port, &t1, "GET", ACCOUNT, &[], None);
        closed.terminate(Duration::from_secs(15))?;
        closed_reply?.expect("gate closed refuses bot token", 401, "unauthenticated")?;

        // AC-01 step 3: start App with automation gate + Staff + Notifications inbox.
        let (mut app, port) = self.start_app_with(
            "bot-lifecycle-app",
            &s.app_runtime,
            uid,
            &[
                ("VINK_AUTOMATION", "enabled"),
                ("VINK_AUTH_SIGN_IN", "enabled"),
                ("VINK_TRUSTED_PROXIES", "127.0.0.1"),
                ("VINK_STAFF_ORIGIN", STAFF_ORIGIN),
                ("VINK_STAFF_SIGN_IN", "enabled"),
                ("VINK_NOTIFICATIONS_INBOX_SOCKET", &inbox_s),
                ("VINK_NOTIFICATIONS_SERVER_UID", &uid_text),
            ],
        )?;
        let mut worker = self.start_lifecycle_worker(&ingest, &uid_text)?;

        let origin = format!("http://127.0.0.1:{port}");
        let mut flow = Flow {
            run: self,
            port,
            origin: origin.clone(),
            outbox: outbox.path(),
            client: "198.51.100.200".into(),
            secrets: vec![PASSWORD.to_owned()],
        };
        flow.secrets.push(t1.clone());

        let result = (|| -> Result<(), String> {
            let socket_s = self.socket.display().to_string();
            let app_env = [
                ("VINK_IDENTITY_SOCKET", socket_s.as_str()),
                ("VINK_IDENTITY_SERVER_UID", uid_text.as_str()),
                ("DATABASE_URL", s.app_runtime.as_str()),
                ("VINK_PUBLIC_ORIGIN", origin.as_str()),
            ];
            let admin_db_env = [
                ("DATABASE_URL", s.admin_app.as_str()),
                ("VINK_PROFILE", "local"),
                ("VINK_PUBLIC_ORIGIN", origin.as_str()),
            ];

            // Producers default to inactive on a fresh cluster. This is idempotent after gateway.
            operator(
                self,
                "vink-app",
                &app_env,
                &["notifications", "activate", "#1297 drill"],
            )?;
            // AC-01 step 4: provision Admin, Moderator, Member and tag catalog.
            let (_, admin_id) = flow.product_principal(
                "quan.tri.bot@vi-du.vn",
                "quan_tri_bot_1297",
                "Quản trị thử 1297",
            )?;
            let (moderator, moderator_id) = flow.product_principal(
                "kiem.duyet.bot@vi-du.vn",
                "kiem_duyet_bot_1297",
                "Kiểm duyệt thử 1297",
            )?;
            let (member, member_id) = flow.product_principal(
                "thanh.vien.bot@vi-du.vn",
                "thanh_vien_bot_1297",
                "Thành viên đối chứng 1297",
            )?;
            operator(
                self,
                "vink-app",
                &app_env,
                &["admin", "add", &admin_id, "#1297 drill"],
            )?;
            operator(
                self,
                "vink-app",
                &app_env,
                &[
                    "moderator",
                    "appoint",
                    &moderator_id,
                    "never",
                    "#1297 drill",
                ],
            )?;
            let (staff_reply, admin_staff) = flow.staff_login("quan.tri.bot@vi-du.vn")?;
            staff_reply.expect("admin Staff sign-in", 200, r#""state":"active""#)?;
            let admin_staff = admin_staff.ok_or("admin Staff sign-in returned no cookie")?;
            let staff_cookie = admin_staff.cookie();
            let staff_headers = [("Cookie", staff_cookie.as_str())];
            let mod_cookie = moderator.cookie();

            let catalog_version = sql(&s.admin_app, "SELECT version FROM tag_catalog")?;
            operator(
                self,
                "vink-app",
                &admin_db_env,
                &[
                    "tag",
                    "create",
                    &catalog_version.to_string(),
                    "form",
                    "Tản văn thử 1297",
                ],
            )?;
            operator(
                self,
                "vink-app",
                &admin_db_env,
                &[
                    "tag",
                    "create",
                    &(catalog_version + 1).to_string(),
                    "theme",
                    "Ký ức thử 1297",
                ],
            )?;
            let catalog = flow.call("GET", "/api/v1/tags", None, None)?;
            catalog.expect("public tag catalog", 200, "tags")?;
            let tags_json = catalog.json();
            let tag_list = tags_json["tags"].as_array().ok_or("missing tag list")?;
            let form_tag = tag_list
                .iter()
                .find(|t| t["facet"] == "form" && t["status"] == "active")
                .and_then(|t| t["tag_id"].as_str())
                .ok_or("missing active form tag")?
                .to_owned();
            let theme_tag = tag_list
                .iter()
                .find(|t| t["facet"] == "theme" && t["status"] == "active")
                .and_then(|t| t["tag_id"].as_str())
                .ok_or("missing active theme tag")?
                .to_owned();

            let bot_account = bot(port, &t1, "GET", ACCOUNT, &[], None)?;
            bot_account.expect("bot account context", 200, "Bot diễn tập 1297")?;
            let bot_id = Uuid::parse_str(
                bot_account.json()["principal_id"]
                    .as_str()
                    .ok_or("missing bot principal_id")?,
            )
            .map_err(|_| "invalid bot principal")?
            .to_string();
            // Freeze day one too, so a wall-clock midnight during the earlier steps is harmless.
            let mut clock = BotClock::new(&s.admin_app)?;
            clock.set("2027-01-09 12:00:00+00")?;
            // AC-01 step 5: verify context in JSON and Protobuf.
            check_context(port, &t1, &bot_id, &t1_expiry, 1, 0)?;

            // AC-01 step 6: draft -> save + tags -> snapshot r1_a -> submit at moderator.
            let work = Uuid::from_u128(0x018f3c2e_0000_7000_8000_00000000d297);
            let (draft_version, meta_version) = create_tagged_draft(
                port,
                &t1,
                work,
                "Bài bot bản một A",
                "Nội dung bản một A để kiểm tra từ chối biên tập.",
                &form_tag,
                &theme_tag,
            )?;
            let r1a =
                capture_and_submit(port, &t1, work, draft_version, meta_version, 1, "moderator")?;
            check_context(port, &t1, &bot_id, &t1_expiry, 0, 1)?;
            // The initial policy may differ when run as part of all.
            assert_zero_bot_eval_jobs(&s.admin_app, &bot_id, "initial policy")?;

            // AC-01 step 7: Moderator sees case, claims and rejects with editorial reason.
            let case_r1a = wait_case_id(&s.admin_app, work, &r1a)?;
            let mod_queue = flow.call(
                "GET",
                &format!("{PRODUCT_MOD}/queue"),
                Some(&mod_cookie),
                None,
            )?;
            mod_queue.expect("moderator queue", 200, &case_r1a)?;
            let mod_case_item = mod_queue
                .json()
                .as_array()
                .and_then(|arr| arr.iter().find(|c| c["id"] == case_r1a))
                .cloned()
                .ok_or("moderator queue missing bot moderator-level case")?;
            if mod_case_item["author_kind"] != "bot" || mod_case_item["review_level"] != "moderator"
            {
                return Err("unexpected moderator queue item".into());
            }
            let claimed = flow.call(
                "POST",
                &format!("{PRODUCT_MOD}/cases/{case_r1a}/claim"),
                Some(&mod_cookie),
                Some(&json!({"expected_version": num(&mod_case_item["version"])?}).to_string()),
            )?;
            claimed.expect("moderator claims bot case", 200, "version")?;
            let editorial_reason = "Câu mở chưa gọn, cần chỉnh lại nhịp câu trước khi đăng.";
            let rejected = flow.call(
                "POST",
                &format!("{PRODUCT_MOD}/cases/{case_r1a}/conclude"),
                Some(&mod_cookie),
                Some(
                    &json!({
                        "expected_version": num(&claimed.json()["version"])?,
                        "verdict": "rejected",
                        "reason_kind": "editorial",
                        "reason": editorial_reason
                    })
                    .to_string(),
                ),
            )?;
            rejected.expect("moderator rejects with editorial reason", 200, "rejected")?;

            // AC-01 step 8: bot reads editorial reason, cannot appeal, receives zero notifications.
            let review_json = bot(
                port,
                &t1,
                "GET",
                &format!("{WORKS}/{work}/publication/review"),
                &[],
                None,
            )?;
            review_json.expect("bot reads publication review", 200, editorial_reason)?;
            let first_decision = &review_json.json()["decisions"][0];
            if first_decision["revision_id"] != r1a
                || first_decision["reason_kind"] != "editorial"
                || first_decision["reason_message"] != editorial_reason
                || first_decision["can_appeal"] != false
            {
                return Err("unexpected bot editorial decision".into());
            }
            let state_after_reject = bot(
                port,
                &t1,
                "GET",
                &format!("{WORKS}/{work}/publication/state"),
                &[],
                None,
            )?;
            state_after_reject.expect("bot reads publication state", 200, editorial_reason)?;
            let gen_after_reject = num(&state_after_reject.json()["generation"])?;
            let appeal_denied = bot(
                port,
                &t1,
                "POST",
                &format!("{WORKS}/{work}/revisions/{r1a}/appeals"),
                &[],
                Some(&json!({"expected_decision_version": num(&first_decision["decision_version"])?}).to_string()),
            )?;
            if appeal_denied.status != 403 || appeal_denied.json()["error"]["code"] != "forbidden" {
                return Err("bot appeal must return 403 forbidden".into());
            }
            // A fresh, later decision for a member witnesses both the mock and the relay.
            let initial = review_state(&flow, &staff_headers)?;
            let initial_mode = initial["mode"].as_str().ok_or("missing mode")?;
            let initial_policy = initial["work_review_policy"]
                .as_str()
                .ok_or("missing review policy")?;
            configure_review(&flow, &staff_headers, "enabled", "ai")?;
            let member_work = member_control(&flow, &member.cookie(), &form_tag, &theme_tag)?;
            wait_member_delivery(
                &s.admin_app,
                &notifications.admin_notifications,
                &member_id,
                member_work,
            )?;
            assert_zero_bot_notifications(
                &s.admin_app,
                &notifications.admin_notifications,
                &bot_id,
            )?;
            println!(
                "==> AC-01 gate, context, draft, Moderator rejection and appeal refusal; member mock delivered, 0 bot notifications"
            );

            // AC-01 step 9: revise and resubmit same work at `admin` (does not consume new daily slot).
            let title_r1b = "Bài bot bản một B";
            let line_r1b = "Nội dung bản một B đã chỉnh sửa để xin Admin duyệt.";
            let saved_r1b = bot(
                port,
                &t1,
                "PUT",
                &format!("{DRAFTS}/{work}"),
                &[],
                Some(&json!({
                    "expected_version": draft_version,
                    "document": {"format": "markdown", "source": format!("# {title_r1b}\n\n{line_r1b}")}
                }).to_string()),
            )?;
            saved_r1b.expect("bot updates draft for r1_b", 200, "version")?;
            let draft_v2 = num(&saved_r1b.json()["version"])?;
            let r1b = capture_and_submit(
                port,
                &t1,
                work,
                draft_v2,
                meta_version,
                gen_after_reject,
                "admin",
            )?;
            check_context(port, &t1, &bot_id, &t1_expiry, 0, 1)?;
            let case_r1b = wait_case_id(&s.admin_app, work, &r1b)?;

            // AC-01 step 10: Moderator cannot see or read admin-level case.
            let mod_queue_2 = flow.call(
                "GET",
                &format!("{PRODUCT_MOD}/queue"),
                Some(&mod_cookie),
                None,
            )?;
            mod_queue_2.expect("moderator queue hides admin case", 200, "[")?;
            if mod_queue_2.body.contains(&case_r1b) {
                return Err("moderator queue leaked an admin-level bot case".into());
            }
            flow.call(
                "GET",
                &format!("{PRODUCT_MOD}/cases/{case_r1b}"),
                Some(&mod_cookie),
                None,
            )?
            .expect("moderator cannot read admin case", 404, "not_found")?;

            // AC-01 step 11: Admin approves r1_b from Staff.
            let staff_queue =
                flow.staff_call("GET", &format!("{STAFF_MOD}/queue"), &staff_headers, None)?;
            staff_queue.expect("staff queue shows admin case", 200, &case_r1b)?;
            let staff_case_item = staff_queue
                .json()
                .as_array()
                .and_then(|arr| arr.iter().find(|c| c["id"] == case_r1b))
                .cloned()
                .ok_or("staff queue missing admin bot case")?;
            if staff_case_item["author_kind"] != "bot" || staff_case_item["review_level"] != "admin"
            {
                return Err("unexpected staff queue item".into());
            }
            let claim = |flow: &Flow<'_>, case: &str, version: i64| {
                let reply = flow.staff_call(
                    "POST",
                    &format!("{STAFF_MOD}/cases/{case}/claim"),
                    &staff_headers,
                    Some(&json!({"expected_version":version}).to_string()),
                )?;
                reply.expect("admin claims bot case", 200, "version")?;
                num(&reply.json()["version"])
            };
            let conclude = |flow: &Flow<'_>,
                            case: &str,
                            version: i64,
                            verdict: &str,
                            reason: &str|
             -> Result<Reply, String> {
                flow.staff_call(
                    "POST",
                    &format!("{STAFF_MOD}/cases/{case}/conclude"),
                    &staff_headers,
                    Some(
                        &json!({"expected_version":version,"verdict":verdict,"reason":reason})
                            .to_string(),
                    ),
                )
            };
            let claimed_1b = claim(&flow, &case_r1b, num(&staff_case_item["version"])?)?;
            conclude(
                &flow,
                &case_r1b,
                claimed_1b,
                "approved",
                "Admin duyệt bản một B",
            )?
            .expect("admin approves r1_b", 200, "approved")?;

            // AC-01 step 12: published Reader and Discovery expose author.account_kind == "bot".
            let reader_1b = exchange(port, "GET", &format!("{WORKS}/{work}/reader"), &[], None)?;
            reader_1b.expect("guest reads published bot work", 200, &r1b)?;
            let rj = reader_1b.json();
            if rj["status"] != "published"
                || rj["revision_id"] != r1b
                || rj["author"]["account_kind"] != "bot"
            {
                return Err("unexpected published bot reader payload".into());
            }
            let works_list = exchange(port, "GET", WORKS, &[], None)?;
            works_list.expect("guest reads discovery list", 200, &work.to_string())?;
            let found_card = works_list.json()["works"]
                .as_array()
                .and_then(|arr| arr.iter().find(|w| w["work_id"] == work.to_string()))
                .cloned()
                .ok_or("discovery list missing published bot work")?;
            if found_card["author"]["account_kind"] != "bot" {
                return Err("discovery card missing bot account_kind".into());
            }

            println!("==> AC-01 revised, Admin approved; Reader and Discovery mark bot");
            // AC-02 step 1: submit r2 requesting `moderator` (Q6: effective level must remain `admin`).
            let state_before_r2 = bot(
                port,
                &t1,
                "GET",
                &format!("{WORKS}/{work}/publication/state"),
                &[],
                None,
            )?;
            state_before_r2.expect("bot reads state before r2", 200, "generation")?;
            let gen_before_r2 = num(&state_before_r2.json()["generation"])?;
            let title_r2 = "Bài bot bản hai mật";
            let line_r2 = "Nội dung bản hai chưa được phép lộ ra.";
            let saved_r2 = bot(
                port,
                &t1,
                "PUT",
                &format!("{DRAFTS}/{work}"),
                &[],
                Some(&json!({
                    "expected_version": draft_v2,
                    "document": {"format": "markdown", "source": format!("# {title_r2}\n\n{line_r2}")}
                }).to_string()),
            )?;
            saved_r2.expect("bot saves draft for r2", 200, "version")?;
            let draft_v3 = num(&saved_r2.json()["version"])?;
            let r2 = capture_and_submit(
                port,
                &t1,
                work,
                draft_v3,
                meta_version,
                gen_before_r2,
                "moderator",
            )?;
            let case_r2 = wait_case_id(&s.admin_app, work, &r2)?;
            let r2_level: String = sql_text(
                &s.admin_app,
                &format!(
                    "SELECT review_level FROM work_revision_moderation WHERE revision_id = '{r2}'"
                ),
            )?;
            if r2_level != "admin" {
                return Err(format!(
                    "Q6 violated: expected r2 effective level admin, got {r2_level}"
                ));
            }

            // AC-02 step 2: Moderator cannot see r2, targets r1_b via post-review, editorial withdrawal refused, policy withdrawal succeeds.
            let mod_queue_3 = flow.call(
                "GET",
                &format!("{PRODUCT_MOD}/queue"),
                Some(&mod_cookie),
                None,
            )?;
            mod_queue_3.expect("moderator queue hides r2", 200, "[")?;
            let leaks_r2 = |body: &str| {
                [&case_r2[..], &r2, title_r2, line_r2]
                    .iter()
                    .any(|part| body.contains(part))
            };
            if leaks_r2(&mod_queue_3.body) {
                return Err("moderator queue leaked pending r2 admin case".into());
            }
            let denied_r2 = flow.call(
                "GET",
                &format!("{PRODUCT_MOD}/cases/{case_r2}"),
                Some(&mod_cookie),
                None,
            )?;
            denied_r2.expect("moderator cannot read r2 case", 404, "not_found")?;
            if leaks_r2(&denied_r2.body) {
                return Err("admin-only revision leaked in Moderator refusal".into());
            }
            let post_review = flow.call(
                "GET",
                &format!("{PRODUCT_MOD}/{work}/post-review"),
                Some(&mod_cookie),
                None,
            )?;
            post_review.expect("moderator post-review targets r1_b", 200, &r1b)?;
            let pr_json = post_review.json();
            if pr_json["expected_revision_id"] != r1b || leaks_r2(&post_review.body) {
                return Err("post-review leaked r2 or missed r1_b".into());
            }
            let pr_dv = num(&pr_json["expected_decision_version"])?;
            let unpublish_editorial = flow.call(
                "POST",
                &format!("{PRODUCT_MOD}/{work}/unpublish"),
                Some(&mod_cookie),
                Some(
                    &json!({
                        "expected_revision_id": r1b,
                        "expected_decision_version": pr_dv,
                        "reason_kind": "editorial",
                        "reason": "Thử thu hồi vì biên tập"
                    })
                    .to_string(),
                ),
            )?;
            if unpublish_editorial.status != 422 {
                return Err(format!(
                    "editorial withdrawal must return 422, got {}",
                    unpublish_editorial.status
                ));
            }
            let withdraw_reason = "Thu hồi bản một vì vi phạm chính sách.";
            let withdrawn = flow.call(
                "POST",
                &format!("{PRODUCT_MOD}/{work}/unpublish"),
                Some(&mod_cookie),
                Some(
                    &json!({
                        "expected_revision_id": r1b,
                        "expected_decision_version": pr_dv,
                        "reason": withdraw_reason
                    })
                    .to_string(),
                ),
            )?;
            if leaks_r2(&withdrawn.body) || leaks_r2(&unpublish_editorial.body) {
                return Err("admin-only revision leaked during withdrawal".into());
            }
            withdrawn.expect(
                "moderator withdraws r1_b with policy reason",
                200,
                "decision_version",
            )?;

            // AC-02 step 3: Reader shows review_withdrawn with bot kind and neither revision body.
            let withdrawn_reader =
                exchange(port, "GET", &format!("{WORKS}/{work}/reader"), &[], None)?;
            withdrawn_reader.expect("reader shows review_withdrawn", 200, "review_withdrawn")?;
            let wr = withdrawn_reader.json();
            if wr["status"] != "review_withdrawn"
                || wr["account_kind"] != "bot"
                || leaks_r2(&withdrawn_reader.body)
                || [title_r1b, line_r1b, withdraw_reason]
                    .iter()
                    .any(|leak| withdrawn_reader.body.contains(leak))
            {
                return Err("review_withdrawn payload leaked or missed bot kind".into());
            }
            let r2_state_after_withdraw = sql_text(
                &s.admin_app,
                &format!("SELECT state FROM moderation_cases WHERE id = '{case_r2}'"),
            )?;
            if r2_state_after_withdraw != "queued" {
                return Err(format!(
                    "expected r2 case still queued, got {r2_state_after_withdraw}"
                ));
            }

            // AC-02 step 4: suspend bot -> token refused, Admin approval refused, pointer stays withdrawn.
            operator(
                self,
                "vink-app",
                &app_env,
                &[
                    "principal",
                    "suspend",
                    &bot_id,
                    "Đình",
                    "chỉ",
                    "thử",
                    "#1297",
                ],
            )?;
            bot(port, &t1, "GET", ACCOUNT, &[], None)?.expect(
                "suspended bot token",
                403,
                "principal_suspended",
            )?;
            let claim_r2_v = claim(&flow, &case_r2, 1)?;
            let approve_suspended = conclude(
                &flow,
                &case_r2,
                claim_r2_v,
                "approved",
                "Thử duyệt khi bot đang đình chỉ",
            )?;
            approve_suspended.expect(
                "approval blocked while suspended",
                409,
                "author_suspended",
            )?;
            exchange(port, "GET", &format!("{WORKS}/{work}/reader"), &[], None)?.expect(
                "still withdrawn during suspension",
                200,
                "review_withdrawn",
            )?;

            // AC-02 step 5: reinstate -> r2 does not auto-publish -> Admin approves -> Reader shows r2.
            operator(
                self,
                "vink-app",
                &app_env,
                &["principal", "reinstate", &bot_id],
            )?;
            check_context(port, &t1, &bot_id, &t1_expiry, 0, 1)?;
            exchange(port, "GET", &format!("{WORKS}/{work}/reader"), &[], None)?.expect(
                "reinstate must not auto-publish r2",
                200,
                "review_withdrawn",
            )?;
            conclude(
                &flow,
                &case_r2,
                claim_r2_v,
                "approved",
                "Duyệt bản hai sau khi mở lại bot",
            )?
            .expect("admin approves r2 after reinstate", 200, "approved")?;
            let reader_r2 = exchange(port, "GET", &format!("{WORKS}/{work}/reader"), &[], None)?;
            reader_r2.expect("reader shows published r2", 200, &r2)?;
            if reader_r2.json()["revision_id"] != r2
                || reader_r2.json()["status"] != "published"
                || reader_r2.json()["author"]["account_kind"] != "bot"
            {
                return Err("unexpected r2 reader payload".into());
            }

            // AC-02 step 6: rotate token -> t2 works, revoke t1 -> t1 immediately 401, t2 still 200.
            let (_, t2, t2_expiry) = self.issue_token(&subject, "máy 1297 B")?;
            flow.secrets.push(t2.clone());
            check_context(port, &t2, &bot_id, &t2_expiry, 0, 0)?;
            self.automation_ok(&["token", "revoke", &t1_id])?;
            bot(port, &t1, "GET", ACCOUNT, &[], None)?.expect(
                "revoked t1",
                401,
                "unauthenticated",
            )?;
            check_context(port, &t2, &bot_id, &t2_expiry, 0, 0)?;

            println!(
                "==> AC-02 withdrawn r1, r2 held during suspension, approved after reinstatement; rotated and revoked"
            );
            // AC-03: check the effective configuration and the committed routing, not a sleep.
            let mut version = draft_v3;
            for (mode, policy, title) in [
                ("enabled", "ai", "Bài bot dưới AI mock"),
                ("enabled", "hybrid", "Bài bot bản ba"),
                ("paused", "hybrid", "Bài bot bản bốn"),
            ] {
                configure_review(&flow, &staff_headers, mode, policy)?;
                let state = bot(
                    port,
                    &t2,
                    "GET",
                    &format!("{WORKS}/{work}/publication/state"),
                    &[],
                    None,
                )?;
                state.expect("bot reads publication generation", 200, "generation")?;
                let saved = bot(port, &t2, "PUT", &format!("{DRAFTS}/{work}"), &[], Some(&json!({
                    "expected_version": version,
                    "document": {"format":"markdown", "source":format!("# {title}\n\nKiểm tra {mode}/{policy} không gửi evaluator.")}
                }).to_string()))?;
                saved.expect("save bot draft for routing check", 200, "version")?;
                version = num(&saved.json()["version"])?;
                let revision = capture_and_submit(
                    port,
                    &t2,
                    work,
                    version,
                    meta_version,
                    num(&state.json()["generation"])?,
                    "admin",
                )?;
                let case = wait_case_id(&s.admin_app, work, &revision)?;
                // Jobs and human cases commit with request-public. Even applied, failed and
                // rerouted jobs remain in the table. A dead worker cannot make this pass.
                if worker
                    .0
                    .as_mut()
                    .ok_or("missing worker")?
                    .try_wait()
                    .map_err(|e| e.to_string())?
                    .is_some()
                {
                    return Err("worker exited during routing checks".into());
                }
                assert_zero_bot_eval_jobs(&s.admin_app, &bot_id, &format!("{mode}/{policy}"))?;
                let claimed = claim(&flow, &case, 1)?;
                conclude(
                    &flow,
                    &case,
                    claimed,
                    "rejected",
                    "Đóng ca sau khi kiểm tra evaluator",
                )?
                .expect("admin rejects routing control case", 200, "rejected")?;
                println!(
                    "==> AC-03 {mode}/{policy}: queued for a human, 0 bot jobs or mock decisions"
                );
            }
            configure_review(&flow, &staff_headers, initial_mode, initial_policy)?;

            // AC-04: two active tokens race across controlled Vietnam midnight (Asia/Ho_Chi_Minh).
            let (_, t3, t3_expiry) = self.issue_token(&subject, "máy 1297 C")?;
            flow.secrets.push(t3.clone());
            midnight_race(
                &clock,
                port,
                &bot_id,
                (&t2, &t2_expiry),
                (&t3, &t3_expiry),
                &form_tag,
                &theme_tag,
            )?;
            clock.restore()?;

            // AC-05 API slice: Staff members list identifies bot and refuses Moderator grant.
            let members =
                flow.staff_call("GET", "/api/v1/staff/members?q=Bot", &staff_headers, None)?;
            members.expect("staff members lists bot", 200, &bot_id)?;
            let found_member = members.json()["items"]
                .as_array()
                .and_then(|arr| arr.iter().find(|m| m["principal_id"] == bot_id))
                .cloned()
                .ok_or("staff members missing bot")?;
            if found_member["account_kind"] != "bot" {
                return Err("staff members returned wrong kind".into());
            }
            flow.staff_call(
                "POST",
                &format!("/api/v1/staff/members/{bot_id}/moderator"),
                &staff_headers,
                Some(r#"{"reason":"Thử trao vai trò cho bot"}"#),
            )?
            .expect("refuse moderator role for bot", 409, "bot_role_forbidden")?;

            // Also confirm zero evaluator jobs across the entire bot lifecycle (including AC-04).
            assert_zero_bot_eval_jobs(&s.admin_app, &bot_id, "final")?;
            assert_zero_bot_notifications(
                &s.admin_app,
                &notifications.admin_notifications,
                &bot_id,
            )?;
            Ok(())
        })();

        // Stop all four processes cleanly even on failure.
        let worker_status = worker.terminate(Duration::from_secs(15));
        let app_status = app.terminate(Duration::from_secs(15));
        let identity_status = self.stop(identity);
        let notifications_status = notif_server.terminate(Duration::from_secs(15));
        check_lifecycle_logs(&self.dir, &flow.secrets, result)?;
        identity_status?;
        for (name, status) in [
            ("worker", worker_status?),
            ("app", app_status?),
            ("notifications", notifications_status?),
        ] {
            if !status.success() {
                return Err(format!(
                    "bot lifecycle {name} did not exit cleanly: {status}"
                ));
            }
        }
        println!(
            "==> #1297 bot lifecycle (4 real binaries): AC-01 gate/editorial/admin-escalation/label, AC-02 r1-withdraw-beside-r2/suspend/reinstate/rotate, AC-03 mock-non-vacuous + 0 bot evaluator jobs under ai/hybrid/paused, AC-04 two-token Vietnam midnight race/replay, AC-05 Staff bot refusal"
        );
        Ok(())
    }

    fn start_notifications_server(
        &self,
        notifications: &crate::notifications::Scratch<'_>,
        ingest: &Path,
        inbox: &Path,
        uid_text: &str,
    ) -> Result<Guard, String> {
        let log = std::fs::File::create(self.log("bot-lifecycle-notifications"))
            .map_err(|e| e.to_string())?;
        let child = Command::new(lifecycle::binary(self.scratch.root, "vink-notifications"))
            .arg("serve")
            .current_dir(self.scratch.root)
            .env_clear()
            .env("VINK_NOTIFICATIONS_DATABASE_URL", &notifications.runtime)
            .env("VINK_NOTIFICATIONS_INGEST_SOCKET", ingest)
            .env("VINK_NOTIFICATIONS_INBOX_SOCKET", inbox)
            .env("VINK_NOTIFICATIONS_RELAY_UID", uid_text)
            .env("VINK_NOTIFICATIONS_GATEWAY_UID", uid_text)
            .env("VINK_LOG_FORMAT", "text")
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .map_err(|e| format!("spawn vink-notifications: {e}"))?;
        let mut guard = Guard(Some(child));
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if let Some(Ok(Some(status))) = guard.0.as_mut().map(|c| c.try_wait()) {
                return Err(format!("vink-notifications exited early with {status}"));
            }
            if request(ingest, "GET", "/health/live", &[], b"")
                .is_ok_and(|(status, _)| status == 200)
                && request(inbox, "GET", "/health/live", &[], b"")
                    .is_ok_and(|(status, _)| status == 200)
            {
                return Ok(guard);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err("vink-notifications did not open both sockets within 15s".into())
    }

    fn start_lifecycle_worker(&self, ingest: &Path, uid_text: &str) -> Result<Guard, String> {
        let log =
            std::fs::File::create(self.log("bot-lifecycle-worker")).map_err(|e| e.to_string())?;
        let mut worker = Command::new(lifecycle::binary(self.scratch.root, "vink-worker"));
        crate::env::clear_capabilities(&mut worker);
        worker
            .current_dir(self.scratch.root)
            .env("DATABASE_URL", &self.scratch.app_runtime)
            .env("VINK_PROFILE", "local")
            .env("VINK_LOG_FORMAT", "text")
            .env("RUST_LOG", "info,sqlx=warn")
            .env("VINK_EVALUATOR", "mock")
            .env("VINK_MOCK_EVALUATION_SCENARIO", "approve")
            .env("VINK_WORKER_REPUTATION", "disabled")
            .env("VINK_NOTIFICATIONS_INGEST_SOCKET", ingest)
            .env("VINK_NOTIFICATIONS_SERVER_UID", uid_text)
            .stdout(Stdio::null())
            .stderr(log);
        worker
            .spawn()
            .map(|child| Guard(Some(child)))
            .map_err(|e| format!("spawn bot-lifecycle vink-worker: {e}"))
    }
}

fn member_control(
    flow: &Flow<'_>,
    member_cookie: &str,
    form_tag: &str,
    theme_tag: &str,
) -> Result<Uuid, String> {
    let member_work = Uuid::from_u128(0x018f3c2e_0000_7000_8000_00000000d298);
    let m_draft = flow.call(
                "POST",
                DRAFTS,
                Some(member_cookie),
                Some(&json!({
                    "work_id": member_work.to_string(),
                    "document": {"format": "markdown", "source": "# Bài đối chứng thành viên\n\nKiểm tra evaluator thật sự hoạt động."}
                }).to_string()),
            )?;
    m_draft.expect("member creates control draft", 201, "work_id")?;
    let m_v = num(&m_draft.json()["version"])?;
    let m_tags_meta = flow.call(
        "GET",
        &format!("{DRAFTS}/{member_work}/tags"),
        Some(member_cookie),
        None,
    )?;
    m_tags_meta.expect("member reads tags", 200, "version")?;
    let m_tags = flow.call(
        "PUT",
        &format!("{DRAFTS}/{member_work}/tags"),
        Some(member_cookie),
        Some(
            &json!({
                "expected_version": num(&m_tags_meta.json()["version"])?,
                "form": form_tag,
                "themes": [theme_tag]
            })
            .to_string(),
        ),
    )?;
    m_tags.expect("member sets tags", 200, "version")?;
    let m_snap = flow.call(
        "POST",
        &format!("{WORKS}/{member_work}/snapshots"),
        Some(member_cookie),
        Some(
            &json!({
                "command_key": uuid_key(),
                "expected_draft_version": m_v,
                "expected_metadata_version": num(&m_tags.json()["version"])?
            })
            .to_string(),
        ),
    )?;
    m_snap.expect("member captures snapshot", 201, "revision_id")?;
    let m_rev = m_snap.json()["revision_id"]
        .as_str()
        .ok_or("missing member revision")?
        .to_owned();
    flow.call(
        "POST",
        &format!("{WORKS}/{member_work}/publication/request-public"),
        Some(member_cookie),
        Some(
            &json!({
                "command_key": uuid_key(),
                "expected_generation": 1,
                "revision_id": m_rev
            })
            .to_string(),
        ),
    )?
    .expect("member submits control work", 200, "submitted")?;
    wait_member_mock_decision(&flow.run.scratch.admin_app, member_work, &m_rev)?;

    Ok(member_work)
}

fn uuid_key() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("bot-lifecycle-1297-{n}")
}

fn num(value: &Value) -> Result<i64, String> {
    value
        .as_i64()
        .ok_or_else(|| "expected an integer in the response".to_owned())
}

fn capture_and_submit(
    port: u16,
    token: &str,
    work: Uuid,
    draft_version: i64,
    metadata_version: i64,
    expected_generation: i64,
    review_level: &str,
) -> Result<String, String> {
    let snap = bot(
        port,
        token,
        "POST",
        &format!("{WORKS}/{work}/snapshots"),
        &[],
        Some(
            &json!({
                "command_key": uuid_key(),
                "expected_draft_version": draft_version,
                "expected_metadata_version": metadata_version
            })
            .to_string(),
        ),
    )?;
    snap.expect("bot captures snapshot", 201, "revision_id")?;
    let rev = snap.json()["revision_id"]
        .as_str()
        .ok_or("missing revision_id")?
        .to_owned();
    let submitted = bot(
        port,
        token,
        "POST",
        &format!("{WORKS}/{work}/publication/request-public"),
        &[],
        Some(
            &json!({
                "command_key": uuid_key(),
                "expected_generation": expected_generation,
                "revision_id": rev,
                "review_level": review_level
            })
            .to_string(),
        ),
    )?;
    submitted.expect("bot submits revision", 200, "submitted")?;
    let receipt = submitted.json();
    if receipt["revision_id"] != rev
        || receipt["outcome"] != "submitted"
        || receipt["replayed"] != false
        || !receipt["ticket_id"].is_null()
    {
        return Err("bot receipt must match the new revision without an evaluator ticket".into());
    }
    Ok(rev)
}

fn midnight_race(
    clock: &BotClock<'_>,
    port: u16,
    bot_id: &str,
    (t2, expiry_a): (&str, &str),
    (t3, expiry_b): (&str, &str),
    form_tag: &str,
    theme_tag: &str,
) -> Result<(), String> {
    clock.set("2027-01-10 16:59:00+00")?;
    check_context(port, t2, bot_id, expiry_a, 1, 0)?;
    check_context(port, t3, bot_id, expiry_b, 1, 0)?;

    let work_a = Uuid::from_u128(0x018f3c2e_0000_7000_8000_00000000d2a1);
    let work_b = Uuid::from_u128(0x018f3c2e_0000_7000_8000_00000000d2b2);
    let cmd_a = prepare_fresh_work(
        port,
        t2,
        work_a,
        "Tác phẩm A trước nửa đêm",
        form_tag,
        theme_tag,
    )?;
    let cmd_b = prepare_fresh_work(
        port,
        t3,
        work_b,
        "Tác phẩm B trước nửa đêm",
        form_tag,
        theme_tag,
    )?;
    let winner = race_and_replay(
        port,
        (t2, work_a, &cmd_a),
        (t3, work_b, &cmd_b),
        Some(("60", "2027-01-10T17:00:00Z")),
    )?;
    let (loser_token, loser_id, loser_cmd) = if winner == work_a {
        (t3, work_b, cmd_b)
    } else {
        (t2, work_a, cmd_a)
    };
    check_context(port, t2, bot_id, expiry_a, 0, 1)?;
    check_context(port, t3, bot_id, expiry_b, 0, 1)?;

    // Advance across Vietnam midnight (same UTC date: 2027-01-10).
    clock.set("2027-01-10 17:00:00+00")?;
    check_context(port, t2, bot_id, expiry_a, 1, 1)?;
    check_context(port, t3, bot_id, expiry_b, 1, 1)?;
    bot(
        port,
        loser_token,
        "POST",
        &format!("{WORKS}/{loser_id}/publication/request-public"),
        &[],
        Some(&loser_cmd.to_string()),
    )?
    .expect(
        "AC-04 submit succeeds after Vietnam midnight",
        200,
        "moderator",
    )?;
    check_context(port, t2, bot_id, expiry_a, 0, 2)?;
    check_context(port, t3, bot_id, expiry_b, 0, 2)?;
    Ok(())
}

fn create_tagged_draft(
    port: u16,
    token: &str,
    work: Uuid,
    title: &str,
    line: &str,
    form_tag: &str,
    theme_tag: &str,
) -> Result<(i64, i64), String> {
    let created = bot(
        port,
        token,
        "POST",
        DRAFTS,
        &[],
        Some(
            &json!({
                "work_id": work.to_string(),
                "document": {"format": "markdown", "source": format!("# {title}\n\n{line}")}
            })
            .to_string(),
        ),
    )?;
    created.expect("bot creates draft", 201, "work_id")?;
    let draft_version = num(&created.json()["version"])?;
    let tags_meta = bot(
        port,
        token,
        "GET",
        &format!("{DRAFTS}/{work}/tags"),
        &[],
        None,
    )?;
    tags_meta.expect("bot reads draft tags", 200, "version")?;
    let saved_tags = bot(
        port,
        token,
        "PUT",
        &format!("{DRAFTS}/{work}/tags"),
        &[],
        Some(
            &json!({
                "expected_version": num(&tags_meta.json()["version"])?,
                "form": form_tag,
                "themes": [theme_tag]
            })
            .to_string(),
        ),
    )?;
    saved_tags.expect("bot sets tags", 200, "version")?;
    let meta_version = num(&saved_tags.json()["version"])?;

    Ok((draft_version, meta_version))
}

fn prepare_fresh_work(
    port: u16,
    token: &str,
    work: Uuid,
    title: &str,
    form_tag: &str,
    theme_tag: &str,
) -> Result<Value, String> {
    let (draft, tags) = create_tagged_draft(
        port,
        token,
        work,
        title,
        "Nội dung kiểm hạn mức nửa đêm.",
        form_tag,
        theme_tag,
    )?;
    let snap = bot(
        port,
        token,
        "POST",
        &format!("{WORKS}/{work}/snapshots"),
        &[],
        Some(
            &json!({
                "command_key": uuid_key(),
                "expected_draft_version": draft,
                "expected_metadata_version": tags
            })
            .to_string(),
        ),
    )?;
    snap.expect("bot captures fresh snapshot", 201, "revision_id")?;
    Ok(json!({
        "command_key": uuid_key(),
        "expected_generation": 1,
        "revision_id": snap.json()["revision_id"],
        "review_level": "moderator"
    }))
}

fn sql_text(database: &str, query: &str) -> Result<String, String> {
    let url = database.to_owned();
    let statement = query.to_owned();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(async move {
            use sqlx::{AssertSqlSafe, Connection, PgConnection};
            let mut connection = PgConnection::connect(&url)
                .await
                .map_err(|e| format!("connect: {e}"))?;
            sqlx::query_scalar::<_, String>(AssertSqlSafe(statement))
                .fetch_optional(&mut connection)
                .await
                .map(|row| row.unwrap_or_default())
                .map_err(|e| e.to_string())
        })
}

fn wait_case_id(database: &str, work: Uuid, revision: &str) -> Result<String, String> {
    let revision = Uuid::parse_str(revision).map_err(|_| "invalid revision id")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let found = sql_text(
            database,
            &format!(
                "SELECT id::text FROM moderation_cases
                 WHERE work_id = '{work}' AND revision_id = '{revision}' AND state = 'queued'
                 ORDER BY created_at DESC LIMIT 1"
            ),
        )?;
        if !found.is_empty() {
            return Ok(found);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(format!(
        "timed out waiting for queued case for {work}/{revision}"
    ))
}

fn wait_member_mock_decision(database: &str, work: Uuid, revision: &str) -> Result<(), String> {
    let revision = Uuid::parse_str(revision).map_err(|_| "invalid member revision")?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        let found = sql(
            database,
            &format!(
                "SELECT count(*) FROM work_revision_decision_history h
                 JOIN work_evaluation_jobs j USING (work_id, revision_id)
                 WHERE h.work_id = '{work}' AND h.revision_id = '{revision}'
                   AND h.moderation = 'approved' AND h.evaluator_kind = 'ai_mock'
                   AND j.state = 'applied'"
            ),
        )?;
        if found > 0 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Err("member control work was not approved by mock worker".into())
}

fn assert_zero_bot_eval_jobs(database: &str, bot_id: &str, phase: &str) -> Result<(), String> {
    let jobs = sql(
        database,
        &format!(
            "SELECT count(*) FROM work_evaluation_jobs j
             JOIN works w ON w.id = j.work_id
             WHERE w.owner_id = '{bot_id}'"
        ),
    )?;
    let mock_decisions = sql(
        database,
        &format!(
            "SELECT count(*) FROM work_revision_decision_history h
             JOIN works w ON w.id = h.work_id
             WHERE w.owner_id = '{bot_id}' AND h.evaluator_kind = 'ai_mock'"
        ),
    )?;
    if jobs != 0 || mock_decisions != 0 {
        return Err(format!(
            "AC-03 failed under {phase}: bot has {jobs} evaluator jobs and {mock_decisions} ai_mock decisions"
        ));
    }
    Ok(())
}

fn assert_zero_bot_notifications(app_db: &str, notif_db: &str, bot_id: &str) -> Result<(), String> {
    let events = sql(
        app_db,
        &format!(
            "SELECT count(*) FROM notification_events WHERE envelope::jsonb -> 'recipients' ? '{bot_id}'"
        ),
    )?;
    let groups = sql(
        notif_db,
        &format!("SELECT count(*) FROM notification_groups WHERE recipient = '{bot_id}'"),
    )?;
    if events != 0 || groups != 0 {
        return Err(format!(
            "N6 violated: bot has {events} outbox events and {groups} notification groups"
        ));
    }
    Ok(())
}

fn review_state(flow: &Flow<'_>, headers: &[(&str, &str)]) -> Result<Value, String> {
    let reply = flow.staff_call("GET", AUTOMATION_STATE, headers, None)?;
    reply.expect("read automation state", 200, "version")?;
    Ok(reply.json())
}

fn configure_review(
    flow: &Flow<'_>,
    headers: &[(&str, &str)],
    mode: &str,
    policy: &str,
) -> Result<(), String> {
    let mut state = review_state(flow, headers)?;
    for (field, value) in [("mode", mode), ("work_review_policy", policy)] {
        if state[field] != value {
            let reply = flow.staff_call(
                "POST",
                AUTOMATION_MODE,
                headers,
                Some(
                    &json!({"expected_version":num(&state["version"])?, (field):value,
                    "reason":"Kiểm tra định tuyến bài bot #1297"})
                    .to_string(),
                ),
            )?;
            reply.expect("set automation state", 200, "version")?;
            state = reply.json();
        }
    }
    let current = review_state(flow, headers)?;
    let route = if mode == "paused" || policy == "human" {
        "human_queue"
    } else {
        "scripted_mock"
    };
    if current["mode"] != mode
        || current["work_review_policy"] != policy
        || current["work_routing"] != route
    {
        return Err(format!(
            "unexpected routing for {mode}/{policy}, expected {route}"
        ));
    }
    Ok(())
}

fn wait_member_delivery(
    app: &str,
    notifications: &str,
    member: &str,
    work: Uuid,
) -> Result<(), String> {
    let member = Uuid::parse_str(member).map_err(|_| "invalid member principal")?;
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if sql(
            app,
            &format!(
                "SELECT count(*) FROM notification_events e
            JOIN notification_deliveries d ON d.event_id = e.id
            WHERE e.event_type = 'work.moderation.decided' AND d.state = 'succeeded'
            AND e.envelope::jsonb -> 'recipients' ? '{member}'
            AND e.envelope::jsonb -> 'target' ->> 'work_id' = '{work}'"
            ),
        )? > 0
            && sql(
                notifications,
                &format!(
                    "SELECT count(*) FROM notification_groups
            WHERE recipient = '{member}' AND event_type = 'work.moderation.decided'
            AND target ->> 'work_id' = '{work}'"
                ),
            )? > 0
        {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Err("member decision did not pass through the notification relay within 60s".into())
}

struct BotClock<'a> {
    database: &'a str,
    original: Option<String>,
}

impl<'a> BotClock<'a> {
    fn new(database: &'a str) -> Result<Self, String> {
        let definition = sql_text(
            database,
            "SELECT pg_get_functiondef('bot_submission_now()'::regprocedure)",
        )?;
        if definition.is_empty() {
            return Err("missing scratch submission clock".into());
        }
        Ok(Self {
            database,
            original: Some(definition),
        })
    }

    fn set(&self, instant: &str) -> Result<(), String> {
        sql(
            self.database,
            &format!(
                "CREATE OR REPLACE FUNCTION bot_submission_now() RETURNS timestamptz
             LANGUAGE sql VOLATILE AS $$ SELECT '{instant}'::timestamptz $$"
            ),
        )?;
        Ok(())
    }

    fn restore(&mut self) -> Result<(), String> {
        if let Some(definition) = &self.original {
            sql(self.database, definition).map_err(|e| format!("restore scratch clock: {e}"))?;
            self.original = None;
        }
        Ok(())
    }
}

impl Drop for BotClock<'_> {
    fn drop(&mut self) {
        if self.restore().is_err() {
            eprintln!("failed to restore the scratch submission clock during cleanup");
        }
    }
}

fn check_lifecycle_logs(
    dir: &Path,
    secrets: &[String],
    result: Result<(), String>,
) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|ext| ext == "log") {
            let log = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            if secrets
                .iter()
                .any(|secret| !secret.is_empty() && log.contains(secret))
            {
                return Err("bot lifecycle log contains a credential, handle or code".into());
            }
        }
    }
    result.map_err(|error| {
        if secrets
            .iter()
            .any(|secret| !secret.is_empty() && error.contains(secret))
        {
            "bot lifecycle failed (sensitive diagnostic suppressed)".into()
        } else {
            crate::api_verify::redact_sensitive(&error)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_scenario_still_checks_logs_and_suppresses_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let secrets = vec!["opaque_fixture_handle".to_string()];
        let failure = || Err(format!("failure: {}", secrets[0]));
        let error = check_lifecycle_logs(dir.path(), &secrets, failure()).unwrap_err();
        assert!(error.contains("suppressed") && !error.contains(&secrets[0]));
        std::fs::write(dir.path().join("worker.log"), &secrets[0]).unwrap();
        for result in [Ok(()), failure()] {
            let error = check_lifecycle_logs(dir.path(), &secrets, result).unwrap_err();
            assert!(error.contains("log contains") && !error.contains(&secrets[0]));
        }
    }
}
