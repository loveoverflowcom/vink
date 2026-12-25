use super::super::inline::{Editor, Field, ReadBack, Status};
use super::announce_change;
use crate::{
    account::Session,
    api,
    contract::{ApiError, profile::OwnProfile},
};
use leptos::{prelude::*, task::spawn_local};

#[derive(Clone)]
pub(super) struct Driver {
    pub session: Session,
    scope: String,
    pub state: ArcRwSignal<Editor>,
}

#[derive(Clone, Copy)]
pub(super) struct DraftSlot(RwSignal<Option<Driver>>);

impl DraftSlot {
    pub fn provide(session: Session) -> Self {
        let slot = RwSignal::new(None::<Driver>);
        let draft = Self(slot);
        provide_context(draft);
        Effect::new(move |_| {
            let scope = session.profile_scope.get();
            if slot.with_untracked(|saved| {
                saved
                    .as_ref()
                    .is_some_and(|d| Some(&d.scope) != scope.as_ref())
            }) {
                slot.set(None);
            }
        });
        draft
    }

    pub fn current() -> Self {
        expect_context()
    }

    pub fn mount(self, session: Session, scope: String, initial: OwnProfile) -> Driver {
        if let Some(d) = self.0.get_untracked().filter(|d| d.scope == scope) {
            d.state.update(|e| e.observe(initial));
            return d;
        }
        let d = Driver {
            session,
            scope,
            state: ArcRwSignal::new(Editor::new(initial)),
        };
        self.0.set(Some(d.clone()));
        d
    }
}

impl Driver {
    pub(super) fn live(&self) -> bool {
        self.session
            .profile_scope
            .try_get_untracked()
            .flatten()
            .as_ref()
            == Some(&self.scope)
            && self.state.with_untracked(|e| {
                self.session
                    .principal
                    .try_get_untracked()
                    .flatten()
                    .as_ref()
                    == Some(&e.acked.principal_id)
            })
    }
    pub fn refresh(&self) {
        if !self.live() {
            return;
        }
        self.state.update(|e| e.refresh_due = true);
        self.refresh_if_due();
    }

    fn refresh_if_due(&self) {
        let start = self.state.try_update(Editor::begin_refresh);
        if start != Some(true) {
            return;
        }
        let d = self.clone();
        spawn_local(async move {
            let result = api::load_own_profile().await;
            if !d.live() {
                return;
            }
            let changed_name = d
                .state
                .try_update(|e| {
                    e.refreshing = false;
                    let p = result.ok()?;
                    if p.principal_id != e.acked.principal_id
                        || p.profile_version <= e.acked.profile_version
                    {
                        return None;
                    }
                    if e.flight.is_some() || e.avatar_writing {
                        // A remote broadcast can arrive between a durable local write and its ACK.
                        e.refresh_due = true;
                        return None;
                    }
                    let changed_name = p.pen_name != e.acked.pen_name;
                    e.observe(p);
                    Some(changed_name)
                })
                .flatten();
            if changed_name == Some(true) {
                d.session.refresh();
            }
            d.refresh_if_due();
        });
    }

    pub(super) fn finish_avatar(&self, stored: Option<OwnProfile>) {
        if !self.live() {
            return;
        }
        self.state.update(|editor| {
            editor.avatar_writing = false;
            if let Some(stored) = stored {
                editor.observe(stored);
            }
        });
        self.pump();
    }

