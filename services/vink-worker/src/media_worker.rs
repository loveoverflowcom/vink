//! Reconciliation of private images with their store (WR-08, #1217).
//!
//! One pass has two halves. [`plan`] walks the image rows in bounded pages, looks each object up
//! and decides what every row still protects. It writes nothing: a dry run is this half alone.
//! [`carry_out`] then removes what is due, one image at a time: the App re-checks and commits the
//! removal under the image's lock, the object is deleted, the row is closed. Any step may be
//! repeated after a crash or by a second worker.
//!
//! `VINK_WORKER_MEDIA` selects `report` (default), `reclaim` or `disabled`. Even `reclaim` removes
//! temporary data only after `VINK_WORKER_MEDIA_TEMPORARY_HOURS`, which has no default: until an
//! operator applies a wait, that data is only reported. Images of an erased account (DEL-08) need
//! no wait. A store that cannot answer never counts as a missing file, and a pass that finds no
//! recorded image at all removes nothing: it is probably looking at the wrong volume.
//!
//! Logs and reports carry counts, sizes and image IDs, never a storage key, a path or a text.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use sqlx::postgres::PgPool;
use time::OffsetDateTime;
use tokio::sync::watch;
use uuid::Uuid;
use vink_media::{
    ContentDigest, DeleteOutcome, LocalFsConfig, LocalFsStore, MediaStore, ObjectKey, StoreError,
};

use crate::application::ports;
use crate::domain::ids::AssetId;
use crate::domain::image_reclaim::{
    ImageRecord, Kept, RowState, Temporary, Verdict, WRITER_MARGIN, decide,
};
use crate::domain::work_image::UploadLimits;
use crate::persistence::image_reclaim::{self as rows, Claim, Holdings};

const INTERVAL: Duration = Duration::from_secs(15 * 60);
/// Rows read per statement, and per pass. The next pass continues where this one ended.
const PAGE_ROWS: i64 = 200;
const PASS_ROWS: usize = 5_000;
/// Store errors in a row that end a pass: the store is down, not one object.
const STORE_ERRORS: u32 = 5;
/// Space or inodes in use, in percent, from which every pass warns.
const VOLUME_WARNING: u8 = 85;
/// Object keys compared with the database per statement.
const INVENTORY_BATCH: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Disabled,
    Report,
    Reclaim,
}

#[derive(Clone)]
pub struct MediaSettings {
    pub mode: Mode,
    /// The applied wait of temporary data. `None` reports it and never removes it.
    pub temporary: Option<time::Duration>,
    /// The private store of the App. Without one there is nothing to reconcile.
    store: Option<LocalFsConfig>,
}

impl MediaSettings {
    pub fn from_lookup(
        media_root: Option<&Path>,
        site_root: &Path,
        get: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let mode = match get("VINK_WORKER_MEDIA").as_deref().map(str::trim) {
            None | Some("" | "report") => Mode::Report,
            Some("reclaim") if media_root.is_none() => {
                return Err("VINK_WORKER_MEDIA: `reclaim` needs VINK_MEDIA_ROOT".into());
            }
            Some("reclaim") => Mode::Reclaim,
            Some("disabled") => Mode::Disabled,
            Some(other) => {
                return Err(format!(
                    "VINK_WORKER_MEDIA: expected `report`, `reclaim` or `disabled`, got `{other}`"
                ));
            }
        };
        let temporary = match get("VINK_WORKER_MEDIA_TEMPORARY_HOURS")
            .as_deref()
            .map(str::trim)
        {
            None | Some("") => None,
            Some(raw) => Some(
                raw.parse::<u16>()
                    .ok()
                    .filter(|hours| (1..=8_760).contains(hours))
                    .map(|hours| time::Duration::hours(i64::from(hours)))
                    .ok_or("VINK_WORKER_MEDIA_TEMPORARY_HOURS: expected 1..=8760 whole hours")?,
            ),
        };
        let site_root: PathBuf = std::path::absolute(site_root)
            .map_err(|error| format!("VINK_SITE_ROOT cannot be resolved: {error}"))?;
        Ok(Self {
            mode,
            temporary,
            store: media_root.map(|root| LocalFsConfig::new(root).with_forbidden_prefix(site_root)),
        })
    }

