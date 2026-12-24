//! WR-08 (#1217): the Worker's reconciliation over a real directory, real loopback uploads and
//! disposable PostgreSQL. Waits pass on a test clock: `later` is handed to the job as its `now`.
use super::*;
use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command as Process;
use time::OffsetDateTime;
use tokio::sync::watch;
use vink_app::application::account::AccountDeletion;
use vink_app::persistence::image_reclaim::{self as rows, Claim, Holdings};
use vink_media::{LocalFsConfig, LocalFsStore};
use vink_worker::media_worker::{
    Action, Findings, Plan, Removed, Scope, Tally, Volume, audit, carry_out, plan,
};

const DAY: Option<time::Duration> = Some(time::Duration::hours(24));

/// A private directory of its own, removed with the test.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let base = std::fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("vink-1217-{}", Uuid::now_v7()));
        std::fs::create_dir(&base).unwrap();
        Self(base)
    }

    fn root(&self) -> PathBuf {
        self.0.join("media")
    }

    /// Every file of the store with its bytes.
    fn files(&self) -> BTreeSet<(PathBuf, Vec<u8>)> {
        let mut found = BTreeSet::new();
        let mut open = vec![self.root()];
        while let Some(directory) = open.pop() {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    open.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    found.insert((path, bytes));
                }
            }
        }
        found
    }

    fn staged(&self, name: &str, age: Duration) -> PathBuf {
        let path = self.root().join(".staging").join(name);
        let file = std::fs::File::create(&path).unwrap();
        file.set_modified(std::time::SystemTime::now() - age)
            .unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Files = Arc<LocalFsStore>;

/// The App host and the Worker's view of one directory.
struct Bench {
    host: Host<Shared>,
    volume: Volume,
    disk: Scratch,
    pool: PgPool,
}

/// `Arc<LocalFsStore>` as a store of its own, so the host and the Worker share one.
struct Shared(Files);

impl MediaStore for Shared {
    fn put_new(&self, key: &ObjectKey, bytes: &[u8]) -> Result<ObjectReceipt, StoreError> {
        self.0.put_new(key, bytes)
    }
    fn read(&self, key: &ObjectKey) -> Result<Vec<u8>, StoreError> {
        self.0.read(key)
    }
    fn size(&self, key: &ObjectKey) -> Result<u64, StoreError> {
        self.0.size(key)
    }
    fn delete(&self, key: &ObjectKey) -> Result<DeleteOutcome, StoreError> {
        self.0.delete(key)
    }
}

async fn bench(pool: &PgPool) -> Bench {
    let disk = Scratch::new();
    let files = Arc::new(LocalFsStore::open(LocalFsConfig::new(disk.root())).unwrap());
    let store = ScriptedStore {
        objects: Shared(files.clone()),
        refuse: AtomicUsize::default(),
        lose_answer: AtomicUsize::default(),
        pause_read: Default::default(),
        unreadable: AtomicUsize::default(),
        refuse_delete: AtomicUsize::default(),
        lose_delete: AtomicUsize::default(),
    };
    let host = host_on(pool, store, UploadLimits::TRIAL, None).await;
    let volume = Volume {
        objects: host.store.clone(),
        files,
    };
    Bench {
        host,
        volume,
        disk,
        pool: pool.clone(),
    }
}

fn later(hours: i64) -> OffsetDateTime {
    OffsetDateTime::now_utc() + time::Duration::hours(hours)
}

impl Bench {
    async fn look(&self, now: OffsetDateTime, wait: Option<time::Duration>) -> Plan {
        plan(&self.pool, &self.volume, now, wait, Scope::Pass, None)
            .await
            .unwrap()
    }

    async fn act(&self, plan: &Plan, now: OffsetDateTime, wait: Option<time::Duration>) -> Removed {
        let (_stop, stop) = watch::channel(false);
        carry_out(&self.pool, &self.volume, plan, now, wait, &stop)
            .await
            .unwrap()
    }

    async fn reclaim(&self, now: OffsetDateTime, wait: Option<time::Duration>) -> Removed {
        let plan = self.look(now, wait).await;
        self.act(&plan, now, wait).await
    }

    async fn holdings(&self) -> Holdings {
        rows::holdings(&self.pool, &UploadLimits::TRIAL)
            .await
            .unwrap()
    }

    async fn on_disk(&self, asset: &str) -> bool {
        let key = object_of(&self.pool, asset).await;
        self.volume.files.size(&key).is_ok()
    }

    /// Every row and link, to prove that a dry run or a refusal wrote nothing.
    async fn rows(&self) -> Value {
        sqlx::query_scalar(
            "SELECT jsonb_build_object(
                'images', (SELECT jsonb_agg(to_jsonb(i) ORDER BY i.id) FROM work_images i),
                'links', (SELECT jsonb_agg(to_jsonb(l) ORDER BY l.image_id)
                            FROM working_draft_images l))",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn state(&self, asset: &str) -> Option<String> {
        sqlx::query_scalar("SELECT state FROM work_images WHERE id = $1")
            .bind(Uuid::parse_str(asset).unwrap())
            .fetch_optional(&self.pool)
            .await
            .unwrap()
    }

    /// A reserved place whose client never came back.
    async fn abandoned(&self, key: &str) -> String {
        place(&self.host, &command(key, PNG, &corpus("upright.png"))).await
    }

    /// The bytes reached the disk, the answer did not reach the client.
    async fn unconfirmed(&self, key: &str) -> String {
        let bytes = corpus("upright.png");
        let asset = place(&self.host, &command(key, PNG, &bytes)).await;
        self.host.store.lose_answer.store(1, Ordering::SeqCst);
        let (status, _) = put(&self.host, &asset, PNG, Body::from(bytes)).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        asset
    }
}

fn uuid(asset: &str) -> Uuid {
    Uuid::parse_str(asset).unwrap()
}

fn due(plan: &Plan) -> BTreeSet<Uuid> {
    plan.steps.iter().map(|step| step.asset.as_uuid()).collect()
}

/// What an App older than #1216 could have captured: the source names the image, nothing links it.
async fn capture_naming(pool: &PgPool, source: &str) {
    sqlx::query(
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         VALUES ($1, $2, 'Mưa', $3, repeat('a', 64), $4)",
    )
    .bind(Uuid::now_v7())
    .bind(WORK)
    .bind(source_document(source))
    .bind(dev_seed::SAMPLE_AUTHOR)
    .execute(pool)
    .await
    .unwrap();
}

fn source_document(text: &str) -> Value {
    json!({"format": "markdown", "source": text})
}

// AC-01 and AC-03: every kind of leftover is told apart, and a dry run changes neither side.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn every_leftover_is_told_apart_and_a_dry_run_changes_nothing(pool: PgPool) {
    let bench = bench(&pool).await;
    let host = &bench.host;
    let linked = ready(host, OWNER, WORK, "anh-dang-dung-1").await;
    let sent = ready(host, OWNER, WORK, "anh-ban-da-gui1").await;
    let unused = ready(host, OWNER, WORK, "anh-khong-dung1").await;
    let lost = ready(host, OWNER, WORK, "anh-mat-tep-001").await;
    let changed = ready(host, OWNER, WORK, "anh-khac-byte-1").await;
    let text = format!(
        "# Mưa\n\nMưa\n\n{}\n\n{}\n\n{}",
        image("Một", &linked),
        image("Hai", &lost),
        image("Ba", &changed)
    );
    let (status, saved) = save_text(&host.app, 1, &text).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    // The sent image hides its ID behind an entity, as CommonMark allows.
    let hidden = image("Ảnh", &sent).replacen('-', "&#45;", 2);
    capture_naming(&pool, &format!("# Mưa\n\nMưa\n\n{hidden}")).await;
    // Spelled out in code, it is only text and protects nothing.
    capture_naming(&pool, &format!("# Mưa\n\n`{}`", image("mã", &unused))).await;

    let empty = bench.abandoned("anh-chua-gui-01").await;
    let written = bench.unconfirmed("anh-mat-ack-001").await;
    let conflict = bench.abandoned("anh-xung-dot-01").await;
    let taken = object_of(&pool, &conflict).await;
    bench.volume.files.put_new(&taken, b"khac").unwrap();
    let bytes = corpus("upright.png");
    let (status, body) = put(host, &conflict, PNG, Body::from(bytes)).await;
    assert_eq!((status.as_u16(), code(&body)), (409, "image_upload_closed"));
    let broken = corpus("upright.png")[..90].to_vec();
    let refused = place(host, &command("anh-hong-000001", PNG, &broken)).await;
    put(host, &refused, PNG, Body::from(broken)).await;
    let live = bench.abandoned("anh-dang-gui-01").await;
    sqlx::query(
        "UPDATE work_images SET lease_expires_at = now() + interval '9 days' WHERE id = $1",
    )
    .bind(uuid(&live))
    .execute(&pool)
    .await
    .unwrap();
    bench
        .volume
        .files
        .delete(&object_of(&pool, &lost).await)
        .unwrap();
    let object = object_of(&pool, &changed).await;
    let size = bench.volume.files.size(&object).unwrap() as usize;
    bench.volume.files.delete(&object).unwrap();
    bench.volume.files.put_new(&object, &vec![7; size]).unwrap();
    let hour = Duration::from_secs(3_600);
    bench.disk.staged("cu.part", 30 * hour);
    bench.disk.staged("dang-ghi.part", Duration::ZERO);

    let before = (bench.rows().await, bench.disk.files());
    let now = later(48);
    let stored = bench.volume.files.size(&object_of(&pool, &unused).await);
    let written_size = bench.volume.files.size(&object_of(&pool, &written).await);
    let expected = Findings {
        linked: 3,
        in_flight: 1,
        named: 1,
        receipts: 1,
        unfinished: Tally {
            waiting: 3,
            due: 0,
            bytes: written_size.unwrap() + 4,
        },
        unused: Tally {
            waiting: 1,
            due: 0,
            bytes: stored.unwrap(),
        },
        written_unconfirmed: 2,
        present: 4,
        missing: 1,
        staging: 1,
        ..Findings::default()
    };
    // Without an applied wait even two days later everything is only reported.
    let report = bench.look(now, None).await;
    assert_eq!(report.findings, expected);
    assert!(report.steps.is_empty());
    assert_eq!(report.missing.len(), 1);
    assert_eq!(report.missing[0].as_uuid(), uuid(&lost));

    // Only an audit reads the bytes, and finds the object of the right size and other content.
    let full = audit(&pool, &bench.volume, None).await.unwrap();
    assert_eq!((full.findings.present, full.findings.damaged), (3, 1));
    assert_eq!(full.damaged, BTreeSet::from([uuid(&changed)]));
    assert_eq!((full.unknown_objects, full.foreign_entries), (0, 0));
    assert!(!full.intact());

    // A store that cannot answer is neither present nor missing, and gives no permission.
    host.store.unreadable.store(usize::MAX, Ordering::SeqCst);
    let blind = bench.look(now, DAY).await;
    assert_eq!(
        (
            blind.findings.present,
            blind.findings.missing,
            blind.findings.unreadable
        ),
        (0, 0, 8)
    );
    assert_eq!(due(&blind), BTreeSet::from([uuid(&refused)]));
    let nothing = Removed {
        stopped: true,
        ..Removed::default()
    };
    assert_eq!(bench.act(&blind, now, DAY).await, nothing);
    host.store.unreadable.store(0, Ordering::SeqCst);

    // With a wait, the dry run names exactly what a removal then takes.
    let dry = bench.look(now, DAY).await;
    let gone = [&empty, &written, &conflict, &unused, &refused].map(|asset| uuid(asset));
    assert_eq!(due(&dry), BTreeSet::from(gone));
    assert_eq!((bench.rows().await, bench.disk.files()), before);

    let objects = [&written, &conflict, &unused];
    let mut kept = before.1.clone();
    for asset in objects {
        let key = object_of(&pool, asset).await;
        kept.retain(|(path, _)| !path.ends_with(key.as_str()));
    }
    kept.retain(|(path, _)| !path.ends_with("cu.part"));
    let removed = bench.act(&dry, now, DAY).await;
    let expected = Removed {
        images: 4,
        receipts: 1,
        staging: 1,
        ..Removed::default()
    };
    assert_eq!(removed, expected);
    assert_eq!(bench.disk.files(), kept);
    for asset in [&empty, &written, &conflict, &unused] {
        assert_eq!(bench.state(asset).await.as_deref(), Some("purged"));
    }
    assert_eq!(bench.state(&refused).await, None);
    for asset in [&linked, &sent, &lost, &changed] {
        assert_eq!(bench.state(asset).await.as_deref(), Some("ready"));
    }
    assert_eq!(bench.state(&live).await.as_deref(), Some("pending"));
}