    pub fn pump(&self) {
        if !self.live() {
            return;
        }
        let Some(f) = self.state.try_update(Editor::start).flatten() else {
            self.refresh_if_due();
            return;
        };
        let d = self.clone();
        spawn_local(async move {
            if !d.live() {
                return;
            }
            let result = api::save_profile(&f.command).await;
            let ambiguous = matches!(
                result,
                Ok(_)
                    | Err(ApiError::Network | ApiError::Unavailable | ApiError::Unexpected { .. })
            );
            // Public caches may need invalidation even after a session change.
            if ambiguous {
                announce_change()
            }
            if !d.live() {
                return;
            }
            match result {
                Ok(p) if f.command.matches_successor(&p) => {
                    d.accept(p, None);
                    d.pump();
                }
                Err(ApiError::Unauthenticated | ApiError::Forbidden | ApiError::NotFound) => {
                    d.session.fence_profile()
                }
                Err(ApiError::Invalid { .. }) => {
                    d.state.update(Editor::refused);
                    d.pump();
                }
                Err(ApiError::VersionConflict { current_version })
                    if current_version > f.command.expected_version =>
                {
                    d.read_back(ReadBack::Stale(current_version));
                }
                _ => d.read_back(ReadBack::Unknown),
            }
        });
    }
    fn read_back(&self, reason: ReadBack) {
        if !self.live() {
            return;
        }
        let Some(f) = self
            .state
            .try_update(|e| {
                if e.reading {
                    return None;
                }
                let f = e.flight.clone()?;
                e.recovery = Some(reason);
                e.reading = true;
                Some(f)
            })
            .flatten()
        else {
            return;
        };
        let d = self.clone();
        spawn_local(async move {
            let result = api::load_own_profile().await;
            if !d.live() {
                return;
            }
            let minimum_version = match reason {
                ReadBack::Stale(version) => version,
                ReadBack::Unknown => f.command.expected_version,
            };
            match result {
                Ok(p)
                    if p.principal_id == f.command.principal_id
                        && p.profile_version >= minimum_version =>
                {
                    d.accept(p, Some(reason));
                    d.pump();
                }
                Err(ApiError::Unauthenticated | ApiError::Forbidden | ApiError::NotFound) => {
                    d.session.fence_profile()
                }
                _ => d.state.update(|e| e.reading = false),
            }
        });
    }
    fn accept(&self, p: OwnProfile, recovery: Option<ReadBack>) {
        let version = p.profile_version;
        let name_changed = self
            .state
            .with_untracked(|e| e.acked.pen_name != p.pen_name);
        self.state.update(|e| match recovery {
            Some(reason) => e.reconcile(p, reason),
            None => e.acknowledge(p),
        });
        if name_changed {
            self.session.refresh();
        }
        if recovery.is_none() {
            self.clear_later(version);
        }
    }
    fn clear_later(&self, version: i64) {
        let d = self.clone();
        set_timeout(
            move || {
                if d.live() {
                    d.state.update(|e| e.clear_notices(version));
                }
            },
            std::time::Duration::from_secs(3),
        );
    }
}

#[derive(Clone, Copy)]
pub(super) struct Form(pub StoredValue<Driver>);
impl Form {
    pub fn live(self) -> bool {
        self.0.try_with_value(Driver::live) == Some(true)
    }
    pub fn read<T>(self, f: impl FnOnce(&Editor) -> T) -> T {
        self.0.with_value(|d| d.state.with(f))
    }
    pub fn change(self, f: impl FnOnce(&mut Editor)) {
        self.0.with_value(|d| d.state.update(f))
    }
    pub fn begin_avatar(self) -> Option<Driver> {
        let driver = self.0.try_get_value()?;
        if !driver.live() {
            return None;
        }
        driver.state.try_update(|editor| {
            if editor.avatar_writing || editor.flight.is_some() {
                return None;
            }
            editor.avatar_writing = true;
            Some(())
        })??;
        Some(driver)
    }

    /// ✓ and the keyboard share this: queue the text on screen, then settle an unknown outcome.
    pub fn save(self, field: Field) {
        self.change(|e| e.commit(field));
        self.retry(field);
    }
    pub fn pump(self) {
        self.0.with_value(Driver::pump)
    }
    pub fn retry(self, field: Field) {
        if self.read(|e| matches!(e.status(field), Status::CheckFailed | Status::RefreshFailed)) {
            self.0.with_value(|d| {
                if let Some(reason) = d.state.with_untracked(|e| e.recovery) {
                    d.read_back(reason);
                }
            });
        } else {
            self.change(|e| e.retry(field));
            self.pump();
        }
    }
}