    pub fn status(&self) -> &'static str {
        match self.mode {
            _ if self.store.is_none() => "no_store",
            Mode::Disabled => "disabled",
            Mode::Report => "report",
            Mode::Reclaim => "reclaim",
        }
    }
}

/// The store twice: as objects, and as the directory whose upkeep only a local volume needs.
#[derive(Clone)]
pub struct Volume {
    pub objects: Arc<dyn MediaStore>,
    pub files: Arc<LocalFsStore>,
}

impl Volume {
    /// Never creates a store: a volume that is not mounted must fail here.
    fn open(config: LocalFsConfig) -> Result<Self, StoreError> {
        let files = Arc::new(LocalFsStore::open_existing(config)?);
        Ok(Self {
            objects: files.clone(),
            files,
        })
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Self) -> T + Send + 'static,
    ) -> Result<T, PassError> {
        let volume = self.clone();
        tokio::task::spawn_blocking(move || work(&volume))
            .await
            .map_err(|_| PassError::Store("task_failed"))
    }
}

/// Why a pass ended early. Nothing about an object leaves with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassError {
    Database,
    /// The database holds a value this binary does not understand.
    Integrity,
    Store(&'static str),
}

impl std::fmt::Display for PassError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database => f.write_str("database unavailable"),
            Self::Integrity => f.write_str("unexpected stored value"),
            Self::Store(reason) => write!(f, "media store: {reason}"),
        }
    }
}

impl From<ports::StoreError> for PassError {
    fn from(error: ports::StoreError) -> Self {
        match error {
            ports::StoreError::Integrity(_) => Self::Integrity,
            _ => Self::Database,
        }
    }
}

impl From<StoreError> for PassError {
    fn from(error: StoreError) -> Self {
        Self::Store(match error {
            StoreError::AlreadyExists { .. } => "already_exists",
            StoreError::NotFound { .. } => "not_found",
            StoreError::UnsafePath { .. } => "unsafe_path",
            StoreError::QuotaOrNoSpace { .. } => "no_space",
            StoreError::Unavailable { .. } => "unavailable",
        })
    }
}

/// How much of the table and of each object one plan reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// At most [`PASS_ROWS`] rows; objects are found by size.
    Pass,
    /// Every row, and every ready object is read and compared with its digest.
    Audit,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    /// Its wait is not over, or nobody applied one.
    pub waiting: u64,
    pub due: u64,
    pub bytes: u64,
}

/// What a plan found. Every row is counted once among the first eight.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Findings {
    pub linked: u64,
    pub in_flight: u64,
    /// Unlinked, but still named by the draft or by a captured revision.
    pub named: u64,
    /// Kept for O-08: the author or a moderator ended the work.
    pub ended_work: u64,
    pub receipts: u64,
    pub unfinished: Tally,
    pub unused: Tally,
    pub erased: Tally,
    /// Removals an earlier pass committed but did not finish.
    pub interrupted: u64,
    /// Receipts that are no longer needed.
    pub expired_receipts: u64,
    /// Unfinished uploads whose bytes did reach the store: only their answer was lost.
    pub written_unconfirmed: u64,
    /// Ready images whose recorded object was found, is absent, or is another object.
    pub present: u64,
    pub missing: u64,
    pub damaged: u64,
    /// Objects the store could not answer for. They are neither present nor missing.
    pub unreadable: u64,
    /// Files of writes that never published an object.
    pub staging: u64,
}