// AC-02: the save and the removal of one image see each other in either order.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn linking_and_removing_exclude_each_other(pool: PgPool) {
    let bench = bench(&pool).await;
    let app = &bench.host.app;
    let first = ready(&bench.host, OWNER, WORK, "anh-tranh-don-1").await;
    let asset = vink_app::domain::ids::AssetId::from_uuid(uuid(&first));
    let now = later(48);
    let stale = bench.look(now, DAY).await;
    assert_eq!(due(&stale), BTreeSet::from([uuid(&first)]));

    // The save holds the image and waits for the draft: the Worker leaves it without waiting.
    let mut blocker = pool.begin().await.unwrap();
    let pid = backend_pid(&mut blocker).await;
    sqlx::query("SELECT 1 FROM working_drafts WHERE work_id = $1 FOR UPDATE")
        .bind(WORK)
        .execute(&mut *blocker)
        .await
        .unwrap();
    let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &first));
    let (saved, ()) = tokio::join!(save_text(app, 1, &text), async {
        wait_blocked_by(&pool, pid).await;
        assert_eq!(rows::claim(&pool, asset, now, DAY).await, Ok(Claim::Kept));
        blocker.commit().await.unwrap();
    });
    assert_eq!(saved.0, StatusCode::OK, "{}", saved.1);
    // The plan is older than the link. The App decides again and keeps the image.
    let removed = bench.act(&stale, now, DAY).await;
    assert_eq!((removed.images, removed.kept), (0, 1));
    assert!(bench.on_disk(&first).await);
    let answer = read(OWNER, &first).send(bench.host.address).await;
    assert_eq!(answer.status, StatusCode::OK);

    // The other order: once the removal is committed, no save links the image again.
    let second = ready(&bench.host, OWNER, WORK, "anh-tranh-don-2").await;
    assert_eq!(bench.reclaim(now, DAY).await.images, 1);
    let before = written(&pool).await;
    let both = format!("{text}\n\n{}", image("Hai", &second));
    let (status, body) = save_text(app, 2, &both).await;
    assert_eq!(
        (status.as_u16(), code(&body)),
        (422, "image_reference_unusable")
    );
    assert_eq!(written(&pool).await, before);

    // Undoing a removal from the text within the wait links the same image again.
    let (status, _) = save_text(app, 2, "# Mưa\n\nMưa").await;
    assert_eq!(status, StatusCode::OK);
    let soon = later(23);
    assert_eq!(bench.reclaim(soon, DAY).await, Removed::default());
    let (status, body) = save_text(app, 3, &text).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

