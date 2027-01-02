//! Pictures of the open draft (WR-08, #1219): the button and the uploads behind the Editor's
//! cards. [`crate::image_upload::Queue`] decides, this module performs. Everything here belongs to
//! one mounted editor, so leaving the draft or changing the account ends it. Each picture keeps its
//! own upload attempt; the draft session only learns what leaving now would lose (#1220).

use leptos::prelude::*;
use vink_ui::{Button, ButtonVariant, PlainTooltip};

use super::controls::{EditorIcon, blocked, render_editor_icon};
use crate::desk_state::DraftSession;
use crate::editor::BodySource;
use crate::image_upload::Gate;
#[cfg(feature = "browser")]
use crate::image_upload::{Answer, Queue, Step, Ticket, card};

#[cfg(feature = "browser")]
const RESERVE_MS: i32 = 30_000;
/// The App closes a slow body after 60 seconds and still has to store the image.
#[cfg(feature = "browser")]
const SEND_MS: i32 = 90_000;

#[derive(Clone, Copy)]
pub(super) struct DraftImages {
    body: BodySource,
    #[cfg(feature = "browser")]
    session: RwSignal<DraftSession>,
    #[cfg(feature = "browser")]
    work: StoredValue<String>,
    #[cfg(feature = "browser")]
    gate: Memo<Gate>,
    #[cfg(feature = "browser")]
    queue: StoredValue<Queue>,
    /// The request each run waits for. Removing it aborts the request.
    #[cfg(feature = "browser")]
    requests: StoredValue<
        std::collections::HashMap<Ticket, vink_web_auth::browser::Deadline>,
        LocalStorage,
    >,
}

impl DraftImages {
    pub(super) fn new(
        body: BodySource,
        session: RwSignal<DraftSession>,
        work: StoredValue<String>,
        gate: Memo<Gate>,
    ) -> Self {
        #[cfg(feature = "browser")]
        {
            let images = Self {
                body,
                session,
                work,
                gate,
                queue: StoredValue::new(Queue::default()),
                requests: StoredValue::new_local(Default::default()),
            };
            Effect::new(move |_| {
                gate.track();
                images.pump();
            });
            on_cleanup(move || {
                images
                    .requests
                    .try_update_value(std::collections::HashMap::clear);
            });
            images
        }
        #[cfg(not(feature = "browser"))]
        {
            let _ = (session, work, gate);
            Self { body }
        }
    }
}

#[cfg(feature = "browser")]
impl DraftImages {
    /// Called while the Editor applies a change, so the work starts after that change.
    pub(super) fn heard(self, id: u32, event: String) {
        // What would be lost is recorded in the same turn, before anything can leave the page.
        if event == "waiting" {
            self.session
                .try_update(|session| session.pictures.set_waiting(id as usize));
            return;
        }
        if let Some(asset) = event.strip_prefix("landed:") {
            self.session
                .try_update(|session| session.pictures.landed(asset));
            return;
        }
        leptos::task::spawn_local(async move {
            match event.as_str() {
                "start" | "retry" | "replace" => {
                    let Some(ticket) = self.queue.try_update_value(|queue| queue.start(id)) else {
                        return;
                    };
                    self.abort(id);
                    if event == "retry" {
                        self.body.report_image(id, card::PREPARING);
                    }
                    self.prepare(ticket).await;
                }
                _ => {
                    self.queue.try_update_value(|queue| queue.stop(id));
                    self.abort(id);
                }
            }
            self.pump();
        });
    }

    async fn prepare(self, ticket: Ticket) {
        use crate::editor::bridge::Prepared;
        let outcome = self.body.prepare_image(ticket.id).await;
        self.queue.try_update_value(|queue| match outcome {
            Prepared::Ready { .. } => {
                queue.prepared(ticket);
            }
            Prepared::Failed(state) if queue.is_current(ticket) => {
                self.body.report_image(ticket.id, &state);
                queue.give_up(ticket);
            }
            Prepared::Failed(_) | Prepared::Cancelled => queue.give_up(ticket),
        });
    }

    fn abort(self, id: u32) {
        self.requests
            .try_update_value(|requests| requests.retain(|ticket, _| ticket.id != id));
    }