impl Findings {
    /// The rows name ready images and the store holds none of them.
    pub fn wrong_volume(&self) -> bool {
        self.present == 0 && self.missing + self.unreadable > 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Commit the removal, delete the object, close the row.
    Remove,
    /// The removal is committed: delete the object, close the row.
    Resume,
    /// Delete the object once more, then the row.
    Forget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub asset: AssetId,
    object: ObjectKey,
    pub action: Action,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub findings: Findings,
    pub steps: Vec<Step>,
    pub missing: Vec<AssetId>,
    pub damaged: Vec<AssetId>,
    /// Where the next pass continues; `None` starts over.
    pub next: Option<Uuid>,
}

enum Object {
    Found(u64),
    Other,
    Absent,
    Unreadable,
}

fn look_up(store: &dyn MediaStore, row: &ImageRecord, scope: Scope) -> Object {
    let key = ObjectKey::from_uuid(row.object);
    let found = match (row.stored, scope) {
        (Some((_, digest)), Scope::Audit) => store.read(&key).map(|bytes| {
            let same = ContentDigest::of_bytes(&bytes).as_bytes() == &digest.0;
            (bytes.len() as u64, same)
        }),
        (Some((recorded, _)), Scope::Pass) => store.size(&key).map(|size| (size, size == recorded)),
        (None, _) => store.size(&key).map(|size| (size, true)),
    };
    match found {
        Ok((size, true)) => Object::Found(size),
        Ok(_) => Object::Other,
        Err(StoreError::NotFound { .. }) => Object::Absent,
        Err(_) => Object::Unreadable,
    }
}

impl Plan {
    fn add(&mut self, row: &ImageRecord, verdict: Verdict, object: Option<Object>) {
        let found = &mut self.findings;
        let mut unreadable = false;
        let mut size = row.stored.map_or(0, |(bytes, _)| bytes);
        let ready = matches!(row.state, RowState::Ready { .. });
        match object {
            Some(Object::Found(_)) if ready => found.present += 1,
            Some(Object::Found(bytes)) => {
                found.written_unconfirmed += 1;
                size = bytes;
            }
            Some(Object::Other) => {
                found.damaged += 1;
                self.damaged.push(row.asset);
            }
            Some(Object::Absent) if ready => {
                found.missing += 1;
                self.missing.push(row.asset);
            }
            Some(Object::Unreadable) => {
                found.unreadable += 1;
                unreadable = true;
            }
            Some(Object::Absent) | None => {}
        }
        let tally = |found: &mut Findings, kind, due: bool| {
            let tally = match kind {
                Temporary::Unfinished => &mut found.unfinished,
                Temporary::Unused => &mut found.unused,
                Temporary::Erased => &mut found.erased,
            };
            if due {
                tally.due += 1;
            } else {
                tally.waiting += 1;
            }
            tally.bytes += size;
        };
        let action = match verdict {
            Verdict::Keep(kept) => {
                *match kept {
                    Kept::InFlight => &mut found.in_flight,
                    Kept::Linked => &mut found.linked,
                    Kept::Named => &mut found.named,
                    Kept::EndedWork => &mut found.ended_work,
                    Kept::Receipt => &mut found.receipts,
                } += 1;
                return;
            }
            Verdict::Wait(kind) => return tally(found, kind, false),
            Verdict::Remove(kind) => {
                tally(found, kind, true);
                Action::Remove
            }
            Verdict::Resume => {
                found.interrupted += 1;
                Action::Resume
            }
            Verdict::Forget => {
                found.expired_receipts += 1;
                Action::Forget
            }
        };
        if !unreadable {
            self.steps.push(Step {
                asset: row.asset,
                object: ObjectKey::from_uuid(row.object),
                action,
            });
        }
    }
}

/// The wait applied to files in staging. No row can vouch for them, so a file younger than any
/// possible write is never even reported.
fn staging_age(temporary: Option<time::Duration>) -> Duration {
    temporary
        .map_or(WRITER_MARGIN, |wait| wait.max(WRITER_MARGIN))
        .unsigned_abs()
}

/// Reads rows after `after` and their objects, and decides. Writes nothing.
pub async fn plan(
    pool: &PgPool,
    volume: &Volume,
    now: OffsetDateTime,
    temporary: Option<time::Duration>,
    scope: Scope,
    after: Option<Uuid>,
) -> Result<Plan, PassError> {
    let mut plan = Plan {
        next: after,
        ..Plan::default()
    };
    let mut read = 0;
    loop {
        let page = rows::page(pool, plan.next, PAGE_ROWS).await?;
        let last = page.last().map(|row| row.asset.as_uuid());
        let full = page.len() == PAGE_ROWS as usize;
        read += page.len();
        let looked_up = volume
            .run(move |volume| {
                page.into_iter()
                    .map(|row| {
                        let verdict = decide(&row, now, temporary);
                        let relevant = match row.state {
                            RowState::Ready { .. } => true,
                            RowState::Pending { .. } | RowState::Failed { .. } => {
                                matches!(verdict, Verdict::Wait(_) | Verdict::Remove(_))
                            }
                            _ => false,
                        };
                        let object = relevant.then(|| look_up(&*volume.objects, &row, scope));
                        (row, verdict, object)
                    })
                    .collect::<Vec<_>>()
            })
            .await?;
        let absent: Vec<Uuid> = looked_up
            .iter()
            .filter(|(row, _, object)| {
                matches!(row.state, RowState::Ready { .. })
                    && matches!(object, Some(Object::Absent))
            })
            .map(|(row, ..)| row.asset.as_uuid())
            .collect();
        let missing = if absent.is_empty() {
            Vec::new()
        } else {
            rows::still_ready(pool, &absent).await?
        };
        for (row, verdict, object) in looked_up {
            // Removed by another worker since the page was read: its next pass sees the new state.
            let id = row.asset.as_uuid();
            if absent.contains(&id) && !missing.contains(&id) {
                continue;
            }
            plan.add(&row, verdict, object);
        }
        plan.next = last.filter(|_| full);
        if !full || (scope == Scope::Pass && read >= PASS_ROWS) {
            break;
        }
    }
    let age = staging_age(temporary);
    plan.findings.staging = volume
        .run(move |volume| volume.files.count_staging_older_than(age))
        .await?? as u64;
    Ok(plan)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Removed {
    /// Images whose object is confirmed gone.
    pub images: u64,
    pub receipts: u64,
    pub staging: u64,
    /// Steps the App refused because the image changed after the plan.
    pub kept: u64,
    /// Objects that appeared under a removed image: a write that outlived its lease.
    pub late_objects: u64,
    pub store_errors: u64,
    /// The rest waits for the next pass: a stop signal or a store that keeps failing.
    pub stopped: bool,
}

/// Removes what a plan found due. Call it only with a plan of the same volume.
pub async fn carry_out(
    pool: &PgPool,
    volume: &Volume,
    plan: &Plan,
    now: OffsetDateTime,
    temporary: Option<time::Duration>,
    stop: &watch::Receiver<bool>,
) -> Result<Removed, PassError> {
    let mut removed = Removed::default();
    if plan.findings.wrong_volume() {
        removed.stopped = true;
        return Ok(removed);
    }
    let mut failing = 0;
    for step in &plan.steps {
        if *stop.borrow() || failing >= STORE_ERRORS {
            removed.stopped = true;
            return Ok(removed);
        }
        if step.action == Action::Remove
            && rows::claim(pool, step.asset, now, temporary).await? == Claim::Kept
        {
            removed.kept += 1;
            continue;
        }
        let object = step.object;
        let deleted = volume
            .run(move |volume| volume.objects.delete(&object))
            .await?;
        match (deleted, step.action) {
            (Err(error), _) => {
                // The row stays `purging` (or keeps its receipt), so a later pass tries again.
                tracing::warn!(reason = %PassError::from(error), "an image object was not deleted");
                removed.store_errors += 1;
                failing += 1;
                continue;
            }
            (Ok(outcome), Action::Forget) => {
                removed.late_objects += u64::from(outcome == DeleteOutcome::Deleted);
                removed.receipts += u64::from(rows::forget(pool, step.asset).await?);
            }
            (Ok(_), Action::Remove | Action::Resume) => {
                removed.images += u64::from(rows::finish(pool, step.asset, now).await?);
            }
        }
        failing = 0;
    }
    if temporary.is_some() {
        let age = staging_age(temporary);
        removed.staging = volume
            .run(move |volume| volume.files.prune_staging_older_than(age))
            .await?? as u64;
    }
    Ok(removed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub holdings: Holdings,
    pub volume_used_percent: u8,
    pub inodes_used_percent: u8,
}

fn used_percent(total: u64, available: u64) -> u8 {
    // Some file systems report no inode limit.
    let used = total.saturating_sub(available);
    u8::try_from(
        (u128::from(used) * 100)
            .checked_div(u128::from(total))
            .unwrap_or(0),
    )
    .unwrap_or(100)
}

async fn usage(pool: &PgPool, volume: &Volume) -> Result<Usage, PassError> {
    let holdings = rows::holdings(pool, &UploadLimits::TRIAL).await?;
    let capacity = volume.run(|volume| volume.files.capacity()).await??;
    Ok(Usage {
        holdings,
        volume_used_percent: used_percent(capacity.total_bytes, capacity.available_bytes),
        inodes_used_percent: used_percent(capacity.total_inodes, capacity.available_inodes),
    })
}

pub struct MediaWorker {
    pool: PgPool,
    settings: MediaSettings,
}

impl MediaWorker {
    pub fn new(pool: PgPool, settings: MediaSettings) -> Self {
        Self { pool, settings }
    }

    /// Supervised loop for a tokio task; returns only on the stop signal or when there is nothing
    /// to do. A failed pass is logged and tried again; it never affects the other jobs.
    pub async fn run(self, mut stop: watch::Receiver<bool>) {
        let store = match (&self.settings.store, self.settings.mode) {
            (Some(store), Mode::Report | Mode::Reclaim) => store.clone(),
            _ => {
                tracing::info!(
                    state = self.settings.status(),
                    "media reconciliation is off"
                );
                return;
            }
        };
        let mut next = None;
        while !*stop.borrow() {
            match self.pass(store.clone(), next, &stop).await {
                Ok(after) => next = after,
                Err(error) => {
                    tracing::warn!(%error, "media reconciliation failed; the next pass tries again");
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(INTERVAL) => {}
                _ = stop.changed() => {}
            }
        }
        tracing::info!("media reconciliation stopping on signal");
    }

    async fn pass(
        &self,
        store: LocalFsConfig,
        after: Option<Uuid>,
        stop: &watch::Receiver<bool>,
    ) -> Result<Option<Uuid>, PassError> {
        let started = tokio::time::Instant::now();
        // Opened again every pass, so a volume mounted later is found and one unmounted is noticed.
        let volume = tokio::task::spawn_blocking(move || Volume::open(store))
            .await
            .map_err(|_| PassError::Store("task_failed"))??;
        let temporary = self.settings.temporary;
        let now = rows::clock(&self.pool).await?;
        let plan = plan(&self.pool, &volume, now, temporary, Scope::Pass, after).await?;
        let removed = match self.settings.mode {
            Mode::Reclaim => carry_out(&self.pool, &volume, &plan, now, temporary, stop).await?,
            _ => Removed::default(),
        };
        let usage = usage(&self.pool, &volume).await?;
        let found = plan.findings;
        tracing::info!(
            elapsed_ms = started.elapsed().as_millis() as u64,
            mode = self.settings.status(),
            temporary_hours = temporary.map(time::Duration::whole_hours),
            ?found,
            ?removed,
            ?usage,
            "media reconciliation pass"
        );
        if found.wrong_volume() {
            tracing::error!(
                missing = found.missing,
                unreadable = found.unreadable,
                "no recorded image was found on this volume; nothing was removed"
            );
        } else if found.missing + found.damaged + found.unreadable > 0 {
            tracing::error!(
                missing = found.missing,
                damaged = found.damaged,
                unreadable = found.unreadable,
                "recorded images do not match the store; run `vink-worker media-audit`"
            );
        }
        if usage.volume_used_percent >= VOLUME_WARNING
            || usage.inodes_used_percent >= VOLUME_WARNING
        {
            tracing::warn!(
                volume = usage.volume_used_percent,
                inodes = usage.inodes_used_percent,
                "the media volume is filling up"
            );
        }
        Ok(plan.next)
    }
}

/// The result of `vink-worker media-audit`.
#[derive(Debug, Serialize)]
pub struct Audit {
    pub findings: Findings,
    pub missing: BTreeSet<Uuid>,
    pub damaged: BTreeSet<Uuid>,
    /// Objects no row names, and entries the store never writes. They are only counted.
    pub unknown_objects: u64,
    pub foreign_entries: u64,
    pub usage: Usage,
}

impl Audit {
    /// Whether every recorded image is intact on this volume.
    pub fn intact(&self) -> bool {
        let found = &self.findings;
        found.missing + found.damaged + found.unreadable == 0
    }
}

/// Compares every row with every object and writes nothing. It also runs while the restore fence
/// is closed, which is when an operator needs it.
pub async fn audit(
    pool: &PgPool,
    volume: &Volume,
    temporary: Option<time::Duration>,
) -> Result<Audit, PassError> {
    // Objects first: a row is written before its object and deleted after it.
    let inventory = volume.run(|volume| volume.files.inventory()).await??;
    let now = rows::clock(pool).await?;
    let plan = plan(pool, volume, now, temporary, Scope::Audit, None).await?;
    let mut unknown_objects = 0;
    for batch in inventory.objects.chunks(INVENTORY_BATCH) {
        let keys: Vec<Uuid> = batch.iter().map(ObjectKey::as_uuid).collect();
        let unknown = rows::unknown_objects(pool, &keys).await?;
        // A removal may have finished since the inventory.
        unknown_objects += volume
            .run(move |volume| {
                unknown
                    .into_iter()
                    .filter(|key| {
                        !matches!(
                            volume.objects.size(&ObjectKey::from_uuid(*key)),
                            Err(StoreError::NotFound { .. })
                        )
                    })
                    .count() as u64
            })
            .await?;
    }
    let ids = |assets: Vec<AssetId>| assets.iter().map(|asset| asset.as_uuid()).collect();
    Ok(Audit {
        findings: plan.findings,
        missing: ids(plan.missing),
        damaged: ids(plan.damaged),
        unknown_objects,
        foreign_entries: inventory.foreign as u64,
        usage: usage(pool, volume).await?,
    })
}

/// Opens the configured store and audits it.
pub async fn run_audit(pool: &PgPool, settings: &MediaSettings) -> Result<Audit, String> {
    let store = settings
        .store
        .clone()
        .ok_or("VINK_MEDIA_ROOT: missing; there is no store to audit")?;
    let volume = tokio::task::spawn_blocking(move || Volume::open(store))
        .await
        .map_err(|_| "the media store task failed".to_owned())?
        .map_err(|error| format!("cannot open VINK_MEDIA_ROOT: {error}"))?;
    audit(pool, &volume, settings.temporary)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(root: Option<&str>, pairs: &[(&str, &str)]) -> Result<MediaSettings, String> {
        MediaSettings::from_lookup(root.map(Path::new), Path::new("target/site"), |key| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_owned())
        })
    }

    #[test]
    fn nothing_is_removed_until_an_operator_says_so() {
        const ROOT: Option<&str> = Some("/var/lib/vink-app/media");
        assert_eq!(settings(None, &[]).unwrap().status(), "no_store");
        let default = settings(ROOT, &[]).unwrap();
        assert_eq!((default.mode, default.temporary), (Mode::Report, None));
        // Removing and the wait of temporary data are two separate choices.
        let reclaim = settings(ROOT, &[("VINK_WORKER_MEDIA", "reclaim")]).unwrap();
        assert_eq!((reclaim.mode, reclaim.temporary), (Mode::Reclaim, None));
        let hours = ("VINK_WORKER_MEDIA_TEMPORARY_HOURS", "72");
        let dry = settings(ROOT, &[hours]).unwrap();
        assert_eq!(
            (dry.mode, dry.temporary),
            (Mode::Report, Some(time::Duration::hours(72)))
        );
        assert_eq!(
            settings(ROOT, &[("VINK_WORKER_MEDIA", "disabled")])
                .unwrap()
                .status(),
            "disabled"
        );
        for (root, pair) in [
            (None, ("VINK_WORKER_MEDIA", "reclaim")),
            (ROOT, ("VINK_WORKER_MEDIA", "delete")),
            (ROOT, ("VINK_WORKER_MEDIA_TEMPORARY_HOURS", "0")),
            (ROOT, ("VINK_WORKER_MEDIA_TEMPORARY_HOURS", "8761")),
            (ROOT, ("VINK_WORKER_MEDIA_TEMPORARY_HOURS", "3d")),
        ] {
            assert!(settings(root, &[pair]).is_err(), "{pair:?}");
        }
    }

    #[test]
    fn a_volume_without_a_limit_is_not_full() {
        assert_eq!(used_percent(0, 0), 0);
        assert_eq!(used_percent(200, 30), 85);
        assert_eq!(used_percent(100, 100), 0);
    }

    #[test]
    fn staging_never_reports_a_write_that_can_still_finish() {
        let hour = Duration::from_secs(3_600);
        assert_eq!(staging_age(None), hour);
        assert_eq!(staging_age(Some(time::Duration::minutes(1))), hour);
        assert_eq!(staging_age(Some(time::Duration::hours(2))), 2 * hour);
    }
}
