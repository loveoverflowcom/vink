//! “Lưu” on the Reader (#388, SAV-04, D1–D5/D11): the feature adapter of `SaveAction`.
//!
//! HTTP, the session scope, the generation fence and late answers stay here and in
//! [`crate::saved_state`]. The viewer's membership is read only in the browser, after the
//! session owner confirmed who is reading, from the private `no-store` route; SSR and the
//! public read cache (READ-01/02) render the same held control for every viewer.
use leptos::prelude::*;
use vink_ui::RecoveryIntent;

use crate::saved_state::SaveController;
use crate::ui::patterns::SaveAction;

/// The save half of the Reader's “Thấm · Lưu” pair for one work.
#[component]
pub(crate) fn ReaderSave(work_id: String) -> impl IntoView {
    let controller = RwSignal::new(SaveController::new(work_id));
    let facts = Memo::new(move |_| controller.with(SaveController::facts));
    #[cfg(feature = "browser")]
    let adapter = browser::Adapter::start(controller);
    view! {
        <SaveAction
            id="save-work"
            facts
            quiet_saved_confirmation=true
            on_set=move |desired: bool| {
                #[cfg(feature = "browser")]
                adapter.press(desired);
                #[cfg(not(feature = "browser"))]
                let _ = desired;
            }
            on_recover=move |_: RecoveryIntent| {
                #[cfg(feature = "browser")]
                adapter.recover();
            }
        />
    }
}

#[cfg(feature = "browser")]
mod browser {
    use leptos::prelude::*;

    use crate::account::Session;
    use crate::pages::discussion::{
        ReaderAuth, ReaderAuthPurpose, ReaderAuthReady, ReaderAuthSettled,
    };
    use crate::read_events::{self, WakePolicy};
    use crate::saved_state::{Next, Press, ReadTicket, SaveCommand, SaveController, SessionView};
    use crate::session::Standing;
    use vink_web_auth::{ChannelNamespace, browser::TabChannel};

    /// Background refreshes (tab shown again, focus) keep two tabs honest without a request
    /// on every focus change.
    const WAKE_INTERVAL_MS: f64 = 15_000.0;
    const BUTTON: &str = "save-work";

    #[derive(Clone, Copy)]
    pub(super) struct Adapter {
        controller: RwSignal<SaveController>,
        session: Option<Session>,
        auth: Option<ReaderAuth>,
        owner: StoredValue<leptos::reactive::owner::WeakOwner>,
        last_read: StoredValue<f64>,
        retry: StoredValue<WakePolicy>,
        changed: StoredValue<bool>,
        channel: StoredValue<Option<TabChannel>, LocalStorage>,
    }

    fn view_of(session: Session) -> SessionView {
        match session.standing.get() {
            Standing::Unknown => SessionView::Unknown,
            Standing::Unavailable => SessionView::Unavailable,
            Standing::Anonymous => SessionView::Guest,
            Standing::NeedsPrincipal => SessionView::NeedsPenName,
            Standing::Suspended => {
                SessionView::Blocked("Tài khoản đang bị tạm khóa nên chưa thể lưu bài.")
            }
            // A cookie change is being confirmed: no private answer applies meanwhile.
            Standing::Active(_) => session
                .profile_scope
                .get()
                .map_or(SessionView::Unknown, |scope| SessionView::Active { scope }),
        }
    }

    impl Adapter {
        pub(super) fn start(controller: RwSignal<SaveController>) -> Self {
            let this = Self {
                controller,
                session: use_context::<Session>(),
                auth: ReaderAuth::current(),
                owner: StoredValue::new(
                    Owner::current()
                        .expect("ReaderSave runs in a component")
                        .downgrade(),
                ),
                last_read: StoredValue::new(0.0),
                retry: StoredValue::new(WakePolicy::default()),
                changed: StoredValue::new(false),
                channel: StoredValue::new_local(None),
            };
            if let Some(session) = this.session {
                Effect::new(move |_| {
                    let next = view_of(session);
                    if let Some(Some(ticket)) = controller.try_update(|c| c.change_session(next)) {
                        this.retry.set_value(WakePolicy::default());
                        this.read(ticket);
                    }
                });
            }
            // The channel conveys no membership or identity. A hidden tab checks
            // its own pair on return, even inside the ordinary 15 second window.
            this.channel.set_value(TabChannel::open(
                ChannelNamespace::new("vink-saved-works"),
                move || {
                    this.changed.set_value(true);
                    if read_events::visible() {
                        this.wake(false);
                    }
                },
            ));
            read_events::observe_lifecycle(move |hint| {
                if read_events::visible() {
                    this.wake(hint == read_events::Hint::HistoryRestored);
                }
            });
            this
        }