// AC-02: free interleavings of one save and two workers end in one of two whole states.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn racing_saves_and_workers_never_leave_a_link_without_its_image(pool: PgPool) {
    let bench = bench(&pool).await;
    let now = later(48);
    let (mut version, mut kept, mut removed) = (1, 0, 0);
    for round in 0..24 {
        let asset = ready(&bench.host, OWNER, WORK, &format!("anh-dua-{round:08}")).await;
        let plans = (bench.look(now, DAY).await, bench.look(now, DAY).await);
        let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &asset));
        let (saved, first, second) = tokio::join!(
            async {
                tokio::time::sleep(Duration::from_micros(round * 400)).await;
                save_text(&bench.host.app, version, &text).await
            },
            bench.act(&plans.0, now, DAY),
            bench.act(&plans.1, now, DAY),
        );
        let on_disk = bench.on_disk(&asset).await;
        let state = bench.state(&asset).await;
        if saved.0 == StatusCode::OK {
            version += 1;
            kept += 1;
            assert!(on_disk);
            assert_eq!(state.as_deref(), Some("ready"));
            assert_eq!(links(&pool).await, [uuid(&asset)]);
            let (status, _) = save_text(&bench.host.app, version, "# Mưa\n\nMưa").await;
            assert_eq!(status, StatusCode::OK);
            version += 1;
        } else {
            removed += 1;
            assert_eq!(code(&saved.1), "image_reference_unusable");
            assert!(!on_disk);
            assert_eq!(state.as_deref(), Some("purged"));
        }
        // Counted by one worker only, whichever finished it. The previous round's image, if it
        // was unlinked again, is due as well.
        assert!(first.images + second.images <= 2, "{first:?} {second:?}");
    }
    assert_eq!(kept + removed, 24);
    let holdings = bench.holdings().await;
    let expected: (i64, i64) = sqlx::query_as(
        "SELECT count(*), coalesce(sum(bytes), 0)::bigint FROM work_images WHERE state = 'ready'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (holdings.ready_images as i64, holdings.ready_bytes as i64),
        expected
    );
}

