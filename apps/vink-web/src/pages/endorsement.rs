//! Literary endorsement (LVE #73) feature adapter for the reader. HTTP, command keys, session
//! scope and late answers stay here and in [`crate::endorsement_state`]; `EndorsementAction`
//! receives facts and emits desired states only. A guest sees public counts and may request
//! the Reader auth host; no endorsement write is sent or replayed on the guest's behalf.
//! The session and server remain the authority for every subsequent write.
use leptos::prelude::*;
use vink_ui::RecoveryIntent;

use crate::contract::EndorsementSummaries;
use crate::endorsement_state::{EndorsementController, Scope, TargetKey};
use crate::ui::patterns::{ActionPair, CommentEndorsements, EndorsementAction, EndorsementKind};

// A streamed SSR half can render after the Reader's owner was cleaned up, so these three facts
// read with `try_*`: a disposed session or controller offers no sign-in and claims no wait.
fn authentication_available(
    host: bool,
    session: Option<crate::account::Session>,
    controller: RwSignal<EndorsementController>,
) -> Signal<bool> {
    Signal::derive(move || {
        host && controller.try_with(|owner| owner.scope().session.is_none()) == Some(true)
            && session.is_some_and(|session| {
                matches!(
                    session.standing.try_get(),
                    Some(
                        crate::session::Standing::Anonymous
                            | crate::session::Standing::NeedsPrincipal
                    )
                )
            })
    })
}

fn authentication_pending(host: bool, session: Option<crate::account::Session>) -> Signal<bool> {
    Signal::derive(move || {
        host && session.is_some_and(|session| {
            matches!(
                session.standing.try_get(),
                Some(crate::session::Standing::Unknown)
            )
        })
    })
}

// A rejected private read and an unavailable session are not an anonymous reader.
fn session_refusal(session: Option<crate::account::Session>) -> Signal<Option<String>> {
    Signal::derive(move || {
        let message = match session.and_then(|s| s.standing.try_get()) {
            Some(crate::session::Standing::Suspended) => "Tài khoản đang bị tạm khóa trên Vink.",
            _ => "Chưa xác nhận được phiên. Tải lại để kiểm tra.",
        };
        Some(message.to_string())
    })
}

/// One reader page's endorsement state, shared by the work action and every comment action.
#[derive(Clone, Copy)]
pub(crate) struct Endorsements {
    controller: RwSignal<EndorsementController>,
    /// Asks READ-02 to revalidate the publication when the server names a newer revision.
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    on_superseded: Callback<()>,
    /// The reader's owner: transports survive comment re-renders and end with the page.
    #[cfg(feature = "browser")]
    owner: StoredValue<leptos::reactive::owner::WeakOwner>,
}

impl Endorsements {
    /// Creates and provides the page's endorsement state; call in the reader's component body.
    pub(crate) fn provide(work_id: String, on_superseded: Callback<()>) -> Self {
        let scope = Scope {
            work_id,
            session: crate::api::local_discussion_fixture_scope(),
        };
        let this = Self {
            controller: RwSignal::new(EndorsementController::new(scope)),
            on_superseded,
            #[cfg(feature = "browser")]
            owner: StoredValue::new(
                Owner::current()
                    .expect("Endorsements::provide runs in a component")
                    .downgrade(),
            ),
        };
        provide_context(this);
        #[cfg(feature = "browser")]
        if crate::api::local_discussion_fixture_scope().is_none() {
            // The tab's session owner decides who is acting. Another session starts empty
            // (`change_scope`): counts and own states are read again, nothing is carried over.
            let session = crate::account::Session::current();
            Effect::new(move |previous: Option<Option<String>>| {
                let scope = session.scope.get();
                if previous.unwrap_or_default() != scope {
                    let targets = this.controller.try_update(|c| {
                        let targets = c.tracked();
                        let work_id = c.scope().work_id.clone();
                        c.change_scope(Scope {
                            work_id,
                            session: scope.clone(),
                        });
                        for target in &targets {
                            c.track(target.clone());
                        }
                        targets
                    });
                    if let Some(targets) = targets.filter(|targets| !targets.is_empty()) {
                        this.read(targets, true);
                    }
                }
                scope
            });
        }
        this
    }