        fn wake(self, restore: bool) {
            let now = read_events::now();
            if self.retry.with_value(|clock| clock.retry_in(now)) > 0.0 {
                return;
            }
            if (restore
                || self.changed.get_value()
                || now - self.last_read.get_value() >= WAKE_INTERVAL_MS)
                && let Some(Some(ticket)) = self.controller.try_update(SaveController::refresh)
            {
                self.read(ticket);
            }
        }

        fn spawn(&self, task: impl std::future::Future<Output = ()> + 'static) {
            if let Some(owner) = self.owner.try_get_value().and_then(|owner| owner.upgrade()) {
                owner.with(|| leptos::task::spawn_local_scoped_with_cancellation(task));
            }
        }

        fn work_id(&self) -> String {
            self.controller.with_untracked(|c| c.work_id().to_owned())
        }

        fn read(&self, ticket: ReadTicket) {
            let this = *self;
            let work_id = this.work_id();
            this.changed.set_value(false);
            this.spawn(async move {
                let result = crate::api::load_saved_work(&work_id).await;
                let ok = result.is_ok();
                let Some(Some(next)) = this
                    .controller
                    .try_update(|c| c.owns_read(&ticket).then(|| c.apply_read(&ticket, result)))
                else {
                    return;
                };
                let now = read_events::now();
                this.retry.update_value(|clock| clock.settled(now, ok));
                if ok {
                    this.last_read.set_value(now);
                } else {
                    this.changed.set_value(true);
                }
                this.follow(Some(next));
                if this.changed.get_value() && read_events::visible() {
                    this.wake(false);
                }
            });
        }

        fn follow(&self, next: Option<Next>) {
            match next {
                Some(Next::Read(ticket)) => self.read(ticket),
                Some(Next::RefreshSession) => {
                    if let Some(session) = self.session {
                        session.refresh();
                    }
                }
                Some(Next::Nothing) | None => {}
            }
        }

        /// `ToggleAction` needs the phase to be pending before this returns.
        pub(super) fn press(&self, desired: bool) {
            if self
                .session
                .is_some_and(|session| session.checking() || session.private_scope_fenced())
            {
                return;
            }
            match self.controller.try_update(|c| c.press(desired)) {
                Some(Press::Send(command)) => {
                    self.send(command);
                }
                Some(Press::SignIn) => self.sign_in(),
                Some(Press::Ignore) | None => {}
            }
        }

        fn send(&self, command: SaveCommand) {
            let this = *self;
            let work_id = this.work_id();
            this.spawn(async move {
                let result = crate::api::set_saved_work(
                    &work_id,
                    command.desired,
                    command.expected_generation,
                    &command.principal,
                )
                .await;
                if this
                    .controller
                    .try_with_untracked(|c| c.owns_command(&command))
                    != Some(true)
                {
                    return;
                }
                if result.is_ok() {
                    this.channel.with_value(|channel| {
                        if let Some(channel) = channel {
                            channel.announce();
                        }
                    });
                    this.last_read.set_value(read_events::now());
                    this.retry.set_value(WakePolicy::default());
                }
                let next = this.controller.try_update(|c| c.complete(&command, result));
                this.follow(next);
                if this.changed.get_value() && read_events::visible() {
                    this.wake(false);
                }
            });
        }

        /// D2: the Reader's sheet, back to this button, never a save on the guest's behalf.
        /// Only Lưu takes this path; a guest's Thấm keeps its blocked reason (outside #388).
        fn sign_in(&self) {
            let Some(auth) = self.auth else {
                return;
            };
            let controller = self.controller;
            controller.update(SaveController::arm_sign_in_hint);
            let ready: ReaderAuthReady = std::sync::Arc::new(move |scope: &str| {
                controller
                    .try_with(|c| c.scope() == Some(scope))
                    .unwrap_or(false)
            });
            let settled: ReaderAuthSettled = std::sync::Arc::new(move |authenticated: bool| {
                if !authenticated {
                    controller.try_update(SaveController::disarm_sign_in_hint);
                }
            });
            auth.open(BUTTON.into(), ReaderAuthPurpose::Save, ready, Some(settled));
        }

        /// “Kiểm tra lại” reads the pair (or the session); the Reconcile button disappears, so
        /// focus moves to “Lưu” instead of the document body.
        pub(super) fn recover(&self) {
            let unavailable = self
                .session
                .is_some_and(|session| session.standing.get_untracked() == Standing::Unavailable);
            if unavailable {
                if let Some(session) = self.session {
                    session.refresh();
                }
            } else if let Some(Some(ticket)) = self.controller.try_update(SaveController::recover) {
                self.read(ticket);
            }
            request_animation_frame(|| {
                use wasm_bindgen::JsCast;
                if let Some(button) = document()
                    .get_element_by_id(BUTTON)
                    .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = button.focus();
                }
            });
        }
    }
}