// AC-02: a failure after each durable step leaves a record that a later pass finishes, and the
// author gets the space back exactly once.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_removal_interrupted_anywhere_is_finished_once(pool: PgPool) {
    let bench = bench(&pool).await;
    let store = bench.host.store.clone();
    let now = later(48);
    for (round, step) in ["refused", "answer_lost", "database_down"]
        .into_iter()
        .enumerate()
    {
        let asset = ready(&bench.host, OWNER, WORK, &format!("anh-dut-doan-{round}")).await;
        assert_eq!(bench.holdings().await.ready_images, 1);
        let plan = bench.look(now, DAY).await;
        assert_eq!(due(&plan), BTreeSet::from([uuid(&asset)]), "{step}");
        match step {
            "refused" => store.refuse_delete.store(1, Ordering::SeqCst),
            "answer_lost" => store.lose_delete.store(1, Ordering::SeqCst),
            _ => {
                sqlx::raw_sql(
                    "CREATE FUNCTION scripted() RETURNS trigger LANGUAGE plpgsql AS
                         $$ BEGIN RAISE EXCEPTION 'scripted'; END $$;
                     CREATE TRIGGER scripted BEFORE UPDATE ON work_images FOR EACH ROW
                         WHEN (NEW.state = 'purged') EXECUTE FUNCTION scripted();",
                )
                .execute(&pool)
                .await
                .unwrap();
            }
        }
        let (_stop, stop) = watch::channel(false);
        let outcome = carry_out(&pool, &bench.volume, &plan, now, DAY, &stop).await;
        if step == "database_down" {
            assert!(outcome.is_err());
            sqlx::raw_sql("DROP TRIGGER scripted ON work_images; DROP FUNCTION scripted();")
                .execute(&pool)
                .await
                .unwrap();
        } else {
            let outcome = outcome.unwrap();
            assert_eq!((outcome.images, outcome.store_errors), (0, 1), "{step}");
        }
        assert_eq!(bench.state(&asset).await.as_deref(), Some("purging"));
        assert_eq!(bench.on_disk(&asset).await, step == "refused", "{step}");
        // The space is free as soon as the removal is decided, and stays free by the same amount.
        let freed = Holdings::default();
        assert_eq!(bench.holdings().await, freed);
        let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &asset));
        let (status, _) = save_text(&bench.host.app, 1, &text).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        // The old command is closed for good; the client takes a new one.
        let bytes = corpus("upright.png");
        let retry = command(&format!("anh-dut-doan-{round}"), PNG, &bytes);
        let (status, body) = reserve(&bench.host, &retry).await;
        assert_eq!((status.as_u16(), code(&body)), (409, "image_upload_closed"));

        // Two workers resume it together, without any applied wait: it was already decided.
        let plans = (bench.look(now, None).await, bench.look(now, None).await);
        assert_eq!(plans.0.findings.interrupted, 1);
        assert!(plans.0.steps.iter().all(|s| s.action == Action::Resume));
        let (first, second) = tokio::join!(
            bench.act(&plans.0, now, None),
            bench.act(&plans.1, now, None)
        );
        assert_eq!(first.images + second.images, 1, "{step}");
        assert!(!bench.on_disk(&asset).await);
        assert_eq!(bench.state(&asset).await.as_deref(), Some("purged"));
        assert_eq!(bench.holdings().await, freed);
        assert_eq!(bench.reclaim(now, None).await, Removed::default());
    }

    // A write that outlived every margin is caught before its last record goes.
    let late = object_of(&pool, &bench.unconfirmed("anh-ghi-muon-01").await).await;
    assert_eq!(bench.reclaim(now, DAY).await.images, 1);
    bench.volume.files.put_new(&late, b"muon").unwrap();
    let removed = bench.reclaim(later(80), DAY).await;
    assert_eq!((removed.receipts, removed.late_objects), (4, 1));
    assert!(bench.volume.files.inventory().unwrap().objects.is_empty());
    assert!(states(&pool).await.is_empty());

    // A stop signal ends the pass between two images.
    ready(&bench.host, OWNER, WORK, "anh-dung-lai-01").await;
    let plan = bench.look(now, DAY).await;
    let (_stop, stop) = watch::channel(true);
    let stopped = carry_out(&pool, &bench.volume, &plan, now, DAY, &stop).await;
    assert!(stopped.unwrap().stopped);
    assert_eq!(states(&pool).await, ["ready"]);
}