    pub(crate) fn current() -> Option<Self> {
        use_context::<Self>()
    }

    /// The state one Suspense half renders, with counts from that half's server-rendered read:
    /// identical on the server and during hydration, before anything renders them.
    ///
    /// On the server each half gets its own controller. Leptos polls the halves of one Reader
    /// on several threads, and a signal read that meets a write panics as "disposed", so the
    /// page's shared state is only read there. The browser seeds the shared state.
    pub(crate) fn seeded(
        self,
        targets: Vec<TargetKey>,
        summaries: Option<&EndorsementSummaries>,
    ) -> Self {
        #[cfg(feature = "browser")]
        {
            // Untracked: nothing already rendered depends on these counts.
            self.controller
                .try_update_untracked(|c| c.seed(targets, summaries));
            self
        }
        #[cfg(not(feature = "browser"))]
        {
            // A streamed read may complete after its Reader owner was cleaned up.
            let Some(scope) = self.controller.try_with_untracked(|c| c.scope().clone()) else {
                return self;
            };
            let mut half = EndorsementController::new(scope);
            half.seed(targets, summaries);
            Self {
                controller: RwSignal::new(half),
                ..self
            }
        }
    }

    fn facts(&self, target: &TargetKey) -> Option<vink_patterns::EndorsementFacts> {
        self.controller.try_with(|c| c.facts(target)).flatten()
    }

    /// The slot `DiscussionThread` renders for each comment.
    pub(crate) fn comments(self) -> CommentEndorsements {
        let auth = super::discussion::ReaderAuth::current();
        let session = use_context::<crate::account::Session>();
        let auth_available = authentication_available(auth.is_some(), session, self.controller);
        let auth_pending = authentication_pending(auth.is_some(), session);
        CommentEndorsements {
            facts: Callback::new(move |id: String| self.facts(&TargetKey::comment(&id))),
            on_set: Callback::new(move |(id, desired): (String, bool)| {
                self.press(TargetKey::comment(&id), desired)
            }),
            on_recover: Callback::new(move |id: String| self.recover(TargetKey::comment(&id))),
            auth_available,
            auth_pending,
            signed_out_reason: session_refusal(session),
            on_auth: auth.map(|host| {
                Callback::new(move |id: String| {
                    #[cfg(feature = "browser")]
                    self.open_auth(
                        host,
                        session,
                        format!("endorse-comment-{id}"),
                        super::discussion::ReaderAuthPurpose::CommentEndorsement,
                    );
                    #[cfg(not(feature = "browser"))]
                    let _ = (host, id, session);
                })
            }),
        }
    }

    #[cfg(feature = "browser")]
    fn open_auth(
        self,
        host: super::discussion::ReaderAuth,
        session: Option<crate::account::Session>,
        origin: String,
        purpose: super::discussion::ReaderAuthPurpose,
    ) {
        use crate::session::Standing;
        if self
            .controller
            .with_untracked(|owner| owner.scope().session.is_some())
            || !session.is_some_and(|session| {
                matches!(
                    session.standing.get_untracked(),
                    Standing::Anonymous | Standing::NeedsPrincipal
                )
            })
        {
            return;
        }
        let controller = self.controller;
        let ready: super::discussion::ReaderAuthReady = std::sync::Arc::new(move |scope: &str| {
            controller
                .try_with(|c| c.scope().session.as_deref() == Some(scope))
                .unwrap_or(false)
        });
        host.open(origin, purpose, ready, None);
    }