    /// Ends uploads of a session that is gone, then fills the free lanes.
    fn pump(self) {
        let Some(gate) = self.gate.try_get_untracked() else {
            return;
        };
        for id in self
            .queue
            .try_update_value(|queue| queue.leave_scope(&gate))
            .unwrap_or_default()
        {
            self.abort(id);
        }
        let Some((runs, cards)) = self.queue.try_update_value(|queue| queue.pump(&gate)) else {
            return;
        };
        for (id, state) in cards {
            self.body.report_image(id, state);
        }
        for ticket in runs {
            leptos::task::spawn_local(self.upload(ticket));
        }
    }

    async fn upload(self, ticket: Ticket) {
        use crate::api::draft_images;
        use crate::editor::bridge::Prepared;
        if let Prepared::Ready { blob, facts } = self.body.prepare_image(ticket.id).await {
            let mut step = self.resume(ticket);
            while let (Some(next), Some(work)) = (step, self.work.try_get_value()) {
                step = match next {
                    Step::Reserve(command_key) => {
                        let command = crate::contract::ReserveDraftImageRequest {
                            command_key,
                            mime: facts.mime.clone(),
                            bytes: facts.bytes,
                            sha256: facts.sha256.clone(),
                        };
                        let answer = match self.request(ticket, RESERVE_MS) {
                            Some(signal) => draft_images::reserve(&signal, &work, &command).await,
                            None => Answer::Lost,
                        };
                        self.answered(ticket, answer)
                    }
                    Step::Send(asset) => {
                        let answer = match self.request(ticket, SEND_MS) {
                            Some(signal) => {
                                draft_images::send(&signal, &work, &asset, &facts.mime, &blob).await
                            }
                            None => Answer::Lost,
                        };
                        self.answered(ticket, answer)
                    }
                    Step::Pause(milliseconds) => {
                        pause(milliseconds).await;
                        self.resume(ticket)
                    }
                    Step::Land(asset) => {
                        self.body.land_image(ticket.id, &asset);
                        None
                    }
                    Step::Stop(state) => {
                        self.body.report_image(ticket.id, state);
                        None
                    }
                };
            }
        } else {
            self.queue.try_update_value(|queue| queue.give_up(ticket));
        }
        self.requests
            .try_update_value(|requests| requests.remove(&ticket));
        self.pump();
    }

    fn request(self, ticket: Ticket, milliseconds: i32) -> Option<web_sys::AbortSignal> {
        let deadline = vink_web_auth::browser::Deadline::after(milliseconds)?;
        let signal = deadline.signal();
        self.requests
            .try_update_value(|requests| requests.insert(ticket, deadline))?;
        Some(signal)
    }

    fn resume(self, ticket: Ticket) -> Option<Step> {
        self.queue
            .try_update_value(|queue| {
                queue.resume(ticket, || {
                    crate::pages::publication::entropy().map(crate::endorsement_state::uuid_v4)
                })
            })
            .flatten()
    }

    fn answered(self, ticket: Ticket, answer: Answer) -> Option<Step> {
        // The session may have ended in this very turn, before the effect above ran.
        let gate = self.gate.try_get_untracked()?;
        self.queue
            .try_update_value(|queue| {
                queue.leave_scope(&gate);
                queue.answered(ticket, answer)
            })
            .flatten()
    }
}

#[cfg(feature = "browser")]
async fn pause(milliseconds: u32) {
    let timer = js_sys::Promise::new(&mut |done, _| {
        if let Some(window) = web_sys::window() {
            let _ = window
                .set_timeout_with_callback_and_timeout_and_arguments_0(&done, milliseconds as i32);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(timer).await;
}

/// Chèn ảnh in the writing tools. The Editor owns the file dialog, the place and the focus.
#[component]
pub(super) fn ImageEntry(
    images: DraftImages,
    #[prop(into)] disabled: Signal<bool>,
    on_press: Callback<()>,
) -> impl IntoView {
    view! {
        <PlainTooltip prefer_above=true id="image-entry-tooltip" text=Signal::stored("Chèn ảnh JPEG, PNG hoặc WebP".to_owned())>
            <Button
                id="image-entry"
                variant=ButtonVariant::Text
                described_by="image-entry-tooltip"
                accessible_label=Signal::stored("Chèn ảnh".to_owned())
                state=Signal::derive(move || blocked(disabled.get()))
                on_press=move |_| {
                    on_press.run(());
                    images.body.choose_images();
                }
            >
                {render_editor_icon(EditorIcon::Image)}
            </Button>
        </PlainTooltip>
    }
}