// AC-03: an ended work keeps its images (O-08 is open); an erased account keeps none (DEL-04).
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn an_ended_work_waits_for_its_decision_and_an_erased_account_does_not(pool: PgPool) {
    let bench = bench(&pool).await;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let ended = create_test_draft(&vink, author()).await.unwrap().work_id;
    let ended = ended.as_uuid();
    let kept = ready(&bench.host, OWNER, ended, "anh-bai-da-xoa1").await;
    let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &kept));
    let saved = save_as(&bench.host.app, OWNER, ended, 1, &text).await;
    assert_eq!(saved.0, StatusCode::OK);
    let state = format!("/api/v1/works/{ended}/publication/state");
    let (_, _, body) = call(&bench.host.app, "GET", &state, OWNER, None, None).await;
    let generation = serde_json::from_str::<Value>(&body).unwrap()["generation"].clone();
    let (status, _, body) = call(
        &bench.host.app,
        "POST",
        &format!("/api/v1/works/{ended}/delete"),
        OWNER,
        Some(ORIGIN),
        Some(
            json!({"command_key": "xoa-bai-doi-soat", "expected_generation": generation,
            "draft_version": 2}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Even without its link (a later O-08 job may erase the draft first), it is not ours to take.
    sqlx::query("DELETE FROM working_draft_images")
        .execute(&pool)
        .await
        .unwrap();
    let years = later(24 * 4_000);
    let plan = bench.look(years, DAY).await;
    assert_eq!((plan.findings.ended_work, plan.steps.len()), (1, 0));
    assert_eq!(bench.act(&plan, years, DAY).await, Removed::default());
    assert!(bench.on_disk(&kept).await);

    let used = ready(&bench.host, OWNER, WORK, "anh-tai-khoan-1").await;
    let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &used));
    assert_eq!(save_text(&bench.host.app, 1, &text).await.0, StatusCode::OK);
    let half = bench.unconfirmed("anh-tai-khoan-2").await;
    let other = ready_of_other(&bench, &vink).await;
    let deletion = AccountDeletion {
        account_id: Uuid::new_v4(),
        operation_id: Uuid::new_v4(),
        accepted_at: OffsetDateTime::now_utc().replace_nanosecond(0).unwrap(),
    };
    sqlx::query(
        "INSERT INTO principal_bindings (principal_id, authority, subject_id)
         VALUES ($1, 'vink-identity', $2)",
    )
    .bind(dev_seed::SAMPLE_AUTHOR)
    .bind(deletion.account_id.to_string())
    .execute(&pool)
    .await
    .unwrap();
    let store = PgStore::new(pool.clone());
    store.apply_account_deletion(deletion).await.unwrap();
    // Fenced but not erased yet: the texts still exist, so do their images.
    let now = later(2);
    assert!(bench.look(now, None).await.steps.is_empty());
    store.purge_account_deletion(deletion).await.unwrap();

    let plan = bench.look(now, None).await;
    let owned = [&kept, &used, &half].map(|asset| uuid(asset));
    assert_eq!(due(&plan), BTreeSet::from(owned));
    assert_eq!(plan.findings.erased.due, 3);
    assert_eq!(bench.act(&plan, now, None).await.images, 3);
    let inventory = bench.volume.files.inventory().unwrap();
    assert_eq!(inventory.objects, [object_of(&pool, &other).await]);
    // Their receipts, the last trace of the uploads, follow after the technical margin.
    assert_eq!(bench.reclaim(later(4), None).await.receipts, 3);
    assert_eq!(states(&pool).await, ["ready"]);
}