    /// Reads public summaries (when `counts`) and the viewer's own states of `targets` in the
    /// browser, at most 100 comments per request. A guest reads counts only.
    #[cfg_attr(not(feature = "browser"), allow(dead_code))]
    pub(crate) fn read(&self, targets: Vec<TargetKey>, counts: bool) {
        #[cfg(feature = "browser")]
        {
            let (work, comments): (Vec<_>, Vec<_>) = targets
                .into_iter()
                .partition(|target| matches!(target, TargetKey::Work { .. }));
            let mut batches: Vec<Vec<TargetKey>> = comments
                .chunks(crate::endorsement_state::MAX_BATCH)
                .map(<[TargetKey]>::to_vec)
                .collect();
            match batches.first_mut() {
                Some(first) => first.extend(work),
                None if !work.is_empty() => batches.push(work),
                None => {}
            }
            let this = *self;
            for batch in batches {
                if counts {
                    let Some(ticket) = this
                        .controller
                        .try_update(|c| c.begin_summaries(batch.clone()))
                    else {
                        return;
                    };
                    let work_id = this.work_id();
                    this.spawn(async move {
                        let result =
                            crate::api::load_endorsement_summaries(&work_id, &ticket.comment_ids())
                                .await;
                        let superseded = this
                            .controller
                            .try_update(|c| c.apply_summaries(&ticket, result.ok().as_ref()));
                        if superseded == Some(true) {
                            this.on_superseded.run(());
                        }
                    });
                }
                this.read_own(batch);
            }
        }
        #[cfg(not(feature = "browser"))]
        let _ = (targets, counts);
    }

    #[cfg(feature = "browser")]
    fn work_id(&self) -> String {
        self.controller
            .with_untracked(|c| c.scope().work_id.clone())
    }

    #[cfg(feature = "browser")]
    fn spawn(&self, task: impl std::future::Future<Output = ()> + 'static) {
        if let Some(owner) = self.owner.try_get_value().and_then(|owner| owner.upgrade()) {
            owner.with(|| leptos::task::spawn_local_scoped_with_cancellation(task));
        }
    }

    #[cfg(feature = "browser")]
    fn read_own(&self, targets: Vec<TargetKey>) {
        let Some(Some(ticket)) = self.controller.try_update(|c| c.begin_own(targets)) else {
            return;
        };
        self.send_own_read(ticket);
    }

    #[cfg(feature = "browser")]
    fn send_own_read(&self, ticket: crate::endorsement_state::ReadTicket) {
        let this = *self;
        let work_id = this.work_id();
        this.spawn(async move {
            let result = crate::api::load_own_endorsements(&work_id, &ticket.comment_ids()).await;
            let superseded = this.controller.try_update(|c| c.apply_own(&ticket, result));
            if superseded == Some(true) {
                this.on_superseded.run(());
            }
        });
    }

    /// `ToggleAction` requires the target to be pending before this returns.
    fn press(&self, target: TargetKey, desired: bool) {
        #[cfg(feature = "browser")]
        {
            let Some(command_key) = random_key() else {
                return;
            };
            let Some(Some(command)) = self
                .controller
                .try_update(|c| c.press(&target, desired, command_key))
            else {
                return;
            };
            self.send(command);
        }
        #[cfg(not(feature = "browser"))]
        let _ = (target, desired);
    }

    fn recover(&self, target: TargetKey) {
        #[cfg(feature = "browser")]
        {
            use crate::endorsement_state::Recovery;
            match self.controller.try_update(|c| c.recover(&target)) {
                Some(Recovery::Replay(command)) => self.send(command),
                Some(Recovery::ReadOwn(ticket)) => self.send_own_read(ticket),
                Some(Recovery::Nothing) | None => {}
            }
        }
        #[cfg(not(feature = "browser"))]
        let _ = target;
    }

    #[cfg(feature = "browser")]
    fn send(&self, command: crate::endorsement_state::Command) {
        use crate::endorsement_state::Completion;
        let this = *self;
        let work_id = this.work_id();
        this.spawn(async move {
            let result = crate::api::set_endorsement(&work_id, &command.request()).await;
            let completion = this.controller.try_update(|c| c.complete(&command, result));
            if completion == Some(Completion::RevisionChanged) {
                this.on_superseded.run(());
            }
        });
    }
}