async fn ready_of_other(bench: &Bench, vink: &Vink<PgStore>) -> String {
    let actor = OTHER.map(PrincipalId::from_uuid);
    let draft = create_test_draft(vink, actor).await.unwrap();
    let work = draft.work_id.as_uuid();
    ready(&bench.host, OTHER, work, "anh-nguoi-khac1").await
}

// AC-04: closing intake and cleaning up leave valid images readable, and neither a wrong volume
// nor a restored database makes the Worker remove what it cannot vouch for.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn a_wrong_volume_or_a_restore_removes_nothing_and_is_reported(pool: PgPool) {
    let bench = bench(&pool).await;
    let used = ready(&bench.host, OWNER, WORK, "anh-con-doc-001").await;
    let unused = ready(&bench.host, OWNER, WORK, "anh-bo-di-00001").await;
    let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &used));
    assert_eq!(save_text(&bench.host.app, 1, &text).await.0, StatusCode::OK);
    let now = later(48);

    // An empty directory in place of the volume: everything looks missing, so nothing is due.
    let empty = Scratch::new();
    let files = Arc::new(LocalFsStore::open(LocalFsConfig::new(empty.root())).unwrap());
    let wrong = Volume {
        objects: files.clone(),
        files,
    };
    let before = bench.rows().await;
    let (_stop, stop) = watch::channel(false);
    let blind = plan(&pool, &wrong, now, DAY, Scope::Pass, None)
        .await
        .unwrap();
    assert!(blind.findings.wrong_volume());
    assert_eq!((blind.findings.missing, blind.steps.len()), (2, 1));
    let removed = carry_out(&pool, &wrong, &blind, now, DAY, &stop).await;
    assert!(removed.unwrap().stopped);
    assert_eq!(bench.rows().await, before);

    // Intake is closed, the unused image goes, the used one is still served.
    assert_eq!(bench.reclaim(now, DAY).await.images, 1);
    assert!(!bench.on_disk(&unused).await);
    let reads = Some(ImageFiles::new(bench.host.store.clone()));
    let (address, server) = listen(app_with(&pool, None, reads)).await;
    let answer = read(OWNER, &used).send(address).await;
    assert_eq!(answer.status, StatusCode::OK);
    let new = command("anh-sau-khi-tat", PNG, &corpus("upright.png"));
    let (status, _) = reserve_as(address, OWNER, WORK, &new).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The volume is older than the database: the file is reported, and putting it back is enough.
    let object = object_of(&pool, &used).await;
    let backup = bench.volume.files.read(&object).unwrap();
    bench.volume.files.delete(&object).unwrap();
    // The database is older than the volume: an object that no row names.
    let orphan = ObjectKey::generate();
    bench.volume.files.put_new(&orphan, b"sau ban sao").unwrap();
    let (code, report) = media_audit(&pool, &bench.disk).await;
    assert_eq!(code, Some(1), "{report}");
    assert_eq!(report["missing"], json!([used]));
    assert_eq!(report["unknown_objects"], 1);
    assert!(!report.to_string().contains(object.as_str()));
    read(OWNER, &used)
        .send(address)
        .await
        .refused(500, "internal");
    bench.volume.files.put_new(&object, &backup).unwrap();
    let (code, report) = media_audit(&pool, &bench.disk).await;
    assert_eq!((code, &report["missing"]), (Some(0), &json!([])));
    assert_eq!(read(OWNER, &used).send(address).await.body, backup);
    // Reconciliation never touches an object it has no row for.
    bench.reclaim(later(24 * 400), DAY).await;
    assert_eq!(bench.volume.files.read(&orphan).unwrap(), b"sau ban sao");
    server.abort();

    // An unmounted volume is an error of its own, not a report full of missing images.
    std::fs::rename(bench.disk.root(), bench.disk.0.join("away")).unwrap();
    std::fs::create_dir(bench.disk.root()).unwrap();
    let private = std::fs::Permissions::from_mode(0o700);
    std::fs::set_permissions(bench.disk.root(), private).unwrap();
    let (code, report) = media_audit(&pool, &bench.disk).await;
    assert_eq!((code, report), (Some(2), Value::Null));
    assert_eq!(std::fs::read_dir(bench.disk.root()).unwrap().count(), 0);
}