/// A random version-4 UUID from the browser's CSPRNG; `None` sends nothing.
#[cfg(feature = "browser")]
fn random_key() -> Option<String> {
    let mut random = [0_u8; 16];
    web_sys::window()?
        .crypto()
        .ok()?
        .get_random_values_with_u8_array(&mut random)
        .ok()?;
    Some(crate::endorsement_state::uuid_v4(random))
}

/// “Thấm · Lưu” after the text (SAV-04, D1/D5): one connected pair, “Thấm” for the revision
/// the reader shows and “Lưu” for the work. The count is the public summary of that revision
/// only; another revision's count is never shown for it. Each half keeps its own authority,
/// pending state and feedback; neither renders on a hidden or removed page.
/// Guests may open the Reader's sign-in host on intent; no endorsement is replayed after sign-in.
#[component]
pub(crate) fn WorkEndorsement(
    revision_id: String,
    summaries: Option<EndorsementSummaries>,
    #[prop(optional)] title: String,
    #[prop(optional)] search: Option<Signal<String>>,
) -> impl IntoView {
    let Some(endorsements) = Endorsements::current() else {
        return ().into_any();
    };
    let target = TargetKey::Work {
        revision_id: revision_id.clone(),
    };
    let endorsements = endorsements.seeded(vec![target.clone()], summaries.as_ref());
    let Some(work_id) = endorsements
        .controller
        .try_with_untracked(|owner| owner.scope().work_id.clone())
    else {
        return ().into_any();
    };
    let save_work = work_id.clone();
    let auth = super::discussion::ReaderAuth::current();
    let session = use_context::<crate::account::Session>();
    let auth_available = authentication_available(auth.is_some(), session, endorsements.controller);
    let auth_pending = authentication_pending(auth.is_some(), session);
    #[cfg(feature = "browser")]
    {
        // After hydration: the viewer's own state (fixture only), and counts if SSR had none
        // or they describe another revision.
        let counts = summaries.as_ref().is_none_or(|s| {
            TargetKey::Work {
                revision_id: s.work.revision_id.clone(),
            } != target
        });
        let read = target.clone();
        endorsements.spawn(async move { endorsements.read(vec![read], counts) });
    }
    let facts = {
        let target = target.clone();
        Memo::new(move |_| endorsements.facts(&target).unwrap_or_default())
    };
    let (set_target, recover_target) = (target.clone(), target);
    let search = search.unwrap_or_else(|| Signal::stored(String::new()));
    let shown_revision = StoredValue::new(revision_id.clone());
    let previous_revision = Memo::new(move |_| {
        search.with(|search| {
            url::form_urlencoded::parse(search.trim_start_matches('?').as_bytes()).any(
                |(key, value)| {
                    (key == "endorsement-revision" || key == "ban-tham")
                        && value.as_ref() != shown_revision.get_value()
                },
            )
        })
    });
    #[cfg(feature = "browser")]
    Effect::new(move |_| {
        if search.with(|search| {
            url::form_urlencoded::parse(search.trim_start_matches('?').as_bytes())
                .any(|(key, _)| key == "endorsement-revision" || key == "ban-tham")
        }) {
            super::focus_recovery("work-endorsement");
        }
    });
    let open = RwSignal::new(false);
    let href = crate::notifications::endorsers_href(&work_id, &revision_id);
    view! {
        <ActionPair id="sv-pair" label="Thấm và lưu tác phẩm">
            <EndorsementAction
                id="endorse-work"
                count_action=move || view! {
                    <crate::notifications::EndorsersTrigger href=href.clone() open
                        count=Signal::derive(move || facts.get().count) />
                }
                kind=EndorsementKind::Work
                facts
                on_set=move |desired: bool| endorsements.press(set_target.clone(), desired)
                on_recover=move |_: RecoveryIntent| endorsements.recover(recover_target.clone())
                auth_available
                auth_pending
                signed_out_reason=session_refusal(session)
                on_auth=auth.map(|host| Callback::new(move |()| {
                    #[cfg(feature = "browser")]
                    endorsements.open_auth(host, session, "endorse-work".into(), super::discussion::ReaderAuthPurpose::WorkEndorsement);
                    #[cfg(not(feature = "browser"))]
                    let _ = (host, session);
                }))
            />
            <super::saved_work::ReaderSave work_id=save_work />
        </ActionPair>
        <Show when=move || previous_revision.get()>
            <p class="vk-notif-note">"Lượt Thấm trong thông báo thuộc một bản trước. Bạn đang xem bản công khai hiện tại."</p>
        </Show>
        <crate::notifications::EndorsersDialog work=work_id revision=revision_id title open />
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{EndorsementSummaries, WorkEndorsementSummary};

    fn summaries(revision: &str, count: i64) -> EndorsementSummaries {
        EndorsementSummaries {
            work_id: "w".into(),
            work: WorkEndorsementSummary {
                status: "available".into(),
                count: Some(count),
                revision_id: revision.into(),
            },
            comments: vec![],
        }
    }

    fn render(session: Option<&str>, summary: Option<EndorsementSummaries>) -> String {
        Owner::new().with(|| {
            let controller = RwSignal::new(EndorsementController::new(Scope {
                work_id: "w".into(),
                session: session.map(str::to_owned),
            }));
            provide_context(Endorsements {
                controller,
                on_superseded: Callback::new(|()| {}),
                #[cfg(feature = "browser")]
                owner: StoredValue::new(Owner::current().unwrap().downgrade()),
            });
            view! { <WorkEndorsement revision_id="r1".to_string() summaries=summary /> }.to_html()
        })
    }

    #[cfg(not(feature = "browser"))]
    #[test]
    fn late_ssr_endorsements_after_reader_disposal_do_not_reach_the_next_reader() {
        let request = Owner::new();
        let owner = request.child();
        let stale = owner.with(|| Endorsements::provide("w".into(), Callback::new(|()| {})));
        owner.cleanup();
        let target = TargetKey::Work {
            revision_id: "r1".into(),
        };
        request.child().with(|| {
            let current = Endorsements::provide("w".into(), Callback::new(|()| {}))
                .seeded(vec![target.clone()], Some(&summaries("r1", 3)));
            let stale = stale.seeded(vec![target.clone()], Some(&summaries("r1", 99)));
            assert!(stale.facts(&target).is_none());
            assert_eq!(
                current.facts(&target).unwrap().count,
                vink_ui::CountFact::Known(3)
            );
        });
        request.child().with(|| {
            provide_context(stale);
            let html =
                view! { <WorkEndorsement revision_id="r1".to_string() summaries=None /> }.to_html();
            assert!(!html.contains("id=\"endorse-work\""), "{html}");
        });
    }

    /// #1381: Leptos renders the work and discussion halves of one Reader on two server threads.
    /// A half that writes the state they share makes the other half's read panic as "disposed".
    #[cfg(not(feature = "browser"))]
    #[test]
    fn two_server_threads_render_the_halves_of_one_reader() {
        let reader = Owner::new();
        reader.with(|| Endorsements::provide("w".into(), Callback::new(|()| {})));
        std::thread::scope(|threads| {
            for _ in 0..2 {
                threads.spawn(|| {
                    for _ in 0..500 {
                        let html = reader.child().with(|| {
                            view! { <WorkEndorsement revision_id="r1".to_string() summaries=Some(summaries("r1", 12)) /> }
                                .to_html()
                        });
                        assert!(html.contains(">12<"), "{html}");
                    }
                });
            }
        });
    }

    /// Builds the streamed endorsement half, ends the Reader's owner, then uses the half while
    /// its own owner is still alive.
    #[cfg(feature = "ssr")]
    fn after_reader_disposal<T>(build: impl FnOnce() -> T, use_late: impl FnOnce(T)) {
        let request = Owner::new();
        let reader = request.child();
        let (session, auth, endorsements) = reader.with(|| {
            provide_context(crate::server::SignInOpen(true));
            (
                crate::account::Session::provide(),
                super::super::discussion::ReaderAuth::provide(),
                Endorsements::provide("w".into(), Callback::new(|()| {})),
            )
        });
        let streamed = request.child();
        let half = streamed.with(|| {
            provide_context(session);
            provide_context(auth);
            provide_context(endorsements);
            build()
        });
        reader.cleanup();
        streamed.with(|| use_late(half));
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn auth_facts_of_a_disposed_reader_are_unavailable_instead_of_a_panic() {
        after_reader_disposal(
            || {
                let session = use_context::<crate::account::Session>();
                let controller = Endorsements::current().unwrap().controller;
                (
                    authentication_available(true, session, controller),
                    authentication_pending(true, session),
                    session_refusal(session),
                )
            },
            |(available, pending, refusal)| {
                assert!(!available.get_untracked());
                assert!(!pending.get_untracked());
                assert_eq!(
                    refusal.get_untracked().as_deref(),
                    Some("Chưa xác nhận được phiên. Tải lại để kiểm tra.")
                );
            },
        );
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn a_streamed_half_rendered_after_reader_disposal_offers_no_sign_in() {
        after_reader_disposal(
            || {
                view! { <WorkEndorsement revision_id="r1".to_string() summaries=Some(summaries("r1", 12)) /> }
            },
            |view| {
                let html = view.to_html();
                let (_, toggle) = html.split_once("id=\"endorse-work\"").unwrap();
                let (button, _) = toggle.split_once('>').unwrap();
                assert!(button.contains("aria-disabled=\"true\""), "{button}");
                assert!(!button.contains("aria-busy=\"true\""), "{button}");
            },
        );
    }

    #[test]
    fn work_count_is_a_sibling_destination_for_every_known_total() {
        for (count, linked) in [
            (Some(0), true),
            (Some(1), true),
            (Some(1_000), true),
            (None, false),
        ] {
            let html = render(None, count.map(|n| summaries("r1", n)));
            let (_, toggle) = html.split_once("id=\"endorse-work\"").unwrap();
            let (button, rest) = toggle.split_once("</button>").unwrap();
            assert!(!button.contains("<a "));
            assert_eq!(html.matches("id=\"endorse-work-count\"").count(), 1);
            assert_eq!(html.contains("id=\"work-endorsers-link\""), linked);
            if let Some(count) = count {
                let (split, _) = rest.split_once("id=\"save-work\"").unwrap();
                assert!(split.contains("id=\"endorse-work-count\""));
                let digits = if count == 1_000 {
                    "1.000".to_owned()
                } else {
                    count.to_string()
                };
                let label = if count == 0 {
                    "Xem danh sách người đã Thấm, chưa có lượt nào".to_owned()
                } else {
                    format!("Xem danh sách {digits} người đã Thấm")
                };
                assert!(split.contains(&format!(">{digits}<")));
                assert!(split.contains(&format!("aria-label=\"{label}\"")));
                assert!(split.contains("href=\"/notifications/works/w/endorsers/r1\""));
            }
        }
    }

    #[test]
    fn lve_web_guest_ssr_shows_the_public_count_and_a_text_reason_without_a_login() {
        let html = render(None, Some(summaries("r1", 1234)));
        assert!(html.contains("id=\"endorse-work\""), "{html}");
        assert!(html.contains("1.234"), "grouped public count: {html}");
        assert!(!html.contains("Vink chưa mở đăng nhập."), "{html}");
        assert!(html.contains("aria-disabled=\"true\""), "{html}");
        assert!(!html.contains("href=\"/me"), "no fake login link: {html}");
        assert!(
            html.contains("href=\"/notifications/works/w/endorsers/r1\""),
            "a guest can open the real public list: {html}"
        );
        assert!(!html.contains("Kiểm tra lại"), "{html}");
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn guest_ssr_offers_auth_intent_without_claiming_a_private_state() {
        let html = Owner::new().with(|| {
            provide_context(crate::server::SignInOpen(true));
            crate::account::Session::provide();
            super::super::discussion::ReaderAuth::provide();
            Endorsements::provide("w".into(), Callback::new(|()| {}));
            view! { <WorkEndorsement revision_id="r1".to_string() summaries=Some(summaries("r1", 12)) /> }.to_html()
        });
        let button = html
            .split("id=\"endorse-work\"")
            .nth(1)
            .unwrap()
            .split('>')
            .next()
            .unwrap();
        assert!(
            button.contains("aria-disabled=\"true\"")
                && button.contains("aria-busy=\"true\"")
                && button.contains("data-pressed=\"unknown\""),
            "{button}"
        );
        assert!(
            !button.contains("aria-pressed") && !html.contains("Cần đăng nhập để Thấm."),
            "{html}"
        );
        assert!(html.contains(">12<"), "{html}");
    }

    #[test]
    fn lve_web_ssr_never_shows_another_revisions_count_or_a_zero_for_a_failed_read() {
        let html = render(None, Some(summaries("r2", 7)));
        assert!(!html.contains(">7<"), "another revision's count: {html}");
        assert!(html.contains("data-count=\"unavailable\""), "{html}");
        let html = render(None, None);
        assert!(
            html.contains("data-count=\"unavailable\"") && !html.contains(">0<"),
            "{html}"
        );
    }

    #[test]
    fn save_web_ssr_renders_one_held_pair_without_private_state() {
        let guest = render(None, Some(summaries("r1", 12)));
        let fixture = render(Some("fixture"), Some(summaries("r1", 12)));
        for html in [&guest, &fixture] {
            assert_eq!(html.matches("role=\"group\"").count(), 1, "{html}");
            assert!(
                html.contains("aria-label=\"Thấm và lưu tác phẩm\""),
                "{html}"
            );
            assert_eq!(
                html.matches("id=\"save-work\"").count(),
                1,
                "D1: one Lưu: {html}"
            );
            let save = html.split("id=\"save-work\"").nth(1).unwrap();
            let save = save.split('>').next().unwrap();
            assert!(save.contains("aria-label=\"Lưu\""), "{save}");
            assert!(save.contains("data-pressed=\"unknown\""), "{save}");
            assert!(
                !save.contains("aria-pressed"),
                "no claim before the private read: {save}"
            );
            assert!(html.contains("data-icon=\"bookmark-border\""), "{html}");
            assert!(
                !html.contains("data-icon=\"heart"),
                "Lưu is never a heart: {html}"
            );
            for private in ["Đã lưu", "generation", "saved-works", "Bỏ lưu", "da-luu"] {
                assert!(!html.contains(private), "{private} in SSR: {html}");
            }
            let pair = html.find("id=\"endorse-work\"").unwrap();
            assert!(
                pair < html.find("id=\"save-work\"").unwrap(),
                "Thấm then Lưu: {html}"
            );
        }
        assert_eq!(
            guest.split("id=\"save-work\"").nth(1),
            fixture.split("id=\"save-work\"").nth(1),
            "the save half does not depend on who renders it"
        );
    }

    #[test]
    fn lve_web_fixture_ssr_is_unknown_until_the_browser_reads_the_own_state() {
        let html = render(Some("fixture"), Some(summaries("r1", 3)));
        assert!(html.contains("data-pressed=\"unknown\""), "{html}");
        assert!(!html.contains("Cần đăng nhập"), "{html}");
        assert!(
            html.contains("Kiểm tra lại"),
            "unknown offers reconcile: {html}"
        );
    }
}