/// The operator's command in its own process, with the restore fence of the test database closed.
async fn media_audit(pool: &PgPool, disk: &Scratch) -> (Option<i32>, Value) {
    let url = outbox::database_url(pool);
    let (root, site) = (disk.root(), disk.0.join("site"));
    let output = tokio::task::spawn_blocking(move || {
        Process::new(crate::worker_binary())
            .arg("media-audit")
            .env_clear()
            .env("DATABASE_URL", url)
            .env("VINK_PROFILE", "local")
            .env("VINK_MEDIA_ROOT", root)
            .env("VINK_SITE_ROOT", site)
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    let report = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    (output.status.code(), report)
}

/// #1215 left this to #1217: a refused upload holds no quota, but it costs a decode and a row.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn refused_uploads_are_bounded_within_one_lease(pool: PgPool) {
    let limits = UploadLimits {
        owner_refused: 2,
        ..UploadLimits::TRIAL
    };
    let host = host_with(&pool, limits, None).await;
    let broken = corpus("upright.png")[..90].to_vec();
    let attempt = |key: &'static str| command(key, PNG, &broken);
    for key in ["anh-hong-000001", "anh-hong-000002"] {
        let asset = place(&host, &attempt(key)).await;
        put(&host, &asset, PNG, Body::from(broken.clone())).await;
    }
    let (status, body) = reserve(&host, &attempt("anh-hong-000003")).await;
    assert_eq!((status.as_u16(), code(&body)), (503, "image_upload_busy"));
    // A settled command still repeats its own answer.
    let (status, _) = reserve(&host, &attempt("anh-hong-000001")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(states(&pool).await.len(), 2);
    sqlx::query("UPDATE work_images SET settled_at = settled_at - interval '16 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    place(&host, &attempt("anh-hong-000003")).await;
}

// The last guard is PostgreSQL itself: no path skips a step or reclaims a linked image.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn the_schema_refuses_every_shortcut(pool: PgPool) {
    let bench = bench(&pool).await;
    let asset = ready(&bench.host, OWNER, WORK, "anh-duong-tat-1").await;
    let text = format!("# Mưa\n\nMưa\n\n{}", image("Ảnh", &asset));
    assert_eq!(save_text(&bench.host.app, 1, &text).await.0, StatusCode::OK);
    let set = async |state: &str, facts: &str| {
        let sql = format!(
            "UPDATE work_images SET state = '{state}', reclaimed_at = now(){facts} WHERE id = $1"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(uuid(&asset))
            .execute(&pool)
            .await
            .map_err(|error| error.as_database_error().unwrap().message().to_owned())
    };
    let cleared = ", mime = NULL, bytes = NULL, width = NULL, height = NULL, sha256 = NULL";
    let refused = set("purging", cleared).await.unwrap_err();
    assert_eq!(refused, "a linked work image cannot be reclaimed");
    sqlx::query("DELETE FROM working_draft_images")
        .execute(&pool)
        .await
        .unwrap();
    let immutable = "work image facts are immutable";
    assert_eq!(set("purged", cleared).await.unwrap_err(), immutable);
    // The facts go with the state.
    assert!(set("purging", "").await.is_err());
    set("purging", cleared).await.unwrap();
    for state in ["ready", "failed", "pending", "rejected"] {
        assert!(set(state, "").await.is_err(), "{state}");
    }
    set("purged", "").await.unwrap();
    assert_eq!(set("purging", "").await.unwrap_err(), immutable);
}
